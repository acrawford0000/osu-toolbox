//! Discover custom skins through the same installation grants as replay playback.

use super::{Files, OverlayArt, assets};
use crate::managed::{Reply, STORAGE, folders, safe_error};
use score_engine::GameSource;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::Window;

pub(super) const STALE: &str = "This installed skin is no longer available. Refresh the skin list.";
const BUSY: &str = "The viewer is already reading your installed skins.";
pub(super) const UNREADABLE: &str = "Could not read installed osu!lazer skins. Close osu!lazer or wait for it to finish saving, then refresh.";
const MAX_CHOICES: usize = 4096;
const READ_TIME: Duration = Duration::from_secs(30);
static READING: Mutex<()> = Mutex::new(());

/// Installed skin identity and display metadata. Never carries filesystem paths.
#[derive(Serialize)]
pub struct InstalledSkin {
    id: String,
    name: String,
    source: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    author: String,
}

/// Skin choices and the number of configured installations unavailable during discovery.
#[derive(Serialize)]
pub struct InstalledSkins {
    skins: Vec<InstalledSkin>,
    unavailable: usize,
}

pub(super) async fn list(window: Window) -> Reply<InstalledSkins> {
    folders(window, |registry, _, _| {
        let _lock = READING.try_lock().map_err(|_| BUSY)?;
        let deadline = Instant::now() + READ_TIME;
        let mut skins = Vec::new();
        let mut unavailable = 0;
        for source in registry.sources().map_err(safe_error(STORAGE))? {
            if skins.len() >= MAX_CHOICES || Instant::now() >= deadline {
                unavailable += 1;
                continue;
            }
            let root = Path::new(&source.root);
            if !osu_media::pinned_directory(root) {
                unavailable += 1;
                continue;
            }
            let scope = source.id();
            let result = match source.kind.as_str() {
                "stable" => stable(root).map(|entries| {
                    entries
                        .into_iter()
                        .map(|entry| InstalledSkin {
                            id: format!("{scope}/{}", stable_key(&entry.path)),
                            name: label(&entry.path),
                            source: "stable",
                            author: String::new(),
                        })
                        .collect::<Vec<_>>()
                }),
                "lazer" => osu_lazer::skins(root, || Instant::now() >= deadline)
                    .map(|rows| {
                        rows.into_iter()
                            .map(|row| InstalledSkin {
                                id: format!("{scope}/{}", row.id),
                                name: if row.name.is_empty() {
                                    "Unnamed skin".into()
                                } else {
                                    row.name
                                },
                                author: row.author,
                                source: "lazer",
                            })
                            .collect()
                    })
                    .map_err(|_| UNREADABLE),
                _ => Err(STALE),
            };
            match result {
                Ok(choices) => {
                    let left = MAX_CHOICES - skins.len();
                    if choices.len() > left {
                        unavailable += 1;
                    }
                    skins.extend(choices.into_iter().take(left));
                }
                Err(_) => unavailable += 1,
            }
        }
        skins.sort_by_cached_key(|skin| (skin.name.to_lowercase(), skin.id.clone()));
        Ok(InstalledSkins { skins, unavailable })
    })
    .await
}

pub(super) async fn load_id(window: Window, id: String, art: Option<OverlayArt>) -> Reply<Files> {
    resolve_id(window, id, move |source, key| {
        load_registered(source, key, art)
    })
    .await
}

pub(super) async fn load_studio_id(window: Window, id: String) -> Reply<Files> {
    resolve_id(window, id, |source, key| {
        let root = Path::new(&source.root);
        match source.kind.as_str() {
            "stable" => {
                let entry = stable_entry(root, key)?;
                if entry.folder {
                    super::studio::load_folder(&entry.path)
                } else {
                    super::studio::load(&entry.path, false)
                }
            }
            "lazer" => super::studio::load_lazer(root, manifest(root, key)?),
            _ => Err(STALE),
        }
    })
    .await
}

async fn resolve_id(
    window: Window,
    id: String,
    read: impl FnOnce(&GameSource, &str) -> Reply<Files> + Send + 'static,
) -> Reply<Files> {
    folders(window, move |registry, _, _| {
        let _lock = READING.try_lock().map_err(|_| BUSY)?;
        if id.len() > 112 {
            return Err(STALE);
        }
        let (scope, key) = id.split_once('/').ok_or(STALE)?;
        let source = registry
            .sources()
            .map_err(safe_error(STORAGE))?
            .into_iter()
            .find(|source| source.id() == scope)
            .ok_or(STALE)?;
        if !osu_media::pinned_directory(Path::new(&source.root)) {
            return Err(STALE);
        }
        read(&source, key)
    })
    .await
}

fn load_registered(source: &GameSource, key: &str, art: Option<OverlayArt>) -> Reply<Files> {
    let root = Path::new(&source.root);
    if !osu_media::pinned_directory(root) {
        return Err(STALE);
    }
    match source.kind.as_str() {
        "stable" => {
            let entry = stable_entry(root, key)?;
            if entry.folder {
                return super::folder_assets(&entry.path, art);
            }
            super::load_archive(&entry.path, art)
        }
        "lazer" => load_lazer(root, manifest(root, key)?, art),
        _ => Err(STALE),
    }
}

fn stable_entry(root: &Path, key: &str) -> Reply<StableSkin> {
    let mut entry = stable(root)?
        .into_iter()
        .find(|entry| stable_key(&entry.path) == key)
        .ok_or(STALE)?;
    if entry.folder {
        if !osu_media::pinned_directory(&entry.path) {
            return Err(STALE);
        }
    } else {
        entry.path = osu_media::safe_file(&root.join("Skins"), &entry.path).ok_or(STALE)?;
    }
    Ok(entry)
}

fn manifest(root: &Path, key: &str) -> Reply<Vec<osu_lazer::NamedFile>> {
    let deadline = Instant::now() + READ_TIME;
    osu_lazer::skin_manifest(root, key, || Instant::now() >= deadline)
        .map_err(|_| UNREADABLE)?
        .ok_or(STALE)
}

fn load_lazer(
    root: &Path,
    manifest: Vec<osu_lazer::NamedFile>,
    art: Option<OverlayArt>,
) -> Reply<Files> {
    if !osu_media::pinned_directory(root) {
        return Err(STALE);
    }
    let entries = super::unique(
        manifest
            .into_iter()
            .filter_map(|file| Some((assets::name(&file.name)?, file.hash?))),
    )?;
    assets::load(art, entries, |hash, limit| {
        let Some(path) = osu_lazer::store_file(root, &hash) else {
            return Ok(assets::Asset::Missing);
        };
        let asset = assets::read_file(&path, limit)?;
        if let assets::Asset::Bytes(bytes) = &asset
            && !hash.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(bytes)))
        {
            return Err("An installed skin asset has changed or is damaged.");
        }
        Ok(asset)
    })
}

pub(super) struct StableSkin {
    pub(super) path: PathBuf,
    pub(super) folder: bool,
}

pub(super) fn stable(root: &Path) -> Reply<Vec<StableSkin>> {
    let base = root.join("Skins");
    let metadata = match base.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        result => result.map_err(|_| STALE)?,
    };
    if !metadata.is_dir() || !osu_media::pinned_directory(&base) {
        return Err(STALE);
    }
    let mut skins = Vec::new();
    for (idx, entry) in fs::read_dir(base).map_err(|_| STALE)?.enumerate() {
        if idx >= assets::ENTRIES {
            return Err(assets::LARGE);
        }
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if (kind.is_dir() && osu_media::pinned_directory(&path))
            || (kind.is_file() && super::is_archive(&path))
        {
            skins.push(StableSkin {
                path,
                folder: kind.is_dir(),
            });
        }
    }
    Ok(skins)
}

pub(super) fn stable_key(path: &Path) -> String {
    // The hashed name is always compared against fresh directory entries.
    // Non-Unicode names round-trip without exposing their underlying bytes.
    let name = path.file_name().unwrap_or_default();
    format!("{:x}", Sha256::digest(name.as_encoded_bytes()))
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_only_a_still_installed_stable_skin() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let folder = root.join("Skins").join("曲 🎵");
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("skin.ini"), b"Name: Skin")?;
        let entries = stable(&root)?;
        assert_eq!(entries.len(), 1);
        let key = stable_key(&entries[0].path);
        let source = GameSource {
            kind: "stable".into(),
            root: root.to_str().ok_or("root is not Unicode")?.into(),
            songs: None,
        };
        assert_eq!(
            load_registered(&source, &key, None)?["skin.ini"],
            "TmFtZTogU2tpbg=="
        );
        fs::rename(&folder, folder.with_file_name("Other skin"))?;
        assert_eq!(load_registered(&source, &key, None), Err(STALE));
        Ok(())
    }

    #[test]
    fn loads_verified_manifest_from_the_lazer_store() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let layout = b"[]";
        let digest = format!("{:x}", Sha256::digest(layout));
        let store = root.join("files").join(&digest[..1]).join(&digest[..2]);
        fs::create_dir_all(&store)?;
        let path = store.join(&digest);
        fs::write(&path, layout)?;
        let rows = vec![osu_lazer::NamedFile {
            name: "MainHUDComponents.json".into(),
            hash: Some(digest),
        }];
        assert_eq!(
            load_lazer(&root, rows.clone(), None)?["mainhudcomponents.json"],
            "W10="
        );
        fs::write(path, b"[ ]")?;
        assert!(load_lazer(&root, rows, None).is_err());
        Ok(())
    }
}
