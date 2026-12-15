//! Copy exactly once, validate source identity and clean up on every path.
use crate::{Error, checkpoint, snapshot::Source};
use std::{fs::File, path::Path};

pub(crate) fn file(scratch: &Path) -> Result<File, Error> {
    osu_media::open_file(&scratch.join("snapshot.realm")).map_err(|_| Error::Workspace)
}

pub(crate) fn snapshot<T, F: FnMut() -> bool>(
    root: &Path,
    mut cancelled: F,
    read: impl FnOnce(&Path, &mut F) -> Result<T, Error>,
) -> Result<T, Error> {
    checkpoint(&mut cancelled)?;
    let mut source = Source::open(root)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix("toolbox-lazer-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let scratch = builder.tempdir().map_err(|_| Error::Workspace)?;
    source.copy(scratch.path(), &mut cancelled)?;
    checkpoint(&mut cancelled)?;
    let result = read(scratch.path(), &mut cancelled)?;
    source.verify()?;
    checkpoint(&mut cancelled)?;
    scratch.close().map_err(|_| Error::Workspace)?;
    Ok(result)
}
