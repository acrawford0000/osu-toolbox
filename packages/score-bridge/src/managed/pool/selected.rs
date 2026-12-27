//! Match user-selected archives by online difficulty ID. Never extract their names to disk.
use super::{Request, WRITE};
use crate::managed::archive;
use score_engine::mapsets::Asset;
use std::{
    collections::HashMap,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};
use tauri_plugin_dialog::DialogExt;

const BAD: &str = "Choose valid .osz files with map difficulties at the archive root.";
const LARGE: &str = "Choose up to 32 mapsets, each up to 128 MiB of expanded map resources.";

pub(super) struct Picked {
    pub(super) hashes: Vec<String>,
    files: HashMap<u32, std::fs::File>,
}
impl Picked {
    pub(super) fn load(&self, id: u32) -> Result<Vec<u8>, String> {
        let mut file = self.files.get(&id).ok_or(BAD)?;
        let mut bytes = Vec::new();
        const LIMIT: u64 = 65 << 20;
        if file.metadata().map_err(|_| BAD)?.len() > LIMIT {
            return Err(LARGE.into());
        }
        file.rewind().map_err(|_| BAD)?;
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD)?;
        if bytes.len() as u64 > LIMIT {
            return Err(LARGE.into());
        }
        Ok(bytes)
    }
}
fn contents(path: &Path) -> Result<Vec<Asset>, String> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("osz"))
    {
        return Err(BAD.into());
    }
    let mut zip = archive::open(path, 300 << 20, 8192)?;
    let mut budget = 128usize << 20;
    let mut files = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|_| BAD)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let size = entry.size();
        drop(entry);
        let ext = name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "osu"
                | "mp3"
                | "wav"
                | "ogg"
                | "m4a"
                | "flac"
                | "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "gif"
                | "bmp"
        ) {
            continue;
        }
        let size_usize = usize::try_from(size).map_err(|_| LARGE)?;
        budget = budget.checked_sub(size_usize).ok_or(LARGE)?;
        let bytes = archive::read(&mut zip, i, size_usize)?;
        if bytes.len() != size_usize {
            return Err(BAD.into());
        }
        files.push(Asset {
            name,
            size,
            bytes: Some(bytes.into()),
            hash: None,
        });
    }
    Ok(files)
}
pub(super) fn collect(request: &Request, paths: &[PathBuf]) -> Result<Picked, String> {
    if !(1..=32).contains(&paths.len()) {
        return Err(LARGE.into());
    }
    let mut files = HashMap::new();
    let mut found = HashMap::new();
    for path in paths {
        let assets = contents(path)?;
        for asset in &assets {
            if !asset.name.to_ascii_lowercase().ends_with(".osu") {
                continue;
            }
            let Some(data) = asset.bytes.as_deref() else {
                continue;
            };
            let Ok(meta) = osu_media::parse(data) else {
                continue;
            };
            let Some(id) = meta.beatmap_id else {
                continue;
            };
            let Some(slot) = request.slots.iter().find(|s| s.beatmap_id == id) else {
                continue;
            };
            if slot
                .revision
                .as_ref()
                .is_some_and(|hash| hash != &meta.hash)
            {
                continue;
            }
            if let Some(hash) = found.get(&id) {
                if hash != &meta.hash {
                    return Err(format!(
                        "{} has multiple revisions. Choose only one.",
                        slot.slot
                    ));
                }
                continue;
            }
            let bytes =
                score_engine::tournament::selected_osz(&assets, id, &meta.hash).map_err(|_| {
                    format!(
                        "{} needs a valid chart and audio with safe asset paths.",
                        slot.slot
                    )
                })?;
            let mut file = tempfile::tempfile().map_err(|_| WRITE)?;
            file.write_all(&bytes).map_err(|_| WRITE)?;
            files.insert(id, file);
            found.insert(id, meta.hash);
        }
    }
    let hashes = request
        .slots
        .iter()
        .map(|slot| {
            found
                .get(&slot.beatmap_id)
                .filter(|hash| {
                    slot.revision
                        .as_ref()
                        .is_none_or(|expected| expected == *hash)
                })
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "{} · No matching revision for #{}. Choose all required mapsets.",
                        slot.slot, slot.beatmap_id
                    )
                })
        })
        .collect::<Result<_, _>>()?;
    Ok(Picked { hashes, files })
}

pub(super) fn pick(window: &tauri::Window, request: &Request) -> Result<Option<Picked>, String> {
    let Some(picks) = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("Choose all mapsets for this round")
        .add_filter("osu! mapsets", &["osz"])
        .blocking_pick_files()
    else {
        return Ok(None);
    };
    let paths = picks
        .into_iter()
        .map(|p| p.into_path().map_err(|_| BAD))
        .collect::<Result<Vec<_>, _>>()?;
    collect(request, &paths).map(Some)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_temporary_archive_is_rejected() -> std::io::Result<()> {
        let file = tempfile::tempfile()?;
        file.set_len((65 << 20) + 1)?;
        let picked = Picked {
            hashes: vec![],
            files: HashMap::from([(9, file)]),
        };
        assert_eq!(picked.load(9), Err(LARGE.to_string()));
        Ok(())
    }
}
