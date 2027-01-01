//! Game roots are explicit grants. Hosts can share grants without sharing a
//! profile lock, transient imports, player preferences or score history.
use crate::{Error, GameSource, Installation, Profile, collections, library, music, scan, sources};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

pub(super) struct SharedFolders {
    pub(super) home: std::path::PathBuf,
    // Last registry bytes applied to this profile. Compare before using cached
    // file grants so other hosts can revoke access without restarting the player.
    pub(super) applied: Mutex<Vec<u8>>,
}

const MAX_SETTINGS: usize = 2 << 20;
const MAX_FOLDERS: usize = 256;
const MIGRATED: &str = "shared_game_folders_v1";

/// Path-free registration failure. Displaying these messages never reveals
/// the selected path outside the settings screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderError {
    /// The folder is unavailable or not a local directory.
    Directory,
    /// The desktop profile cannot round-trip this path.
    Encoding,
    /// No stable database or usable Songs directory.
    Stable,
    /// No lazer database in this directory.
    Lazer,
    /// Database is being changed by another process.
    Locked,
    /// User lacks filesystem access.
    Denied,
    /// Linked database or a non-regular file.
    Linked,
    /// Empty database.
    Empty,
    /// A previously displayed installation was removed.
    Stale,
    /// Limit on the combined settings.
    Limit,
}

impl FolderError {
    /// A path-free error suitable for the settings dialog.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Directory => {
                "Choose an accessible installation folder. Check that its drive is connected."
            }
            Self::Encoding => {
                "The folder name cannot be stored as Unicode. Choose a folder with a Unicode name."
            }
            Self::Stable => {
                "Choose the osu!stable folder containing scores.db or Songs, or select a custom Songs folder."
            }
            Self::Lazer => {
                "Choose the osu!lazer data folder containing client.realm. In osu!lazer, use Open osu! folder to locate it."
            }
            Self::Locked => "The game database is in use. Close osu! and try again.",
            Self::Denied => {
                "Access to this folder was denied. Check its read permissions and try again."
            }
            Self::Linked => {
                "The database itself is linked or is not a regular file. Select the folder containing the original database."
            }
            Self::Empty => "The game database is empty. Allow osu! to finish saving and try again.",
            Self::Stale => "This installation has changed. Refresh the folder list and try again.",
            Self::Limit => "The saved game folder list is too large.",
        }
    }
}

impl std::fmt::Display for FolderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for FolderError {}

fn classify(error: &io::Error) -> FolderError {
    #[cfg(windows)]
    if matches!(error.raw_os_error(), Some(32 | 33)) {
        return FolderError::Locked;
    }
    match error.kind() {
        io::ErrorKind::PermissionDenied => FolderError::Denied,
        io::ErrorKind::InvalidInput | io::ErrorKind::IsADirectory => FolderError::Linked,
        _ => FolderError::Directory,
    }
}

fn selected(path: &Path) -> Result<String, FolderError> {
    osu_media::selected_directory(path)
        .map_err(|e| classify(&e))?
        .into_os_string()
        .into_string()
        .map_err(|_| FolderError::Encoding)
}

impl Installation<'_> {
    /// Resolve an explicitly chosen root once. Automatic discovery may use
    /// this to preview a candidate without changing the user's profile.
    ///
    /// # Errors
    /// Returns the registration issue when the selected client is unavailable.
    pub fn resolve(self) -> Result<GameSource, FolderError> {
        let (kind, root, songs) = match self {
            Self::Stable(root, songs) => ("stable", root, songs),
            Self::Lazer(root) => ("lazer", root, None),
        };
        let source = GameSource {
            kind: kind.into(),
            root: selected(root)?,
            songs: songs.map(selected).transpose()?,
        };
        source.check()?;
        Ok(source)
    }
}

impl GameSource {
    /// Stable client-scoped identity for selection, deduplication and removal.
    #[must_use]
    pub fn id(&self) -> String {
        sources::pinned_key(&self.kind, Path::new(&self.root))
    }

    pub(crate) fn check(&self) -> Result<(), FolderError> {
        let root = Path::new(&self.root);
        let (name, missing) = match self.kind.as_str() {
            "stable" => ("scores.db", FolderError::Stable),
            "lazer" => ("client.realm", FolderError::Lazer),
            _ => return Err(FolderError::Directory),
        };
        if !self.available() {
            return Err(missing);
        }
        if self.kind == "stable" && sources::music_only(root, self.songs.as_deref().map(Path::new))
        {
            return Ok(());
        }
        match osu_media::database_size(&root.join(name)) {
            Ok(0) => Err(FolderError::Empty),
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(missing),
            Err(e) => Err(classify(&e)),
        }
    }
}

// This file contains only folder grants. Former entries are opaque IDs so
// another host's first upgrade cannot bring a removed installation back.
#[derive(Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Settings {
    folders: Vec<GameSource>,
    removed: BTreeSet<String>,
    #[serde(default)]
    explicit_default: BTreeSet<String>,
}

fn validate_sources(folders: &[GameSource]) -> Result<BTreeSet<String>, Error> {
    if folders.len() > MAX_FOLDERS {
        return Err(FolderError::Limit.into());
    }
    let mut ids = BTreeSet::new();
    for source in folders {
        if !matches!(source.kind.as_str(), "stable" | "lazer")
            || !Path::new(&source.root).is_absolute()
            || source
                .songs
                .as_ref()
                .is_some_and(|path| source.kind != "stable" || !Path::new(path).is_absolute())
            || !ids.insert(source.id())
        {
            return Err(Error::Unmanaged);
        }
    }
    Ok(ids)
}

// Earlier releases saved the picker's spelling. Accept only aliases verified
// by the platform adapter. Leave disconnected or redirected paths untouched.
fn migrate_spelling(path: &mut String) {
    let previous = Path::new(path);
    if let Ok(resolved) = selected(previous)
        && resolved != *path
        && osu_media::matches_directory(Path::new(&resolved), previous)
    {
        *path = resolved;
    }
}

impl Settings {
    fn validate(&self) -> Result<(), Error> {
        let ids = validate_sources(&self.folders)?;
        if !ids.is_disjoint(&self.removed) {
            return Err(Error::Unmanaged);
        }
        Ok(())
    }

    fn merge(&mut self, prior: &[GameSource]) {
        for mut source in prior.iter().cloned() {
            migrate_spelling(&mut source.root);
            if let Some(songs) = &mut source.songs {
                migrate_spelling(songs);
            }
            let id = source.id();
            if self.removed.contains(&id) {
                continue;
            }
            if let Some(saved) = self.folders.iter_mut().find(|s| s.id() == id) {
                if saved.songs.is_none()
                    && source.songs.is_some()
                    && !self.explicit_default.contains(&id)
                {
                    saved.songs = source.songs;
                }
            } else {
                self.folders.push(source);
            }
        }
    }

    fn apply(&mut self, edit: Edit<'_>) -> Result<(), Error> {
        match edit {
            Edit::Sync => (),
            Edit::Add(source, replace) => {
                let id = source.id();
                self.removed.remove(&id);
                if replace && source.kind == "stable" {
                    if source.songs.is_none() {
                        self.explicit_default.insert(id.clone());
                    } else {
                        self.explicit_default.remove(&id);
                    }
                }
                if let Some(old) = self.folders.iter_mut().find(|item| item.id() == id) {
                    if replace {
                        *old = source;
                    }
                } else {
                    self.folders.push(source);
                }
            }
            Edit::Remove(id) => {
                let index = self
                    .folders
                    .iter()
                    .position(|s| s.id() == id)
                    .ok_or(FolderError::Stale)?;
                self.explicit_default.remove(id);
                self.removed.insert(self.folders.remove(index).id());
            }
        }
        if self.folders.len() > MAX_FOLDERS {
            return Err(FolderError::Limit.into());
        }
        Ok(())
    }
}

enum Edit<'a> {
    Sync,
    Add(GameSource, bool),
    Remove(&'a str),
}

fn lock_directory(root: &Path) -> Result<File, Error> {
    named_lock(root, "game-folders.lock")
}

pub(super) fn named_lock(root: &Path, name: &str) -> Result<File, Error> {
    if !root.is_absolute() || osu_media::directory(root).is_none() {
        return Err(Error::Unmanaged);
    }
    let path = root.join(name);
    match File::create_new(&path) {
        Ok(_) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let file = osu_media::open_file(&path)?;
    file.try_lock().map_err(|err| match err {
        fs::TryLockError::WouldBlock => Error::Busy,
        fs::TryLockError::Error(e) => e.into(),
    })?;
    Ok(file)
}

fn registry(
    root: &Path,
    prior: Option<&[GameSource]>,
    edit: Edit<'_>,
) -> Result<(Vec<GameSource>, Vec<u8>), Error> {
    let _guard = lock_directory(root)?;
    let path = root.join("game-folders-v1.json");
    let bytes = match osu_media::read_file(&path, MAX_SETTINGS) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut settings: Settings = match bytes.as_deref() {
        Some(buf) => serde_json::from_slice(buf).map_err(|_| Error::Unmanaged)?,
        None if prior.is_some() => Settings::default(),
        None => return Err(Error::Unmanaged),
    };
    settings.validate()?;
    if let Some(prior) = prior {
        validate_sources(prior)?;
        settings.merge(prior);
    }
    settings.apply(edit)?;
    settings.validate()?;
    let out = serde_json::to_vec(&settings).map_err(|_| Error::Unmanaged)?;
    if out.len() > MAX_SETTINGS {
        return Err(FolderError::Limit.into());
    }
    if bytes.as_deref() != Some(out.as_slice()) {
        let mut temp = tempfile::NamedTempFile::new_in(root)?;
        temp.write_all(&out)?;
        temp.as_file().sync_all()?;
        temp.persist(&path).map_err(|e| e.error)?;
    }
    Ok((settings.folders, out))
}

/// Read and edit the installation registry without initializing a score history.
pub struct FolderRegistry(std::path::PathBuf);

impl FolderRegistry {
    /// Resolve a host-selected local settings directory.
    /// # Errors
    /// Rejects unavailable or linked directories.
    pub fn open(shared: &Path) -> Result<Self, Error> {
        fs::create_dir_all(shared)?;
        Ok(Self(osu_media::directory(shared).ok_or(Error::Unmanaged)?))
    }
    /// Read the shared list, including unavailable folders.
    /// # Errors
    /// Rejects malformed or inaccessible configuration.
    pub fn sources(&self) -> Result<Vec<GameSource>, Error> {
        registry(&self.0, Some(&[]), Edit::Sync).map(|(folders, _)| folders)
    }
    /// Apply an explicit native selection or a rechecked detection.
    /// # Errors
    /// Rejects invalid game data or conflicting edits.
    pub fn add(&self, installation: Installation<'_>, replace: bool) -> Result<(), Error> {
        self.edit(Edit::Add(installation.resolve()?, replace))
    }
    /// Recheck a native detection without overwriting existing Songs paths.
    /// # Errors
    /// Rejects stale candidates or conflicting edits.
    pub fn add_detected(&self, source: GameSource) -> Result<(), Error> {
        if selected(Path::new(&source.root))? != source.root || source.songs.is_some() {
            return Err(FolderError::Stale.into());
        }
        source.check()?;
        self.edit(Edit::Add(source, false))
    }
    /// Stop using this installation in every app, preserving previous plays.
    /// # Errors
    /// Rejects stale IDs or conflicting edits.
    pub fn remove_source(&self, id: &str) -> Result<(), Error> {
        self.edit(Edit::Remove(id))
    }
    fn edit(&self, edit: Edit<'_>) -> Result<(), Error> {
        let _publisher = named_lock(&self.0, "beatmaps-v1.lock")?;
        registry(&self.0, Some(&[]), edit)?;
        Ok(())
    }
}

impl Profile {
    /// Open a private history using an installation list shared with other Toolbox apps.
    /// Both directories must be supplied by the native host, never by the webview.
    ///
    /// # Errors
    /// Rejects unsafe storage, a locked history or an unreadable shared configuration.
    pub fn open_shared(home: &Path, shared: &Path) -> Result<Self, Error> {
        if !shared.is_absolute() {
            return Err(Error::Unmanaged);
        }
        let mut profile = Self::open(home)?;
        fs::create_dir_all(shared)?;
        let home = osu_media::directory(shared).ok_or(Error::Unmanaged)?;
        profile.calculations =
            std::sync::Arc::new(crate::calculators::Controller::with_catalog(home.clone()));
        profile.shared_folders = Some(SharedFolders {
            home,
            applied: Mutex::default(),
        });
        profile.sync_folders_locked()?;
        Ok(profile)
    }

    /// List the shared grants, retaining offline folders for a future retry.
    ///
    /// # Errors
    /// Rejects unreadable settings or a competing foreground task.
    pub fn sources(&self) -> Result<Vec<GameSource>, Error> {
        self.check_folders()?;
        Ok(sources::list(&self.music_reader()?)?)
    }

    /// Add or update a selected folder without scanning the user's files.
    ///
    /// # Errors
    /// Rejects unavailable sources, conflicting edits or invalid settings.
    pub fn add(&self, installation: Installation<'_>) -> Result<(), Error> {
        let source = installation.resolve()?;
        let _job = self.writer()?;
        self.update_folders(Edit::Add(source, true))?;
        Ok(())
    }

    /// Link a new shared installation without replacing an existing custom Songs grant.
    ///
    /// # Errors
    /// Reports missing game folders, a busy profile or storage errors.
    pub fn link_if_absent(&self, installation: Installation<'_>) -> Result<(), Error> {
        let source = installation.resolve()?;
        let _job = self.writer()?;
        self.update_folders(Edit::Add(source, false))?;
        Ok(())
    }

    /// Register a confirmed candidate only if its destination still matches the preview.
    /// Never replace a custom Songs location set by another host.
    ///
    /// # Errors
    /// Rejects stale or unavailable folders and competing edits.
    pub fn add_detected(&self, source: GameSource) -> Result<(), Error> {
        let _job = self.writer()?;
        if selected(Path::new(&source.root))? != source.root || source.songs.is_some() {
            return Err(FolderError::Stale.into());
        }
        source.check()?;
        self.update_folders(Edit::Add(source, false))?;
        Ok(())
    }

    /// Remove a previously listed installation, preserving imported plays.
    ///
    /// # Errors
    /// Rejects a stale ID, conflicting edits or invalid settings.
    pub fn remove_source(&self, id: &str) -> Result<(), Error> {
        let _job = self.writer()?;
        self.update_folders(Edit::Remove(id))?;
        Ok(())
    }

    /// Remove the installation at an index in the local CLI's last list.
    ///
    /// # Errors
    /// Rejects unknown indices and the same failures as [Self::remove_source].
    pub fn remove(&self, index: usize) -> Result<(), Error> {
        let _job = self.writer()?;
        let local = sources::list(&library::db(self.database())?)?;
        let id = local.get(index).ok_or(FolderError::Stale)?.id();
        self.update_folders(Edit::Remove(&id))?;
        Ok(())
    }

    pub(super) fn sync_folders_locked(&self) -> Result<(), Error> {
        if self.shared_folders.is_some() {
            self.update_folders(Edit::Sync)?;
        }
        Ok(())
    }

    // Compare native grants before each long-running audit read without opening
    // another SQLite connection or acquiring the cross-process writer lease.
    pub(crate) fn audit_registry(&self) -> Result<Vec<u8>, Error> {
        match &self.shared_folders {
            Some(shared) => Ok(osu_media::read_file(
                &shared.home.join("game-folders-v1.json"),
                MAX_SETTINGS,
            )?),
            None => Err(Error::Unmanaged),
        }
    }

    pub(super) fn check_folders(&self) -> Result<(), Error> {
        if let Some(shared) = &self.shared_folders {
            let current =
                osu_media::read_file(&shared.home.join("game-folders-v1.json"), MAX_SETTINGS)?;
            if *shared.applied.lock().map_err(|_| Error::Busy)? != current {
                // A peer can already have applied these grants. A new reader
                // must not need the writer lease just to listen during a scan.
                let settings: Settings =
                    serde_json::from_slice(&current).map_err(|_| Error::Unmanaged)?;
                settings.validate()?;
                if sources::list(&self.music_reader()?)? == settings.folders {
                    *shared.applied.lock().map_err(|_| Error::Busy)? = current;
                } else {
                    let _job = self.writer()?;
                    self.sync_folders_locked()?;
                }
            }
        }
        Ok(())
    }

    fn update_folders(&self, edit: Edit<'_>) -> Result<Vec<GameSource>, Error> {
        let mut db = library::db(self.database())?;
        let old = sources::list(&db)?;
        let mut migrating = false;
        let (next, bytes) = if let Some(shared) = &self.shared_folders {
            migrating = sources::checked_value(&db, MIGRATED)?.is_none();
            let prior = migrating.then_some(old.as_slice());
            registry(&shared.home, prior, edit)?
        } else {
            if matches!(edit, Edit::Sync) {
                return Ok(old);
            }
            let mut local = Settings {
                folders: old.clone(),
                ..Settings::default()
            };
            local.apply(edit)?;
            (local.folders, vec![])
        };
        if migrating || old != next {
            self.with_calculator_stopped(|| reconcile(&mut db, &old, &next, migrating))?;
            for removed in old.iter().filter(|s| !next.contains(s)) {
                if let Ok(db) = self.catalog_connection() {
                    let _ = crate::mapsets::forget(&db, &removed.id());
                }
            }
        }
        if let Some(shared) = &self.shared_folders {
            *shared.applied.lock().map_err(|_| Error::Busy)? = bytes;
        }
        Ok(next)
    }
}

// Hold the shared lock for the settings update only. Local projection failures
// can be retried from the last committed list without blocking other hosts.
fn reconcile(
    db: &mut Connection,
    old: &[GameSource],
    next: &[GameSource],
    migrating: bool,
) -> Result<(), Error> {
    let tx = db.transaction().map_err(collections::sql)?;
    sources::save(&tx, next.to_vec())?;
    if migrating {
        tx.execute("INSERT OR REPLACE INTO metadata VALUES(?1,'1')", [MIGRATED])
            .map_err(collections::sql)?;
    }
    let mut changed = false;
    for source in old.iter().filter(|s| !next.contains(s)) {
        let key = source.id();
        changed = true;
        if next.iter().any(|s| s.id() == key) {
            continue;
        }
        collections::forget(&tx, &key).map_err(collections::sql)?;
        tx.execute(
            "DELETE FROM metadata WHERE key IN (?1,?2,?3)",
            params![
                format!("replay_stamp:{key}"),
                format!("collection_stamp:{key}"),
                format!("auto_stamp:{key}")
            ],
        )
        .map_err(collections::sql)?;
    }
    if changed {
        let control = scan::Controller::default();
        music::rebuild(&tx, &scan::Session::new(&control)?)?;
    }
    tx.commit().map_err(collections::sql)?;
    Ok(())
}
