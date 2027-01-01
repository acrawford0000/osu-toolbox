//! A single verified download shared by both client imports and the viewer.
use super::{BUSY, Client, ImportGrant, Profile, UNSAFE, WRITE, replay_actions, stage};
use crate::downloads;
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
    /// Some selected clients succeeded and others failed.
    pub partial: bool,
    /// Restrict retries to the failed half of a combined batch.
    pub retry: Option<&'static str>,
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

fn linked_replay(root: &Path, bytes: &[u8], digest: &str) -> bool {
    osu_lazer::store_file(root, digest)
        .is_some_and(|path| osu_media::read_file(&path, bytes.len()).is_ok_and(|v| v == bytes))
        && osu_lazer::import_replay(root, digest).unwrap_or(false)
}
const LAZER_BUSY: &str = "Cannot verify the active lazer library. Close lazer and retry.";
fn active_chart(root: &Path, hash: &str, set: Option<u32>) -> Result<Option<Vec<u8>>, String> {
    match osu_lazer::import_map(root,hash,set).map_err(|_|LAZER_BUSY)?{
        osu_lazer::ImportMap::Missing=>Ok(None),
        osu_lazer::ImportMap::Conflict=>Err("A different revision of this set is installed. Restore the exact difficulty in lazer to avoid replacing local maps.".into()),
        osu_lazer::ImportMap::Present(sha)=>{
            let path=osu_lazer::store_file(root,&sha).ok_or(LAZER_BUSY)?;
            let data=osu_media::read_map(&path).map_err(|_|LAZER_BUSY)?;
            if !crate::lazer::matches_map(&data,&sha,hash){return Err("The installed lazer chart has changed. Repair the set and retry.".into())}
            Ok(Some(data))
        }
    }
}
// The game imports asynchronously. Wait for both its file and active Realm
// membership. The replay must never be opened on a launcher result alone.
fn wait_for_import(
    timeout: Duration,
    mut confirmed: impl FnMut() -> bool,
    mut check_launcher: impl FnMut() -> Result<(), String>,
) -> Result<bool, String> {
    let start = Instant::now();
    let mut launcher = Ok(());
    loop {
        if confirmed() {
            return Ok(true);
        }
        // A wrapper may fail after handing off to the game. Keep the staged
        // file and the original confirmation deadline even after a bad exit.
        if launcher.is_ok() {
            launcher = check_launcher();
        }
        if start.elapsed() >= timeout {
            return launcher.map(|()| false);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
/// Verified replay bytes awaiting an exclusive installation slot.
pub struct PublicRecording {
    id: String,
    bytes: Vec<u8>,
    set: Option<u32>,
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
        Self::check_destinations(grants)?;
        self.install_public(self.download_public(id)?, grants, |_| {})
    }

    fn check_destinations(grants: &[ImportGrant]) -> Result<(), String> {
        if grants.is_empty()
            || grants.len() > 2
            || (grants.len() == 2 && (!grants[0].is_stable() || grants[1].is_stable()))
        {
            return Err("Invalid destinations.".into());
        }
        Ok(())
    }

    /// Fetch and verify an online recording before reserving the game writer.
    ///
    /// # Errors
    /// Rejects malformed IDs and unavailable or mismatched replays.
    pub fn download_public(&self, id: &str) -> Result<PublicRecording, String> {
        if id.len() > 19
            || id
                .parse::<i64>()
                .ok()
                .is_none_or(|n| n <= 0 || n.to_string() != id)
        {
            return Err("Invalid score ID.".into());
        }
        let (bytes, set) = self
            .online
            .public_recording(&format!("scores/{id}"), true)
            .map_err(|e| e.to_string())?;
        Ok(PublicRecording {
            id: id.to_owned(),
            bytes,
            set,
        })
    }

    /// Install one verified recording under the host's exclusive game writer.
    ///
    /// # Errors
    /// Rejects stale registrations and unverified game storage.
    pub fn install_public(
        &self,
        recording: PublicRecording,
        grants: &[ImportGrant],
        progress: impl Fn(&'static str),
    ) -> Result<PreparedPlay, String> {
        Self::check_destinations(grants)?;
        let PublicRecording { id, bytes, set } = recording;
        let root = self
            .path
            .parent()
            .filter(|r| osu_media::pinned_directory(r))
            .ok_or(UNSAFE)?;
        let header = osu_stable::replay(&bytes).map_err(|_| UNSAFE)?;
        let hash = header.beatmap_hash.ok_or(UNSAFE)?.to_ascii_lowercase();
        let mut chart = self.beatmap_bytes(&hash).ok().flatten();
        let mut package = None;
        let mut recovered = false;
        let mut messages = Vec::new();
        let mut failed = false;
        let mut pending = false;
        let mut retry = None;
        let mut successes = 0;
        let lazer_only = osu_replay::decode(&bytes).map_err(|_| UNSAFE)?.version >= 30_000_000;
        for grant in grants {
            let result = (|| -> Result<String, String> {
                self.recheck(grant)?;
                let stable = grant.is_stable();
                if stable && lazer_only {
                    return Err("This recording requires lazer.".into());
                }
                #[cfg(windows)]
                let check_closed = || {
                    super::closed_except(
                        grants
                            .iter()
                            .find_map(|g| g.launcher.as_deref())
                            .map(|l| (l, grant.game.as_path())),
                    )
                };
                progress(if stable {
                    "Checking stable map"
                } else {
                    "Checking lazer map"
                });
                let installed = if stable {
                    #[cfg(windows)]
                    check_closed()?;
                    let db = self.music_reader().map_err(|_| UNSAFE)?;
                    downloads::installed_chart(&db, &grant.media, &hash)?
                } else {
                    active_chart(&grant.game, &hash, set)?
                };
                let missing = installed.is_none();
                if let Some(data) = installed {
                    chart = Some(data);
                }
                if missing {
                    let id = set.ok_or("No online mapset ID. Locate the exact map and retry.")?;
                    let bundle = package
                        .get_or_insert_with(|| {
                            progress("Downloading mapset");
                            downloads::Bundle::fetch(id, &hash, self.download_mirrors()?)
                        })
                        .as_ref()
                        .map_err(Clone::clone)?;
                    chart = Some(bundle.chart.clone());
                }
                let archive = package
                    .as_ref()
                    .and_then(|result| result.as_ref().ok())
                    .filter(|_| missing);
                if stable {
                    if !cfg!(windows) {
                        return Err(UNSAFE.into());
                    }
                    let _writer = self.writer().map_err(|_| BUSY)?;
                    self.sync_folders_locked().map_err(|_| UNSAFE)?;
                    self.recheck(grant)?;
                    #[cfg(windows)]
                    check_closed()?;
                    let publish_map = || -> Result<(), String> {
                        if let Some(bundle) = archive {
                            progress("Installing map in stable");
                            bundle.install(self.database(), &grant.media)?;
                            recovered = true;
                        } else if downloads::installed_chart(
                            &self.music_reader().map_err(|_| UNSAFE)?,
                            &grant.media,
                            &hash,
                        )?
                        .is_none()
                        {
                            return Err("The stable map changed. Retry to check it again.".into());
                        }
                        progress("Installing replay in stable");
                        Ok(())
                    };
                    #[cfg(windows)]
                    {
                        let mut backup = grant.backup.try_lock().map_err(|_| BUSY)?;
                        return super::install_with_map(
                            &grant.game,
                            &root.join("score-backups"),
                            &bytes,
                            check_closed,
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
                if active_chart(&grant.game, &hash, set)?.is_none() {
                    let bundle =
                        archive.ok_or("The active map changed. Retry to verify it again.")?;
                    progress("Installing map in lazer");
                    let file = bundle.stage(&inbox)?;
                    self.recheck(grant)?;
                    let mut launcher = replay_actions::launch_explicit(
                        &settings,
                        Client::Lazer,
                        &replay_actions::shell_path(file.to_path_buf()),
                    )?;
                    recovered = true;
                    let digest = format!("{:x}", Sha256::digest(&bundle.chart));
                    progress("Waiting for lazer to confirm map");
                    if !wait_for_import(
                        Duration::from_secs(45),
                        || {
                            osu_lazer::store_file(&grant.game, &digest).is_some()
                                && matches!(active_chart(&grant.game, &hash, set), Ok(Some(_)))
                        },
                        || launcher.check(),
                    )? {
                        return Err("Mapset sent to lazer. Replay withheld until the map is confirmed. Check the game, then retry.".into());
                    }
                    drop(file);
                }
                self.recheck(grant)?;
                progress("Installing replay in lazer");
                let digest = format!("{:x}", Sha256::digest(&bytes));
                let linked = || linked_replay(&grant.game, &bytes, &digest);
                if linked() {
                    return Ok("Already installed in lazer".into());
                }
                let file = staged(&inbox, &format!("score-{id}.osr"), &bytes)?;
                let mut launcher =
                    replay_actions::launch_explicit(&settings, Client::Lazer, &file)?;
                if wait_for_import(Duration::from_secs(8), linked, || launcher.check())? {
                    return Ok("Installed in lazer".into());
                }
                pending = true;
                Ok("Sent to lazer · awaiting game confirmation".into())
            })();
            match result {
                Ok(msg) => {
                    successes += 1;
                    messages.push(msg);
                }
                Err(e) => {
                    failed = true;
                    retry = Some(if grant.is_stable() {
                        if lazer_only { "none" } else { "stable" }
                    } else {
                        "lazer"
                    });
                    messages.push(format!("{}: {e}", grant.kind));
                }
            }
        }
        // Preserve Viewer access even when the game rejects the play or a
        // historical set is unavailable. Never send this fallback to a game.
        if chart.is_none()
            && let Some(set) = set
            && let Ok(archive) = downloads::fetch_set(set, &hash)
        {
            chart = chart_from_archive(&archive, &hash).ok();
        }
        if successes == 0 && grants.len() == 2 && !lazer_only {
            retry = None;
        }
        Ok(PreparedPlay {
            bytes,
            hash,
            chart,
            message: messages.join(" · "),
            pending,
            recovered,
            partial: failed && successes > 0,
            retry,
            failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires the synthetic --store Realm fixture"]
    fn active_import_uses_exact_map_and_live_replay_links() {
        let root = PathBuf::from(std::env::var_os("OSU_TOOLBOX_LAZER_FIXTURE").unwrap());
        let media = osu_lazer::media(&root, || false).unwrap();
        let data = osu_media::read_map(Path::new(&media.maps[0].path)).unwrap();
        let hash = format!("{:x}", md5::compute(&data));
        // A writer handle must not prevent observing a committed game state.
        let _game = fs::OpenOptions::new()
            .write(true)
            .open(root.join("client.realm"))
            .unwrap();
        assert_eq!(active_chart(&root, &hash, None).unwrap(), Some(data));
        assert!(
            active_chart(&root, &"0".repeat(32), Some(11))
                .unwrap()
                .is_none()
        );
        assert!(active_chart(&root, &"0".repeat(32), Some(1)).is_err());
        let digest = media.rows.iter().find_map(|r| r.path.as_ref()).unwrap();
        assert!(
            osu_lazer::import_replay(
                &root,
                Path::new(digest).file_name().unwrap().to_str().unwrap()
            )
            .unwrap()
        );
        assert!(!osu_lazer::import_replay(&root, &"0".repeat(64)).unwrap());
    }
    #[test]
    fn only_game_confirmation_advances_an_import_regardless_of_launcher_exit() {
        assert!(!wait_for_import(Duration::ZERO, || false, || Ok(())).unwrap());
        let failed = || Err("launcher failed".to_owned());
        assert!(wait_for_import(Duration::ZERO, || false, failed).is_err());
        assert!(wait_for_import(Duration::ZERO, || true, failed).unwrap());
        let mut checks = 0;
        assert!(
            wait_for_import(
                Duration::from_secs(2),
                || {
                    checks += 1;
                    checks == 2
                },
                failed
            )
            .unwrap()
        );
        assert_eq!(checks, 2);
    }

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
