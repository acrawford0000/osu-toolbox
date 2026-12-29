//! Read-only folder scans. All registry normalization, indexes and locks live in scratch.
use super::Snapshot;
use score_engine::{Calculator, Control, FolderRegistry, Installation, Profile, Scan};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

const SETTINGS: &str = "Add a stable or lazer installation in Settings, then retry.";
const CHANGED: &str = "Approved folders changed. Review Settings and scan again.";
const FAILED: &str = "Scan failed. Close osu! and check the selected folders.";
const CANCELLED: &str = "Scan cancelled. Your previous scores are unchanged.";
const REGISTRY: &str = "game-folders-v1.json";

pub(super) enum Source {
    File(PathBuf),
    Lazer(PathBuf),
    Approved(PathBuf),
    Shared(PathBuf),
}

struct Grants {
    shared: PathBuf,
    bytes: Vec<u8>,
}

impl Grants {
    fn read(shared: &Path) -> Result<Vec<u8>, &'static str> {
        if !osu_media::pinned_directory(shared) {
            return Err(SETTINGS);
        }
        osu_media::read_file(&shared.join(REGISTRY), 2 << 20).map_err(|_| SETTINGS)
    }

    fn verify(&self) -> Result<(), &'static str> {
        if Self::read(&self.shared).as_ref().ok() != Some(&self.bytes) {
            return Err(CHANGED);
        }
        Ok(())
    }

    fn apply(
        base: &Path,
        scratch: &Path,
        profile: &Profile,
    ) -> Result<(Self, usize), &'static str> {
        if !osu_media::pinned_directory(base) {
            return Err(SETTINGS);
        }
        let shared = toolbox_storage::shared_home(base);
        let bytes = Self::read(&shared)?;
        // FolderRegistry::sources may migrate settings or create a lock. Never
        // open the live registry through the writer, even when just listing it.
        let copy = scratch.join("settings");
        std::fs::create_dir(&copy).map_err(|_| FAILED)?;
        std::fs::write(copy.join(REGISTRY), &bytes).map_err(|_| FAILED)?;
        let sources = FolderRegistry::open(&copy)
            .and_then(|r| r.sources())
            .map_err(|_| SETTINGS)?;
        let grants = Self { shared, bytes };
        let mut available = Vec::new();
        let mut offline = 0;
        for source in sources {
            grants.verify()?;
            if !source.score_destination() {
                continue;
            }
            let root = Path::new(&source.root);
            let installation = match source.kind.as_str() {
                "lazer" => Installation::Lazer(root),
                "stable" => Installation::Stable(root, source.songs.as_deref().map(Path::new)),
                _ => return Err(SETTINGS),
            };
            if !source.is_readable() {
                offline += 1;
                continue;
            }
            if installation.resolve().as_ref().ok() != Some(&source) {
                return Err(CHANGED);
            }
            profile.add(installation).map_err(|_| FAILED)?;
            available.push(source);
        }
        if profile.sources().map_err(|_| FAILED)? != available {
            return Err(CHANGED);
        }
        if available.is_empty() {
            return Err(if offline > 0 { FAILED } else { SETTINGS });
        }
        Ok((grants, offline))
    }
}

pub(super) fn load(
    source: Source,
    cancel: &AtomicBool,
    progress: impl Fn(String),
) -> Result<(Snapshot, usize), &'static str> {
    if let Source::Shared(base) = &source {
        const EMPTY: &str = "No shared score history yet. Scan scores or import a score file.";
        const READ: &str =
            "Could not open the shared history. Close any active import and try again.";
        let _guard = toolbox_storage::work()?;
        let shared = toolbox_storage::shared_home(base);
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        let Some(data) = Profile::shared_worker_snapshot(&shared).map_err(|e|match e {
            score_engine::Error::Version=>"Open Score Explorer in the current Tauri Toolbox to upgrade this score history, then retry.",
            _=>READ,
        })? else {
            let status = Profile::history_status(&shared, &toolbox_storage::prior_homes(&shared))
                .map_err(|_| READ)?;
            return Err(if status.choices.is_empty() {
                EMPTY
            } else {
                "Choose your previous score library in Toolbox before opening it here."
            });
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        let snapshot = serde_json::from_slice(&data).map_err(|_| READ)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        return Ok((snapshot, 0));
    }
    if let Source::File(path) = &source {
        const INVALID: &str = "Choose a readable stable scores.db. Close osu! and try again.";
        return super::read_scores(path)
            .map(|scores| (scores, 0))
            .map_err(|_| INVALID);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED);
    }
    let scratch = tempfile::tempdir().map_err(|_| FAILED)?;
    let profile = Profile::open(scratch.path()).map_err(|_| FAILED)?;
    profile.select(Calculator::Rosu).map_err(|_| FAILED)?;
    let (grants, offline) = match source {
        Source::Lazer(path) => {
            profile
                .add(Installation::Lazer(&path))
                .map_err(|_| "Choose the osu!lazer folder containing client.realm.")?;
            (None, 0)
        }
        Source::Approved(base) => {
            let (grants, offline) = Grants::apply(&base, scratch.path(), &profile)?;
            (Some(grants), offline)
        }
        Source::File(_) | Source::Shared(_) => return Err(FAILED),
    };
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        if let Some(ref grants) = grants {
            grants.verify()?;
        }
        Ok(())
    };
    check()?;
    let report = thread::scope(|scope| {
        let task = thread::Builder::new()
            .name("score-source-scan".into())
            .spawn_scoped(scope, || profile.scan(Scan::Incremental))
            .map_err(|_| FAILED)?;
        let mut stopped = None;
        while !task.is_finished() {
            if let Err(reason) = check() {
                stopped = Some(reason);
            }
            if stopped.is_some() {
                let _ = profile.control(Control::Cancel);
            } else if let Some(status) = profile
                .progress()
                .ok()
                .and_then(|p| serde_json::to_value(p).ok())
            {
                let count = |name: &str| status[name].as_u64().unwrap_or(0);
                if count("folders") > 0 {
                    progress(format!(
                        "Folder {} of {}   ·   {} / {}",
                        count("folder"),
                        count("folders"),
                        count("processed"),
                        count("total")
                    ));
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
        let result = task.join().map_err(|_| FAILED)?;
        if let Some(reason) = stopped {
            return Err(reason);
        }
        result.map_err(|_| FAILED)
    })?;
    check()?;
    if report.cancelled {
        return Err(CANCELLED);
    }
    if report.completed == 0 {
        return Err(FAILED);
    }
    let bytes = profile.worker_snapshot().map_err(|_| FAILED)?;
    drop(profile);
    scratch.close().map_err(|_| FAILED)?;
    let snapshot = serde_json::from_slice(&bytes).map_err(|_| FAILED)?;
    check()?;
    Ok((snapshot, offline + report.errors.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grant_changes_fail_closed() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let shared = osu_media::selected_directory(root.path())?;
        let file = shared.join(REGISTRY);
        std::fs::write(&file, b"before")?;
        let grants = Grants {
            shared,
            bytes: b"before".to_vec(),
        };
        assert_eq!(grants.verify(), Ok(()));
        std::fs::write(&file, b"after")?;
        assert_eq!(grants.verify(), Err(CHANGED));
        std::fs::remove_file(file)?;
        assert_eq!(grants.verify(), Err(CHANGED));
        Ok(())
    }
}
