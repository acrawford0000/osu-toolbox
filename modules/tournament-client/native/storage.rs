//! Fixed host-local files only. No paths, credentials or live connections in the session.
use super::Session;
use same_file::Handle;
use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 4 * 1024 * 1024;
const UNSAFE: &str = "Cannot verify the local save location.";
const WRITE_ERROR: &str = "Could not save. Check folder permissions and retry.";
const TOO_LARGE: &str = "Save exceeds 4 MiB. Reduce the round data.";

pub(super) fn location(root: &Path, standalone: bool) -> PathBuf {
    root.join("osu-toolbox").join(if standalone {
        "tournament-standalone.json"
    } else {
        "tournament.json"
    })
}

fn directory(path: &Path) -> Result<&Path, &'static str> {
    let dir = path.parent().ok_or(UNSAFE)?;
    if !osu_media::pinned_directory(dir) {
        return Err(UNSAFE);
    }
    Ok(dir)
}

fn existing(path: &Path) -> Result<bool, &'static str> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Ok(meta) if meta.is_file() && osu_media::safe_file(directory(path)?, path).is_some() => {
            Ok(true)
        }
        _ => Err(UNSAFE),
    }
}

pub(super) fn read(path: &Path) -> Result<Option<Vec<u8>>, &'static str> {
    let dir = path.parent().ok_or(UNSAFE)?;
    if dir
        .symlink_metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        return Ok(None);
    }
    directory(path)?;
    if !existing(path)? {
        return Ok(None);
    }
    osu_media::read_file(path, LIMIT)
        .map(Some)
        .map_err(|e| match e.kind() {
            ErrorKind::FileTooLarge => TOO_LARGE,
            _ => "Could not read the save.",
        })
}

#[derive(Default)]
struct Buffer(Vec<u8>);
impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > LIMIT - self.0.len() {
            return Err(ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn persist(
    path: &Path,
    session: &Session,
    original: Option<&[u8]>,
    replace: bool,
) -> Result<Vec<u8>, &'static str> {
    let mut buffer = Buffer::default();
    serde_json::to_writer(&mut buffer, session).map_err(|_| TOO_LARGE)?;
    let dir = path.parent().ok_or(UNSAFE)?;
    if !osu_media::pinned_directory(dir.parent().ok_or(UNSAFE)?) {
        return Err(UNSAFE);
    }
    if let Err(e) = fs::create_dir(dir)
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(WRITE_ERROR);
    }
    let identity = Handle::from_path(directory(path)?).map_err(|_| UNSAFE)?;
    let lock_path = path.with_extension("lock");
    let create = !existing(&lock_path)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create_new(create)
        .open(&lock_path)
        .map_err(|_| WRITE_ERROR)?;
    lock.try_lock()
        .map_err(|_| "Another operator is saving. Try again.")?;
    if !replace && read(path)?.as_deref() != original {
        return Err("Save changed in another window. Reload or keep this copy.");
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| WRITE_ERROR)?;
    temp.write_all(&buffer.0).map_err(|_| WRITE_ERROR)?;
    let present = existing(path)?;
    if Handle::from_path(directory(path)?).map_err(|_| UNSAFE)? != identity {
        return Err(UNSAFE);
    }
    if present && (replace || original.is_some()) {
        temp.persist(path).map_err(|_| WRITE_ERROR)?;
    } else {
        temp.persist_noclobber(path).map_err(|_| WRITE_ERROR)?;
    }
    Ok(buffer.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_input_and_output_leave_the_original_alone()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let path = location(&root, false);
        fs::create_dir(path.parent().ok_or("parent")?)?;
        fs::File::create(&path)?.set_len(LIMIT as u64 + 1)?;
        assert_eq!(read(&path), Err(TOO_LARGE));
        let session = Session {
            pool: "X".repeat(LIMIT),
            ..Session::default()
        };
        assert_eq!(persist(&path, &session, None, true), Err(TOO_LARGE));
        assert_eq!(path.metadata()?.len(), LIMIT as u64 + 1);
        Ok(())
    }

    #[test]
    fn linked_save_cannot_be_loaded_or_replaced() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let source = root.join("source");
        fs::write(&source, b"private")?;
        let path = location(&root, true);
        fs::create_dir(path.parent().ok_or("parent")?)?;
        fs::hard_link(&source, &path)?;
        assert!(read(&path).is_err());
        assert!(persist(&path, &Session::default(), None, true).is_err());
        assert_eq!(fs::read(&source)?, b"private");
        Ok(())
    }
}
