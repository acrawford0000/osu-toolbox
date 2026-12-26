//! Resolve and read native files without following links within a selected root.

use crate::MAX_MAP_BYTES;
use same_file::Handle;
use std::{
    fs,
    io::{self, ErrorKind, Read},
    path::{Component, Path, PathBuf},
};

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes junctions and other reparse points that are not symlinks.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

/// Return a canonical directory, skipping inaccessible, linked and non-directory entries.
#[must_use]
pub fn directory(path: &Path) -> Option<PathBuf> {
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_dir() || is_link(&metadata) {
        return None;
    }
    path.canonicalize().ok()
}

// Windows can put a short name (e.g. RUNNER~1) in TEMP while a saved
// root has its long name. Verify each alternate spelling from the trusted
// parent. Resolving the whole candidate first would hide junctions.
#[cfg(windows)]
fn local_alias_suffix<'a>(base: &Path, path: &'a Path) -> Option<&'a Path> {
    use std::path::Prefix::{Disk, VerbatimDisk};

    let mut actual = path.components();
    let mut parent = PathBuf::new();
    for expected in base.components() {
        let candidate = actual.next()?;
        match (expected, candidate) {
            (Component::Prefix(a), Component::Prefix(b)) => match (a.kind(), b.kind()) {
                (Disk(x) | VerbatimDisk(x), Disk(y) | VerbatimDisk(y)) if x == y => {}
                _ => return None,
            },
            (a, b) if a == b => {}
            (Component::Normal(name), Component::Normal(alias))
                if !alias.as_encoded_bytes().contains(&b':') =>
            {
                if directory(&parent.join(alias))? != parent.join(name) {
                    return None;
                }
            }
            _ => return None,
        }
        parent.push(expected);
    }
    Some(actual.as_path())
}

// macOS may store an asset under /var while the picker resolves its parent
// to /private/var. Only translate the OS prefix. Never resolve the untrusted
// tail before safe_file has examined every component.
#[cfg(target_os = "macos")]
fn local_alias_suffix<'a>(base: &Path, path: &'a Path) -> Option<&'a Path> {
    for (alias, target) in [("/var", "/private/var"), ("/tmp", "/private/tmp")] {
        if let Ok(rest) = path.strip_prefix(alias)
            && let Ok(root) = base.strip_prefix(target)
            && Path::new(alias).canonicalize().ok()?.as_path() == Path::new(target)
        {
            return rest.strip_prefix(root).ok();
        }
    }
    None
}

/// Check whether an absolute cached root names this specific directory.
/// OS aliases may affect the spelling of a root in an older index.
#[must_use]
pub fn matches_directory(root: &Path, recorded: &Path) -> bool {
    if root == recorded {
        return true;
    }
    directory(root).is_some_and(|actual| same_spelling(&actual, recorded))
}

#[cfg(any(windows, target_os = "macos"))]
fn same_spelling(actual: &Path, path: &Path) -> bool {
    dunce::simplified(actual) == dunce::simplified(path)
        || local_alias_suffix(actual, path).is_some_and(|tail| tail.as_os_str().is_empty())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn same_spelling(actual: &Path, path: &Path) -> bool {
    actual == path
}

/// Resolve a directory the user explicitly chose, including a junction or symlink.
///
/// Persist this destination so a later alias change cannot retarget an installation.
/// Never call this on a database, a path from a game file, or a stored media root.
///
/// # Errors
/// Rejects relative paths, inaccessible destinations and non-directories.
pub fn selected_directory(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let target = dunce::canonicalize(path)?;
    let meta = target.symlink_metadata()?;
    if !meta.is_dir() || is_link(&meta) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(target)
}

/// Check that a stored destination still resolves to itself. A replaced parent
/// must not redirect access even if the last path component is still a folder.
#[must_use]
pub fn pinned_directory(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Some(actual) = directory(path) else {
        return false;
    };
    same_spelling(&actual, path)
}

/// Resolve an existing regular file beneath a selected folder.
///
/// Accepts root-relative references and absolute paths from an existing index.
/// Rejects traversal, hard links and reparse points, including Windows junctions.
/// The returned path describes the current file, so recheck cached references
/// at the time of use. Use [read_file] for a bounded, identity-checked read.
#[must_use]
pub fn safe_file(root: &Path, path: &Path) -> Option<PathBuf> {
    resolve_file(root, path).map(|(path, _)| path)
}

fn confined_leaf(root: &Path, path: &Path) -> Option<(PathBuf, PathBuf)> {
    let base = directory(root)?;
    let relative = if path.is_absolute() {
        // Windows canonical paths can have a verbatim prefix that cached
        // paths from an older library or another adapter do not have.
        let suffix = path
            .strip_prefix(&base)
            .or_else(|_| path.strip_prefix(root))
            .or_else(|_| dunce::simplified(path).strip_prefix(dunce::simplified(&base)))
            .ok();
        #[cfg(any(windows, target_os = "macos"))]
        let suffix = suffix.or_else(|| local_alias_suffix(&base, path));
        suffix?
    } else {
        path
    };

    let mut current = base.clone();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        let Component::Normal(part) = component else {
            return None;
        };
        if part.as_encoded_bytes().contains(&b':') {
            return None;
        }
        current.push(part);
        if components.peek().is_some() {
            let metadata = current.symlink_metadata().ok()?;
            if !metadata.is_dir() || is_link(&metadata) {
                return None;
            }
        }
    }
    Some((base, current))
}

/// Confirm only an absent leaf in a still-accessible, unchanged directory.
/// Missing parents, redirected paths and failed access remain inconclusive.
#[must_use]
pub fn missing_indexed_file(root: &Path, path: &Path) -> bool {
    if !path.is_absolute() || !pinned_directory(root) {
        return false;
    }
    let Some((_, leaf)) = confined_leaf(root, path) else {
        return false;
    };
    let Some(parent) = leaf.parent() else {
        return false;
    };
    leaf == path
        && pinned_directory(parent)
        && leaf
            .symlink_metadata()
            .is_err_and(|e| e.kind() == ErrorKind::NotFound)
        && pinned_directory(parent)
        && pinned_directory(root)
}

fn resolve_file(root: &Path, path: &Path) -> Option<(PathBuf, fs::File)> {
    let (base, current) = confined_leaf(root, path)?;
    let file = open_file(&current).ok()?;
    let canonical = current.canonicalize().ok()?;
    canonical.starts_with(base).then_some((canonical, file))
}

/// Open a selected native file for read-only streaming.
///
/// For references from an external file, resolve the path with [safe_file]
/// first. Streaming callers enforce their own read limit and identity checks.
///
/// # Errors
///
/// Rejects inaccessible files, non-regular files, and linked file entries.
pub fn open_file(path: &Path) -> io::Result<fs::File> {
    open_regular(path, Access::Exclusive)
}

/// Check an installation's database type and size without reading any bytes.
/// The game may have it open while a user saves a folder.
///
/// # Errors
/// Returns an error for an inaccessible, linked or non-regular file.
pub fn database_size(path: &Path) -> io::Result<u64> {
    open_regular(path, Access::Metadata)?
        .metadata()
        .map(|m| m.len())
}

enum Access {
    Exclusive,
    Metadata,
    Observe,
}
/// Read a live database without blocking the game. The caller must reject
/// changes to the file identity and commit marker across the observation.
/// # Errors
/// Rejects links, aliases and non-regular files as for [open_file].
pub fn observe_file(path: &Path) -> io::Result<fs::File> {
    open_regular(path, Access::Observe)
}

fn open_regular(path: &Path, access: Access) -> io::Result<fs::File> {
    #[cfg(not(windows))]
    let _ = access;
    let reject = || io::Error::new(ErrorKind::InvalidInput, "expected an unlinked regular file");
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file()
        || is_link(&metadata)
        || path
            .file_name()
            .is_none_or(|s| s.as_encoded_bytes().contains(&b':'))
    {
        return Err(reject());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ and FILE_FLAG_OPEN_REPARSE_POINT. A concurrent
        // writer, deletion or replacement by a link must not redirect a read.
        if matches!(access, Access::Metadata) {
            // No data access. Registration may coexist with the game. Actual
            // imports below still require exclusive access against writers.
            options.access_mode(0).share_mode(7);
        } else if matches!(access, Access::Observe) {
            options.share_mode(7);
        } else {
            options.share_mode(1);
        }
        options.custom_flags(0x0020_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err(reject());
    }
    #[cfg(windows)]
    if winapi_util::file::information(&file)?.number_of_links() != 1 {
        return Err(reject());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(reject());
        }
    }
    Ok(file)
}

/// Read a selected regular file, checking its identity and size before returning.
///
/// Pass only explicitly selected files or paths resolved by [safe_file].
///
/// # Errors
///
/// Reports I/O errors for inaccessible, linked, changing or non-regular files,
/// [ErrorKind::FileTooLarge] for inputs above the byte limit and
/// [ErrorKind::OutOfMemory] for failed reservations.
pub fn read_file(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    read_opened(path, open_file(path)?, limit).map(|(bytes, _)| bytes)
}

fn read_opened(path: &Path, file: fs::File, limit: usize) -> io::Result<(Vec<u8>, fs::Metadata)> {
    let source = Handle::from_file(file)?;
    let mut file = source.as_file();
    let before = file.metadata()?;
    let len = usize::try_from(before.len())
        .ok()
        .filter(|&len| len <= limit)
        .ok_or(ErrorKind::FileTooLarge)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| ErrorKind::OutOfMemory)?;
    bytes.resize(len, 0);
    file.read_exact(&mut bytes)?;
    let current = Handle::from_file(open_file(path)?)?;
    let after = file.metadata()?;
    if source != current || before.len() != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "file changed during read",
        ));
    }
    Ok((bytes, after))
}

/// Read an enumerated map and return the metadata for those exact bytes.
///
/// Pass a canonical absolute path from directory enumeration or [safe_file].
/// The file is opened under the selected root and checked again after reading.
/// Use the returned metadata for the index stamp, never as an access grant.
///
/// # Errors
/// Rejects paths outside the root, aliases of the indexed path and changes
/// during the read. Applies the same bounds and identity checks as [read_map].
pub fn read_indexed_map(root: &Path, path: &Path) -> io::Result<(Vec<u8>, fs::Metadata)> {
    let (_, file) = resolve_file(root, path)
        .filter(|(canonical, _)| canonical == path)
        .ok_or(ErrorKind::InvalidInput)?;
    let result = read_opened(path, file, MAX_MAP_BYTES)?;
    if path.canonicalize()? != path {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(result)
}

/// Read a selected .osu file or a lazer map store entry.
///
/// # Errors
///
/// Propagates [read_file] errors, applying the [MAX_MAP_BYTES] limit.
pub fn read_map(path: &Path) -> io::Result<Vec<u8>> {
    read_file(path, MAX_MAP_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_cached_aliases_use_only_the_trusted_system_prefix() -> io::Result<()> {
        let tmp = tempfile::tempdir_in("/tmp")?;
        let root = tmp.path().canonicalize()?;
        let file = tmp.path().join("song.ogg");
        fs::write(&file, b"music")?;
        assert!(matches_directory(&root, tmp.path()));
        assert!(pinned_directory(tmp.path()));
        assert_eq!(safe_file(&root, &file), Some(file.canonicalize()?));
        let redirect = tmp.path().join("redirect");
        std::os::unix::fs::symlink(&root, &redirect)?;
        assert!(!matches_directory(&root, &redirect));
        assert!(safe_file(&root, &redirect.join("song.ogg")).is_none());
        Ok(())
    }

    #[test]
    fn resolves_native_and_relative_paths_but_rechecks_after_deletion() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("Songs");
        fs::create_dir_all(root.join("曲"))?;
        let child = Path::new("曲/music.mp3");
        let file = root.join(child);
        fs::write(&file, b"audio")?;
        let canonical = file.canonicalize()?;

        assert_eq!(safe_file(&root, child).as_ref(), Some(&canonical));
        assert_eq!(safe_file(&root, &file).as_ref(), Some(&canonical));
        assert_eq!(safe_file(&root, &canonical).as_ref(), Some(&canonical));
        #[cfg(windows)]
        assert_eq!(
            safe_file(&root.canonicalize()?, &file).as_ref(),
            Some(&canonical)
        );
        #[cfg(windows)]
        {
            let other_case = temp.path().join("songs");
            let resolved = safe_file(&root.canonicalize()?, &other_case.join(child));
            if other_case.is_dir() {
                assert_eq!(resolved.as_ref(), Some(&canonical));
            } else {
                // Windows allows case-sensitive directories.
                assert!(resolved.is_none());
            }
        }
        let (bytes, metadata) = read_indexed_map(&root, &canonical)?;
        assert_eq!(bytes, b"audio");
        assert_eq!(metadata.len(), 5);
        assert_eq!(metadata.modified()?, file.metadata()?.modified()?);
        assert!(read_indexed_map(&root, child).is_err());
        assert!(safe_file(&root, Path::new("曲")).is_none());
        assert!(safe_file(&root, Path::new("../Songs/曲/music.mp3")).is_none());
        let sibling = temp.path().join("Songs-extra");
        fs::write(&sibling, b"private")?;
        assert!(safe_file(&root, &sibling).is_none());
        assert!(read_indexed_map(&root, &sibling.canonicalize()?).is_err());
        fs::remove_file(&file)?;
        assert!(safe_file(&root, &canonical).is_none());
        assert!(read_file(&canonical, 5).is_err());
        Ok(())
    }

    #[test]
    fn rejects_links_directories_and_oversized_files_before_allocating() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("input.osu");
        fs::write(&path, b"data")?;
        assert_eq!(read_file(&path, 4)?, b"data");
        assert_eq!(
            read_file(&path, 3).expect_err("byte limit").kind(),
            ErrorKind::FileTooLarge
        );
        assert!(read_map(temp.path()).is_err());
        fs::File::create(&path)?.set_len(20_000_001)?;
        assert_eq!(
            read_map(&path).expect_err("oversized map").kind(),
            ErrorKind::FileTooLarge
        );
        assert_eq!(
            read_indexed_map(temp.path(), &path.canonicalize()?)
                .expect_err("oversized map")
                .kind(),
            ErrorKind::FileTooLarge
        );
        let alias = temp.path().join("alias");
        fs::hard_link(&path, &alias)?;
        assert!(safe_file(temp.path(), &path).is_none());
        assert!(safe_file(temp.path(), &alias).is_none());
        assert_eq!(
            read_indexed_map(temp.path(), &path.canonicalize()?)
                .expect_err("hard link")
                .kind(),
            ErrorKind::InvalidInput
        );
        assert_eq!(
            read_map(&alias).expect_err("linked input").kind(),
            ErrorKind::InvalidInput
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn skips_leaf_and_parent_symlinks() -> io::Result<()> {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir(root.join("real"))?;
        fs::write(root.join("real/song"), b"song")?;
        symlink(root.join("real/song"), root.join("link"))?;
        symlink(root.join("real"), root.join("linked"))?;
        assert!(safe_file(root, Path::new("link")).is_none());
        assert!(read_map(&root.join("link")).is_err());
        assert!(safe_file(root, Path::new("linked/song")).is_none());
        assert!(directory(&root.join("linked")).is_none());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn skips_windows_junctions_even_if_they_stay_inside_the_root() -> io::Result<()> {
        use std::{os::windows::process::CommandExt, process::Command};
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let real = root.join("real");
        let junction = root.join("junction");
        fs::create_dir(&real)?;
        fs::write(real.join("song"), b"song")?;
        // A junction does not require developer mode or elevation. Keep all
        // fixture paths out of shell source and avoid opening a console.
        let status = Command::new("powershell.exe")
            .creation_flags(0x0800_0000)
            .env("TEST_JUNCTION", &junction)
            .env("TEST_TARGET", &real)
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "New-Item -ItemType Junction -Path $env:TEST_JUNCTION -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"])
            .status()?;
        assert!(status.success());
        assert!(junction.join("song").is_file());
        assert!(directory(&junction).is_none());
        assert!(safe_file(root, Path::new("junction/song")).is_none());
        assert!(safe_file(&junction, Path::new("song")).is_none());
        assert!(safe_file(&real.canonicalize()?, &junction.join("song")).is_none());
        Ok(())
    }
}
