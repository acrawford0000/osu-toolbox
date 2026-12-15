//! A bounded, checkpointed in-memory image. SQLite never sees the source filename.

use crate::{Error, Stop, check_cancel};
use rusqlite::{Connection, MAIN_DB, config::DbConfig, limits::Limit};
use same_file::Handle;
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const MAX_DB: u64 = 512 * 1024 * 1024;

struct Cancellable<'a> {
    file: &'a fs::File,
    stop: &'a Stop,
}

impl Read for Cancellable<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        check_cancel(self.stop).map_err(io::Error::other)?;
        let chunk = bytes.len().min(1024 * 1024);
        self.file.read(&mut bytes[..chunk])
    }
}

fn check_file(path: &Path) -> Result<(), Error> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(Error::File);
    }
    for ext in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(ext);
        match fs::symlink_metadata(sidecar) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(Error::Busy),
        }
    }
    Ok(())
}

// A hard link can have a pending WAL under a different name.
fn check_links(file: &fs::File) -> Result<(), Error> {
    #[cfg(windows)]
    if winapi_util::file::information(file)?.number_of_links() != 1 {
        return Err(Error::File);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file.metadata()?.nlink() != 1 {
            return Err(Error::File);
        }
    }
    Ok(())
}

fn open(path: &Path) -> Result<Handle, Error> {
    check_file(path)?;
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ, FILE_FLAG_OPEN_REPARSE_POINT. Refuse writers or a swapped link.
        opts.share_mode(1).custom_flags(0x0020_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = opts.open(path)?;
    check_links(&file)?;
    if !file.metadata()?.is_file() {
        return Err(Error::File);
    }
    file.try_lock_shared().map_err(|_| Error::Busy)?;
    Ok(Handle::from_file(file)?)
}

pub(super) fn snapshot(path: &Path, stop: &Stop) -> Result<Connection, Error> {
    let source = open(path)?;
    let mut file = source.as_file();
    let before = file.metadata()?;
    if before.len() > MAX_DB {
        return Err(Error::TooLarge);
    }
    let len = usize::try_from(before.len()).map_err(|_| Error::TooLarge)?;
    let mut header = [0; 100];
    file.read_exact(&mut header).map_err(|_| Error::Invalid)?;
    if &header[..16] != b"SQLite format 3\0" || !matches!(&header[18..20], [1, 1] | [2, 2]) {
        return Err(Error::Invalid);
    }
    let page = match u16::from_be_bytes([header[16], header[17]]) {
        1 => 65536,
        n if n >= 512 && n.is_power_of_two() => usize::from(n),
        _ => return Err(Error::Invalid),
    };
    let count = u32::from_be_bytes([header[28], header[29], header[30], header[31]]);
    if !len.is_multiple_of(page) || u64::from(count) != before.len() / page as u64 {
        return Err(Error::Invalid);
    }

    // sqlite.org/c3ref/deserialize.html requires rollback-mode bytes for a memory image.
    // Adjust only our private header, after rejecting any uncheckpointed sidecars.
    header[18..20].fill(1);
    let mut db = Connection::open_in_memory()?;
    // SQLite recommends spare bytes after untrusted images. rusqlite takes a
    // single size for both the buffer and its contents. A zero tail shorter
    // than one page supplies padding without introducing another database page.
    let padding = [0u8; 32];
    let input = header
        .as_slice()
        .chain(Cancellable { file, stop })
        .take(before.len())
        .chain(padding.as_slice());
    let copied = db.deserialize_read_exact(MAIN_DB, input, len + padding.len(), true);
    check_cancel(stop)?;
    copied?;
    // Reopen under the same nonblocking, no-follow policy. A replacement
    // must not be able to stall the identity check with a named pipe.
    let current = open(path)?;
    let after = file.metadata()?;
    if before.len() != after.len() || before.modified()? != after.modified()? || source != current {
        return Err(Error::Busy);
    }

    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 64 * 1024)?;
    db.set_limit(Limit::SQLITE_LIMIT_SCHEMA, 512)?;
    db.set_limit(Limit::SQLITE_LIMIT_COLUMN, 128)?;
    db.set_limit(Limit::SQLITE_LIMIT_EXPR_DEPTH, 64)?;
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    db.execute_batch(
        "PRAGMA query_only=ON; PRAGMA temp_store=MEMORY; PRAGMA automatic_index=OFF;",
    )?;
    // Bound pathological joins even when the input omits indexes.
    let mut ticks = 0;
    let cancel = stop.clone();
    db.progress_handler(
        1000,
        Some(move || {
            ticks += 1;
            ticks > 20_000 || check_cancel(&cancel).is_err()
        }),
    )?;
    Ok(db)
}
