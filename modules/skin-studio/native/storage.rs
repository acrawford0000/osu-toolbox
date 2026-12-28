//! Two alternating recovery generations and one independently confirmed save.
//! Slot names are generated here, never taken from skin data or the UI.
use super::{
    Draft, Files,
    files::{self, Result},
};
use score_engine::archive::{Archive, open};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use zip::{ZipWriter, write::SimpleFileOptions};

const LIMIT: usize = 32;
const BAD: &str = "Studio storage is unavailable or damaged. Keep the app open and export a copy.";
const STALE: &str = "Another Studio session changed this copy. Duplicate it before closing.";
const BUSY: &str = "Studio storage is busy. Retry recovery.";
const FULL: &str = "All 32 local slots are in use. Export this working copy before closing.";

#[derive(Default)]
pub(super) struct Record {
    slot: Option<usize>,
    pub(super) revision: u64,
    pub(super) saved: u64,
    pub(super) stamp: String,
    pub(super) dirty: bool,
    pub(super) damaged: bool,
    pub(super) viewing_saved: bool,
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u8,
    generation: u64,
    name: String,
    favorite: bool,
    lazer: bool,
    selected: String,
    stamp: String,
}

fn directory(root: &Path, create: bool) -> Result<PathBuf> {
    if !osu_media::pinned_directory(root) {
        return Err(BAD);
    }
    let dir = root.join("skin-studio-v1");
    if create && !dir.try_exists().map_err(|_| BAD)? {
        fs::create_dir(&dir).map_err(|_| BAD)?;
    }
    if !osu_media::pinned_directory(&dir) {
        return Err(BAD);
    }
    Ok(dir)
}

fn lock(dir: &Path) -> Result<File> {
    let path = dir.join("writer.lock");
    if !path.try_exists().map_err(|_| BAD)? {
        File::create_new(&path).map_err(|_| BUSY)?;
    }
    let file = osu_media::open_file(&path).map_err(|_| BAD)?;
    file.try_lock().map_err(|_| BUSY)?;
    Ok(file)
}

fn entry(dir: &Path, slot: usize, kind: &str) -> PathBuf {
    dir.join(format!("draft-{slot:02}-{kind}.zip"))
}

fn header(archive: &Archive) -> Result<Header> {
    let h: Header = serde_json::from_slice(archive.comment()).map_err(|_| BAD)?;
    if h.version != 1
        || h.generation == 0
        || h.name.len() > 1024
        || h.selected.len() > 1024
        || h.stamp.len() > 64
        || h.name.chars().chain(h.stamp.chars()).any(char::is_control)
    {
        return Err(BAD);
    }
    Ok(h)
}

fn read(path: &Path) -> Result<Option<(Header, Archive)>> {
    if !path.try_exists().map_err(|_| BAD)? {
        return Ok(None);
    }
    let file = osu_media::open_file(path).map_err(|_| BAD)?;
    let archive = open(file, 144 << 20, 4096)?;
    Ok(Some((header(&archive)?, archive)))
}

fn current(dir: &Path, slot: usize) -> Result<(Option<Header>, Option<Header>)> {
    let mut latest = None;
    for kind in ["a", "b"] {
        if let Some((h, _)) = read(&entry(dir, slot, kind))?
            && latest
                .as_ref()
                .is_none_or(|old: &Header| old.generation < h.generation)
        {
            latest = Some(h);
        }
    }
    let saved = read(&entry(dir, slot, "saved"))?.map(|(h, _)| h);
    Ok((latest, saved))
}

pub(super) fn catalog(root: &Path) -> Result<(Vec<Draft>, bool)> {
    if !osu_media::pinned_directory(root) {
        return Err(BAD);
    }
    if !root.join("skin-studio-v1").try_exists().map_err(|_| BAD)? {
        return Ok((vec![], false));
    }
    let dir = directory(root, false)?;
    let mut drafts = vec![];
    let mut skipped = false;
    for slot in 0..LIMIT {
        match current(&dir, slot) {
            Ok((Some(h), saved)) => drafts.push(Draft {
                name: h.name,
                favorite: h.favorite,
                lazer: h.lazer,
                selected: h.selected,
                record: Record {
                    slot: Some(slot),
                    revision: h.generation,
                    saved: saved.as_ref().map_or(0, |s| s.generation),
                    stamp: saved.map(|s| s.stamp).unwrap_or_default(),
                    dirty: false,
                    damaged: false,
                    viewing_saved: false,
                },
                ..Draft::default()
            }),
            Ok((None, None)) => {}
            _ => {
                skipped = true;
                // A broken alternate or saved file must not hide a readable working copy.
                // Never rotate over a damaged slot. Duplicate to continue editing safely.
                let fallback = ["a", "b", "saved"]
                    .into_iter()
                    .filter_map(|k| {
                        let (h, _) = read(&entry(&dir, slot, k)).ok()??;
                        (k == "saved" || side(h.generation) == k).then_some((k, h))
                    })
                    .max_by_key(|(k, h)| (*k != "saved", h.generation));
                if let Some((kind, h)) = fallback {
                    drafts.push(Draft {
                        name: h.name,
                        favorite: h.favorite,
                        lazer: h.lazer,
                        selected: h.selected,
                        record: Record {
                            slot: Some(slot),
                            revision: if kind == "saved" { 0 } else { h.generation },
                            saved: read(&entry(&dir, slot, "saved"))
                                .ok()
                                .flatten()
                                .map_or(0, |(saved, _)| saved.generation),
                            damaged: true,
                            ..Record::default()
                        },
                        ..Draft::default()
                    });
                }
            }
        }
    }
    Ok((drafts, skipped))
}

fn side(n: u64) -> &'static str {
    if n % 2 == 1 { "a" } else { "b" }
}

pub(super) fn restore(root: &Path, r: &Record, previous: bool, saved: bool) -> Result<Files> {
    let dir = directory(root, false)?;
    let slot = r.slot.ok_or(BAD)?;
    let n = if saved {
        r.saved
    } else {
        r.revision.saturating_sub(u64::from(previous))
    };
    let path = entry(&dir, slot, if saved { "saved" } else { side(n) });
    let (h, archive) = read(&path)?.ok_or(BAD)?;
    if n == 0 || h.generation != n {
        return Err(STALE);
    }
    files::unpack(archive)
}

/// Catalog reads only ZIP headers. Consume each member through EOF here so
/// CRC failures are handled before any content is offered for editing.
pub(super) fn hydrate(root: &Path, d: &mut Draft) -> Result<()> {
    let r = &mut d.record;
    if r.revision > 0 {
        match restore(root, r, false, false) {
            Ok(files) => {
                d.files = files;
                return Ok(());
            }
            Err(STALE) => return Err(STALE),
            Err(_) => {}
        }
    }
    // Keep the original slot immutable even when only one member failed.
    r.damaged = true;
    if r.revision > 1
        && let Ok(files) = restore(root, r, true, false)
    {
        r.revision -= 1;
        d.files = files;
        return Ok(());
    }
    if r.saved > 0
        && let Ok(files) = restore(root, r, false, true)
    {
        r.revision = 0;
        r.viewing_saved = true;
        d.files = files;
        return Ok(());
    }
    Err("No readable recovery or saved edits were found. The damaged files were left untouched.")
}

pub(super) fn store(root: &Path, d: &mut Draft, save: bool) -> Result<()> {
    if d.record.damaged {
        return Err("Damaged recovery history. Duplicate this copy to continue.");
    }
    files::check(&d.files)?;
    let dir = directory(root, true)?;
    let _lock = lock(&dir)?;
    let r = &mut d.record;
    let slot = match r.slot {
        Some(id) => id,
        None => (0..LIMIT)
            .find(|i| {
                ["a", "b", "saved"]
                    .iter()
                    .all(|k| !entry(&dir, *i, k).try_exists().unwrap_or(true))
            })
            .ok_or(FULL)?,
    };
    let (latest, saved) = current(&dir, slot)?;
    if latest.map_or(0, |h| h.generation) != r.revision
        || saved.map_or(0, |h| h.generation) != r.saved
    {
        return Err(STALE);
    }
    let generation = (if save { r.saved } else { r.revision })
        .checked_add(1)
        .ok_or(BAD)?;
    let path = entry(&dir, slot, if save { "saved" } else { side(generation) });
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let h = Header {
        version: 1,
        generation,
        name: d.name.clone(),
        favorite: d.favorite,
        lazer: d.lazer,
        selected: d.selected.clone(),
        stamp: stamp.clone(),
    };
    let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|_| BAD)?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    zip.set_comment(serde_json::to_string(&h).map_err(|_| BAD)?);
    for (key, data) in &d.files {
        zip.start_file(
            key.as_str(),
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(|_| BAD)?;
        zip.write_all(data).map_err(|_| BAD)?;
    }
    zip.finish().map_err(|_| BAD)?.sync_all().map_err(|_| BAD)?;
    header(&open(
        temp.as_file().try_clone().map_err(|_| BAD)?,
        144 << 20,
        4096,
    )?)?;
    if directory(root, false)? != dir {
        return Err(BAD);
    }
    if generation <= if save { 1 } else { 2 } {
        temp.persist_noclobber(path).map_err(|_| BAD)?;
    } else {
        temp.persist(path).map_err(|_| BAD)?;
    }
    r.slot = Some(slot);
    if save {
        r.saved = generation;
        r.stamp = stamp;
    } else {
        r.revision = generation;
        r.dirty = false;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn change(d: &mut Draft, value: u8) {
        d.files.insert("skin.ini".into(), vec![value].into());
    }
    #[test]
    fn recovery_survives_restart_and_preserves_manual_save() -> Result<()> {
        let temp = tempfile::tempdir().expect("sandbox");
        let root = &osu_media::selected_directory(temp.path()).expect("pinned");
        let mut d = Draft {
            name: "Test".into(),
            lazer: true,
            ..Draft::default()
        };
        change(&mut d, 1);
        store(root, &mut d, false)?;
        store(root, &mut d, true)?;
        let mut stale = catalog(root)?.0.remove(0);
        change(&mut d, 2);
        store(root, &mut d, false)?;
        change(&mut d, 3);
        store(root, &mut d, false)?;
        let (loaded, skipped) = catalog(root)?;
        assert!(!skipped);
        assert!(loaded[0].files.is_empty());
        let r = &loaded[0].record;
        assert_eq!(restore(root, r, false, false)?["skin.ini"].as_ref(), &[3]);
        assert_eq!(restore(root, r, true, false)?["skin.ini"].as_ref(), &[2]);
        assert_eq!(restore(root, r, false, true)?["skin.ini"].as_ref(), &[1]);
        change(&mut stale, 4);
        assert_eq!(store(root, &mut stale, false), Err(STALE));
        assert_eq!(store(root, &mut stale, true), Err(STALE));
        fs::write(entry(&directory(root, false)?, 0, "a"), b"broken").expect("corrupt fixture");
        let (mut recovered, warn) = catalog(root)?;
        assert!(warn);
        assert_eq!(
            restore(root, &recovered[0].record, false, false)?["skin.ini"].as_ref(),
            &[2]
        );
        assert!(store(root, &mut recovered[0], false).is_err());
        Ok(())
    }

    fn flip_member(path: &Path) -> Result<()> {
        let offset = {
            let (_, mut archive) = read(path)?.ok_or(BAD)?;
            let member = archive.by_index(0).map_err(|_| BAD)?;
            member.data_start() as usize
        };
        let mut bytes = fs::read(path).expect("test archive");
        bytes[offset] ^= 1;
        fs::write(path, bytes).expect("flip payload only");
        Ok(())
    }

    #[test]
    fn lazy_open_checks_crc_and_protects_previous_and_saved() -> Result<()> {
        let temp = tempfile::tempdir().expect("sandbox");
        let root = &osu_media::selected_directory(temp.path()).expect("pinned");
        let mut d = Draft::default();
        change(&mut d, 1);
        store(root, &mut d, false)?;
        store(root, &mut d, true)?;
        change(&mut d, 2);
        store(root, &mut d, false)?;
        change(&mut d, 3);
        store(root, &mut d, false)?;
        let dir = directory(root, false)?;
        for (kind, expected) in [("a", 2u8), ("b", 1u8)] {
            flip_member(&entry(&dir, 0, kind))?;
            let (mut drafts, skipped) = catalog(root)?;
            assert!(!skipped, "ZIP metadata should still be intact");
            let copy = &mut drafts[0];
            assert!(copy.files.is_empty());
            hydrate(root, copy)?;
            assert!(copy.record.damaged);
            assert_eq!(copy.record.viewing_saved, expected == 1);
            assert_eq!(copy.files["skin.ini"].as_ref(), &[expected]);
            assert_eq!(
                restore(root, &copy.record, false, true)?["skin.ini"].as_ref(),
                &[1]
            );
            assert!(store(root, copy, false).is_err());
            assert!(store(root, copy, true).is_err());
            use super::super::{Request, Studio};
            let mut studio = Studio {
                root: Some(root.to_owned()),
                drafts,
                ..Studio::default()
            };
            let request = |action: &str| Request {
                action: action.into(),
                argument: String::new(),
                text: "edit".into(),
                filter: String::new(),
                lazer: false,
            };
            assert!(studio.run(request("Apply")).is_err());
            let duplicated = studio.run(request("Duplicate"))?.ok_or(BAD)?;
            assert!(!duplicated.damaged && !studio.unrecovered());
            assert_eq!(
                studio.drafts[studio.active].files["skin.ini"].as_ref(),
                &[expected]
            );
        }
        flip_member(&entry(&dir, 0, "saved"))?;
        let mut all_bad = catalog(root)?.0.remove(0);
        assert!(hydrate(root, &mut all_bad).is_err());
        assert!(all_bad.files.is_empty());
        Ok(())
    }

    #[test]
    fn full_storage_leaves_inactive_draft_unrecovered() -> Result<()> {
        use super::super::{Request, Studio};
        let temp = tempfile::tempdir().expect("sandbox");
        let root = osu_media::selected_directory(temp.path()).expect("pinned");
        let mut initial = Draft::default();
        change(&mut initial, 1);
        store(&root, &mut initial, false)?;
        let dir = directory(&root, false)?;
        for slot in 1..LIMIT {
            File::create_new(entry(&dir, slot, "a")).expect("occupied test slot");
        }
        let mut studio = Studio {
            root: Some(root),
            drafts: vec![initial],
            ..Studio::default()
        };
        let request = |action: &str| Request {
            action: action.into(),
            argument: "0".into(),
            text: String::new(),
            filter: String::new(),
            lazer: false,
        };
        assert!(!studio.unrecovered());
        assert_eq!(studio.run(request("New skin"))?.ok_or(BAD)?.message, FULL);
        assert!(studio.unrecovered());
        studio.run(request("Open"))?;
        assert_eq!(studio.active, 0);
        assert!(studio.unrecovered());
        Ok(())
    }
}
