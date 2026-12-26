//! Verify the source while copying, then release the Windows writer exclusion.

use crate::{Error, checkpoint};
use same_file::Handle;
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

const MAX_SOURCE: u64 = 4 * 1024 * 1024 * 1024;

fn size(length: u64) -> Result<u64, Error> {
    match length {
        0 => Err(Error::Invalid),
        1..=MAX_SOURCE => Ok(length),
        _ => Err(Error::Limit),
    }
}

fn open(path: &Path) -> std::io::Result<Handle> {
    Handle::from_file(osu_media::open_file(path)?)
}

/// Read a small, opaque change marker for a granted client.realm.
///
/// Includes file length, modification time, both header slots, the active
/// selector and the current group node. Scope the marker to one installation.
/// Use a verified snapshot for data and recheck the marker before publishing.
///
/// # Errors
/// Returns [Error] for inaccessible, linked, changed, oversized, malformed
/// or unsupported Realm sources.
///
/// # Examples
///
/// ```no_run
/// # fn example(granted_root: &std::path::Path) -> Result<(), osu_lazer::Error> {
/// let before = osu_lazer::revision(granted_root)?;
/// let sets = osu_lazer::mapset_catalog(granted_root, || false)?;
/// if osu_lazer::revision(granted_root)? != before {
///     return Err(osu_lazer::Error::Changed);
/// }
/// # Ok(())
/// # }
/// ```
pub fn revision(root: &Path) -> Result<Vec<u8>, Error> {
    let source = Source::open(root)?;
    let file = source
        .handle
        .as_file()
        .try_clone()
        .map_err(|_| Error::Source)?;
    let mut marker = crate::realm::revision(file)?;
    let modified = source
        .modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| Error::Source)?;
    marker.extend(source.length.to_le_bytes());
    marker.extend(modified.as_nanos().to_le_bytes());
    source.verify()?;
    Ok(marker)
}

// Only for import confirmation. Use independent file positions for each
// header read. Scans and persistent indexing retain writer exclusion.
pub(crate) fn observe<T>(
    root: &Path,
    read: impl FnOnce(File) -> Result<T, Error>,
) -> Result<T, Error> {
    let path = osu_media::directory(root)
        .ok_or(Error::Source)?
        .join("client.realm");
    let open = || osu_media::observe_file(&path).map_err(|_| Error::Source);
    let anchor = Handle::from_file(open()?).map_err(|_| Error::Source)?;
    let marker = || {
        let file = open()?;
        let handle = Handle::from_file(file.try_clone().map_err(|_| Error::Source)?)
            .map_err(|_| Error::Source)?;
        if handle != anchor {
            return Err(Error::Changed);
        }
        let meta = file.metadata().map_err(|_| Error::Source)?;
        Ok((
            size(meta.len())?,
            meta.modified().map_err(|_| Error::Source)?,
            crate::realm::revision(file)?,
        ))
    };
    let before = marker()?;
    let result = read(anchor.as_file().try_clone().map_err(|_| Error::Source)?)?;
    if marker()? != before {
        return Err(Error::Changed);
    }
    Ok(result)
}

pub(crate) struct Source {
    path: PathBuf,
    handle: Handle,
    length: u64,
    modified: SystemTime,
}

impl Source {
    pub(crate) fn open(root: &Path) -> Result<Self, Error> {
        let path = osu_media::directory(root)
            .ok_or(Error::Source)?
            .join("client.realm");
        let handle = open(&path).map_err(|_| Error::Source)?;
        let meta = handle.as_file().metadata().map_err(|_| Error::Source)?;
        Ok(Self {
            path,
            handle,
            length: size(meta.len())?,
            modified: meta.modified().map_err(|_| Error::Source)?,
        })
    }

    pub(crate) fn verify(&self) -> Result<(), Error> {
        let current = open(&self.path).map_err(|_| Error::Changed)?;
        let meta = current.as_file().metadata().map_err(|_| Error::Changed)?;
        if self.handle != current
            || meta.len() != self.length
            || meta.modified().ok() != Some(self.modified)
        {
            return Err(Error::Changed);
        }
        Ok(())
    }

    pub(crate) fn copy(
        &mut self,
        scratch: &Path,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<(), Error> {
        let mut file =
            File::create_new(scratch.join("snapshot.realm")).map_err(|_| Error::Workspace)?;
        let mut remaining = self.length;
        let mut buffer = vec![0; 1024 * 1024];
        while remaining != 0 {
            checkpoint(cancelled)?;
            let n = remaining.min(buffer.len() as u64) as usize;
            self.handle
                .as_file_mut()
                .read_exact(&mut buffer[..n])
                .map_err(|_| Error::Changed)?;
            file.write_all(&buffer[..n]).map_err(|_| Error::Workspace)?;
            remaining -= n as u64;
        }
        file.sync_all().map_err(|_| Error::Workspace)?;
        self.verify()?;
        #[cfg(windows)]
        {
            // Keep a same-file identity token but allow osu! to resume saving.
            let shared = Handle::from_path(&self.path).map_err(|_| Error::Changed)?;
            if shared != self.handle {
                return Err(Error::Changed);
            }
            self.handle = shared;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn rejects_empty_and_oversized_sources_before_copying() {
        assert_eq!(size(0), Err(Error::Invalid));
        assert_eq!(size(MAX_SOURCE), Ok(MAX_SOURCE));
        assert_eq!(size(MAX_SOURCE + 1), Err(Error::Limit));
    }

    #[test]
    fn rejects_missing_nonregular_and_linked_sources() -> std::io::Result<()> {
        let root = tempdir()?;
        let db = root.path().join("client.realm");
        assert!(matches!(Source::open(root.path()), Err(Error::Source)));
        fs::create_dir(&db)?;
        assert!(matches!(Source::open(root.path()), Err(Error::Source)));
        fs::remove_dir(&db)?;
        let external = root.path().join("external.realm");
        fs::write(&external, b"original")?;
        fs::hard_link(&external, &db)?;
        assert!(matches!(Source::open(root.path()), Err(Error::Source)));
        #[cfg(unix)]
        {
            fs::remove_file(&db)?;
            std::os::unix::fs::symlink(&external, &db)?;
            assert!(matches!(Source::open(root.path()), Err(Error::Source)));
        }
        assert_eq!(fs::read(&external)?, b"original");
        Ok(())
    }

    #[test]
    fn isolated_copies_are_cleaned_up_and_never_overwrite() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = tempdir()?;
        let source = root.path().join("client.realm");
        fs::write(&source, b"original")?;
        let mut read = Source::open(root.path())?;
        let first = tempdir()?;
        let other = tempdir()?;
        let snapshot = first.path().join("snapshot.realm");
        assert_ne!(first.path(), other.path());
        read.copy(first.path(), &mut || false)?;
        assert_eq!(
            read.copy(first.path(), &mut || false),
            Err(Error::Workspace)
        );
        assert_eq!(fs::read(&snapshot)?, b"original");
        fs::write(&snapshot, b"copy")?;
        assert_eq!(fs::read(&source)?, b"original");
        drop(first);
        assert!(!snapshot.exists());
        assert!(other.path().is_dir());
        Ok(())
    }

    #[test]
    fn cancellation_during_a_copy_discards_partial_data() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = tempdir()?;
        let db = root.path().join("client.realm");
        File::create_new(&db)?.set_len(2 * 1024 * 1024)?;
        let mut source = Source::open(root.path())?;
        let scratch = tempdir()?;
        let copy = scratch.path().join("snapshot.realm");
        let mut calls = 0;
        assert_eq!(
            source.copy(scratch.path(), &mut || {
                calls += 1;
                calls > 1
            }),
            Err(Error::Cancelled)
        );
        assert_eq!(copy.metadata()?.len(), 1024 * 1024);
        drop(scratch);
        assert!(!copy.exists());
        assert_eq!(db.metadata()?.len(), 2 * 1024 * 1024);
        Ok(())
    }

    #[test]
    fn refuse_a_replaced_source_after_copying() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempdir()?;
        let db = root.path().join("client.realm");
        fs::write(&db, b"first")?;
        let mut source = Source::open(root.path())?;
        let scratch = tempdir()?;
        source.copy(scratch.path(), &mut || false)?;
        fs::rename(&db, root.path().join("old.realm"))?;
        fs::write(&db, b"second")?;
        assert_eq!(source.verify(), Err(Error::Changed));
        Ok(())
    }
}
