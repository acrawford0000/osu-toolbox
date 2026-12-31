//! Share the last verified medal catalog across trusted hosts.
pub mod pictures;
use crate::updates::storage;
use osekai::{Catalog, LIMIT};
use std::{
    io::ErrorKind,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
const FILE: &str = "medals-catalog-v1.json";
const DISK: &str = "Could not access the medal catalog on disk.";
type Reply<T> = Result<T, &'static str>;

fn read(root: &Path) -> Reply<Option<Catalog>> {
    if !osu_media::pinned_directory(root) {
        return Err(DISK);
    }
    match osu_media::read_file(&root.join(FILE), LIMIT) {
        Ok(bytes) => Catalog::decode(&bytes).map(Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) if error.kind() == ErrorKind::FileTooLarge => {
            Err("Saved catalog is too large. Download it again.")
        }
        Err(_) => Err(DISK),
    }
}

fn save(root: &Path, bytes: &[u8], updated: u64) -> Reply<Catalog> {
    let previous = match read(root) {
        Ok(old) => old,
        Err(DISK) => return Err(DISK),
        Err(_) => None,
    };
    let catalog = Catalog::replacement(bytes, updated, previous.as_ref())?;
    let data = serde_json::to_vec(&catalog).map_err(|_| DISK)?;
    if data.len() > LIMIT || !osu_media::pinned_directory(root) {
        return Err(DISK);
    }
    storage::replace(root, FILE, &data).map_err(|_| DISK)?;
    Ok(catalog)
}

/// Read locally or refresh anonymously for a scheduled check or a manual retry.
///
/// # Errors
/// Reports bounded download, validation, lock and storage failures without payloads.
#[tauri::command]
pub async fn medal_catalog(app: AppHandle, refresh: bool) -> Reply<Option<Catalog>> {
    let _work = toolbox_storage::work()?;
    let home = toolbox_storage::shared_home(&app.path().app_local_data_dir().map_err(|_| DISK)?);
    let (root, lease) = tauri::async_runtime::spawn_blocking(move || {
        let root = storage::directory(&home).map_err(|_| DISK)?;
        let lease = refresh
            .then(|| {
                storage::exclusive(
                    &root,
                    "medals-catalog.lock",
                    "Another window is downloading medals. Retry shortly.",
                )
            })
            .transpose()?;
        Ok::<_, &'static str>((root, lease))
    })
    .await
    .map_err(|_| DISK)??;
    let bytes = if refresh {
        Some(osekai::download().await?)
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        if let Some(data) = bytes {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| DISK)?
                .as_secs();
            save(&root, &data, now).map(Some)
        } else {
            read(&root)
        }
    })
    .await
    .map_err(|_| DISK)?
}

/// Open a fixed reference without player, search or OAuth data.
///
/// # Errors
/// Returns a safe message if no browser is available.
#[tauri::command]
pub async fn open_medal_reference() -> Reply<()> {
    const ERROR: &str = "Could not open https://inex.osekai.net/medals in your browser.";
    tauri::async_runtime::spawn_blocking(|| opener::open_browser("https://inex.osekai.net/medals"))
        .await
        .map_err(|_| ERROR)?
        .map_err(|_| ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    #[ignore = "explicit anonymous live catalog check"]
    fn public_catalog_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let bytes = tauri::async_runtime::block_on(osekai::download())?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let original = serde_json::to_value(save(dir.path(), &bytes, now)?)?;
        let restored = serde_json::to_value(read(dir.path())?)?;
        assert!(original == restored);
        let medals = restored["medals"].as_array().ok_or("missing entries")?;
        let solutions = medals.iter().filter(|m| m["solution"].is_string()).count();
        let pictures = medals.iter().filter(|m| m["picture"].is_string()).count();
        assert!(solutions > 0 && pictures > 0);
        println!(
            "{} public medals validated and reopened with {solutions} solutions and {pictures} picture names",
            medals.len()
        );
        Ok(())
    }

    #[test]
    fn last_good_survives_bad_refresh() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        assert!(read(root)?.is_none());
        let entries: Vec<_> = (1..=353).map(|id| {
            json!({
            "Medal_ID":id,"Name":format!("Entry {id}"),"Description":"Hint",
            "Grouping":"Skill","Gamemode":"osu","Solution":"Pass <b>any</b> map","Is_Solution_Found":1,"First_Achieved_Username":"secret"
            })
        }).collect();
        let mut body = json!({"success":true,"content":entries});
        std::fs::write(root.join(FILE), vec![0; LIMIT + 1])?;
        assert!(read(root).is_err());
        body["content"][2]["Gamemode"] = json!(null);
        save(root, &serde_json::to_vec(&body)?, 123)?;
        assert_eq!(
            serde_json::to_value(read(root)?)?["medals"][2]["mode"],
            "Any"
        );
        assert_eq!(
            serde_json::to_value(read(root)?)?["medals"][2]["solution"],
            "Pass any map"
        );
        assert!(!std::fs::read_to_string(root.join(FILE))?.contains("secret"));
        for broken in [json!(0), json!(1), json!(400)] {
            body["content"][1]["Medal_ID"] = broken;
            assert!(save(root, &serde_json::to_vec(&body)?, 124).is_err());
        }
        body["content"][1]["Medal_ID"] = json!(2);
        body["content"][1]
            .as_object_mut()
            .ok_or("entry")?
            .remove("Gamemode");
        assert!(save(root, &serde_json::to_vec(&body)?, 124).is_err());
        body["content"][1]["Gamemode"] = json!("osu");
        body["success"] = json!(false);
        assert!(save(root, &serde_json::to_vec(&body)?, 124).is_err());
        body["success"] = json!(true);
        assert!(save(root, &serde_json::to_vec(&body)?, u64::MAX).is_err());
        body["content"].as_array_mut().ok_or("entries")?.pop();
        assert!(save(root, &serde_json::to_vec(&body)?, 125).is_err());
        assert!(save(root, b"{", 126).is_err());
        assert!(save(root, &vec![0; LIMIT + 1], 127).is_err());
        let cached = serde_json::to_value(read(root)?.ok_or("missing")?)?;
        assert_eq!(cached["updated"], 123);
        assert_eq!(cached["medals"][0]["description"], "Hint");
        assert_eq!(cached["medals"][0]["solution"], "Pass any map");
        assert_eq!(cached["medals"][0]["mode"], "osu!");
        std::fs::write(root.join(FILE), b"{}")?;
        assert!(read(root).is_err());
        Ok(())
    }
}
