//! Offline tournament exports. Only operator-selected archives and charts are read.
use super::{Session, State, Toolbox, calculate};
use crate::destination::Guard;
use score_engine::{
    mapsets::Asset,
    tournament::{collection_db, selected_osz},
};
use slint::ComponentHandle;
use std::{
    collections::HashMap,
    fmt::Write as _,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

// This host-independent helper merges selected sibling difficulties into one .osz.
// Keep the bridge's slot shape private to the adapter.
#[path = "../../../packages/score-bridge/src/managed/pool/sets.rs"]
mod sets;

struct Slot {
    slot: String,
    beatmap_id: u32,
}

const WRITE: &str = "Could not write the export. Check the folder and available space.";
const CHANGED: &str = "A selected archive is invalid or missing a required file.";
const LARGE: &str = "Select up to 32 files. Each mapset can expand to 128 MiB.";
const CANCEL: &str = "Export cancelled.";

fn cell(value: &str) -> String {
    let clean = value.replace(['\r', '\n', '\t'], " ");
    let prefix = if clean.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", clean.replace('"', "\"\""))
}

fn results(m: &Session) -> Result<String, String> {
    if !m.started || m.games.is_empty() {
        return Err("Record a result before exporting.".into());
    }
    let score = calculate(&m.games, m.format + 1)?;
    let mut out = String::from(
        "Map,Beatmap,Left team,Left total,Right team,Right total,Winner,Left points,Right points,Best of\r\n",
    );
    let mut points = [0, 0];
    for (game, (number, winner)) in m.games.iter().zip(score.rows) {
        if let Some(side) = winner {
            points[side] += 1;
        }
        let name = winner.map_or("Tie", |i| m.names[i].as_str());
        write!(
            out,
            "{number},{},{},{},{},{},{},{},{},{}\r\n",
            cell(&game.title),
            cell(&m.names[0]),
            game.totals[0],
            cell(&m.names[1]),
            game.totals[1],
            cell(name),
            points[0],
            points[1],
            m.format * 2 + 1
        )
        .map_err(|_| WRITE)?;
    }
    Ok(out)
}

fn archive_file<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    data: &[u8],
) -> Result<(), String> {
    zip.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )
    .map_err(|_| WRITE)?;
    zip.write_all(data).map_err(|_| WRITE.into())
}

fn assets(path: &Path) -> Result<Vec<Asset>, String> {
    let file = osu_media::open_file(path).map_err(|_| CHANGED)?;
    let mut zip = score_engine::archive::open(file, 300 << 20, 8192)?;
    let mut budget = 128usize << 20;
    let mut files = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| CHANGED)?;
        let name = entry.name().replace('\\', "/");
        if entry.is_symlink()
            || entry.enclosed_name().is_none()
            || osu_media::relative_asset(name.trim_end_matches('/')).is_none()
        {
            return Err("An archive contains an unsafe path or link.".into());
        }
        if !entry.is_file() {
            continue;
        }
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
        let size = entry.size();
        let len = usize::try_from(size).map_err(|_| LARGE)?;
        budget = budget.checked_sub(len).ok_or(LARGE)?;
        if entry.compressed_size() > 64 << 20 || (ext == "osu" && len > osu_media::MAX_MAP_BYTES) {
            return Err(LARGE.into());
        }
        let mut bytes = Vec::with_capacity(len);
        entry
            .take(size + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CHANGED)?;
        if bytes.len() != len {
            return Err(CHANGED.into());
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

struct Pool {
    name: String,
    slots: Vec<Slot>,
    charts: bool,
}

impl Pool {
    fn package<W: Write + Seek>(&self, paths: &[PathBuf], writer: W) -> Result<usize, String> {
        if !(1..=32).contains(&paths.len()) {
            return Err(LARGE.into());
        }
        let mut found = HashMap::new();
        let mut sets = sets::Sets::default();
        let mut zip = ZipWriter::new(writer);
        let mut budget = 2u64 << 30;
        for path in paths {
            let expected = if self.charts { "osu" } else { "osz" };
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
            {
                return Err(format!("Choose .{expected} files."));
            }
            let files = if self.charts {
                let bytes =
                    osu_media::read_file(path, osu_media::MAX_MAP_BYTES).map_err(|_| CHANGED)?;
                vec![Asset {
                    name: "chart.osu".into(),
                    size: bytes.len() as u64,
                    bytes: Some(bytes.into()),
                    hash: None,
                }]
            } else {
                assets(path)?
            };
            for asset in &files {
                if !asset.name.to_ascii_lowercase().ends_with(".osu") {
                    continue;
                }
                let data = asset.bytes.as_deref().ok_or(CHANGED)?;
                let Ok(meta) = osu_media::parse(data) else {
                    continue;
                };
                let Some(id) = meta.beatmap_id else { continue };
                let Some(slot) = self.slots.iter().find(|s| s.beatmap_id == id) else {
                    continue;
                };
                if let Some(previous) = found.get(&id) {
                    if previous != &meta.hash {
                        return Err(format!(
                            "{} · Choose only one revision for #{id}.",
                            slot.slot
                        ));
                    }
                    continue;
                }
                if self.charts {
                    archive_file(&mut zip, &format!("Charts/{id}.osu"), data)?;
                } else {
                    let packed = selected_osz(&files, id, &meta.hash).map_err(|_| {
                        format!(
                            "{} · Missing or conflicting map assets. Choose a complete mapset.",
                            slot.slot
                        )
                    })?;
                    budget = budget
                        .checked_sub(packed.len() as u64)
                        .ok_or("Split pools larger than 2 GiB.")?;
                    sets.add(slot, &packed, &meta.hash)?;
                }
                found.insert(id, meta.hash);
            }
        }
        let mut manifest = String::from("Slot,Beatmap,Revision,Link\r\n");
        let mut hashes = Vec::new();
        for slot in &self.slots {
            let id = slot.beatmap_id;
            let hash = found.get(&id).ok_or_else(|| {
                format!(
                    "{} · Missing difficulty #{id}. Select every required file together.",
                    slot.slot
                )
            })?;
            write!(
                manifest,
                "{},{id},{hash},https://osu.ppy.sh/beatmaps/{id}\r\n",
                if slot.slot.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    slot.slot.clone()
                } else {
                    cell(&slot.slot)
                }
            )
            .map_err(|_| WRITE)?;
            hashes.push(hash.clone());
        }
        sets.finish(&mut |name, data| archive_file(&mut zip, name, data))?;
        archive_file(&mut zip, "Mappool.csv", manifest.as_bytes())?;
        archive_file(
            &mut zip,
            "collection.db",
            &collection_db(&self.name, &hashes)
                .map_err(|_| "Check the round name and difficulty IDs.")?,
        )?;
        let note = if self.charts {
            "Chart files only. Audio is not included."
        } else {
            "Import missing sets only. A partial set can replace a full set in lazer."
        };
        archive_file(&mut zip,"Read me.txt",format!("{note}\r\nCheck Mappool.csv for revisions. Merge collection.db separately. Never overwrite an existing database.\r\n").as_bytes())?;
        zip.finish().map_err(|_| WRITE)?;
        Ok(found.len())
    }
}

enum Job {
    Results(String),
    Round(Pool),
}

impl Job {
    fn run(self) -> Result<String, String> {
        let folder = rfd::FileDialog::new()
            .set_title("Choose an export folder outside osu! and Toolbox")
            .pick_folder()
            .ok_or(CANCEL)?;
        let parent =
            osu_media::selected_directory(&folder).map_err(|_| "Choose an existing folder.")?;
        let guard = Guard::new(&parent)?;
        let paths = if let Self::Round(pool) = &self {
            let dialog =
                rfd::FileDialog::new().set_title("Select all required files for this round");
            let dialog = if pool.charts {
                dialog.add_filter("Difficulty files", &["osu"])
            } else {
                dialog.add_filter("Mapset archives", &["osz"])
            };
            dialog.pick_files().ok_or(CANCEL)?
        } else {
            Vec::new()
        };
        guard.check(&parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(&parent).map_err(|_| WRITE)?;
        let (base, ext, summary) = match self {
            Self::Results(csv) => {
                temp.write_all(csv.as_bytes()).map_err(|_| WRITE)?;
                (
                    "Results",
                    "csv",
                    format!("{} recorded results", csv.lines().count() - 1),
                )
            }
            Self::Round(pool) => {
                let count = pool.package(&paths, temp.as_file_mut())?;
                (
                    if pool.charts { "Charts" } else { "Player" },
                    "zip",
                    format!("{} slots · {count} distinct maps", pool.slots.len()),
                )
            }
        };
        temp.as_file_mut().sync_all().map_err(|_| WRITE)?;
        for n in 1..=999 {
            let name = if n == 1 {
                format!("{base}.{ext}")
            } else {
                format!("{base}-{n}.{ext}")
            };
            guard.check(&parent)?;
            match temp.persist_noclobber(parent.join(&name)) {
                Ok(_) => return Ok(format!("Exported {name} · {summary}")),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => temp = e.file,
                Err(_) => return Err(WRITE.into()),
            }
        }
        Err("Choose another export folder.".into())
    }
}

pub(super) fn start(ui: &Toolbox, m: &Session, action: &str) -> Result<(), String> {
    let s = ui.global::<State>();
    if s.get_exporting() {
        return Err("An export is already running.".into());
    }
    let job = if action == "results" {
        Job::Results(results(m)?)
    } else {
        let name = m.pool.trim();
        if name.is_empty()
            || name.len() > 256
            || name.contains(char::is_control)
            || m.slots.is_empty()
        {
            return Err("Name the round and add maps before exporting.".into());
        }
        Job::Round(Pool {
            name: name.into(),
            charts: action == "charts",
            slots: m
                .slots
                .iter()
                .map(|slot| Slot {
                    slot: slot.label.clone(),
                    beatmap_id: slot.id,
                })
                .collect(),
        })
    };
    s.set_message("".into());
    s.set_exporting(true);
    let weak = ui.as_weak();
    if std::thread::Builder::new()
        .name("tournament-export".into())
        .spawn(move || {
            let message = job.run().unwrap_or_else(|error| error);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let state = ui.global::<State>();
                state.set_exporting(false);
                state.set_message(message.into());
            });
        })
        .is_err()
    {
        s.set_exporting(false);
        return Err("Could not start the export worker.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::series::Game;
    use super::*;
    use std::{fs, io::Cursor};
    type Test = Result<(), Box<dyn std::error::Error>>;
    const CHART: &str = "osu file format v14\n[General]\nAudioFilename: music.ogg\nMode:3\n[Metadata]\nTitle:Song\nArtist:Composer\nVersion:Keys\nBeatmapID:123\nBeatmapSetID:77\n[HitObjects]\n64,192,500,1,0,0:0:0:0:\n";

    fn pool(charts: bool) -> Pool {
        Pool {
            name: "Final".into(),
            charts,
            slots: ["NM1", "HD2"]
                .map(|name| Slot {
                    slot: name.into(),
                    beatmap_id: 123,
                })
                .into(),
        }
    }

    #[test]
    fn results_escape_cells_keep_ties_and_omit_drafts() -> Test {
        let m = Session {
            started: true,
            format: 2,
            names: ["=Left".into(), "Right".into()],
            games: vec![
                Game {
                    title: "A,\"B\"".into(),
                    totals: ["1".into(), "1".into()],
                },
                Game {
                    title: "Replay".into(),
                    totals: ["3".into(), "1".into()],
                },
            ],
            draft: Game {
                title: "secret".into(),
                ..Game::default()
            },
            ..Session::default()
        };
        let csv = results(&m)?;
        assert!(csv.contains("\"'=Left\""));
        assert!(csv.contains("\"A,\"\"B\"\"\""));
        assert!(csv.contains("\"Tie\",0,0,5\r\n1,"));
        assert!(!csv.contains("secret"));
        Ok(())
    }

    #[test]
    fn charts_keep_repeated_slots_without_audio() -> Test {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("input.osu");
        fs::write(&path, CHART)?;
        let mut bytes = Cursor::new(Vec::new());
        assert_eq!(pool(true).package(&[path], &mut bytes)?, 1);
        let mut zip = zip::ZipArchive::new(bytes)?;
        assert_eq!(zip.len(), 4);
        assert!(zip.by_name("Charts/123.osu").is_ok());
        assert!(zip.by_name("collection.db").is_ok());
        let mut manifest = String::new();
        zip.by_name("Mappool.csv")?.read_to_string(&mut manifest)?;
        assert_eq!(manifest.lines().count(), 3);
        assert!(manifest.contains("HD2,123,"));
        assert!(manifest.contains(&osu_media::parse(CHART.as_bytes())?.hash));
        Ok(())
    }

    #[test]
    fn missing_ids_and_ambiguous_revisions_block_export() -> Test {
        let temp = tempfile::tempdir()?;
        let first = temp.path().join("a.osu");
        let second = temp.path().join("b.osu");
        fs::write(&first, CHART.replace("ID:123", "ID:999"))?;
        let package = |paths: &[PathBuf]| pool(true).package(paths, Cursor::new(Vec::new()));
        assert!(package(std::slice::from_ref(&first)).is_err());
        fs::write(&first, CHART)?;
        fs::write(&second, CHART.replace("Title:Song", "Title:Edited"))?;
        assert!(package(&[first, second]).is_err());
        Ok(())
    }

    #[test]
    fn player_zip_requires_audio_and_packages_only_selected_assets() -> Test {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("input.osz");
        for complete in [false, true] {
            let mut source = ZipWriter::new(fs::File::create(&path)?);
            archive_file(&mut source, "Keys.osu", CHART.as_bytes())?;
            archive_file(&mut source, "unused.jpg", b"unused")?;
            if complete {
                archive_file(&mut source, "music.ogg", b"OggSfixture")?;
            }
            drop(source.finish()?);
            let mut output = Cursor::new(Vec::new());
            let packaged = pool(false).package(std::slice::from_ref(&path), &mut output);
            if !complete {
                assert!(packaged.is_err());
                continue;
            }
            assert_eq!(packaged?, 1);
            let mut zip = zip::ZipArchive::new(output)?;
            let mut set = Vec::new();
            zip.by_name("Songs/77.osz")?.read_to_end(&mut set)?;
            let mut inner = zip::ZipArchive::new(Cursor::new(set))?;
            assert_eq!(inner.len(), 2);
            assert!(inner.by_name("music.ogg").is_ok());
        }
        Ok(())
    }
}
