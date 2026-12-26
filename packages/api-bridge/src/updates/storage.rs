//! Versioned per-user choices, product-specific staging, and cross-process leases.
use super::{BUSY, INVALID, Mode, Preferences, Reply};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

const STORAGE: &str = "Could not access the update folder. Check your app data folder and retry.";
const SETTINGS: &str = "Could not read update preferences. Save your preference again.";
const TRANSFER: &str = "Another window is managing this update. Try again after it finishes.";
const WINDOWS: &str = "Close other windows of this app before updating.";
const METADATA: &str = "latest.json";
const PAYLOAD: &str = "update.exe";

pub(super) const MANIFEST_LIMIT: usize = 128 * 1024;
pub(super) const SETUP_LIMIT: usize = 256 * 1024 * 1024;

pub(crate) fn directory(path: &Path) -> Reply<PathBuf> {
    if !path.is_absolute() {
        return Err(STORAGE);
    }
    fs::create_dir_all(path).map_err(|_| STORAGE)?;
    osu_media::directory(path).ok_or(STORAGE)
}

fn lock_file(root: &Path, name: &str) -> Reply<File> {
    let path = osu_media::directory(root).ok_or(STORAGE)?.join(name);
    match File::create_new(&path) {
        Ok(_) => (),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
        Err(_) => return Err(STORAGE),
    }
    let file = osu_media::open_file(&path).map_err(|_| STORAGE)?;
    if file.metadata().map_err(|_| STORAGE)?.len() != 0 {
        return Err(STORAGE);
    }
    Ok(file)
}

pub(crate) fn exclusive(root: &Path, name: &str, busy: &'static str) -> Reply<File> {
    let file = lock_file(root, name)?;
    file.try_lock().map_err(|_| busy)?;
    Ok(file)
}

// Hold both until NSIS launches. The bootstrap lock excludes a new profile
// appearing between the existence check and process exit.
pub(super) fn idle_library(shared: &Path) -> Reply<(File, Option<File>)> {
    let bootstrap = exclusive(shared, "bootstrap.lock", BUSY)?;
    let profile = shared.join("score-explorer-v1");
    let jobs = match profile.symlink_metadata() {
        Ok(_) => {
            // Never create a lock in a linked or unrelated directory which
            // happens to have the same name as a score profile.
            let profile = osu_media::directory(&profile).ok_or(STORAGE)?;
            let owner = b"osu-toolbox/shared-history/v1\n";
            if osu_media::read_file(&profile.join(".toolbox-profile"), owner.len())
                .map_err(|_| STORAGE)?
                != owner
            {
                return Err(STORAGE);
            }
            Some(exclusive(&profile, "jobs.lock", BUSY)?)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_) => return Err(STORAGE),
    };
    Ok((bootstrap, jobs))
}

pub(crate) fn replace(root: &Path, name: &str, data: &[u8]) -> Reply<()> {
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(|_| STORAGE)?;
    file.write_all(data).map_err(|_| STORAGE)?;
    file.as_file().sync_all().map_err(|_| STORAGE)?;
    file.persist(root.join(name)).map_err(|_| STORAGE)?;
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    mode: Mode,
    always: bool,
}

const POLICY: &str = "preferences.json";

pub(super) fn preferences(root: &Path, installed: bool) -> Reply<Preferences> {
    let bytes = match osu_media::read_file(&root.join(POLICY), 1024) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(Preferences {
                mode: if installed {
                    Mode::Automatic
                } else {
                    Mode::Manual
                },
                always: false,
                configured: false,
            });
        }
        Err(_) => return Err(SETTINGS),
    };
    let saved: Saved = serde_json::from_slice(&bytes).map_err(|_| SETTINGS)?;
    Ok(Preferences {
        mode: if !installed && saved.mode == Mode::Automatic {
            Mode::Notify
        } else {
            saved.mode
        },
        always: installed && saved.always,
        configured: true,
    })
}

pub(super) fn save(root: &Path, installed: bool, mode: Mode, always: bool) -> Reply<()> {
    if !installed && (mode == Mode::Automatic || always) {
        return Err("Use the Windows installer to enable automatic downloads and installation.");
    }
    let _lease = exclusive(
        root,
        "preferences.lock",
        "Another app is saving update preferences. Retry.",
    )?;
    // A portable window cannot edit the hidden installed-only checkbox.
    // Switching to Manual clears remembered installations. An installed user
    // can later opt in again when downloading manually.
    let always = match (installed, mode) {
        (_, Mode::Manual) => {
            installed
                && always
                && preferences(root, true).is_ok_and(|saved| saved.mode == Mode::Manual)
        }
        (true, _) => always,
        (false, _) => preferences(root, true).is_ok_and(|saved| saved.always),
    };
    let bytes = serde_json::to_vec(&Saved { mode, always }).map_err(|_| STORAGE)?;
    replace(root, POLICY, &bytes)
}

pub(super) struct Instance {
    lease: File,
    folder: PathBuf,
}

impl Instance {
    pub(super) fn join(path: &Path) -> Reply<Self> {
        let folder = directory(path)?;
        let lease = lock_file(&folder, "instances.lock")?;
        lease.try_lock_shared().map_err(|_| WINDOWS)?;
        Ok(Self { lease, folder })
    }

    // Upgrade with the transfer lock held, so another installer cannot upgrade
    // simultaneously. A failed launch must leave us counted as a live instance.
    pub(super) fn alone(&self, run: impl FnOnce() -> Reply<()>) -> Reply<()> {
        self.lease.unlock().map_err(|_| WINDOWS)?;
        let result = match self.lease.try_lock() {
            Ok(()) => {
                let result = run();
                self.lease.unlock().map_err(|_| WINDOWS)?;
                result
            }
            Err(_) => Err(WINDOWS),
        };
        self.lease.try_lock_shared().map_err(|_| WINDOWS)?;
        result
    }

    pub(super) fn staging(&self) -> Reply<Stage<'_>> {
        if !osu_media::pinned_directory(&self.folder) {
            return Err(STORAGE);
        }
        Ok(Stage {
            root: &self.folder,
            _lease: exclusive(&self.folder, "transfer.lock", TRANSFER)?,
        })
    }
}

pub(super) struct Stage<'a> {
    root: &'a Path,
    _lease: File,
}

impl Stage<'_> {
    pub(super) fn manifest(&self) -> Reply<Option<Vec<u8>>> {
        match osu_media::read_file(&self.root.join(METADATA), MANIFEST_LIMIT) {
            Ok(data) => Ok(Some(data)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(INVALID),
        }
    }

    pub(super) fn payload(&self) -> Reply<Vec<u8>> {
        osu_media::read_file(&self.root.join(PAYLOAD), SETUP_LIMIT).map_err(|_| INVALID)
    }

    pub(super) fn discard(&self, expected: &serde_json::Value) -> Reply<()> {
        if let Some(bytes) = self.manifest()?
            && serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| INVALID)?
                != *expected
        {
            return Err(
                "The staged update changed in another window. Restart this app to review it.",
            );
        }
        self.clear()
    }

    pub(super) fn clear(&self) -> Reply<()> {
        for name in [METADATA, PAYLOAD] {
            if let Err(err) = fs::remove_file(self.root.join(name))
                && err.kind() != ErrorKind::NotFound
            {
                return Err(
                    "Could not remove the previous download. Close other windows and retry.",
                );
            }
        }
        Ok(())
    }

    pub(super) fn save(&self, manifest: &[u8], bytes: &[u8]) -> Reply<()> {
        if manifest.len() > MANIFEST_LIMIT || bytes.len() > SETUP_LIMIT {
            return Err(INVALID);
        }
        if self.manifest()?.is_some() {
            return Err("A different window staged an update. Restart this app to review it.");
        }
        // Commit metadata last. A crash can only leave an unreferenced payload.
        replace(self.root, PAYLOAD, bytes)?;
        replace(self.root, METADATA, manifest)
    }
}
