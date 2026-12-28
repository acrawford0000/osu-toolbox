//! Native export policy shared by both window modes.
use same_file::Handle;
use score_engine::FolderRegistry;
use std::{io::ErrorKind, path::Path};

const CHOOSE: &str = "Choose an existing folder outside osu! and Toolbox.";
const SETTINGS: &str = "Could not check protected folders. Check Settings and try again.";

/// Check an existing export parent on a worker before staging or publishing.
/// The caller must keep the same directory identity and use a no-clobber write.
pub(crate) fn validate(parent: &Path) -> Result<(), &'static str> {
    validate_for(parent, &crate::data_root().ok_or(SETTINGS)?)
}

pub(crate) struct Guard(Handle);
impl Guard {
    pub(crate) fn new(dir: &Path) -> Result<Self, &'static str> {
        let handle = Handle::from_path(dir).map_err(|_| CHOOSE)?;
        validate(dir)?;
        Ok(Self(handle))
    }
    pub(crate) fn check(&self, dir: &Path) -> Result<(), &'static str> {
        validate(dir)?;
        if self.0 != Handle::from_path(dir).map_err(|_| CHOOSE)? {
            return Err(CHOOSE);
        }
        Ok(())
    }
}

fn validate_for(parent: &Path, base: &Path) -> Result<(), &'static str> {
    if !osu_media::pinned_directory(parent) {
        return Err(CHOOSE);
    }
    let original = Handle::from_path(parent).map_err(|_| CHOOSE)?;
    if !osu_media::pinned_directory(base) {
        return Err(SETTINGS);
    }
    let shared = toolbox_storage::shared_home(&base.join(toolbox_storage::SCORE_HOSTS[0]));
    let registry = FolderRegistry::open(&shared).map_err(|_| SETTINGS)?;
    let sources = registry.sources().map_err(|_| SETTINGS)?;
    let roots = [base, shared.as_path()]
        .into_iter()
        .chain(sources.iter().flat_map(|source| {
            std::iter::once(Path::new(&source.root)).chain(source.songs.as_deref().map(Path::new))
        }));

    // Compare identities too. Different drive aliases or mount points may
    // name the same directory even after canonicalization.
    let mut protected = Vec::new();
    for root in roots {
        if parent.starts_with(root) || root.canonicalize().is_ok_and(|dir| parent.starts_with(dir))
        {
            return Err(CHOOSE);
        }
        match Handle::from_path(root) {
            Ok(handle) => protected.push(handle),
            // The registry retains disconnected installations.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err(SETTINGS),
        }
    }
    for ancestor in parent.ancestors() {
        let identity = Handle::from_path(ancestor).map_err(|_| CHOOSE)?;
        if protected.contains(&identity) {
            return Err(CHOOSE);
        }
        for marker in ["osu!.db", "scores.db", "client.realm"] {
            match ancestor.join(marker).symlink_metadata() {
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                _ => return Err(CHOOSE),
            }
        }
    }
    if !osu_media::pinned_directory(parent)
        || Handle::from_path(parent).map_err(|_| CHOOSE)? != original
    {
        return Err(CHOOSE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    type Test = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn protects_storage_and_registered_folders_without_markers() -> Test {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let base = root.join("host");
        let shared = toolbox_storage::shared_home(&base.join(toolbox_storage::SCORE_HOSTS[0]));
        let stable = root.join("stable");
        let songs = root.join("external");
        let lazer = root.join("lazer");
        let safe = root.join("external-copy");
        let protected = [&base, &shared, &stable, &songs, &lazer];
        for path in protected {
            fs::create_dir_all(path.join("nested"))?;
        }
        fs::create_dir(&safe)?;
        let settings = shared.join("game-folders-v1.json");
        fs::write(
            &settings,
            serde_json::to_vec(&serde_json::json!({
                "folders": [
                    {"kind":"stable", "root":stable, "songs":songs},
                    {"kind":"lazer", "root":lazer, "songs":null}
                ],
                "removed":[]
            }))?,
        )?;
        assert_eq!(validate_for(&safe, &base), Ok(()));
        for path in protected {
            assert_eq!(validate_for(path, &base), Err(CHOOSE));
            assert_eq!(validate_for(&path.join("nested"), &base), Err(CHOOSE));
        }
        fs::write(settings, b"{")?;
        assert_eq!(validate_for(&safe, &base), Err(SETTINGS));
        Ok(())
    }

    #[test]
    fn rejects_invalid_parents_and_unregistered_game_ancestors() -> Test {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let base = root.join("host");
        fs::create_dir(&base)?;
        assert_eq!(validate_for(Path::new("."), &base), Err(CHOOSE));
        assert_eq!(validate_for(&root.join("missing"), &base), Err(CHOOSE));
        for marker in ["osu!.db", "scores.db", "client.realm"] {
            let game = root.join(format!("with-{marker}"));
            let nested = game.join("nested");
            fs::create_dir_all(&nested)?;
            assert_eq!(validate_for(&nested, &base), Ok(()));
            fs::write(game.join(marker), b"")?;
            assert_eq!(validate_for(&game.join(marker), &base), Err(CHOOSE));
            assert_eq!(validate_for(&nested, &base), Err(CHOOSE));
        }
        Ok(())
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn rejects_redirected_ancestors() -> Test {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let base = root.join("host");
        let alias = root.join("alias");
        fs::create_dir_all(base.join("nested"))?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&base, &alias)?;
        #[cfg(windows)]
        {
            use std::{os::windows::process::CommandExt, process::Command};
            let status = Command::new("powershell.exe")
                .creation_flags(0x0800_0000)
                .env("TEST_JUNCTION", &alias)
                .env("TEST_TARGET", &base)
                .args(["-NoProfile", "-NonInteractive", "-Command",
                    "New-Item -ItemType Junction -Path $env:TEST_JUNCTION -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"])
                .status()?;
            assert!(status.success());
        }
        assert!(alias.join("nested").is_dir());
        assert_eq!(validate_for(&alias.join("nested"), &base), Err(CHOOSE));

        // A stored alias may also point at a normally spelled destination.
        let other = root.join("other-host");
        let shared = toolbox_storage::shared_home(&other.join(toolbox_storage::SCORE_HOSTS[0]));
        fs::create_dir_all(&shared)?;
        fs::write(
            shared.join("game-folders-v1.json"),
            serde_json::to_vec(&serde_json::json!({
                "folders": [{"kind":"stable", "root":alias, "songs":null}],
                "removed":[]
            }))?,
        )?;
        assert_eq!(validate_for(&base.join("nested"), &other), Err(CHOOSE));
        Ok(())
    }
}
