//! Tournament exports use fresh operator-selected destinations outside every game.
pub mod host;
mod selected;
use super::{STORAGE, export_folder, folder, media_library, shared_home};
use score_engine::{
    FolderRegistry, Profile, ReplayDestination,
    tournament::{PoolMap, PoolSets, PoolStatus, collection_db},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};
use tauri::{Manager, Window};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const REFRESH: &str = "Refresh the beatmap library, then check this installation again.";
const WRITE: &str =
    "Export failed. Check free space and choose a writable folder outside the games.";
const CHANGED: &str = "A selected difficulty changed or is missing. Recheck the installation.";
const MAX: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Slot {
    slot: String,
    beatmap_id: u32,
    revision: Option<String>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Zip,
    Files,
    Charts,
    Collection,
    Toolbox,
    Host {
        acronym: String,
        size: u8,
        skin: bool,
        ipc: bool,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Validated client choices for one export.
pub struct Request {
    name: String,
    source: String,
    slots: Vec<Slot>,
    action: Action,
}

#[derive(Serialize)]
/// Folder or file name with the number of exported slots and distinct maps.
pub struct Receipt {
    output: String,
    unique: usize,
    slots: usize,
}

fn validate(request: &Request) -> Result<(), String> {
    let mut labels = HashSet::new();
    if request.name.trim().is_empty()
        || request.name.chars().count() > 64
        || request.name.chars().any(char::is_control)
        || request.source.len() > 160
        || !(1..=32).contains(&request.slots.len())
        || request.slots.iter().any(|s| {
            s.beatmap_id == 0
                || s.slot.is_empty()
                || s.slot.len() > 12
                || !s
                    .slot
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                || !labels.insert(&s.slot)
                || s.revision
                    .as_ref()
                    .is_some_and(|r| r.len() != 32 || !r.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    {
        return Err("Check the round name, distinct slots and difficulty IDs.".into());
    }
    Ok(())
}

/// Resolve the name, mode and exact revision without an installed library.
///
/// # Errors
/// Requires an explicit positive ID and a public difficulty from the official site.
#[tauri::command]
pub async fn tournament_details(window: Window, beatmap_id: u32) -> Result<PoolMap, String> {
    if window.label() != "main" || beatmap_id == 0 {
        return Err("Enter a positive difficulty ID.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = score_engine::pool_chart(beatmap_id)?;
        let meta = osu_media::parse(&bytes).map_err(|_| CHANGED)?;
        Ok(PoolMap {
            beatmap_id,
            status: PoolStatus::MissingAudio,
            title: meta.title,
            artist: meta.artist,
            difficulty: meta.difficulty,
            ruleset_id: meta.mode,
            revision: meta.hash,
        })
    })
    .await
    .map_err(|_| "Could not finish looking up the difficulty.")?
}

/// Return a bounded check of just the chosen installation.
///
/// # Errors
/// Returns a path-free error for unknown sources or missing catalog data.
#[tauri::command]
pub async fn tournament_check(
    window: Window,
    source: String,
    ids: Vec<u32>,
) -> Result<Vec<PoolMap>, String> {
    if window.label() != "main"
        || source.len() > 160
        || ids.is_empty()
        || ids.len() > 32
        || ids.contains(&0)
    {
        return Err("Choose an installation and 1–32 difficulties.".into());
    }
    media_library(window, move |p, _, _| {
        p.tournament_maps(&source, &ids).map_err(|_| REFRESH)
    })
    .await
    .map_err(str::to_owned)
}

fn local(profile: &Profile, req: &Request) -> Result<Vec<String>, String> {
    let ids: Vec<_> = req.slots.iter().map(|s| s.beatmap_id).collect();
    let maps = profile
        .tournament_maps(&req.source, &ids)
        .map_err(|_| REFRESH)?;
    if maps.len() != ids.len() {
        return Err(CHANGED.into());
    }
    maps.into_iter()
        .zip(&req.slots)
        .map(|(m, s)| {
            if m.beatmap_id != s.beatmap_id
                || s.revision.as_deref() != Some(m.revision.as_str())
                || !(matches!(m.status, PoolStatus::Ready)
                    || (matches!(req.action, Action::Toolbox | Action::Collection)
                        && matches!(m.status, PoolStatus::MissingAudio)))
            {
                return Err(CHANGED.into());
            }
            Ok(m.revision)
        })
        .collect()
}

fn filename(name: &str) -> String {
    let text: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    format!("Pool-{text}")
}
fn manifest(req: &Request, hashes: &[String]) -> String {
    let mut out = "Slot,Beatmap,Revision,Link\r\n".to_string();
    for (slot, hash) in req.slots.iter().zip(hashes) {
        use std::fmt::Write as _;
        let id = slot.beatmap_id;
        let _ = write!(
            out,
            "{},{id},{hash},https://osu.ppy.sh/beatmaps/{id}\r\n",
            slot.slot
        );
    }
    out
}
fn unique(hashes: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    hashes.iter().filter(|h| seen.insert(*h)).cloned().collect()
}

fn archive_file<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    mut data: impl Read,
) -> Result<(), String> {
    zip.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )
    .map_err(|_| WRITE)?;
    std::io::copy(&mut data, zip).map_err(|_| WRITE)?;
    Ok(())
}

fn write_pool(
    req: &Request,
    mut hashes: Vec<String>,
    sets: PoolSets,
    mut load_chart: impl FnMut(&Slot) -> Result<Vec<u8>, String>,
    mut put: impl FnMut(&str, &mut dyn Read) -> Result<(), String>,
) -> Result<usize, String> {
    let charts = matches!(req.action, Action::Charts);
    let mut written = HashMap::<u32, String>::new();
    let mut total = 0u64;
    for (i, slot) in req.slots.iter().enumerate() {
        let id = slot.beatmap_id;
        if let Some(hash) = written.get(&id) {
            if slot.revision.as_ref().is_some_and(|r| r != hash) {
                return Err(CHANGED.into());
            }
            if charts {
                hashes.push(hash.clone());
            }
            continue;
        }
        let hash = if charts {
            let bytes = load_chart(slot)?;
            total = total.saturating_add(bytes.len() as u64);
            if total > MAX {
                return Err("The pool exceeds 2 GiB. Split it into smaller rounds.".into());
            }
            let hash = osu_media::parse(&bytes).map_err(|_| CHANGED)?.hash;
            if slot.revision.as_ref().is_some_and(|r| r != &hash) {
                return Err(format!(
                    "{} has a different online revision. Check the slot before retrying.",
                    slot.slot
                ));
            }
            put(&format!("Charts/{id}.osu"), &mut bytes.as_slice())?;
            hashes.push(hash.clone());
            hash
        } else {
            hashes.get(i).ok_or(CHANGED)?.clone()
        };
        written.insert(id, hash);
    }
    for (name, mut file) in sets.finish().map_err(|_| WRITE)? {
        put(&name, &mut file)?;
    }
    if matches!(req.action, Action::Zip | Action::Files) {
        put("Read me.txt", &mut concat!(
            "Extract the ZIP. Mappool.csv lists every slot and its exact difficulty.\r\n",
            "Each .osz under Songs has only the selected difficulties for one set.\r\n",
            "Open only missing sets. In lazer a partial set can replace an existing full set.\r\n",
            "For existing sets use the links to update them or import the collection separately.\r\n",
            "Never overwrite an existing collection.db. Merge it using a collection manager.\r\n"
        ).as_bytes())?;
    }
    put("Mappool.csv", &mut manifest(req, &hashes).as_bytes())?;
    put(
        "collection.db",
        &mut collection_db(&req.name, &unique(&hashes))
            .map_err(|_| WRITE)?
            .as_slice(),
    )?;
    Ok(written.len())
}

struct Staging<'a> {
    root: &'a Path,
    folders: [same_file::Handle; 2],
}
impl<'a> Staging<'a> {
    fn new(root: &'a Path) -> Result<Self, String> {
        let pin = |path: &Path| {
            if !osu_media::pinned_directory(path) {
                return Err(WRITE.to_owned());
            }
            same_file::Handle::from_path(path).map_err(|_| WRITE.to_owned())
        };
        Ok(Self {
            root,
            folders: [pin(root)?, pin(&root.join("Songs"))?],
        })
    }
    fn check(&self) -> Result<(), String> {
        if self.folders != Self::new(self.root)?.folders {
            return Err(WRITE.into());
        }
        Ok(())
    }
    fn write(&self, name: &str, mut bytes: &[u8]) -> Result<(), String> {
        self.copy(name, &mut bytes)
    }
    fn copy(&self, name: &str, source: &mut dyn Read) -> Result<(), String> {
        self.check()?;
        let mut out = fs::File::create_new(self.root.join(name)).map_err(|_| WRITE)?;
        std::io::copy(source, &mut out).map_err(|_| WRITE)?;
        Ok(())
    }
}

fn publish(
    profile: &Profile,
    window: &Window,
    request: &Request,
    folder: &Path,
    hashes: Vec<String>,
) -> Result<Option<Receipt>, String> {
    let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
    let registry = FolderRegistry::open(&shared_home(&home)).map_err(|_| STORAGE)?;
    let path = export_folder(profile, folder)?;
    let grant = ReplayDestination::select(&registry, &path)?;
    let (hashes, sets) = if matches!(request.action, Action::Files) {
        let Some(inputs) = selected::pick(window, request)? else {
            return Ok(None);
        };
        (inputs.hashes, inputs.sets)
    } else {
        let mut sets = PoolSets::default();
        if matches!(request.action, Action::Zip | Action::Host { .. }) {
            let mut seen = HashSet::new();
            for slot in &request.slots {
                if seen.insert(slot.beatmap_id) {
                    sets.add_installed(
                        profile,
                        &request.source,
                        slot.beatmap_id,
                        slot.revision.as_deref().ok_or(CHANGED)?,
                    )
                    .map_err(|e| format!("{} · {e}", slot.slot))?;
                }
            }
        }
        (hashes, sets)
    };
    grant.check(&registry)?;
    let base = filename(&request.name);
    let mut first = true;
    let load = |s: &Slot| {
        if !first {
            std::thread::sleep(Duration::from_millis(1100));
        }
        first = false;
        score_engine::pool_chart(s.beatmap_id).map_err(|e| format!("{} · {e}", s.slot))
    };
    let slots = request.slots.len();
    if matches!(request.action, Action::Zip | Action::Files | Action::Charts) {
        let suffix = if matches!(request.action, Action::Charts) {
            "-charts"
        } else {
            ""
        };
        let output = format!("{base}{suffix}.zip");
        let target = path.join(&output);
        if target.try_exists().map_err(|_| WRITE)? {
            return Err(
                "A ZIP with that name already exists. Choose a different folder or round name."
                    .into(),
            );
        }
        let mut temporary = tempfile::NamedTempFile::new_in(&path).map_err(|_| WRITE)?;
        let mut zip = ZipWriter::new(temporary.as_file_mut());
        let count = write_pool(request, hashes, sets, load, |name, bytes| {
            archive_file(&mut zip, name, bytes)
        })?;
        zip.finish()
            .map_err(|_| WRITE)?
            .sync_all()
            .map_err(|_| WRITE)?;
        grant.check(&registry)?;
        temporary.persist_noclobber(target).map_err(|_| WRITE)?;
        return Ok(Some(Receipt {
            output,
            unique: count,
            slots,
        }));
    }
    let skin_file = if matches!(request.action, Action::Host { skin: true, .. }) {
        let Some(file) = host::pick_skin(window)? else {
            return Ok(None);
        };
        Some(file)
    } else {
        None
    };
    grant.check(&registry)?;
    let stage = tempfile::Builder::new()
        .prefix(&format!("{base}-"))
        .tempdir_in(&path)
        .map_err(|_| WRITE)?;
    let root = stage.path();
    fs::create_dir(root.join("Songs")).map_err(|_| WRITE)?;
    let pinned = Staging::new(root)?;
    let count = match &request.action {
        Action::Host {
            acronym, size, ipc, ..
        } => {
            pinned.check()?;
            host::prepare(root, acronym, *size, *ipc, skin_file.as_deref())?;
            write_pool(request, hashes, sets, load, |name, bytes| {
                pinned.copy(name, bytes)
            })?
        }
        Action::Collection => {
            let selected = unique(&hashes);
            let bytes = collection_db(&request.name, &selected).map_err(|_| WRITE)?;
            pinned.write("collection.db", &bytes)?;
            pinned.write("Mappool.csv", manifest(request, &hashes).as_bytes())?;
            selected.len()
        }
        _ => return Err(WRITE.into()),
    };
    grant.check(&registry)?;
    pinned.check()?;
    let output = root
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or(WRITE)?
        .to_owned();
    let _ = stage.keep();
    Ok(Some(Receipt {
        output,
        unique: count,
        slots,
    }))
}

/// Export into a new file or folder. No game database is opened for writing.
///
/// # Errors
/// Rejects invalid input, stale revisions, unsafe folders and incomplete packages.
#[tauri::command]
pub async fn tournament_export(
    window: Window,
    request: Request,
) -> Result<Option<Receipt>, String> {
    if window.label() != "main" {
        return Err("Use the main tournament window.".into());
    }
    validate(&request)?;
    media_library(window, move |profile, state, window| {
        let _lock = state
            .picker
            .try_lock()
            .map_err(|_| "Finish the open file operation first.")?;
        let result = (|| {
            let hashes = if matches!(request.action, Action::Charts | Action::Files) {
                Vec::new()
            } else {
                local(profile, &request)?
            };
            if matches!(request.action, Action::Toolbox) {
                let selected = unique(&hashes);
                profile
                    .create_collection_from_hashes(&request.name, &selected)
                    .map_err(|_| "Cannot save this collection. Check the name and library.")?;
                return Ok(Some(Receipt {
                    output: request.name,
                    unique: selected.len(),
                    slots: hashes.len(),
                }));
            }
            let Some(dir) = folder(
                window,
                "Choose an export folder outside your game installations",
            )?
            else {
                return Ok(None);
            };
            publish(profile, window, &request, &dir, hashes)
        })();
        Ok(result)
    })
    .await?
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn request() -> Result<Request, serde_json::Error> {
        serde_json::from_value(
            serde_json::json!({"name":"Finals","action":{"kind":"zip"},"source":"A",
            "slots":[{"slot":"NM1","beatmapId":17},{"slot":"HD1","beatmapId":17},{"slot":"TB1","beatmapId":31}]}),
        )
    }
    #[test]
    fn two_slots_one_archive_and_no_private_paths() -> Result<(), Box<dyn std::error::Error>> {
        let req = request()?;
        validate(&req)?;
        let root = tempfile::tempdir()?;
        let path = root.path().join("pool.osz");
        let mut input = ZipWriter::new(fs::File::create(&path)?);
        for id in [17, 31, 52] {
            let data = format!(
                "osu file format v14\n[General]\nAudioFilename: music.ogg\nMode:0\n[Metadata]\nTitle:Song\nArtist:Composer\nVersion:Map{id}\nBeatmapID:{id}\nBeatmapSetID:4\n[HitObjects]\n64,192,500,1,0,0:0:0:0:\n"
            );
            archive_file(&mut input, &format!("{id}.osu"), data.as_bytes())?;
        }
        archive_file(&mut input, "music.ogg", b"OggS000000000000".as_slice())?;
        archive_file(&mut input, "private.txt", b"test".as_slice())?;
        input.finish()?;
        let chosen = selected::collect(&req, &[path])?;
        let hashes = chosen.hashes.clone();
        let mut zip = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        let total = write_pool(
            &req,
            hashes,
            chosen.sets,
            |_| panic!("local selections never fetch charts"),
            |n, b| archive_file(&mut zip, n, b),
        )?;
        assert_eq!(total, 2);
        let mut result = zip::ZipArchive::new(zip.finish()?)?;
        assert_eq!(result.len(), 4);
        assert!(result.by_name("Read me.txt").is_ok());
        let mut bytes = Vec::new();
        result.by_name("Songs/4.osz")?.read_to_end(&mut bytes)?;
        let nested = zip::ZipArchive::new(Cursor::new(bytes))?;
        let mut entries = nested.file_names().collect::<Vec<_>>();
        entries.sort_unstable();
        assert_eq!(entries, ["17.osu", "31.osu", "music.ogg"]);
        assert!(result.by_name("collection.db")?.size() > 64);
        let mut csv = String::new();
        result.by_name("Mappool.csv")?.read_to_string(&mut csv)?;
        assert_eq!(csv.lines().count(), 4);
        assert!(csv.contains("HD1,17,"));
        Ok(())
    }
    #[test]
    fn staging_never_replaces_an_existing_file_or_changed_directory()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("Songs"))?;
        let pinned = Staging::new(root)?;
        fs::write(root.join("collection.db"), b"existing")?;
        assert!(pinned.write("collection.db", b"new").is_err());
        assert_eq!(fs::read(root.join("collection.db"))?, b"existing");
        fs::rename(root.join("Songs"), root.join("previous"))?;
        fs::create_dir(root.join("Songs"))?;
        assert!(pinned.write("Songs/1.osz", b"new").is_err());
        assert!(!root.join("Songs/1.osz").exists());
        Ok(())
    }
    #[test]
    fn refuses_paths_duplicate_labels_and_partial_loads() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut req = request()?;
        req.action = Action::Charts;
        let result = write_pool(
            &req,
            Vec::new(),
            PoolSets::default(),
            |s| {
                if s.beatmap_id == 31 {
                    Err("Missing audio".into())
                } else {
                    Ok(b"osu file format v14\n[Metadata]\nTitle:Fixture\nBeatmapID:17\n[HitObjects]\n64,192,500,1,0\n".to_vec())
                }
            },
            |_, _| Ok(()),
        );
        assert_eq!(result, Err("Missing audio".into()));
        req.slots[0].slot = "HD1".to_string();
        assert!(validate(&req).is_err());
        req.slots[0].slot = "../file".to_string();
        assert!(validate(&req).is_err());
        assert_eq!(filename("../export"), "Pool-___export");
        Ok(())
    }
}
