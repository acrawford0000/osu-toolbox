//! Local player preference, independent of credentials, score aliases and update policy.
use crate::updates::storage;
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

const FILE: &str = "username-v1.json";
const ERROR: &str = "Could not access the default username.";
type Reply<T> = Result<T, &'static str>;

fn home(app: &AppHandle) -> Reply<PathBuf> {
    let path = app.path().app_local_data_dir().map_err(|_| ERROR)?;
    Ok(toolbox_storage::shared_home(&path))
}

// Empty is the explicit cleared state. Keep numeric names as text.
fn validate(name: &str) -> Reply<()> {
    if name.len() > 64
        || name.trim() != name
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" []_-".contains(&b))
    {
        return Err("Enter a valid osu! username.");
    }
    Ok(())
}

pub(crate) fn read(root: &Path) -> Reply<String> {
    let root = storage::directory(root).map_err(|_| ERROR)?;
    match osu_media::read_file(&root.join(FILE), 128) {
        Ok(bytes) => {
            let name: String = serde_json::from_slice(&bytes).map_err(|_| ERROR)?;
            validate(&name)?;
            Ok(name)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(_) => Err(ERROR),
    }
}

pub(crate) fn save(root: &Path, expected: &str, username: &str) -> Reply<Option<String>> {
    validate(username)?;
    validate(expected)?;
    let root = storage::directory(root).map_err(|_| ERROR)?;
    let _lease = storage::exclusive(&root, "username.lock", ERROR).map_err(|_| ERROR)?;
    let current = read(&root)?;
    if current != expected && current != username {
        return Ok(Some(current));
    }
    let data = serde_json::to_vec(username).map_err(|_| ERROR)?;
    storage::replace(&root, FILE, &data).map_err(|_| ERROR)?;
    Ok(None)
}

/// Read the shared name or an empty string for an unconfigured profile.
///
/// # Errors
/// Returns an error for unavailable storage or invalid saved data.
#[tauri::command]
pub async fn default_username(app: AppHandle) -> Reply<String> {
    let root = home(&app)?;
    tauri::async_runtime::spawn_blocking(move || read(&root))
        .await
        .map_err(|_| ERROR)?
}

/// Save or clear the name. A conflicting edit returns the other window's name without writing.
///
/// # Errors
/// Returns an error for invalid input, busy or unavailable storage, or a pending update.
#[tauri::command]
pub async fn save_default_username(
    app: AppHandle,
    expected: String,
    username: String,
) -> Reply<Option<String>> {
    let root = home(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = toolbox_storage::work()?;
        save(&root, &expected, &username)
    })
    .await
    .map_err(|_| ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use toolbox_storage::{SCORE_HOSTS, shared_home};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn shared_edit_clear_and_conflicting_windows() -> TestResult {
        let dir = tempfile::tempdir()?;
        let [toolbox, explorer] = SCORE_HOSTS.map(|id| shared_home(&dir.path().join(id)));
        assert_eq!(read(&toolbox)?, "");
        save(&toolbox, "", "[Test] Player")?;
        assert_eq!(read(&explorer)?, "[Test] Player");
        let lease = storage::exclusive(&explorer, "username.lock", ERROR)?;
        assert!(save(&toolbox, "[Test] Player", "").is_err());
        drop(lease);
        assert_eq!(save(&explorer, "[Test] Player", "007")?, None);
        assert_eq!(save(&toolbox, "[Test] Player", "")?.as_deref(), Some("007"));
        assert_eq!(read(&toolbox)?, "007");
        assert_eq!(save(&toolbox, "007", "")?, None);
        assert_eq!(read(&explorer)?, "");
        Ok(())
    }

    #[test]
    fn rejects_invalid_inputs_and_preserves_bad_storage() -> TestResult {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        save(root, "", "Test_1")?;
        for bad in [" ", "a\nb", "x/y", "name@example", &"a".repeat(65)] {
            assert!(save(root, "Test_1", bad).is_err());
            assert_eq!(read(root)?, "Test_1");
        }
        for bad in [b"{}".to_vec(), vec![0; 129]] {
            fs::write(root.join(FILE), &bad)?;
            assert!(read(root).is_err());
            assert!(save(root, "", "Other").is_err());
            assert_eq!(fs::read(root.join(FILE))?, bad);
        }
        Ok(())
    }
}
