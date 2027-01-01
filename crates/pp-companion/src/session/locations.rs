use super::{Program, Result, Session, executable};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const SAVE: &str = "Could not save companion locations. Check Toolbox data folder permissions.";
const LIMIT: usize = 32768;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Locations {
    tosu: Option<PathBuf>,
    jkps: Option<PathBuf>,
    custom: Option<PathBuf>,
}
fn local(path: &Path) -> bool {
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
    {
        return false;
    }
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
}

impl Session {
    /// Restore native selections once. Launch and write permissions are checked separately.
    pub fn restore(&mut self, home: &Path) {
        if self.settings.is_some() {
            return;
        }
        let path = home.join("pp-locations.json");
        let saved = osu_media::pinned_directory(home)
            .then(|| osu_media::safe_file(home, &path))
            .flatten()
            .and_then(|file| osu_media::read_file(&file, LIMIT).ok())
            .and_then(|data| serde_json::from_slice::<Locations>(&data).ok())
            .unwrap_or_default();
        self.tosu.selected = saved.tosu.clone().filter(|p| local(p));
        self.jkps.selected = saved.jkps.clone().filter(|p| local(p));
        self.settings = Some((path, saved));
    }

    fn store(&mut self, choices: Locations) -> Result<()> {
        let (path, previous) = self.settings.as_mut().ok_or(SAVE)?;
        let home = path.parent().ok_or(SAVE)?;
        fs::create_dir_all(home).map_err(|_| SAVE)?;
        if !osu_media::pinned_directory(home) {
            return Err(SAVE);
        }
        let bytes = serde_json::to_vec(&choices).map_err(|_| SAVE)?;
        if bytes.len() > LIMIT {
            return Err(SAVE);
        }
        let mut file = tempfile::NamedTempFile::new_in(home).map_err(|_| SAVE)?;
        file.write_all(&bytes)
            .and_then(|()| file.as_file().sync_all())
            .map_err(|_| SAVE)?;
        file.persist(&*path).map_err(|_| SAVE)?;
        *previous = choices;
        Ok(())
    }
    /// Remember a native executable selection without granting launch permission.
    /// # Errors
    /// Rejects invalid executables and failed preference writes.
    pub fn remember(&mut self, program: Program, path: PathBuf) -> Result<()> {
        executable(program, &path)?;
        let mut choices = self.settings.as_ref().ok_or(SAVE)?.1.clone();
        match program {
            Program::Tosu => {
                if self.tosu.selected.as_ref() != Some(&path) {
                    choices.custom = None;
                }
                choices.tosu = Some(path.clone());
            }
            Program::Jkps => choices.jkps = Some(path.clone()),
        }
        self.store(choices)?;
        self.slot(program).selected = Some(path);
        Ok(())
    }
    /// Set or reset the static override shared with community downloads.
    /// # Errors
    /// Rejects non-local folders and failed preference writes.
    pub fn set_static(&mut self, folder: Option<PathBuf>) -> Result<()> {
        if folder
            .as_ref()
            .is_some_and(|p| !local(p) || !osu_media::pinned_directory(p))
        {
            return Err("Choose a local static folder.");
        }
        let mut choices = self.settings.as_ref().ok_or(SAVE)?.1.clone();
        choices.custom = folder;
        choices.tosu.clone_from(&self.tosu.selected);
        self.store(choices)
    }
    /// Whether an explicit static directory is configured.
    #[must_use]
    pub fn custom_static(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|(_, s)| s.custom.is_some())
    }
    /// Resolve the current static location. Never fall back when an override disappears.
    /// # Errors
    /// Missing selections and inaccessible overrides require a new native selection.
    pub fn static_root(&self) -> Result<PathBuf> {
        if let Some(folder) = self.settings.as_ref().and_then(|(_, s)| s.custom.as_ref()) {
            return if local(folder) && osu_media::pinned_directory(folder) {
                Ok(folder.clone())
            } else {
                Err("Choose the custom static folder again or reset it on the tosu page.")
            };
        }
        let missing = "Choose Locate tosu on the tosu page first.";
        let path = self.tosu.selected.as_ref().ok_or(missing)?;
        executable(Program::Tosu, path).map_err(|_| missing)?;
        Ok(path.parent().ok_or(missing)?.join("static"))
    }
}

#[test]
fn remembered_locations_survive_restart_and_follow_tosu()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let exe = home.join(Program::Tosu.executable());
    let header = if cfg!(windows) { b"MZ00" } else { b"\x7fELF" };
    fs::write(&exe, header)?;
    let mut first = Session::default();
    first.restore(home);
    first.remember(Program::Tosu, exe.clone())?;
    if cfg!(windows) {
        let keys = home.join("JKPS.exe");
        fs::write(&keys, header)?;
        first.remember(Program::Jkps, keys)?;
    }
    assert_eq!(first.static_root()?, home.join("static"));
    let other = home.join("other");
    fs::create_dir(&other)?;
    first.set_static(Some(other.clone()))?;
    let mut resumed = Session::default();
    resumed.restore(home);
    if cfg!(windows) {
        assert_eq!(resumed.jkps.selected, Some(home.join("JKPS.exe")));
    }
    assert_eq!(resumed.static_root()?, other);
    assert!(
        resumed
            .remember(Program::Tosu, home.join("invalid"))
            .is_err()
    );
    assert_eq!(resumed.static_root()?, other);
    resumed.set_static(None)?;
    assert_eq!(resumed.static_root()?, home.join("static"));
    resumed.set_static(Some(other.clone()))?;
    let next = other.join(Program::Tosu.executable());
    fs::write(&next, header)?;
    resumed.remember(Program::Tosu, next)?;
    assert_eq!(resumed.static_root()?, other.join("static"));
    Ok(())
}
