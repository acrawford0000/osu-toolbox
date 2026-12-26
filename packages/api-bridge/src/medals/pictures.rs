//! Medal pictures are independent of player state and of the last good catalog.
use super::{DISK, Reply, read, storage};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use osekai::Picture;
use std::{io::ErrorKind, path::Path};
use tauri::{AppHandle, Manager};

const BUSY: &str = "Medal picture is busy.";
const FOLDER: &str = "medal-pictures-v1";
const MAX_ID: u32 = 4096; // bounded number of fixed disk slots, independent of filenames
const QUOTA: u64 = 32 * 1024 * 1024;
static NETWORK: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static LOCAL: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// Checked pixels and their identity. The UI discards stale replies after a catalog change.
#[derive(serde::Serialize, PartialEq)]
pub struct Artwork {
    name: String,
    src: String,
    saved: bool,
}

fn lease(folder: &Path, name: &str) -> Reply<std::fs::File> {
    for _ in 0..20 {
        match storage::exclusive(folder, name, BUSY) {
            Ok(lock) => return Ok(lock),
            Err(BUSY) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return Err(DISK),
        }
    }
    Err(BUSY)
}

fn cached(folder: &Path, file: &str, name: &str) -> Reply<Option<Vec<u8>>> {
    if !osu_media::pinned_directory(folder) {
        return Err(DISK);
    }
    match osu_media::read_file(&folder.join(file), Picture::LIMIT + 101) {
        Ok(data) => Ok(data
            .strip_prefix(name.as_bytes())
            .and_then(|b| b.strip_prefix(b"\n"))
            .and_then(|bytes| Picture::sanitize(bytes).ok())),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::FileTooLarge) => Ok(None),
        Err(_) => Err(DISK),
    }
}

fn write(folder: &Path, file: &str, name: &str, bytes: &[u8]) -> Reply<()> {
    if !osu_media::pinned_directory(folder) {
        return Err(DISK);
    }
    let _lock = lease(folder, "write.lock")?;
    let mut data = Vec::with_capacity(name.len() + 1 + bytes.len());
    data.extend_from_slice(name.as_bytes());
    data.push(b'\n');
    data.extend_from_slice(bytes);
    let mut usage = data.len() as u64;
    for entry in std::fs::read_dir(folder).map_err(|_| DISK)? {
        let entry = entry.map_err(|_| DISK)?;
        if entry.file_name() != file && entry.path().extension().is_some_and(|ext| ext == "bin") {
            usage = usage.saturating_add(entry.metadata().map_err(|_| DISK)?.len());
            if usage > QUOTA {
                return Err(DISK);
            }
        }
    }
    if !osu_media::pinned_directory(folder) {
        return Err(DISK);
    }
    storage::replace(folder, file, &data).map_err(|_| DISK)
}

fn load(
    root: &Path,
    id: u32,
    allow_download: bool,
    fetch: impl FnOnce(&Picture<'_>) -> Reply<Option<Vec<u8>>>,
) -> Reply<Option<Artwork>> {
    if !(1..=MAX_ID).contains(&id) {
        return Ok(None);
    }
    let Some(catalog) = read(root)? else {
        return Ok(None);
    };
    let Some(picture) = catalog.picture(id) else {
        return Ok(None);
    };
    let folder = storage::directory(&root.join(FOLDER)).map_err(|_| DISK)?;
    let file = format!("{id}.bin");
    let mut saved = true;
    let bytes = if let Some(hit) = cached(&folder, &file, picture.name())? {
        hit
    } else if allow_download {
        // The same user can run both hosts. Recheck after taking the per-medal lease.
        let _lease = lease(&folder, &format!("{id}.lock"))?;
        if let Some(hit) = cached(&folder, &file, picture.name())? {
            hit
        } else {
            let Some(bytes) = fetch(&picture)? else {
                return Ok(None);
            };
            if !osu_media::pinned_directory(root)
                || read(root)?
                    .as_ref()
                    .and_then(|c| c.picture(id))
                    .is_none_or(|current| current.name() != picture.name())
            {
                return Ok(None);
            }
            saved = write(&folder, &file, picture.name(), &bytes).is_ok();
            bytes
        }
    } else {
        return Ok(None);
    };
    Ok(Some(Artwork {
        name: picture.name().to_owned(),
        src: format!("data:image/png;base64,{}", BASE64_STANDARD.encode(bytes)),
        saved,
    }))
}

/// Return one cached official picture, optionally repairing a miss from the static CDN.
/// No paths, URLs, player names or credentials cross this boundary.
///
/// # Errors
/// Returns a safe failure for busy workers, unavailable storage or invalid downloads.
#[tauri::command]
pub async fn medal_picture(app: AppHandle, id: u32, download: bool) -> Reply<Option<Artwork>> {
    let pool = if download { &NETWORK } else { &LOCAL };
    let slot = pool.acquire().await.map_err(|_| BUSY)?;
    let path = app.path().app_local_data_dir().map_err(|_| DISK)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _slot = slot;
        let _work = toolbox_storage::work()?;
        let root = storage::directory(&toolbox_storage::shared_home(&path)).map_err(|_| DISK)?;
        load(&root, id, download, |picture| picture.download())
    })
    .await
    .map_err(|_| DISK)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };
    type Check = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn partial_and_legacy_metadata_keep_details() -> Check {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let mut entries:Vec<_>=(1..=353).map(|id|json!({
            "Medal_ID":id,"Grouping":"Skill","Description":"Hint","Name":"Example","Gamemode":null
        })).collect();
        let save = |entries: &Vec<serde_json::Value>| {
            super::super::save(
                root,
                &serde_json::to_vec(&json!({"success":true,"content":entries})).expect("fixture"),
                123,
            )
        };
        let legacy = save(&entries)?;
        assert!(legacy.picture(1).is_none());
        entries[0]["Link"] = json!("ok-Test.png");
        entries[1]["Link"] = json!("https://example.org/wrong.png");
        entries[2]["Link"] = json!(true);
        let current = save(&entries)?;
        assert_eq!(
            current.picture(1).map(|p| p.name().to_owned()),
            Some("ok-Test.png".into())
        );
        for id in [0, 2, 3, 4097] {
            assert!(
                load(root, id, true, |_| panic!("untrusted link")).is_ok_and(|url| url.is_none())
            );
        }
        assert!(load(root, 1, true, |_| Err("offline")).is_err());
        assert!(read(root)?.is_some());
        // Synthetic 16x16 transparent RGBA PNG. No provider art in the source tree.
        let png=BASE64_STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAE0lEQVR4nGNgGAWjYBSMAgYwAAAEEAABsax5zAAAAABJRU5ErkJggg==")?;
        let fresh =
            load(root, 1, true, |_| Picture::sanitize(&png).map(Some))?.ok_or("missing image")?;
        assert!(fresh.saved);
        let cached =
            load(root, 1, true, |_| panic!("unnecessary download"))?.ok_or("cache miss")?;
        assert!(fresh == cached);
        let slot = root.join(FOLDER).join("1.bin");
        fs::write(&slot, b"ok-Test.png\ninvalid")?;
        assert!(load(root, 1, false, |_| panic!("offline"))?.is_none());
        assert!(load(root, 1, true, |_| Picture::sanitize(&png).map(Some))? == Some(fresh));
        entries[0]["Link"] = json!(null);
        assert!(save(&entries)?.picture(1).is_some());
        entries[0]["Link"] = json!("replacement.png");
        save(&entries)?;
        assert!(load(root, 1, false, |_| panic!("stale entry"))?.is_none());
        assert!(
            load(root, 1, true, |_| {
                entries[0]["Link"] = json!("changed-during-request.png");
                save(&entries)?;
                Picture::sanitize(&png).map(Some)
            })?
            .is_none()
        );
        Ok(())
    }

    #[test]
    #[ignore = "explicit anonymous catalog and official picture check"]
    fn public_picture_round_trip() -> Check {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let data = tauri::async_runtime::block_on(osekai::download())?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let catalog = super::super::save(root, &data, now)?;
        let mut preview = serde_json::to_value(catalog)?;
        let medals = preview["medals"].as_array_mut().ok_or("no medals")?;
        medals.truncate(12);
        let mut pictures = serde_json::Map::new();
        for medal in medals.iter() {
            let id = u32::try_from(medal["id"].as_u64().ok_or("no id")?)?;
            let online = load(root, id, true, |p| p.download())?.ok_or("missing image")?;
            let offline = load(root, id, true, |_| panic!("cache missed"))?.ok_or("not cached")?;
            assert!(online == offline);
            pictures.insert(id.to_string(), json!(offline.src));
        }
        assert_eq!(pictures.len(), 12);
        let sample = u32::try_from(medals.first().ok_or("sample")?["id"].as_u64().ok_or("id")?)?;
        let path = root.join(FOLDER).join(format!("{sample}.bin"));
        assert!(path.is_file());
        fs::write(&path, b"corrupt")?;
        assert!(load(root, sample, false, |_| panic!("offline"))?.is_none());
        assert!(load(root, sample, true, |p| p.download())?.is_some());
        if let Some(dest) = std::env::var_os("MEDAL_ART_PREVIEW") {
            let mut output = fs::File::create_new(dest)?;
            serde_json::to_writer(&mut output, &json!({"catalog":preview,"pictures":pictures}))?;
        }
        println!(
            "12 official pictures validated, cached and reopened without network. One corrupted entry repaired."
        );
        Ok(())
    }
}
