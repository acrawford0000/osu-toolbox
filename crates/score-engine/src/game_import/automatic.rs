//! A single verified download shared by both client imports and the viewer.
use super::{BUSY, Client, ImportGrant, Profile, UNSAFE, WRITE, replay_actions, stage};
use crate::{catalog, downloads};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Session-only handoff. No public replay or chart paths cross the webview boundary.
pub struct PreparedPlay {
    /// Original verified recording.
    pub bytes: Vec<u8>,
    /// Exact beatmap revision.
    pub hash: String,
    /// Verified chart when available, including before indexing completes.
    pub chart: Option<Vec<u8>>,
    /// Status for each selected client.
    pub message: String,
    /// At least one requested import failed.
    pub failed: bool,
    /// Waiting for a game to finish indexing.
    pub pending: bool,
    /// Rebuild the catalog once after a batch that prepared missing charts.
    pub recovered: bool,
}
fn staged(inbox: &Path, name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let file = inbox.join(name);
    if !file.try_exists().map_err(|_| WRITE)? {
        stage(inbox, data)?
            .persist_noclobber(&file)
            .map_err(|_| WRITE)?;
    }
    if osu_media::read_file(&file, data.len()).map_err(|_| WRITE)? != data {
        return Err(UNSAFE.into());
    }
    Ok(replay_actions::shell_path(file))
}
fn chart_from_archive(path: &Path, hash: &str) -> Result<Vec<u8>, String> {
    let mut archive =
        zip::ZipArchive::new(fs::File::open(path).map_err(|_| WRITE)?).map_err(|_| WRITE)?;
    let mut chart = Vec::new();
    archive
        .by_index(0)
        .map_err(|_| WRITE)?
        .take(osu_media::MAX_MAP_BYTES as u64 + 1)
        .read_to_end(&mut chart)
        .map_err(|_| WRITE)?;
    if chart.len() > osu_media::MAX_MAP_BYTES || !crate::lazer::matches_map(&chart, "", hash) {
        return Err(UNSAFE.into());
    }
    Ok(chart)
}
fn linked(root: &Path, bytes: &[u8], map: bool, timeout: Duration) -> bool {
    let digest = format!("{:x}", Sha256::digest(bytes));
    let start = Instant::now();
    let mut last = None;
    loop {
        if let Some(path) = osu_lazer::store_file(root, &digest)
            && let Ok(revision) = osu_lazer::revision(root)
            && last.as_ref() != Some(&revision)
            && osu_media::read_file(&path, bytes.len()).is_ok_and(|v| v == bytes)
            && let Ok(media) = osu_lazer::media(root, || false)
        {
            if if map {
                media.maps.iter().any(|m| {
                    Path::new(&m.path).file_name() == Some(std::ffi::OsStr::new(&digest))
                        && !m.delete_pending
                        && m.set_id.is_some()
                })
            } else {
                media.rows.iter().any(|r| {
                    r.path.as_deref().and_then(|s| Path::new(s).file_name())
                        == Some(std::ffi::OsStr::new(&digest))
                })
            } {
                return true;
            }
            last = Some(revision);
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(350));
    }
}
impl Profile {
    fn recheck(&self, grant: &ImportGrant) -> Result<(), String> {
        let mut current = self.import_destination(&grant.target)?;
        if current.needs_launcher() {
            current.choose_launcher(grant.launcher.as_deref().ok_or(UNSAFE)?)?;
        }
        if current.identity != grant.identity
            || current.kind != grant.kind
            || current.launcher != grant.launcher
            || current.media_identity != grant.media_identity
            || current.media != grant.media
        {
            return Err(UNSAFE.into());
        }
        Ok(())
    }
    /// Prepare both clients in stable-first order, retaining partial failures.
    ///
    /// # Errors
    /// Rejects invalid selections, unverified recordings and stale storage.
    pub fn import_public(&self, id: &str, grants: &[ImportGrant]) -> Result<PreparedPlay, String> {
        if id.len() > 19
            || id
                .parse::<u64>()
                .ok()
                .is_none_or(|n| n == 0 || n.to_string() != id)
            || grants.is_empty()
            || grants.len() > 2
            || (grants.len() == 2 && (!grants[0].is_stable() || grants[1].is_stable()))
        {
            return Err("Invalid score or destinations.".into());
        }
        let root = self
            .path
            .parent()
            .filter(|r| osu_media::pinned_directory(r))
            .ok_or(UNSAFE)?;
        let (bytes, set) = self
            .online
            .public_recording(&format!("scores/{id}"), true)
            .map_err(|e| e.to_string())?;
        let header = osu_stable::replay(&bytes).map_err(|_| UNSAFE)?;
        let hash = header.beatmap_hash.ok_or(UNSAFE)?.to_ascii_lowercase();
        let mut chart = self.beatmap_bytes(&hash).ok().flatten();
        let mut package = None;
        let mut messages = Vec::new();
        let mut failed = false;
        let mut pending = false;
        for grant in grants {
            let result = (|| -> Result<String, String> {
                self.recheck(grant)?;
                let stable = grant.is_stable();
                let db = self.read_published(false).map_err(|_| UNSAFE)?;
                let installed = catalog::read_md5(&db, &[grant.media.clone()].into(), &hash, None)?;
                let known_active=!stable && installed.is_some() && db.query_row("SELECT EXISTS(SELECT 1 FROM catalog_sets WHERE installation=?1 AND hash=?2)",rusqlite::params![&grant.target,&hash], |row|row.get::<_,bool>(0)).unwrap_or(false);
                drop(db);
                let missing = installed.is_none();
                if let Some(data) = installed {
                    chart = Some(data);
                }
                if missing && (stable || chart.is_none()) && package.is_none() {
                    let archive = if let Some(data) = &chart {
                        downloads::pack_chart(data, &hash)?
                    } else {
                        downloads::fetch_set(set.ok_or("Missing beatmap set ID.")?, &hash)?
                    };
                    chart = Some(chart_from_archive(&archive, &hash)?);
                    package = Some(archive);
                }
                if stable && osu_replay::decode(&bytes).map_err(|_| UNSAFE)?.version >= 30_000_000 {
                    return Err("This recording requires lazer.".into());
                }
                let archive = package.as_deref().filter(|_| missing);
                if stable {
                    if !cfg!(windows) {
                        return Err(UNSAFE.into());
                    }
                    let _writer = self.writer().map_err(|_| BUSY)?;
                    self.sync_folders_locked().map_err(|_| UNSAFE)?;
                    self.recheck(grant)?;
                    #[cfg(windows)]
                    super::closed()?;
                    let publish_map = || -> Result<(), String> {
                        if let Some(path) = archive {
                            downloads::install_set(
                                self.database(),
                                path,
                                &grant.media,
                                set.ok_or("Missing beatmap set ID.")?,
                                &hash,
                            )?;
                        }
                        Ok(())
                    };
                    #[cfg(windows)]
                    {
                        let mut backup = grant.backup.try_lock().map_err(|_| BUSY)?;
                        return super::install_with_map(
                            &grant.game,
                            &root.join("score-backups"),
                            &bytes,
                            super::closed,
                            &mut backup,
                            publish_map,
                        );
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = publish_map;
                        return Err(UNSAFE.into());
                    }
                }
                let _lock = crate::installations::named_lock(root, "lazer-import.lock")
                    .map_err(|_| "Another lazer import is running.")?;
                self.recheck(grant)?;
                let mut settings =
                    replay_actions::read_settings(&self.music_reader().map_err(|_| UNSAFE)?)?;
                settings.set_launcher(Client::Lazer, grant.launcher.clone());
                let inbox = root.join("lazer-imports");
                fs::create_dir_all(&inbox).map_err(|_| WRITE)?;
                if !osu_media::pinned_directory(&inbox) {
                    return Err(UNSAFE.into());
                }
                // A single-difficulty archive can displace a full set with the
                // same online ID. Only the viewer and stable use recovered charts.
                // Windows can deny read access while the game holds Realm.
                // Only trust a previously active set for this exact installation
                // when the indexed file itself was just read and verified.
                let busy = osu_lazer::revision(&grant.game).is_err();
                if busy && !known_active {
                    return Err("Close lazer to verify the beatmap and retry.".into());
                }
                if !busy
                    && !linked(
                        &grant.game,
                        chart.as_deref().ok_or(UNSAFE)?,
                        true,
                        Duration::ZERO,
                    )
                {
                    return Err("Install the complete matching set in lazer and retry. A single chart could replace the full set.".into());
                }
                self.recheck(grant)?;
                if linked(&grant.game, &bytes, false, Duration::ZERO) {
                    return Ok("Already installed in lazer".into());
                }
                let file = staged(&inbox, &format!("score-{id}.osr"), &bytes)?;
                replay_actions::launch_explicit(&settings, Client::Lazer, &file)?;
                if linked(&grant.game, &bytes, false, Duration::from_secs(8)) {
                    return Ok("Installed in lazer".into());
                }
                pending = true;
                Ok("Sent to lazer · awaiting game confirmation".into())
            })();
            match result {
                Ok(msg) => messages.push(msg),
                Err(e) => {
                    failed = true;
                    messages.push(format!("{}: {e}", grant.kind));
                }
            }
        }
        if package.is_some() {
            messages.push("Chart only · audio may be unavailable".into());
        }
        Ok(PreparedPlay {
            bytes,
            hash,
            chart,
            message: messages.join(" · "),
            pending,
            recovered: package.is_some(),
            failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verified_staging_reuses_files_but_refuses_conflicts() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let first = staged(root, "score-13.osr", b"original").unwrap();
        assert_eq!(first, staged(root, "score-13.osr", b"original").unwrap());
        assert!(staged(root, "score-13.osr", b"modified").is_err());
        assert_eq!(fs::read(first).unwrap(), b"original");
    }
    #[test]
    fn viewer_handoff_rechecks_the_extracted_revision() {
        let bytes = crate::downloads::tests::map("Test");
        let hash = format!("{:x}", md5::compute(&bytes));
        let archive = downloads::pack_chart(&bytes, &hash).unwrap();
        assert_eq!(chart_from_archive(&archive, &hash).unwrap(), bytes);
        assert!(chart_from_archive(&archive, &"0".repeat(32)).is_err());
    }
}
