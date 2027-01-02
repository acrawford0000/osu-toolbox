//! Read only the assets needed by Replay Viewer from selected and installed skins.
mod assets;
mod image;
mod installed;
mod mixer;
mod studio;

use super::{LOCAL_ONLY, PICKER_BUSY, Reply, archive, blocking};
use assets::{BAD, ENTRIES, Files, LARGE, MAX};
use base64::{Engine, engine::general_purpose::STANDARD};
pub use image::*;
pub use installed::{InstalledSkin, InstalledSkins};
pub use mixer::*;
use std::{collections::BTreeMap, fs, path::Path};
pub use studio::*;
use tauri::Window;
use tauri::ipc::Response;
use tauri_plugin_dialog::DialogExt;

/// Select a skin and read supported sprites, hitsounds, settings and layouts.
///
/// # Errors
/// Returns an error for inaccessible, unsafe or oversized input.
#[tauri::command]
pub async fn viewer_skin(window: Window, folder: bool) -> Reply<Option<Files>> {
    blocking(window, move |state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let picker = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Choose an osu! skin");
        let selected = if folder {
            picker.blocking_pick_folder()
        } else {
            picker
                .add_filter("osu! skin", &["osk"])
                .blocking_pick_file()
        };
        let Some(selected) = selected else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|_| LOCAL_ONLY)?;
        load(&path, folder).map(Some)
    })
    .await
}

/// List custom skins from configured stable and lazer installations.
///
/// # Errors
/// Reports an unreadable installation registry or an in-progress skin lookup.
/// An inaccessible installation leaves other results available.
#[tauri::command]
pub async fn viewer_installed_skins(window: Window) -> Reply<InstalledSkins> {
    installed::list(window).await
}

/// Optional subset of installed artwork for a shared replay playfield.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayArt {
    /// Standard cursor, center and trail.
    Cursor,
    /// Catcher animation states.
    Catcher,
}

/// Load an installed skin by its path-free choice ID.
///
/// # Errors
/// Rejects unknown or stale identities, missing or changed data and oversized assets.
#[tauri::command]
pub async fn viewer_installed_skin(
    window: Window,
    id: String,
    art: Option<OverlayArt>,
) -> Reply<Files> {
    installed::load_id(window, id, art).await
}

/// Decode one already selected skin sound when the webview codec cannot.
///
/// # Errors
/// Rejects oversized, malformed and unsupported audio. Receives bytes only,
/// so the decoder can't access files on behalf of the webview.
#[tauri::command]
pub async fn viewer_skin_sound(window: Window, encoded: String, gameplay: bool) -> Reply<Response> {
    const ERROR: &str = "This skin sound is damaged, unsupported or exceeds the decoding limit.";
    let limit: usize = if gameplay { 1 << 20 } else { 16 << 20 };
    if encoded.len() > limit.div_ceil(3) * 4 {
        return Err(ERROR);
    }
    // Do not queue large encoded buffers behind the blocking worker pool.
    // Keep a separate lane for short hitsounds during a batch edit.
    static PREVIEWS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    static AUDITIONS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let pool = if gameplay { &PREVIEWS } else { &AUDITIONS };
    let permit = pool
        .try_acquire()
        .map_err(|_| "Skin audio is busy. Try again in a moment.")?;
    blocking(window, move |_, _| {
        let _permit = permit;
        let bytes = STANDARD
            .decode(encoded)
            .ok()
            .filter(|bytes| bytes.len() <= limit)
            .ok_or(ERROR)?;
        verifier_core::skin_sound_wave(bytes, if gameplay { 5. } else { 120. })
            .map(Response::new)
            .ok_or(ERROR)
    })
    .await
}

pub(super) fn load(path: &Path, folder: bool) -> Reply<Files> {
    if folder {
        let root = osu_media::selected_directory(path).map_err(|_| BAD)?;
        load_folder(&root)
    } else if is_archive(path) {
        load_archive(path, None)
    } else {
        Err(BAD)
    }
}

fn is_archive(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("osk"))
}

fn unique<T>(entries: impl Iterator<Item = (String, T)>) -> Reply<BTreeMap<String, T>> {
    let mut into = BTreeMap::new();
    for (key, value) in entries {
        if into.insert(key, value).is_some() {
            return Err("This skin contains duplicate asset names.");
        }
    }
    Ok(into)
}

pub(super) fn load_folder(root: &Path) -> Reply<Files> {
    folder_assets(root, None)
}

fn folder_assets(root: &Path, art: Option<OverlayArt>) -> Reply<Files> {
    let mut directories = vec![(root.to_path_buf(), String::new())];
    let mut entries = Vec::new();
    let mut visited = 0;
    while let Some((directory, prefix)) = directories.pop() {
        if !osu_media::pinned_directory(&directory) {
            return Err(BAD);
        }
        let entries_in_folder = match fs::read_dir(&directory) {
            Ok(files) => files,
            Err(_) if directory != root => continue,
            Err(_) => return Err(BAD),
        };
        for file in entries_in_folder {
            visited += 1;
            if visited > ENTRIES {
                return Err(LARGE);
            }
            let Ok(file) = file else { continue };
            let Ok(kind) = file.file_type() else { continue };
            let filename = file.file_name();
            let Some(name) = filename
                .to_str()
                .and_then(|name| assets::name(&format!("{prefix}{name}")))
            else {
                continue;
            };
            if kind.is_dir() && osu_media::pinned_directory(&file.path()) {
                directories.push((file.path(), format!("{name}/")));
            } else if kind.is_file() {
                entries.push((name, file.path()));
            }
        }
    }
    assets::load(art, unique(entries.into_iter())?, |path, limit| {
        let Some(path) = osu_media::safe_file(root, &path) else {
            return Ok(assets::Asset::Missing);
        };
        assets::read_file(&path, limit)
    })
}

fn archive_prefix(entries: &[(String, usize, u64)]) -> Reply<&str> {
    // Prefer a root configuration or loose legacy sprites. Otherwise locate
    // one wrapper by its configuration/legacy sprites, never by nesting depth
    // of unrelated art or other files.
    let recognized: Vec<_> = entries
        .iter()
        .filter_map(|(name, _, _)| {
            let (dir, file) = name.rsplit_once('/').unwrap_or(("", name));
            (assets::config(file).is_some() || assets::gameplay(file).is_some()).then_some(dir)
        })
        .collect();
    if recognized.contains(&"") {
        return Ok("");
    }
    let prefix = recognized
        .iter()
        .min_by_key(|path| path.len())
        .copied()
        .unwrap_or_default();
    if recognized.iter().all(|path| {
        *path == prefix
            || path
                .strip_prefix(prefix)
                .is_some_and(|suffix| suffix.starts_with('/'))
    }) {
        Ok(prefix)
    } else {
        Err("Choose a single skin folder or a skin archive with one main directory.")
    }
}

fn load_archive(path: &Path, art: Option<OverlayArt>) -> Reply<Files> {
    let mut zip = archive::open(path, 256 << 20, ENTRIES)?;
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|_| BAD)?;
        if entry.is_file()
            && let Some(name) = assets::name(entry.name())
        {
            entries.push((name, i, entry.compressed_size()));
        }
    }
    let prefix = archive_prefix(&entries)?;
    let selected = unique(entries.iter().filter_map(|(name, i, size)| {
        let relative = if prefix.is_empty() {
            name
        } else {
            name.strip_prefix(prefix)?.strip_prefix('/')?
        };
        Some((relative.to_owned(), (*i, *size)))
    }))?;
    let mut compressed = 0u64;
    assets::load(art, selected, |(i, size), limit| {
        if zip.by_index_raw(i).map_err(|_| BAD)?.size() > limit as u64 {
            return Ok(assets::Asset::Oversized);
        }
        compressed = compressed
            .checked_add(size)
            .filter(|n| *n <= MAX as u64 * 2)
            .ok_or(LARGE)?;
        archive::read(&mut zip, i, limit).map(assets::Asset::Bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn main_skin_wins_and_ambiguous_assets_are_rejected() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.osk");
        for (names, expected) in [
            (vec!["skin.ini", "alternative/skin.ini"], true),
            (vec!["only/skin.ini", "only/Sub/custom.png"], true),
            (vec!["Skin.ini", "skin.ini"], false),
            (vec!["one/skin.ini", "two/skin.ini"], false),
        ] {
            let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
            for (i, name) in names.into_iter().enumerate() {
                zip.start_file(name, zip::write::SimpleFileOptions::default())?;
                zip.write_all(format!("Name: {i}").as_bytes())?;
            }
            drop(zip.finish()?);
            let result = load(&path, false);
            if expected {
                assert_eq!(result?["skin.ini"], "TmFtZTogMA==");
            } else {
                assert!(result.is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn accepts_lazer_layout_only_and_skips_unrelated_files()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("Playfield.json"), b"{}")?;
        fs::write(dir.path().join("private.txt"), b"ignore me")?;
        let assets = load(dir.path(), true)?;
        assert_eq!(assets.len(), 1);
        assert!(assets.contains_key("playfield.json"));
        Ok(())
    }
}
