//! Package only a pinned difficulty and media explicitly referenced by that file.
use super::CHANGED;
use crate::{Error, downloads, mapsets::Asset};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const AUDIO: &str = "The selected difficulty needs its original local audio.";
const SAMPLE: &str = "A custom sample referenced by this difficulty is missing.";
const UNREADABLE: &str =
    "A referenced media file is empty, unreadable or exceeds the local media limit.";
const LIMIT: &str = "The difficulty exceeds the export limits.";
const UNSAFE: &str = "The selected difficulty has an unsafe or ambiguous filename.";

fn filename(input: &str) -> Result<String, Error> {
    downloads::asset(input).map_err(|_| Error::Operation(UNSAFE.into()))?;
    let name = osu_media::relative_asset(input)
        .and_then(|path| path.into_os_string().into_string().ok())
        .ok_or_else(|| Error::Operation(UNSAFE.into()))?
        .replace('\\', "/");
    if name.len() > 1024 || name.split('/').count() > 13 || name.contains('"') {
        return Err(Error::Operation(UNSAFE.into()));
    }
    Ok(name)
}

fn audio_file(name: &str) -> bool {
    matches!(
        name.rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .as_deref(),
        Some("mp3" | "ogg" | "wav" | "flac" | "m4a")
    )
}

fn media(name: &str) -> bool {
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    audio_file(name)
        || matches!(
            extension.to_ascii_lowercase().as_str(),
            "jpg"
                | "jpeg"
                | "png"
                | "gif"
                | "webp"
                | "bmp"
                | "mp4"
                | "avi"
                | "webm"
                | "mkv"
                | "mov"
                | "flv"
        )
}

pub(super) fn audio_name(path: &Path) -> Result<String, Error> {
    let name = filename(
        path.to_str()
            .ok_or_else(|| Error::Operation(AUDIO.into()))?,
    )?;
    if !audio_file(&name) {
        return Err(Error::Operation(AUDIO.into()));
    }
    Ok(name)
}

fn referenced(chart: &[u8]) -> Result<BTreeSet<String>, Error> {
    let mut files = BTreeSet::new();
    let mut remaining = 256 << 10;
    downloads::visit_references(chart, |name| {
        let name = filename(name).map_err(|_| UNSAFE)?;
        if media(&name) && !files.contains(&name) {
            remaining = usize::checked_sub(remaining, name.len()).ok_or(LIMIT)?;
            if files.len() >= 1024 {
                return Err(LIMIT.into());
            }
            files.insert(name);
        }
        Ok(())
    })?;
    Ok(files)
}

struct Chart {
    map: String,
    audio: String,
    set: Option<u32>,
}

fn chart(files: &[Asset], id: u32, revision: &str) -> Result<Chart, Error> {
    for file in files {
        let Some(bytes) = file.bytes.as_deref() else {
            continue;
        };
        if !file.name.to_ascii_lowercase().ends_with(".osu")
            || !crate::lazer::matches_map(bytes, "", revision)
        {
            continue;
        }
        let meta = osu_media::parse(bytes).map_err(|_| Error::Operation(CHANGED.into()))?;
        if meta.beatmap_id != Some(id) || meta.hash != revision {
            return Err(Error::Operation(CHANGED.into()));
        }
        let name = filename(&file.name)?;
        if name.contains('/') {
            return Err(Error::Operation(UNSAFE.into()));
        }
        let audio = meta
            .audio
            .as_deref()
            .ok_or_else(|| Error::Operation(AUDIO.into()))?;
        return Ok(Chart {
            map: name,
            audio: audio_name(audio)?,
            set: meta.set_id,
        });
    }
    Err(Error::Operation(CHANGED.into()))
}

pub(super) struct Selection<'a> {
    pub set: Option<u32>,
    pub members: Vec<(String, &'a [u8])>,
}

pub(super) fn select<'a>(
    files: &'a [Asset],
    id: u32,
    revision: &str,
) -> Result<Selection<'a>, Error> {
    let revision = crate::catalog::query::revision(revision)?;
    if id == 0 || files.is_empty() || files.len() > 8192 {
        return Err(Error::Operation(CHANGED.into()));
    }
    let mut index = BTreeMap::new();
    let mut input = 128usize << 20;
    for file in files {
        let data = file.bytes.as_deref().unwrap_or_default();
        input = input
            .checked_sub(data.len())
            .ok_or_else(|| Error::Operation(LIMIT.into()))?;
        if file.name.len() > 1024
            || (file.name.to_ascii_lowercase().ends_with(".osu")
                && data.len() > osu_media::MAX_MAP_BYTES)
        {
            return Err(Error::Operation(LIMIT.into()));
        }
        let key = file.name.replace('\\', "/").to_lowercase();
        if index.insert(key, file).is_some() {
            return Err(Error::Operation(UNSAFE.into()));
        }
    }
    let Chart { map, audio, set } = chart(files, id, &revision)?;
    let read = |name: &str| {
        index.get(&name.to_lowercase()).and_then(|asset| {
            asset
                .bytes
                .as_deref()
                .filter(|data| data.len() as u64 == asset.size)
        })
    };
    let bytes = read(&map).ok_or_else(|| Error::Operation(CHANGED.into()))?;
    let song = read(&audio)
        .filter(|data| crate::is_track(data))
        .ok_or_else(|| Error::Operation(AUDIO.into()))?;
    let mut members = vec![(map, bytes), (audio.clone(), song)];
    let mut known = BTreeSet::from([audio.to_lowercase()]);
    let mut remaining = (64usize << 20)
        .checked_sub(bytes.len() + song.len())
        .ok_or_else(|| Error::Operation(LIMIT.into()))?;
    for name in referenced(bytes)? {
        let key = name.to_lowercase();
        if !known.insert(key.clone()) {
            continue;
        }
        let Some(file) = index.get(&key) else {
            // Optional art and video may already be stripped from a local set.
            // Explicit custom samples have no equivalent automatic fallback.
            if audio_file(&name) {
                return Err(Error::Operation(SAMPLE.into()));
            }
            continue;
        };
        let data = file
            .bytes
            .as_deref()
            .filter(|data| !data.is_empty() && data.len() as u64 == file.size)
            .ok_or_else(|| Error::Operation(UNREADABLE.into()))?;
        remaining = remaining
            .checked_sub(data.len())
            .ok_or_else(|| Error::Operation(LIMIT.into()))?;
        members.push((name, data));
    }
    Ok(Selection { set, members })
}
