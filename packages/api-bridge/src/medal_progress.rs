//! Explicit official player lookup and shared, offline medal snapshots.
use crate::{updates::storage, username};
use osu_api::{OsuApi, PlayerMedals};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, io::ErrorKind, path::Path, time::SystemTime};
use tauri::{AppHandle, Manager};

const MAX_BYTES: usize = 384 * 1024;
const STORAGE: &str = "Could not access saved medal progress.";
const CHANGED: &str = "The default username changed. Check Global Settings and try again.";
const INVALID: &str = "Saved medal progress is invalid. Refresh to try again.";
const BUSY: &str = "Medal progress is already refreshing. Try again shortly.";
const INCOMPLETE: &str =
    "The player or medal list did not match saved progress. Saved progress was kept.";

/// A validated player snapshot, timestamped in Unix seconds.
#[derive(Serialize, Deserialize)]
pub struct Progress {
    updated: u64,
    #[serde(flatten)]
    player: PlayerMedals,
}

fn now() -> Result<u64, &'static str> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|time| time.as_secs())
        .map_err(|_| "Check your system clock and try again.")
}

fn filename(name: &str) -> String {
    let key = Sha256::digest(name.to_ascii_lowercase());
    format!("medal-progress-v1-{key:x}.json")
}

fn check_selection(root: &Path, name: &str) -> Result<(), &'static str> {
    if !osu_media::pinned_directory(root) {
        return Err(STORAGE);
    }
    if name.is_empty() || name.len() > 64 || username::read(root)? != name {
        return Err(CHANGED);
    }
    Ok(())
}

fn cached(root: &Path, name: &str) -> Result<Option<Progress>, &'static str> {
    let data = match osu_media::read_file(&root.join(filename(name)), MAX_BYTES) {
        Ok(data) => data,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if e.kind() == ErrorKind::FileTooLarge => return Err(INVALID),
        Err(_) => return Err(STORAGE),
    };
    let mut snapshot: Progress = serde_json::from_slice(&data).map_err(|_| INVALID)?;
    if snapshot.updated == 0 || snapshot.updated > now()?.saturating_add(300) {
        return Err(INVALID);
    }
    if !snapshot.player.username.eq_ignore_ascii_case(name) {
        return Err(INVALID);
    }
    name.clone_into(&mut snapshot.player.username);
    snapshot
        .player
        .validate(name, snapshot.updated)
        .map_err(|_| INVALID)?;
    Ok(Some(snapshot))
}

fn progress(
    root: &Path,
    name: &str,
    refresh: bool,
    fetch: impl FnOnce() -> Result<PlayerMedals, osu_api::Error>,
) -> Result<Option<Progress>, String> {
    let root = storage::directory(root).map_err(|_| STORAGE)?;
    check_selection(&root, name)?;
    if !refresh {
        let saved = cached(&root, name)?;
        check_selection(&root, name)?;
        return Ok(saved);
    }

    // Serialize refreshes across hosts. Reads and username changes stay available.
    let _refresh = storage::exclusive(&root, "medal-progress.lock", BUSY)?;
    let previous = match cached(&root, name) {
        Ok(previous) => previous,
        Err(INVALID) => None, // A valid explicit refresh can repair a corrupt file.
        Err(error) => return Err(error.into()),
    };
    check_selection(&root, name)?;
    let player = fetch().map_err(|error| error.to_string())?;
    check_selection(&root, name)?;
    let updated = now()?;
    player
        .validate(name, updated)
        .map_err(|error| error.to_string())?;
    if let Some(saved) = previous {
        let ids: HashSet<_> = player.awards.iter().map(|award| award.id).collect();
        if saved.player.id != player.id
            || saved.updated > updated
            || saved
                .player
                .awards
                .iter()
                .any(|award| !ids.contains(&award.id))
        {
            return Err(INCOMPLETE.into());
        }
    }
    let snapshot = Progress { updated, player };
    let bytes = serde_json::to_vec(&snapshot).map_err(|_| STORAGE)?;
    if bytes.len() > MAX_BYTES {
        return Err(STORAGE.into());
    }
    // Use the same brief lease as username::save, only during the commit.
    let _selection = storage::exclusive(&root, "username.lock", CHANGED)?;
    check_selection(&root, name)?;
    if !osu_media::pinned_directory(&root) {
        return Err(STORAGE.into());
    }
    storage::replace(&root, &filename(name), &bytes).map_err(|_| STORAGE)?;
    Ok(Some(snapshot))
}

/// Read only the default player's saved medals. An explicit refresh uses the
/// shared native connection. A cache miss is unknown, distinct from zero medals.
///
/// # Errors
/// Returns redacted storage, connection, identity or invalid-response failures.
#[tauri::command]
pub async fn medal_progress(
    app: AppHandle,
    username: String,
    refresh: bool,
) -> Result<Option<Progress>, String> {
    let local = app.path().app_local_data_dir().map_err(|_| STORAGE)?;
    let root = toolbox_storage::shared_home(&local);
    tauri::async_runtime::spawn_blocking(move || {
        let _work = toolbox_storage::work()?;
        progress(&root, &username, refresh, || {
            OsuApi::default().user_medals(&username, || check_selection(&root, &username).is_err())
        })
    })
    .await
    .map_err(|_| "Could not finish the medal lookup.")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use osu_api::{Error, Medal};
    use std::{fs, num::NonZeroU32};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn player(username: &str, id: u32, awards: &[u32]) -> PlayerMedals {
        PlayerMedals {
            username: username.into(),
            id: NonZeroU32::new(id).expect("positive fixture account"),
            awards: awards
                .iter()
                .map(|&award| Medal {
                    id: NonZeroU32::new(award).expect("positive fixture award"),
                    earned: "2022-01-01T00:00:00Z".into(),
                })
                .collect(),
        }
    }

    fn offline(root: &Path, name: &str) -> Result<Option<Progress>, String> {
        progress(root, name, false, || panic!("offline read went online"))
    }

    #[test]
    fn isolated_caches_distinguish_missing_and_empty_and_restore_across_hosts() -> TestResult {
        let dir = tempfile::tempdir()?;
        let [root, other] = [
            "dev.acrawford.osu-toolbox",
            "dev.acrawford.osu-toolbox.medal-browser",
        ]
        .map(|id| toolbox_storage::shared_home(&dir.path().join(id)));
        assert!(offline(&root, "").is_err());
        username::save(&root, "", "Test")?;
        assert!(offline(&root, "Test")?.is_none());
        let first =
            progress(&root, "Test", true, || Ok(player("Test", 1, &[7])))?.ok_or("missing")?;
        assert_eq!(
            serde_json::to_value(&first)?,
            serde_json::json!({
                "id":1, "username":"Test", "updated":first.updated, "awards":[{"id":7,"earned":"2022-01-01T00:00:00Z"}]
            })
        );
        username::save(&other, "Test", "Other")?;
        assert!(offline(&other, "Test").is_err());
        assert!(offline(&other, "Other")?.is_none());
        progress(&other, "Other", true, || Ok(player("Other", 2, &[])))?;
        assert!(
            offline(&root, "Other")?
                .ok_or("missing")?
                .player
                .awards
                .is_empty()
        );
        username::save(&root, "Other", "Test")?;
        let restored = offline(&other, "Test")?.ok_or("missing")?;
        assert_eq!(first.player, restored.player);
        assert_eq!(first.updated, restored.updated);
        Ok(())
    }

    #[test]
    fn case_only_edits_restore_configured_spelling_and_keep_account_id_pinned() -> TestResult {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        username::save(root, "", "Test")?;
        progress(root, "Test", true, || Ok(player("Test", 1, &[3])))?;
        username::save(root, "Test", "TEST")?;
        assert!(offline(root, "Test").is_err());
        let saved = offline(root, "TEST")?.ok_or("missing after case change")?;
        assert_eq!(saved.player, player("TEST", 1, &[3]));

        assert!(progress(root, "TEST", true, || Ok(player("TEST", 2, &[3, 5]))).is_err());
        let preserved = offline(root, "TEST")?.ok_or("missing after ID mismatch")?;
        assert_eq!(preserved.player, saved.player);
        assert_eq!(preserved.updated, saved.updated);
        progress(root, "TEST", true, || Ok(player("TEST", 1, &[3, 5])))?;
        username::save(root, "TEST", "Test")?;
        let updated = offline(root, "Test")?.ok_or("missing updated awards")?;
        assert_eq!(updated.player, player("Test", 1, &[3, 5]));
        Ok(())
    }

    #[test]
    fn failed_refresh_stale_selection_or_partial_list_preserves_last_good() -> TestResult {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        username::save(root, "", "Test")?;
        progress(root, "Test", true, || Ok(player("Test", 1, &[3, 5])))?;
        let path = root.join(filename("Test"));
        let original = fs::read(&path)?;
        for reply in [
            Err(Error::Storage),
            Err(Error::Disconnected),
            Err(Error::Network),
            Err(Error::Http(404)),
            Err(Error::RateLimited(60)),
            Ok(player("Test", 1, &[])),
            Ok(player("Test", 1, &[3, 7])),
            Ok(player("Test", 2, &[3, 5])),
            Ok(player("Other", 1, &[3, 5])),
        ] {
            assert!(progress(root, "Test", true, || reply).is_err());
            assert_eq!(fs::read(&path)?, original);
        }
        assert!(
            progress(root, "Test", true, || {
                assert!(progress(root, "Test", true, || panic!("second request")).is_err());
                assert!(offline(root, "Test").is_ok());
                username::save(root, "Test", "").expect("clear selection");
                Ok(player("Test", 1, &[3, 5, 7]))
            })
            .is_err()
        );
        assert_eq!(fs::read(&path)?, original);
        assert!(progress(root, "Test", true, || panic!("cleared name")).is_err());
        username::save(root, "", "Test")?;
        progress(root, "Test", true, || Ok(player("Test", 1, &[3, 5, 7])))?;
        assert_eq!(
            offline(root, "Test")?.ok_or("missing")?.player.awards.len(),
            3
        );
        Ok(())
    }

    #[test]
    fn corrupt_and_swapped_snapshots_fail_closed_and_repair_on_refresh() -> TestResult {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        username::save(root, "", "Test")?;
        let path = root.join(filename("Test"));
        for bad in [
            b"{".to_vec(),
            vec![0; MAX_BYTES + 1],
            serde_json::to_vec(&Progress {
                updated: now()?,
                player: player("Other", 2, &[3]),
            })?,
            serde_json::to_vec(&Progress {
                updated: now()?,
                player: player("Test", 1, &[3, 3]),
            })?,
            serde_json::to_vec(&Progress {
                updated: u64::MAX,
                player: player("Test", 1, &[]),
            })?,
        ] {
            fs::write(&path, bad)?;
            assert!(offline(root, "Test").is_err());
        }
        progress(root, "Test", true, || Ok(player("Test", 1, &[3])))?;
        assert!(offline(root, "Test")?.is_some());
        Ok(())
    }
}
