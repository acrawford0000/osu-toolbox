//! Import original public recordings only. The game owns its Realm and file store.
use crate::{Client, Profile, replay_actions};
#[cfg(windows)]
use std::fs;
use std::{
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
const UNSAFE: &str = "Choose an accessible game installation without links.";
const BUSY: &str = "Close osu!stable before importing. A database may have changed.";
const WRITE: &str = "Could not safely publish the score. Check space and permissions.";
fn stage(dir: &Path, bytes: &[u8]) -> Result<NamedTempFile, String> {
    let mut file = NamedTempFile::new_in(dir).map_err(|_| WRITE)?;
    file.write_all(bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|_| WRITE)?;
    Ok(file)
}
#[cfg(windows)]
fn closed() -> Result<(), String> {
    closed_except(None)
}

#[cfg(windows)]
fn known_lazer(exe: &Path, launcher: &Path, stable: &Path) -> bool {
    // A custom application can also be named osu!.exe. A launcher choice
    // alone cannot establish that this process isn't the selected stable.
    let Some(directory) = exe.parent() else {
        return false;
    };
    same_file::is_same_file(exe, launcher).unwrap_or(false)
        && matches!(same_file::is_same_file(directory, stable), Ok(false))
        && directory.join("osu.Game.dll").is_file()
        && directory.join("osu.Framework.dll").is_file()
}

#[cfg(windows)]
fn closed_except(approved: Option<(&Path, &Path)>) -> Result<(), String> {
    let mut system = sysinfo::System::new().map_err(|_| BUSY)?;
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
    );
    if system.processes().values().any(|p| {
        if !matches!(
            p.name().to_string_lossy().to_ascii_lowercase().as_str(),
            "osu!.exe" | "osu!" | "osu" | "osu.exe"
        ) {
            return false;
        }
        if let Some((launcher, stable)) = approved
            && let Some(exe) = p.exe()
            && known_lazer(exe, launcher, stable)
        {
            return false;
        }
        if let Some(base) =
            std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("osulazer"))
            && let Some(exe) = p.exe()
            && let Some(parent) = exe.parent()
            && (parent == base
                || (parent.parent() == Some(&base)
                    && parent
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("app-"))))
        {
            return false;
        }
        true
    }) {
        return Err(BUSY.into());
    }
    Ok(())
}
#[cfg(windows)]
fn path(root: &Path, name: &str) -> Result<PathBuf, String> {
    if !osu_media::pinned_directory(root) {
        return Err(UNSAFE.into());
    }
    osu_media::safe_file(root, Path::new(name)).ok_or_else(|| UNSAFE.into())
}
/// Install one original stable replay into an explicitly selected installation.
/// A verified snapshot is kept in the application's backup folder before replacement.
///
/// # Errors
/// Refuses running clients, mismatches, collisions, stale folders and unsupported formats.
pub fn install_stable(root: &Path, backups: &Path, bytes: &[u8]) -> Result<String, String> {
    #[cfg(not(windows))]
    {
        let _ = (root, backups, bytes);
        Err("Direct stable import requires Windows. Save the replay as a file instead.".into())
    }
    #[cfg(windows)]
    {
        install_checked(root, backups, bytes, closed, &mut None)
    }
}

#[cfg(windows)]
fn install_checked(
    root: &Path,
    backups: &Path,
    bytes: &[u8],
    check: impl Fn() -> Result<(), String>,
    batch: &mut Option<Snapshot>,
) -> Result<String, String> {
    install_with_map(root, backups, bytes, check, batch, || Ok(()))
}
#[cfg(windows)]
fn install_with_map(
    root: &Path,
    backups: &Path,
    bytes: &[u8],
    check: impl Fn() -> Result<(), String>,
    batch: &mut Option<Snapshot>,
    map: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    use std::io::Read;
    check()?;
    let recording = osu_replay::decode(bytes).map_err(|e| e.to_string())?;
    let sections = osu_replay::sections(bytes).map_err(|e| e.to_string())?;
    if recording.version >= 30_000_000 {
        return Err("This recording requires lazer. Choose lazer or Save As.".into());
    }
    let stamp = sections
        .header
        .ticks
        .checked_sub(504_911_232_000_000_000)
        .ok_or(UNSAFE)?;
    let dir = root.join("Data").join("r");
    if !osu_media::pinned_directory(&dir) || !osu_media::pinned_directory(&root.join("Data")) {
        return Err(UNSAFE.into());
    }
    let file = dir.join(format!("{}-{stamp}.osr", recording.hash));
    let db = path(root, "scores.db")?;
    drop(recording);

    if backups.starts_with(root) || !backups.is_absolute() {
        return Err(UNSAFE.into());
    }
    fs::create_dir_all(backups).map_err(|_| WRITE)?;
    if !osu_media::pinned_directory(backups) {
        return Err(UNSAFE.into());
    }
    let _publisher =
        crate::installations::named_lock(backups, "stable-import.lock").map_err(|_| BUSY)?;
    // Deny writes and renames while validating scores.db. The profile writer
    // and backup-directory lease also serialize both Toolbox hosts at commit.
    let mut guard = osu_media::open_file(&db).map_err(|_| BUSY)?;
    guard.try_lock().map_err(|_| BUSY)?;
    let identity =
        same_file::Handle::from_file(guard.try_clone().map_err(|_| BUSY)?).map_err(|_| BUSY)?;
    let current = || -> Result<(), String> {
        if path(root, "scores.db")? != db
            || !osu_media::pinned_directory(&dir)
            || same_file::Handle::from_path(&db).map_err(|_| BUSY)? != identity
        {
            return Err(BUSY.into());
        }
        Ok(())
    };
    let len = usize::try_from(guard.metadata().map_err(|_| BUSY)?.len()).map_err(|_| BUSY)?;
    if len > osu_stable::MAX_SCORES_BYTES {
        return Err(BUSY.into());
    }
    let mut old = Vec::new();
    old.try_reserve_exact(len).map_err(|_| BUSY)?;
    old.resize(len, 0);
    guard.read_exact(&mut old).map_err(|_| BUSY)?;
    current()?;
    let new = osu_stable::append_replay(&old, bytes)
        .map_err(|_| "Unsupported stable database or conflicting score. No scores changed.")?;
    let exists = file.try_exists().map_err(|_| UNSAFE)?;
    if exists
        && osu_media::read_file(&file, osu_replay::MAX_REPLAY_BYTES).map_err(|_| UNSAFE)? != bytes
    {
        return Err("A different replay is already stored at this timestamp.".into());
    }
    if new.is_none() && exists {
        check()?;
        map()?;
        return Ok("Already installed in stable".into());
    }

    // Preserve one original per continuous batch. If a game or another host
    // saved between requests, start a fresh verified recovery point.
    let digest = md5::compute(&old);
    if batch.as_ref().is_some_and(|saved| {
        saved.expected != digest
            || !osu_media::read_file(&saved.backup, osu_stable::MAX_SCORES_BYTES)
                .is_ok_and(|b| md5::compute(&b) == saved.original)
    }) {
        *batch = None;
    }
    if batch.is_none() {
        let backup = backups.join(format!("scores-{digest:x}.db"));
        if !backup.try_exists().map_err(|_| WRITE)? {
            stage(backups, &old)?
                .persist_noclobber(&backup)
                .map_err(|_| WRITE)?;
        }
        if osu_media::read_file(&backup, osu_stable::MAX_SCORES_BYTES).map_err(|_| WRITE)? != old {
            return Err("Database backup verification failed.".into());
        }
        *batch = Some(Snapshot {
            backup,
            original: digest,
            expected: digest,
        });
    }
    drop(old);
    let replacement = new.as_deref().map(|b| stage(root, b)).transpose()?;
    let replay = stage(&dir, bytes)?;
    check()?;
    current()?;
    map()?;
    check()?;
    current()?;
    // Keep the database locked while publishing the replay. A failed database rename
    // removes only the replay this call created, never an existing recording.
    let published = if exists {
        None
    } else {
        Some(replay.persist_noclobber(&file).map_err(|_| WRITE)?)
    };
    if let Some(temp) = replacement {
        // Win32 replacement requires every open stream on the destination
        // to be closed. Release only at the atomic rename, after staging,
        // checking client state and checking the original file identity.
        let publication = current().and_then(|()| {
            drop(identity);
            drop(guard);
            temp.persist(&db).map(drop).map_err(|_| WRITE.to_owned())
        });
        if let Err(cause) = publication {
            if let Some(created) = published {
                let owner = same_file::Handle::from_file(created).map_err(|_| WRITE)?;
                if same_file::Handle::from_path(&file).ok().as_ref() == Some(&owner) {
                    fs::remove_file(&file).map_err(|_| WRITE)?;
                }
            }
            return Err(cause);
        }
        if new.as_deref()
            != Some(
                osu_media::read_file(&db, osu_stable::MAX_SCORES_BYTES)
                    .map_err(|_| BUSY)?
                    .as_slice(),
            )
        {
            // Never overwrite a later writer with an unconditional rollback.
            return Err(
                "Verification failed. Keep the original in score-backups for recovery.".into(),
            );
        }
    }
    if let Some(saved) = batch {
        saved.expected = new.as_deref().map_or(digest, md5::compute);
    }
    Ok("Installed in stable".into())
}

#[cfg(windows)]
#[derive(Debug)]
struct Snapshot {
    backup: PathBuf,
    original: md5::Digest,
    expected: md5::Digest,
}

/// One registered destination pinned before the native confirmation.
#[derive(Debug)]
pub struct ImportGrant {
    target: String,
    kind: String,
    game: PathBuf,
    identity: same_file::Handle,
    media: PathBuf,
    media_identity: same_file::Handle,
    launcher: Option<PathBuf>,
    #[cfg(windows)]
    backup: std::sync::Mutex<Option<Snapshot>>,
}

impl ImportGrant {
    /// Identify the client for destination ordering.
    #[must_use]
    pub fn is_stable(&self) -> bool {
        self.kind == "stable"
    }
    /// True when the active game requires a native launcher choice.
    #[must_use]
    pub fn needs_launcher(&self) -> bool {
        self.kind == "lazer" && self.launcher.is_none()
    }
    /// Pin a user-selected executable for this batch only.
    /// # Errors
    /// Rejects unsuitable launcher choices and non-lazer targets.
    pub fn choose_launcher(&mut self, path: &Path) -> Result<(), String> {
        if !self.needs_launcher() {
            return Err(UNSAFE.into());
        }
        self.launcher = Some(replay_actions::verified_launcher(path)?);
        Ok(())
    }
    /// Show the actual write destination or configured launcher in a native dialog.
    #[must_use]
    pub fn description(&self) -> String {
        match &self.launcher {
            Some(exe) => format!(
                "Open mapsets and original recordings with {}. Verify the launcher uses the selected lazer installation at {}.",
                exe.display(),
                self.game.display()
            ),
            None if self.kind == "lazer" => "Choose the osu!lazer launcher.".into(),
            None => format!(
                "Add original recordings to scores.db and Data/r in {}? Close osu!stable. A verified backup will be kept in Toolbox.",
                self.game.display()
            ),
        }
    }
}

impl Profile {
    fn lazer_launcher(&self) -> Result<PathBuf, String> {
        let settings = replay_actions::read_settings(&self.music_reader().map_err(|_| UNSAFE)?)?;
        if let Some(exe) = settings.launcher(Client::Lazer) {
            return replay_actions::verified_launcher(exe);
        }
        #[cfg(windows)]
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return replay_actions::verified_launcher(
                &PathBuf::from(local).join("osulazer/osu!.exe"),
            );
        }
        Err("Choose the lazer launcher in Score Explorer first.".into())
    }
    /// Pin a registered install and resolve the launcher before asking for consent.
    ///
    /// # Errors
    /// Refuses unavailable or unregistered clients and unsupported platforms.
    pub fn import_destination(&self, target: &str) -> Result<ImportGrant, String> {
        let sources = self.sources().map_err(|_| UNSAFE)?;
        let mut seen_stable = false;
        let source = sources
            .into_iter()
            .filter(crate::GameSource::score_destination)
            .find(|s| {
                if s.kind == "stable" && std::mem::replace(&mut seen_stable, true) {
                    return false;
                }
                s.id() == target
            })
            .ok_or("Import to the first registered stable database or choose lazer.")?;
        source.check().map_err(|_| UNSAFE)?;
        let game = PathBuf::from(source.root);
        let launcher = match source.kind.as_str() {
            "stable" if cfg!(windows) => None,
            "stable" => {
                return Err(
                    "Direct stable import requires Windows. Save the replay as a file instead."
                        .into(),
                );
            }
            "lazer" => self.lazer_launcher().ok(),
            _ => return Err(UNSAFE.into()),
        };
        let identity = same_file::Handle::from_path(&game).map_err(|_| UNSAFE)?;
        let media = if source.kind == "stable" {
            source
                .songs
                .map(PathBuf::from)
                .unwrap_or_else(|| game.join("Songs"))
        } else {
            game.join("files")
        };
        let media = media.canonicalize().map_err(|_| UNSAFE)?;
        Ok(ImportGrant {
            media_identity: same_file::Handle::from_path(&media).map_err(|_| UNSAFE)?,
            media,
            target: target.to_owned(),
            kind: source.kind,
            game,
            identity,
            launcher,
            #[cfg(windows)]
            backup: std::sync::Mutex::default(),
        })
    }
}
mod automatic;
pub use automatic::{PreparedPlay, PublicRecording};

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::replays::tests::{replay_bytes, score};
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, Vec<u8>, Vec<u8>) {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("stable");
        let backup = home.path().join("backups");
        fs::create_dir_all(root.join("Data/r")).unwrap();
        let mut db = 20250107_u32.to_le_bytes().to_vec();
        db.extend_from_slice(&0_u32.to_le_bytes());
        fs::write(root.join("scores.db"), &db).unwrap();
        let play = replay_bytes(&score("stable"), 20_170_101);
        (home, root, backup, db, play)
    }

    #[test]
    fn only_verified_custom_lazer_is_exempt_from_stable_process_check() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let stable = dir.join("stable");
        fs::create_dir(&stable).unwrap();
        let exe = dir.join("osu!.exe");
        fs::write(&exe, b"fixture").unwrap();
        assert!(!known_lazer(&exe, &exe, &stable));
        for name in ["osu.Game.dll", "osu.Framework.dll"] {
            fs::write(dir.join(name), b"fixture").unwrap();
        }
        assert!(known_lazer(&exe, &exe, &stable));
        assert!(!known_lazer(&exe, &exe, dir));
        assert!(!known_lazer(&exe, &stable.join("osu!.exe"), &stable));
    }
    #[test]
    fn stable_publish_checks_original_snapshot_and_duplicate_identity() {
        let (_home, root, backup, original, play) = setup();
        let db = root.join("scores.db");
        let attempt = |data: &[u8]| install_checked(&root, &backup, data, || Ok(()), &mut None);
        attempt(&play).unwrap();
        let updated = fs::read(&db).unwrap();
        let decoded = osu_stable::scores(&updated).unwrap();
        assert_eq!(decoded.beatmaps.len(), 1);
        assert_eq!(decoded.beatmaps[0].scores.len(), 1);
        assert_eq!(decoded.beatmaps[0].scores[0].online_score_id, 1);
        let snapshot = fs::read_dir(&backup)
            .unwrap()
            .flatten()
            .map(|f| f.path())
            .find(|p| p.extension().is_some_and(|v| v == "db"))
            .unwrap();
        assert_eq!(fs::read(snapshot).unwrap(), original);
        let replay = fs::read_dir(root.join("Data/r"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read(&replay).unwrap(), play);
        assert!(attempt(&play).unwrap().contains("Already"));
        let mut conflict = play.clone();
        let offset = play.len() - 8;
        conflict[offset..].copy_from_slice(&2_i64.to_le_bytes());
        assert!(attempt(&conflict).is_err());
        assert_eq!(fs::read(&db).unwrap(), updated);
        assert_eq!(fs::read(replay).unwrap(), play);
    }

    #[test]
    fn one_verified_snapshot_covers_a_continuous_batch() {
        let (_home, root, backup, original, play) = setup();
        let mut batch = None;
        install_checked(&root, &backup, &play, || Ok(()), &mut batch).unwrap();
        let mut second = score("stable");
        second.date = "2017-01-01T00:00:01Z".into();
        let mut recording = replay_bytes(&second, 20_170_101);
        let offset = recording.len() - 8;
        recording[offset..].copy_from_slice(&2_i64.to_le_bytes());
        install_checked(&root, &backup, &recording, || Ok(()), &mut batch).unwrap();
        let db = fs::read(root.join("scores.db")).unwrap();
        assert_eq!(osu_stable::scores(&db).unwrap().beatmaps[0].scores.len(), 2);
        assert_eq!(
            fs::read_dir(&backup)
                .unwrap()
                .flatten()
                .filter(|f| f.path().extension().is_some_and(|v| v == "db"))
                .count(),
            1
        );
        assert_eq!(fs::read(batch.unwrap().backup).unwrap(), original);
    }

    #[test]
    fn failed_chart_install_preserves_scores_and_verified_backup() {
        let (_home, root, backup, original, play) = setup();
        let result = install_with_map(
            &root,
            &backup,
            &play,
            || Ok(()),
            &mut None,
            || {
                let saved = backup.join(format!("scores-{:x}.db", md5::compute(&original)));
                assert_eq!(fs::read(saved).unwrap(), original);
                Err("chart unavailable".into())
            },
        );
        assert_eq!(result.unwrap_err(), "chart unavailable");
        assert_eq!(fs::read(root.join("scores.db")).unwrap(), original);
        assert_eq!(fs::read_dir(root.join("Data/r")).unwrap().count(), 0);
    }
    #[test]
    fn stale_database_and_failed_commit_leave_no_new_replay() {
        use std::cell::Cell;
        let (_home, root, backup, original, play) = setup();
        let db = root.join("scores.db");
        let calls = Cell::new(0);
        let result = install_checked(
            &root,
            &backup,
            &play,
            || {
                calls.set(calls.get() + 1);
                if calls.get() == 2 {
                    assert!(fs::OpenOptions::new().write(true).open(&db).is_err());
                    return Err(BUSY.into());
                }
                Ok(())
            },
            &mut None,
        );
        assert_eq!(result.unwrap_err(), BUSY);
        assert_eq!(fs::read(&db).unwrap(), original);
        assert_eq!(fs::read_dir(root.join("Data/r")).unwrap().count(), 0);
        // A reader denying delete sharing allows staging but prevents replacement.
        let _guard = osu_media::open_file(&db).unwrap();
        assert!(install_checked(&root, &backup, &play, || Ok(()), &mut None).is_err());
        assert_eq!(fs::read(&db).unwrap(), original);
        assert_eq!(fs::read_dir(root.join("Data/r")).unwrap().count(), 0);
    }
}
