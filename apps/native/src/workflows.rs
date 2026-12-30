//! Offline callback checks for the native host's temporary --workflows session.
#![forbid(unsafe_code)]

use crate::{
    BeatmapAuditorState, BeatmapExplorerState, ChartState, CollectionManagerState, Draft,
    MapsetVerifierState, MedalBrowserState, Player, PlaystyleAnalyzerState, ReplayManagerState,
    ScoreDownloaderState, ScoreExplorerState, SkinStudioState, Toolbox, TournamentClientState,
};
use slint::{ComponentHandle, Model, Timer, TimerMode};
use std::{
    cell::RefCell,
    fs::File,
    io::Write,
    rc::Rc,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn check(ok: bool, reason: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(reason.into()) }
}

fn sandbox() -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    let root = crate::data_root().ok_or("missing workflow sandbox")?;
    let temp = osu_media::selected_directory(&std::env::temp_dir())?;
    check(
        root.parent() == Some(temp.as_path()) && osu_media::pinned_directory(&root),
        "workflows require a fresh temporary data root",
    )?;
    let home = toolbox_storage::shared_home(&root);
    check(
        home.parent() == Some(root.as_path()),
        "expected sandbox folder registry",
    )?;
    Ok((root, home))
}

fn shared_profile() -> Result<score_engine::Profile> {
    let (root, home) = sandbox()?;
    check(osu_media::pinned_directory(&home), "unsafe shared home")?;
    Ok(score_engine::Profile::open_shared(
        &root.join("workflow-reader"),
        &home,
    )?)
}

fn seed_catalog() -> Result<()> {
    let (_, home) = sandbox()?;
    std::fs::create_dir_all(&home)?;
    check(
        osu_media::pinned_directory(&home),
        "unsafe sandbox registry",
    )?;
    // The catalog validator rejects truncated feeds with fewer than 353 entries.
    let medals: Vec<_> = (1..=353)
        .map(|id| {
            serde_json::json!({
                "id": id, "name": format!("Badge {id}"), "category": "Dedication",
                "description": format!("Fixture {id}"), "mode": "Any"
            })
        })
        .collect();
    let file = File::create_new(home.join("medals-catalog-v1.json"))?;
    serde_json::to_writer(
        file,
        &serde_json::json!({"updated": 1700000000, "medals": medals}),
    )?;
    Ok(())
}

enum Step {
    Wait,
    Advance,
    Done,
}
use Step::{Advance, Done, Wait};

type Workflow = (&'static str, fn(&Toolbox, usize) -> Result<Step>);

const WORKFLOWS: &[Workflow] = &[
    ("beatmap-auditor", auditor),
    ("beatmap-explorer", explorer),
    ("chart", |ui, _| {
        let s = ui.global::<ChartState>();
        s.invoke_edit("sample".into(), 0, 0);
        check(
            s.get_has_lines()
                && s.get_active().row_count() == 3
                && s.get_names().row_data(1).is_some_and(|v| v == "Kiri"),
            "sample histories",
        )?;
        s.invoke_edit("toggle".into(), 1, 0);
        check(s.get_active().iter().eq([0, 2]), "hide second series")?;
        Ok(Done)
    }),
    ("collection-manager", collection),
    ("lyric-storyboard", |ui, phase| {
        let s = ui.global::<Draft>();
        if phase > 0 {
            if s.get_busy() {
                return Ok(Wait);
            }
            check(
                !s.get_rendering()
                    && s.get_status() == "Export cancelled."
                    && s.get_source().contains("Second marker")
                    && s.get_duration() > 0,
                "cancel preserves playable draft",
            )?;
            s.set_source("invalid".into());
            s.invoke_edit();
            check(
                s.get_duration() == 0 && !s.get_playing(),
                "invalid timeline remained playable",
            )?;
            return Ok(Done);
        }
        s.set_source("[00:01.20]First marker\n[00:03.50]Second marker".into());
        s.invoke_edit();
        s.invoke_jump(1);
        check(
            s.get_time() == 1400 && s.get_cue() == "First marker",
            "first cue",
        )?;
        s.invoke_jump(1);
        check(
            s.get_time() == 3700 && s.get_cue() == "Second marker",
            "second cue",
        )?;
        s.invoke_file("zip".into());
        check(s.get_rendering(), "export did not start")?;
        s.invoke_file("cancel".into());
        Ok(Advance)
    }),
    ("mapset-verifier", |ui, phase| {
        let s = ui.global::<MapsetVerifierState>();
        if s.get_busy() {
            return Ok(Wait);
        }
        if phase == 0 {
            s.invoke_run("example".into(), 0);
            return Ok(Advance);
        }
        check(
            s.get_ready()
                && s.get_example()
                && s.get_title().contains("Afterimage")
                && s.get_scopes().row_count() == 6
                && s.get_rows().row_count() > 0,
            "four-difficulty example findings",
        )?;
        Ok(Done)
    }),
    ("medal-browser", |ui, phase| {
        let s = ui.global::<MedalBrowserState>();
        if s.get_busy() {
            return Ok(Wait);
        }
        if phase == 0 {
            s.invoke_load(false);
            return Ok(Advance);
        }
        check(
            s.get_total() == 353 && s.get_error().is_empty(),
            "offline medal cache",
        )?;
        s.set_query("fixture 317".into());
        s.invoke_filter();
        check(
            s.get_names().row_count() == 1
                && s.get_names().row_data(0).is_some_and(|v| v == "Badge 317"),
            "medal hint search",
        )?;
        Ok(Done)
    }),
    ("playstyle-analyzer", |ui, _| {
        let s = ui.global::<PlaystyleAnalyzerState>();
        s.invoke_run("demo".into());
        check(
            s.get_demo() && s.get_metrics().row_data(0).is_some_and(|v| v == "72"),
            "synthetic play count",
        )?;
        s.set_selected(1);
        s.invoke_run("skill".into());
        check(
            s.get_heading() == "Precision" && !s.get_details().is_empty(),
            "skill breakdown",
        )?;
        Ok(Done)
    }),
    ("replay-manager", replay_manager),
    ("replay-viewer", replay),
    ("score-downloader", |ui, _| {
        let s = ui.global::<ScoreDownloaderState>();
        s.invoke_action("category".into(), 2);
        s.set_query("fixture".into());
        s.invoke_action("filter".into(), 0);
        check(
            s.get_category() == 2
                && s.get_message().contains("Import .osr")
                && s.get_rows().row_count() == 0,
            "offline queue guidance",
        )?;
        Ok(Done)
    }),
    ("score-explorer", |ui, phase| {
        let s = ui.global::<ScoreExplorerState>();
        if phase > 0 {
            if s.get_attempt_total() == -1 {
                return Ok(Wait);
            }
            let other = s
                .get_comparisons()
                .row_data(0)
                .ok_or("comparison missing")?;
            check(
                s.get_attempt_total() == 2 && other.play_id == "earlier",
                "same-player same-map attempt",
            )?;
            s.set_inspected(Default::default());
            return Ok(Done);
        }
        s.set_size(12);
        let roster = slint::ModelRc::<slint::SharedString>::from([
            "All players".into(),
            "Ada".into(),
            "Noa Star".into(),
            "noA".into(),
        ]);
        let hits = s.invoke_matching_players(roster.clone(), "  oA  ".into());
        check(
            hits.iter().eq([2, 3])
                && s.invoke_matching_players(roster.clone(), "star NOA".into())
                    .row_data(0)
                    == Some(2)
                && s.invoke_matching_players(roster, "missing".into())
                    .row_count()
                    == 0,
            "player search retains unfiltered indices",
        )?;
        s.invoke_open_history(false);
        check(
            s.get_total() == 73
                && s.get_pages() == 7
                && s.get_rows().row_count() == 12
                && s.get_rows()
                    .row_data(0)
                    .is_some_and(|row| row.play_id == "cover-0"),
            "sample pagination",
        )?;
        s.invoke_refresh(6);
        check(
            s.get_page() == 6 && s.get_rows().row_count() == 1,
            "last sample page",
        )?;
        s.set_outcome(0);
        s.invoke_refresh(0);
        check(s.get_total() == 75, "sample Nori roster")?;
        s.set_sample_player(0);
        s.set_mode(0);
        s.invoke_refresh(0);
        check(s.get_total() == 123, "sample all players")?;
        s.set_sample_player(s.get_default_sample_player());
        s.set_query("Afterglow".into());
        s.invoke_refresh(0);
        check(s.get_total() == 3, "sample player and song filter")?;
        s.set_query("".into());
        s.set_view(1);
        s.invoke_refresh(0);
        check(
            s.get_points().row_count() > 0
                && s.get_points()
                    .iter()
                    .all(|p| p.known + p.missing == p.plays),
            "progression summaries",
        )?;
        s.set_view(2);
        s.invoke_refresh(0);
        check(
            s.get_total() == 73 && s.get_rows().row_count() == s.get_retry_size() as usize,
            "ranked retry suggestions across 73 eligible maps",
        )?;
        let first = s.get_rows().row_data(0).ok_or("missing top retry")?;
        s.invoke_refresh(1);
        check(
            s.get_page() == 1
                && s.get_rows()
                    .row_data(0)
                    .is_some_and(|row| row.play_id != first.play_id),
            "second retry page",
        )?;
        s.invoke_toggle_pin("cover-0".into());
        s.set_view(3);
        s.invoke_refresh(0);
        let pin = s.get_rows().row_data(0).ok_or("pinned attempt missing")?;
        check(
            s.get_total() == 1 && pin.pinned && pin.play_id == "cover-0",
            "pinned attempts",
        )?;
        s.invoke_toggle_pin(pin.play_id.clone());
        check(s.get_total() == 0, "removed pin")?;
        s.set_view(0);
        s.invoke_refresh(0);
        s.set_inspected(pin.play_id);
        s.invoke_compare();
        Ok(Advance)
    }),
    ("skin-studio", skin),
    ("tournament-client", tournament),
];

const SET: &str = "fixture/Songs/Harbor";
const NORMAL: &str = "osu file format v14\n[General]\nMode:0\nAudioFilename: absent.ogg\n\
    [Metadata]\nArtist:Summer\nTitle:Harbor\nVersion:Normal\nCreator:Ink\nBeatmapSetID:7\n\
    [Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,0,0,100,1,0\n[HitObjects]\n64,192,500,1,0\n";

/// Give the desktop search capture a real, disposable installation containing
/// only the explicitly supplied trace inputs. Never register their parent folders.
pub(crate) fn seed_trace_search(
    map: &std::ffi::OsStr,
    replay: &std::ffi::OsStr,
    background: Option<&std::ffi::OsString>,
) -> Result<()> {
    let (root, home) = sandbox()?;
    std::fs::create_dir_all(home)?;
    let fixture = root.join("trace-stable");
    std::fs::create_dir(&fixture)?;
    let songs = fixture.join("Songs").join("Trace");
    let replays = fixture.join("Replays");
    std::fs::create_dir_all(&songs)?;
    std::fs::create_dir(&replays)?;
    let chart = osu_media::read_file(map.as_ref(), 8 << 20)?;
    File::create_new(songs.join("chart.osu"))?.write_all(&chart)?;
    File::create_new(replays.join("recording.osr"))?
        .write_all(&osu_media::read_file(replay.as_ref(), 32 << 20)?)?;
    if let Some(path) = background
        && let Some(relative) = osu_media::parse(&chart)?.background
        && let Some(name) = relative.file_name()
        && relative == std::path::Path::new(name)
        && !name.to_string_lossy().contains(':')
        && relative
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "webp"
                )
            })
    {
        File::create_new(songs.join(name))?
            .write_all(&osu_media::read_file(path.as_ref(), 16 << 20)?)?;
    }
    let profile = shared_profile()?;
    profile.add(score_engine::Installation::Stable(&fixture, None))?;
    profile.refresh_beatmaps()?;
    Ok(())
}

fn seed_maps(chart: &str) -> Result<()> {
    let (root, _) = sandbox()?;
    let installation = root.join("fixture");
    std::fs::create_dir(&installation)?;
    let set = root.join(SET);
    std::fs::create_dir(installation.join("Songs"))?;
    std::fs::create_dir(&set)?;
    check(osu_media::pinned_directory(&set), "unsafe fixture folder")?;
    File::create_new(set.join("normal.osu"))?.write_all(chart.as_bytes())?;
    File::create_new(set.join("hard.osu"))?
        .write_all(NORMAL.replace("Version:Normal", "Version:Hard").as_bytes())?;
    shared_profile()?.add(score_engine::Installation::Stable(&installation, None))?;
    Ok(())
}

fn auditor(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<BeatmapAuditorState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    match phase {
        0 => {
            s.set_search("word ".repeat(33).into());
            s.invoke_run("filter".into(), "".into());
            check(
                !s.get_busy() && s.get_status().contains("32 search terms"),
                "audit query limit",
            )?;
            s.set_search("".into());
            s.invoke_run("approved".into(), "".into());
        }
        1 => {
            check(
                s.get_shared() && s.get_sources().row_count() == 2,
                "load temporary approval",
            )?;
            s.invoke_run("refresh".into(), "".into());
        }
        2 => {
            check(s.get_indexed() && !s.get_checked(), "publish audit index")?;
            s.invoke_run("check".into(), "".into());
        }
        3 => {
            let row = s.get_rows().row_data(0).ok_or("missing audio group")?;
            check(
                s.get_checked()
                    && s.get_total() == 1
                    && row.row_data(1).is_some_and(|v| v == "Harbor")
                    && row.row_data(3).is_some_and(|v| v == "Missing audio"),
                "grouped missing audio",
            )?;
            s.invoke_run(
                "detail".into(),
                row.row_data(0).ok_or("missing finding ID")?,
            );
        }
        4 => {
            check(
                s.get_selected().starts_with("audio-")
                    && s.get_copies() == 2
                    && s.get_evidence().row_count() == 2,
                "two affected difficulties",
            )?;
            // The auditor checks presence only. No media is played or decoded.
            let (root, _) = sandbox()?;
            let set = root.join(SET);
            check(osu_media::pinned_directory(&set), "unsafe fixture folder")?;
            File::create_new(set.join("absent.ogg"))?.write_all(b"presence only")?;
            s.invoke_run("retry".into(), s.get_selected());
        }
        _ => {
            check(
                s.get_checked()
                    && s.get_total() == 0
                    && s.get_rows().row_count() == 0
                    && s.get_evidence().row_count() == 0
                    && s.get_selected().is_empty(),
                "recheck resolved audio group",
            )?;
            return Ok(Done);
        }
    }
    Ok(Advance)
}

fn verify_copy(name: &str, version: u32, hashes: &[&str]) -> Result<()> {
    let profile = shared_profile()?;
    let head = profile
        .collection_copies()?
        .into_iter()
        .find(|v| v.name == name)
        .ok_or("missing persisted copy")?;
    check(head.version == version, "persisted collection version")?;
    let saved = profile.collection_copy(&head.id, version)?;
    check(
        saved
            .hashes
            .iter()
            .map(String::as_str)
            .eq(hashes.iter().copied()),
        "saved revision sequence",
    )
}

fn explorer(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<BeatmapExplorerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    let op = match phase {
        0 => "refresh",
        1 => {
            check(
                s.get_linked()
                    && s.get_rows().row_count() == 2
                    && s.get_atlas().size().width == 1440,
                "indexed atlas",
            )?;
            s.set_search("nonexistent".into());
            "filter"
        }
        2 => {
            check(
                s.get_rows().row_count() == 0 && s.get_title().is_empty(),
                "clear unmatched inspector",
            )?;
            s.set_search("word ".repeat(32).into());
            "filter"
        }
        3 => {
            check(
                s.get_status().contains("31 words") && s.get_rows().row_count() == 0,
                "explorer query limit",
            )?;
            s.set_search("Normal".into());
            "filter"
        }
        4 => {
            check(
                s.get_rows().row_count() == 1
                    && s.get_title().contains("Normal")
                    && s.get_difficulties() == 2
                    && s.get_siblings().row_data(0).is_some_and(|v| v == "Hard"),
                "filter with sibling",
            )?;
            "sibling"
        }
        5 => {
            check(
                s.get_title().contains("Hard") && s.get_selected() == -1,
                "inspect outside filter",
            )?;
            "select"
        }
        6 => {
            check(
                s.get_title().contains("Normal") && s.get_selected() == 0,
                "return to filtered revision",
            )?;
            s.set_copy_name("Harbor drills".into());
            "create"
        }
        7 => {
            check(
                s.get_copies()
                    .row_data(1)
                    .is_some_and(|v| v.contains("Harbor drills") && v.contains("v1")),
                "created explorer copy",
            )?;
            s.set_destination(1);
            s.set_collection(1);
            "append"
        }
        _ => {
            check(
                s.get_copies()
                    .row_data(1)
                    .is_some_and(|v| v.contains("v2 (2)"))
                    && s.get_collections()
                        .row_data(s.get_collection() as usize)
                        .is_some_and(|v| v.contains("v1 (pinned)"))
                    && s.get_rows().row_count() == 1,
                "pinned explorer version after append",
            )?;
            let hash = format!("{:x}", md5::compute(NORMAL.as_bytes()));
            verify_copy("Harbor drills", 2, &[&hash, &hash])?;
            return Ok(Done);
        }
    };
    s.invoke_run(op.into(), 0, 0., 0.);
    Ok(Advance)
}

fn collection(ui: &Toolbox, phase: usize) -> Result<Step> {
    const FIRST: &str = "0123456789abcdef0123456789abcdef";
    const SECOND: &str = "fedcba9876543210fedcba9876543210";
    let s = ui.global::<CollectionManagerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    match phase {
        0 => {
            s.set_name("Practice".into());
            s.set_hash(FIRST.into());
            s.invoke_run("add".into(), 0);
        }
        1 => {
            check(
                s.get_count() == 1 && s.get_dirty() && s.get_has_undo(),
                "add map revision",
            )?;
            s.invoke_run("save".into(), 0);
        }
        2 => {
            check(
                s.get_saved()
                    && !s.get_dirty()
                    && s.get_saved_count() == 1
                    && s.get_status().contains("Version 1"),
                "save collection copy",
            )?;
            verify_copy("Practice", 1, &[FIRST])?;
            s.set_hash("invalid".into());
            s.invoke_run("add".into(), 0);
        }
        3 => {
            check(
                s.get_status().contains("32-digit")
                    && s.get_count() == 1
                    && !s.get_dirty()
                    && !s.get_has_undo(),
                "invalid hash leaves saved copy clean",
            )?;
            s.set_hash(SECOND.to_ascii_uppercase().into());
            s.invoke_run("add".into(), 0);
        }
        4 => {
            check(
                s.get_can_move() && s.get_position() == 2 && s.get_selection().ends_with(SECOND),
                "append normalized revision",
            )?;
            s.invoke_run("up".into(), 0);
        }
        5 => {
            check(
                s.get_position() == 1 && s.get_selection().ends_with(SECOND),
                "move selected revision",
            )?;
            s.invoke_run("remove".into(), 0);
        }
        6 => {
            check(
                s.get_count() == 1
                    && s.get_selected() == -1
                    && s.get_details()
                        .row_data(0)
                        .is_some_and(|v| v.ends_with(FIRST)),
                "remove moved revision",
            )?;
            s.invoke_run("undo".into(), 0);
        }
        7 => {
            check(
                s.get_dirty()
                    && s.get_count() == 2
                    && s.get_position() == 1
                    && s.get_selection().ends_with(SECOND),
                "undo restores revision and position",
            )?;
            verify_copy("Practice", 1, &[FIRST])?;
            s.set_name("Finals".into());
            s.invoke_run("save".into(), 0);
        }
        8 => {
            check(
                s.get_saved()
                    && !s.get_dirty()
                    && !s.get_has_undo()
                    && s.get_saved_count() == 2
                    && s.get_status().contains("Version 2"),
                "save renamed and reordered copy",
            )?;
            verify_copy("Finals", 2, &[SECOND, FIRST])?;
            s.invoke_run("history".into(), 0);
        }
        9 => {
            check(
                s.get_mode() == "history"
                    && s.get_ready()
                    && !s.get_restorable()
                    && s.get_options().row_count() == 2
                    && s.get_name() == "Finals"
                    && s.get_count() == 2,
                "history opens current version",
            )?;
            s.invoke_run("choose".into(), 1);
        }
        10 => {
            check(
                s.get_ready()
                    && s.get_restorable()
                    && s.get_name() == "Practice"
                    && s.get_count() == 1
                    && s.get_details()
                        .row_data(0)
                        .is_some_and(|v| v.ends_with(FIRST)),
                "preview original name and membership",
            )?;
            s.invoke_run("back".into(), 0);
        }
        _ => {
            check(
                s.get_mode() == "edit"
                    && !s.get_dirty()
                    && s.get_name() == "Finals"
                    && s.get_count() == 2
                    && s.get_details()
                        .row_data(0)
                        .is_some_and(|v| v.ends_with(SECOND)),
                "leave preview without restoring",
            )?;
            verify_copy("Finals", 2, &[SECOND, FIRST])?;
            return Ok(Done);
        }
    }
    Ok(Advance)
}

// Use the decoder suite's synthetic frames in two byte-identical stable exports.
fn seed_recordings() -> Result<()> {
    let (root, _) = sandbox()?;
    let fixture = root.join("fixture");
    check(
        osu_media::pinned_directory(&fixture),
        "unsafe replay fixture",
    )?;
    let exports = fixture.join("Replays");
    std::fs::create_dir(&exports)?;
    check(
        osu_media::pinned_directory(&exports),
        "unsafe replay exports",
    )?;

    let bytes = recording(NORMAL)?;
    for name in ["first.osr", "second.osr"] {
        File::create_new(exports.join(name))?.write_all(&bytes)?;
    }
    Ok(())
}

pub(crate) fn recording(chart: &str) -> Result<Vec<u8>> {
    recording_with_frames(
        chart,
        include_bytes!("../../../crates/osu-replay/tests/fixtures/stable.lzma"),
    )
}

fn recording_with_frames(chart: &str, frames: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = vec![0];
    bytes.extend(20250107_u32.to_le_bytes());
    bytes.extend([11, 32]);
    bytes.extend(format!("{:x}", md5::compute(chart.as_bytes())).bytes());
    bytes.extend([11, 3, b'A', b'B', b'C', 0]);
    for count in [9_u16, 0, 0, 0, 0, 1] {
        bytes.extend(count.to_le_bytes());
    }
    bytes.extend(456789_u32.to_le_bytes());
    bytes.extend(7_u16.to_le_bytes());
    bytes.extend([0; 6]); // full combo, mods, life graph
    bytes.extend(638_712_864_000_000_000_u64.to_le_bytes());
    bytes.extend(u32::try_from(frames.len())?.to_le_bytes());
    bytes.extend_from_slice(frames);
    bytes.extend(1234_u64.to_le_bytes());
    Ok(bytes)
}

// Optional populated desktop evidence in the same temporary workflow sandbox.
const ARTWORK_CASES: &[Workflow] = &[
    ("replay-manager", artwork_replays),
    ("collection-manager", artwork_collections),
    ("beatmap-explorer", artwork_maps),
];

// These tests feed the actual approved-folder importer, including player lookup.
const LOCAL_CASES: &[Workflow] = &[("score-explorer", local_scores)];

fn local_scores(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<ScoreExplorerState>();
    if s.get_busy() || s.get_searching() {
        return Ok(Wait);
    }
    match phase {
        0 => s.invoke_shared_history(),
        1 => {
            check(
                s.get_imported() && s.get_total() >= 24,
                "could not load snapshot or insufficient scores",
            )?;
            eprintln!("Snapshot loaded {} plays", s.get_total());
            s.set_size(12);
            s.invoke_refresh(1);
        }
        2 => {
            check(s.get_page() == 1, "snapshot page two")?;
            if std::env::args_os().any(|s| s == "--score-snapshot-artwork") {
                let count = s
                    .get_covers()
                    .iter()
                    .filter(|image| image.size().width > 0)
                    .count();
                if count == 0 {
                    return Ok(Wait);
                }
                eprintln!("Snapshot artwork loaded on page two");
            }
            s.set_active_play(s.get_rows().row_data(1).ok_or("missing score")?.play_id);
            s.set_scroll_y(-90.);
            s.invoke_visit(1, Default::default(), -1);
        }
        3 => {
            check(s.get_points().row_count() > 0, "snapshot progression")?;
            s.set_metric(1);
            s.set_trend_span(0.5);
            s.invoke_visit(
                0,
                s.get_points().row_data(0).ok_or("missing period")?.period,
                -1,
            );
        }
        4 | 5 => s.invoke_traverse(-1),
        6 => {
            check(
                s.get_page() == 1
                    && s.get_size() == 12
                    && s.get_scroll_y() < -80.
                    && s.get_metric() == 0
                    && s.get_rows()
                        .row_data(1)
                        .is_some_and(|p| p.play_id == s.get_active_play()),
                "snapshot Back state",
            )?;
            s.invoke_traverse(1);
        }
        7 => {
            check(
                s.get_view() == 1 && s.get_metric() == 1 && s.get_trend_span() == 0.5,
                "snapshot chart restore",
            )?;
            s.invoke_traverse(1);
        }
        8 => {
            check(!s.get_period().is_empty(), "snapshot Forward state")?;
            s.invoke_visit(4, Default::default(), -1);
        }
        _ => return map_check(ui, phase - 9, false),
    }
    Ok(Advance)
}

fn map_check(ui: &Toolbox, phase: usize, capture: bool) -> Result<Step> {
    thread_local! {
        static SELECTION: std::cell::RefCell<slint::SharedString> = std::cell::RefCell::default();
    }
    let s = ui.global::<ScoreExplorerState>();
    if s.get_searching() || s.get_map_pending() {
        return Ok(Wait);
    }
    match phase {
        0 => {
            check(
                s.get_view() == 4
                    && s.get_map_raster().size().width > 300
                    && s.get_total() == s.get_library_total()
                    && s.get_map_groups().row_count() > 0
                    && !s.get_active_play().is_empty()
                    && s.get_camera_zoom() == 1.,
                "score map initial layout",
            )?;
            if capture {
                evidence(ui, "score-map")?;
            }
            SELECTION.set(s.get_active_play());
            s.invoke_map_action(5, 1., 0., 0.);
            s.invoke_map_action(3, s.get_map_width() / 2., s.get_map_height() / 2., 1.5);
        }
        1 => {
            check(s.get_camera_zoom() == 1.5, "score map zoom")?;
            check(
                SELECTION.replace(s.get_active_play()) != s.get_active_play(),
                "score map selection changed",
            )?;
            s.invoke_map_action(2, 24., 0., 0.);
        }
        2 => {
            check(s.get_camera_x() < 550., "score map pan")?;
            s.invoke_traverse(-1);
        }
        3 => {
            check(
                if capture {
                    s.get_page() == 1 && s.get_size() == 12
                } else {
                    !s.get_period().is_empty()
                },
                "Back from map restores scores",
            )?;
            s.invoke_traverse(1);
        }
        4 => {
            check(
                s.get_view() == 4
                    && s.get_camera_zoom() == 1.5
                    && SELECTION.take() == s.get_active_play()
                    && s.get_camera_x() < 550.
                    && s.get_rows()
                        .row_data(0)
                        .is_some_and(|p| p.play_id == s.get_active_play()),
                "Forward restores map camera and selection",
            )?;
            s.invoke_map_action(4, 0., 0., 0.);
        }
        5 => {
            check(s.get_camera_zoom() == 1., "fit map")?;
            s.set_map_list(true);
            s.invoke_refresh(0);
        }
        6 => {
            check(s.get_rows().row_count() == 12, "score map list")?;
            s.invoke_refresh(1);
        }
        _ => {
            check(
                s.get_page() == 1 && s.get_rows().row_count() == 12,
                "score map second page",
            )?;
            return Ok(Done);
        }
    }
    Ok(Advance)
}

const SCORE_CASES: &[Workflow] = &[("score-explorer", score_evidence)];

fn seed_scores(chart: &str) -> Result<()> {
    let (root, _) = sandbox()?;
    let fixture = root.join("fixture");
    check(
        osu_media::pinned_directory(&fixture),
        "unsafe score fixture",
    )?;
    let set = root.join(SET);
    check(osu_media::pinned_directory(&set), "unsafe map fixture")?;
    poster(&set, 0)?;
    shared_profile()?.refresh_beatmaps()?;
    let hash = format!("{:x}", md5::compute(chart.as_bytes()));
    let mut data = 20250107_u32.to_le_bytes().to_vec();
    data.extend(1_u32.to_le_bytes());
    data.extend([11, 32]);
    data.extend(hash.bytes());
    data.extend(4_u32.to_le_bytes());
    for (i, name) in ["Rin", "Noa", "Aki", "Mika"].iter().enumerate() {
        data.push(0);
        data.extend(20250107_u32.to_le_bytes());
        data.extend([11, 32]);
        data.extend(hash.bytes());
        data.extend([11, name.len() as u8]);
        data.extend(name.bytes());
        data.push(0);
        for hits in [15_u16, 0, 0, 0, 0, 1] {
            data.extend(hits.to_le_bytes());
        }
        data.extend((1000 + i as u32).to_le_bytes());
        data.extend(16_u16.to_le_bytes());
        data.push(0);
        data.extend(8_u32.to_le_bytes());
        data.push(0);
        let time = chrono::DateTime::parse_from_rfc3339(&format!("2026-06-{}T17:20:00Z", 27 - i))?;
        data.extend(((time.timestamp() + 62_135_596_800) * 10_000_000).to_le_bytes());
        data.extend(u32::MAX.to_le_bytes());
        data.extend(0_u64.to_le_bytes());
    }
    File::create_new(fixture.join("scores.db"))?.write_all(&data)?;
    Ok(())
}

fn score_evidence(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<ScoreExplorerState>();
    if s.get_busy() || s.get_searching() || (phase == 3 && s.get_attempt_total() == -1) {
        return Ok(Wait);
    }
    match phase {
        0 => {
            check(
                s.get_sample_covers().row_count() == 0,
                "sample artwork stays lazy",
            )?;
            evidence(ui, "start")?;
            s.invoke_open_history(false);
        }
        1 => {
            if s.get_sample_covers().row_count() != 8
                || s.get_sample_covers().iter().any(|i| i.size().width == 0)
            {
                return Ok(Wait);
            }
            evidence(ui, "sample")?;
            s.set_size(12);
            s.invoke_refresh(0);
            let timer = Instant::now();
            s.invoke_refresh(1);
            eprintln!(
                "Score sample page callback (us) {}",
                timer.elapsed().as_micros()
            );
        }
        2 => {
            check(
                s.get_page() == 1 && s.get_total() == 73 && s.get_rows().row_count() == 12,
                "second page of sample scores",
            )?;
            evidence(ui, "page2")?;
            let score = s.get_rows().row_data(0).ok_or("no second-page scores")?;
            // Exercise the same card and popup as a click. Assigning the inspected
            // ID directly would only query attempts without opening the dialog.
            use slint::platform::{PointerEventButton, WindowEvent};
            let window = ui.window();
            let size = window.size().to_logical(window.scale_factor());
            let position = if size.width >= 1200. {
                slint::LogicalPosition::new(338., 265.)
            } else {
                slint::LogicalPosition::new(110., 475.)
            };
            let button = PointerEventButton::Left;
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button });
            window.dispatch_event(WindowEvent::PointerReleased { position, button });
            check(
                s.get_inspected() == score.play_id,
                "open first play on second page",
            )?;
        }
        3 => {
            let row = s.get_detail_row();
            check(
                row.song == "Glass Forest"
                    && row.rating == "5.75"
                    && row.cs == "5.2"
                    && row.ar == "10.0"
                    && row.od == "10.0"
                    && row.hp == "8.4"
                    && row.points == "265.4"
                    && row.estimate == "281.4",
                "adjusted HR details and performance",
            )?;
            evidence(ui, "details")?;
            let opener = s.get_inspected();
            s.invoke_adjacent(-1);
            check(
                s.get_detail_rank() == 11 && s.get_page() == 1 && s.get_inspected() != opener,
                "details across page boundary",
            )?;
            s.invoke_adjacent(1);
            check(
                s.get_detail_rank() == 12
                    && s.get_inspected() == opener
                    && s.get_active_play() == opener,
                "return to details opener",
            )?;
            s.invoke_traverse(-1);
        }
        4 => {
            check(
                !s.get_details_open() && s.get_can_forward() && s.get_page() == 1,
                "Back closes details",
            )?;
            s.invoke_traverse(1);
        }
        5 => {
            check(
                s.get_details_open()
                    && s.get_detail_rank() == 12
                    && s.get_inspected() == s.get_active_play(),
                "Forward reopens details",
            )?;
            use slint::platform::{Key, WindowEvent};
            ui.window().dispatch_event(WindowEvent::KeyPressed {
                text: Key::Escape.into(),
            });
            ui.window().dispatch_event(WindowEvent::KeyReleased {
                text: Key::Escape.into(),
            });
            check(s.get_page() == 1, "close score details keeps page")?;
            s.set_scroll_y(-90.);
            s.invoke_visit(1, Default::default(), -1);
        }
        6 => {
            check(!s.get_details_open(), "Escape dismisses details")?;
            evidence(ui, "progression")?;
            let period = s
                .get_points()
                .row_data(0)
                .ok_or("no sample periods")?
                .period;
            s.set_metric(1);
            s.set_trend_span(0.5);
            s.invoke_visit(0, period.clone(), -1);
            s.invoke_traverse(-1);
            check(
                s.get_view() == 1 && s.get_metric() == 1 && s.get_trend_span() == 0.5,
                "Back restores Progression",
            )?;
            s.invoke_traverse(-1);
            check(
                s.get_view() == 0
                    && s.get_page() == 1
                    && s.get_size() == 12
                    && s.get_metric() == 0
                    && s.get_rows()
                        .row_data(0)
                        .is_some_and(|p| p.play_id == s.get_active_play())
                    && s.get_pending_y() == -90.,
                "Back restores Explore page, offset and play",
            )?;
            s.invoke_traverse(1);
            s.invoke_traverse(1);
            check(
                s.get_period() == period && s.get_metric() == 1,
                "Forward restores period",
            )?;
            s.invoke_traverse(-1);
            s.invoke_traverse(-2);
            check(s.get_page() == 1, "Back to scores restores second page")?;
            s.invoke_visit(4, Default::default(), -1);
            check(!s.get_can_forward(), "branch clears forward")?;
        }
        7..=13 => return map_check(ui, phase - 7, true),
        14 => {
            map_check(ui, 7, true)?;
            let selected = s.get_active_play();
            s.invoke_traverse(-1);
            s.invoke_visit(4, Default::default(), -1);
            check(
                s.get_map_list() && s.get_page() == 1 && s.get_active_play() == selected,
                "map re-entry restores list and selection",
            )?;
            s.invoke_traverse(-2);
            s.set_size(36);
            s.invoke_scan_folders(true);
        }
        15 => {
            if !s.get_imported() || s.get_import_count() != 4 {
                return Err(format!("score scan: {} {}", s.get_error(), s.get_notice()).into());
            }
            if s.get_covers().row_count() != 4 || s.get_covers().iter().any(|i| i.size().width == 0)
            {
                return Ok(Wait);
            }
            evidence(ui, "imported")?;
            let index = s
                .get_players()
                .iter()
                .position(|label| label == "Noa")
                .ok_or("Noa missing")?;
            s.set_source(index as i32);
            s.invoke_refresh(0);
        }
        _ => {
            check(
                s.get_total() == 1
                    && s.get_rows().row_count() == 1
                    && s.get_rows()
                        .row_data(0)
                        .is_some_and(|row| row.played == "26 Jun 2026")
                    && s.get_players()
                        .row_data(s.get_source() as usize)
                        .is_some_and(|name| name == "Noa"),
                "filtered imported score",
            )?;
            if !s
                .get_covers()
                .row_data(0)
                .is_some_and(|i| i.size().width > 0)
            {
                return Ok(Wait);
            }
            evidence(ui, "filtered")?;
            return Ok(Done);
        }
    }
    Ok(Advance)
}

fn poster(set: &std::path::Path, i: u32) -> Result<()> {
    let poster = image::RgbImage::from_fn(320, 180, |x, y| {
        let hue = (i * 53) % 130;
        let ridge = 75 + (x + 23 * i).abs_diff(160 + i * 21) / 3;
        let color = if (x as i32 - 218).pow(2) + (y as i32 - 62).pow(2) < 30 * 30 {
            [255, 235, 176]
        } else if y > ridge {
            [26, 39, 75]
        } else {
            [
                (55 + hue + y / 3) as u8,
                (90 + y / 2) as u8,
                (230 - hue / 2) as u8,
            ]
        };
        image::Rgb(color)
    });
    poster.write_to(
        &mut File::create_new(set.join(format!("{i}.png")))?,
        image::ImageFormat::Png,
    )?;
    Ok(())
}

fn seed_artwork() -> Result<()> {
    let (root, _) = sandbox()?;
    let set = root.join(SET);
    let exports = root.join("fixture/Replays");
    std::fs::create_dir(&exports)?;
    check(
        osu_media::pinned_directory(&exports) && osu_media::pinned_directory(&set),
        "unsafe artwork fixture",
    )?;
    for i in 0..25u32 {
        let title = ["Azure", "Crescent", "Dawn", "Estuary", "Florence"][i as usize % 5];
        let chart = NORMAL
            .replace("Title:Harbor", &format!("Title:{title} {:02}", i / 5 + 1))
            .replace("BeatmapSetID:7", &format!("BeatmapSetID:{}", 20 + i))
            .replace(
                "[TimingPoints]",
                &format!("[Events]\n0,0,\"{i}.png\",0,0\n[TimingPoints]"),
            );
        File::create_new(set.join(format!("{i}.osu")))?.write_all(chart.as_bytes())?;
        File::create_new(exports.join(format!("{title}-{i:02}.osr")))?
            .write_all(&recording(&chart)?)?;
        poster(&set, i)?;
    }
    shared_profile()?.refresh_beatmaps()?;
    Ok(())
}

thread_local! {
    static GRID: std::cell::RefCell<Option<slint::Weak<crate::bindings::LinkedViewer>>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn observe_grid(grid: &crate::bindings::LinkedViewer) {
    GRID.with(|cell| cell.replace(Some(grid.as_weak())));
}

fn grid_window() -> Result<crate::bindings::LinkedViewer> {
    GRID.with(|cell| cell.borrow().as_ref().and_then(slint::Weak::upgrade))
        .ok_or_else(|| "Missing linked grid".into())
}

fn evidence(ui: &impl ComponentHandle, name: &str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let start = Instant::now();
    crate::smoke::capture(ui, dir.path(), name)?;
    eprintln!(
        "Capture {name} with PNG (ms) {}",
        start.elapsed().as_millis()
    );
    eprintln!("Artwork evidence {name} {}", dir.keep().display());
    Ok(())
}

fn artwork_replays(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<ReplayManagerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    match phase {
        0 => {
            s.invoke_change_view(true);
            s.invoke_refresh();
        }
        1 => {
            check(
                s.get_total() == 25 && s.get_files().row_count() == 12,
                "initial replay page",
            )?;
            s.invoke_page(1);
            s.invoke_inspect(2);
            s.invoke_select_page();
            s.invoke_resize(1);
            check(
                s.get_current() == 14 && s.get_page_size() == 24 && s.get_count() == 12,
                "resize keeps inspection and marks",
            )?;
            s.invoke_page(1);
            check(
                s.get_current() == -1 && s.get_count() == 0 && s.get_files().row_count() == 1,
                "final page clears inspection and marks",
            )?;
            s.invoke_resize(2);
            check(s.get_files().row_count() == 25, "enlarged replay page")?;
            s.invoke_resize(0);
        }
        _ => {
            if !s.get_covers().iter().all(|img| img.size().width > 0) {
                return Ok(Wait);
            }
            check(
                s.get_covers().row_count() == 12,
                "cover count after rapid replay paging",
            )?;
            evidence(ui, "replay-manager")?;
            let mut limits = vec![slint::SharedString::default(); 11];
            limits[0] = "99".into();
            limits[1] = "1".into();
            check(
                !s.invoke_validate_filters(slint::ModelRc::from(limits.as_slice()), 0)
                    .is_empty(),
                "invalid star interval",
            )?;
            limits[1] = "".into();
            s.set_limits(slint::ModelRc::from(limits.as_slice()));
            s.invoke_filter(false);
            check(
                s.get_total() == 0 && s.get_constrained(),
                "exclude unrated recordings",
            )?;
            s.set_limits(crate::play_filters::Filters::default().fields());
            s.invoke_filter(false);
            check(
                s.get_total() == 25 && !s.get_constrained(),
                "reset replay filters",
            )?;
            s.set_editing_filters(true);
            evidence(ui, "replay-filters")?;
            // Exercise a real edit, not only the host callback, on the compact fixture.
            use slint::platform::{PointerEventButton, WindowEvent};
            let window = ui.window();
            let size = window.size().to_logical(window.scale_factor());
            if (size.width - 480.).abs() < 1. && (size.height - 800.).abs() < 1. {
                let click = |x, y| {
                    let position = slint::LogicalPosition::new(x, y);
                    let button = PointerEventButton::Left;
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed { position, button });
                    window.dispatch_event(WindowEvent::PointerReleased { position, button });
                };
                click(165., 182.);
                for _ in 0..2 {
                    window.dispatch_event(WindowEvent::KeyPressed { text: "9".into() });
                    window.dispatch_event(WindowEvent::KeyReleased { text: "9".into() });
                }
                click(425., 100.);
                check(
                    !s.get_editing_filters()
                        && s.get_total() == 0
                        && s.get_limits().row_data(0).is_some_and(|v| v == "99"),
                    "edited star minimum applied from filter controls",
                )?;
            } else {
                s.set_editing_filters(false);
            }
            return Ok(Done);
        }
    }
    Ok(Advance)
}

fn artwork_collections(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<CollectionManagerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    match phase {
        0 => s.invoke_run("catalog".into(), 0),
        1 => {
            check(s.get_rows().row_count() == 20, "initial catalog page")?;
            s.invoke_run("next".into(), 0);
        }
        2 => {
            check(
                s.get_page_index() == 1 && s.get_rows().row_count() == 7,
                "last catalog page",
            )?;
            s.invoke_run("resize".into(), 2);
        }
        _ => {
            check(
                s.get_page_size() == 80
                    && s.get_page_index() == 0
                    && s.get_rows().row_count() == 27,
                "resize catalog to first page",
            )?;
            if s.get_covers()
                .iter()
                .filter(|img| img.size().width > 0)
                .count()
                != 25
            {
                return Ok(Wait);
            }
            for (index, title) in s.get_titles().iter().enumerate() {
                let image = s.get_covers().row_data(index).ok_or("no cover slot")?;
                if title == "Harbor" {
                    check(image.size().width == 0, "absent map art must remain empty")?;
                    continue;
                }
                let (name, number) = title.split_once(' ').ok_or("unexpected fixture title")?;
                let i = ["Azure", "Crescent", "Dawn", "Estuary", "Florence"]
                    .iter()
                    .position(|&label| label == name)
                    .ok_or("unexpected fixture")?
                    + (number.parse::<usize>()? - 1) * 5;
                let pixels = image.to_rgba8().ok_or("no art pixels")?;
                check(
                    pixels.as_bytes()[0] == (55 + (i * 53) % 130) as u8,
                    "artwork follows catalog sort and resize",
                )?;
            }
            evidence(ui, "collection-manager")?;
            return Ok(Done);
        }
    }
    Ok(Advance)
}

fn artwork_maps(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<BeatmapExplorerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    match phase {
        0 => {
            s.set_list_view(true);
            s.invoke_run("refresh".into(), 0, 0., 0.);
        }
        1 => {
            check(s.get_rows().row_count() == 20, "initial difficulty page")?;
            s.invoke_run("page".into(), 1, 0., 0.);
        }
        2 => {
            check(
                s.get_page_index() == 1 && s.get_rows().row_count() == 7,
                "last difficulty page",
            )?;
            s.invoke_run("resize".into(), 0, 0., 0.);
        }
        3 => {
            check(
                s.get_page_index() == 0 && s.get_rows().row_count() == 10,
                "resize difficulty list to first page",
            )?;
            let index = s
                .get_rows()
                .iter()
                .position(|row| !row.contains("Harbor"))
                .ok_or("no art row")?;
            s.invoke_run("select".into(), index as i32, 0., 0.);
        }
        _ => {
            if s.get_cover().size().width == 0 {
                return Ok(Wait);
            }
            evidence(ui, "beatmap-explorer")?;
            return Ok(Done);
        }
    }
    Ok(Advance)
}

fn replay_manager(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<ReplayManagerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    if phase == 0 {
        check(s.get_loaded(), "automatic registered replay inventory")?;
        let preference = sandbox()?.0.join("replay-manager.view.v1");
        for (cards, expected) in [(true, b"cards"), (false, b"table")] {
            s.invoke_change_view(cards);
            check(
                s.get_cards() == cards
                    && osu_media::read_file(&preference, 5)?.as_slice() == expected,
                "persist replay view preference",
            )?;
        }

        return Ok(Advance);
    }
    if phase == 1 {
        check(
            s.get_loaded()
                && s.get_files().row_count() == 1
                && s.get_players()
                    .row_data(0)
                    .is_some_and(|p| p.starts_with("ABC ")),
            "group matching registered exports",
        )?;
        s.set_editor("create".into());
        s.set_name(" Practice ".into());
        s.invoke_apply_edit();
        check(
            s.get_active() == 1
                && s.get_library() == 3
                && s.get_list_names()
                    .row_data(1)
                    .is_some_and(|v| v == "Favorites")
                && s.get_list_names()
                    .row_data(2)
                    .is_some_and(|v| v == "Multiple copies")
                && s.get_list_names()
                    .row_data(3)
                    .is_some_and(|v| v == "Practice (0)"),
            "session list",
        )?;
        s.set_editor("rename".into());
        s.set_name("Finals".into());
        s.invoke_apply_edit();
        check(
            s.get_destinations()
                .row_data(0)
                .is_some_and(|v| v == "Finals"),
            "renamed list destination",
        )?;
        s.set_editor("create".into());
        s.set_name(" finals ".into());
        s.invoke_apply_edit();
        check(
            s.get_status().contains("already in use") && s.get_destinations().row_count() == 1,
            "reject duplicate list without changing destinations",
        )?;
        s.invoke_open_list(2);
        s.invoke_inspect(0);
        check(
            s.get_current() == 0 && s.get_copies().row_count() == 3 && s.get_copy_index() == 0,
            "multiple copies require an explicit choice",
        )?;
        let index = s
            .get_copies()
            .iter()
            .position(|label| label.ends_with("second.osr"))
            .ok_or("missing second export")?;
        s.invoke_choose_copy(i32::try_from(index)?);
        s.invoke_favorite(false);
        check(
            s.get_starred() && s.get_can_undo() && s.get_detail().ends_with("second.osr"),
            "favorite chosen recording",
        )?;
        s.invoke_toggle(0);
        s.set_editor("add".into());
        s.invoke_apply_edit();
        check(
            s.get_count() == 0
                && s.get_list_names()
                    .row_data(3)
                    .is_some_and(|v| v == "Finals (1)"),
            "add selected recording once",
        )?;
        s.invoke_open_list(3);
        s.invoke_inspect(0);
        s.invoke_toggle(0);
        // Require the refresh to repopulate the inspector, even if file order changes.
        s.set_detail("".into());
        s.invoke_refresh();
        check(s.get_busy(), "refresh edited replay library")?;
        return Ok(Advance);
    }
    check(
        s.get_files().row_count() == 1
            && s.get_library() == 3
            && s.get_missing() == 0
            && s.get_current() == 0
            && s.get_count() == 1
            && s.get_starred()
            && s.get_copy_index() > 0
            && s.get_detail().ends_with("second.osr")
            && s.get_detail().contains("456789"),
        "refresh retains list, selection, favorite and chosen copy",
    )?;
    s.set_editor("remove".into());
    s.invoke_apply_edit();
    check(
        s.get_files().row_count() == 0
            && s.get_list_names()
                .row_data(3)
                .is_some_and(|v| v == "Finals (0)"),
        "remove from list",
    )?;
    s.invoke_open_list(1);
    check(
        s.get_files().row_count() == 1,
        "list removal preserves favorite",
    )?;
    s.invoke_favorite(true);
    check(
        !s.get_has_favorites() && !s.get_can_undo() && s.get_files().row_count() == 0,
        "undo favorite",
    )?;
    s.invoke_open_list(0);
    check(s.get_files().row_count() == 1, "edits preserve recording")?;
    Ok(Done)
}

fn replay(ui: &Toolbox, phase: usize) -> Result<Step> {
    let p = ui.global::<Player>();
    if p.get_loading() {
        return Ok(Wait);
    }
    match phase {
        0 => p.invoke_open("sample".into()),
        1 => {
            check(
                p.get_duration() > 0. && p.get_title().contains("Sample"),
                "sample timeline",
            )?;
            check(
                ui.global::<crate::bindings::TimelineState>()
                    .get_density()
                    .size()
                    .width
                    == 1200,
                "object density strip",
            )?;
            p.set_frame(Default::default());
            p.invoke_seek(p.get_duration() / 2.);
        }
        2 => {
            let size = p.get_frame().size();
            if size.width == 0 {
                return Ok(Wait);
            }
            check(
                (size.width, size.height) == (1122, 631)
                    && (p.get_time() - p.get_duration() / 2.).abs() < 0.01,
                "seek and render sample",
            )?;
            ui.set_viewer_section("options".into());
        }
        3 => {
            let options = ui.global::<crate::bindings::ViewerOptions>();
            options.set_quality(0.5);
            options.set_muted(true);
            options.set_unlimited(true);
            options.set_flying_notes(false);
            options.set_cursor_size(1.5);
            ui.global::<crate::bindings::MetricsState>().set_corner(2);
            check(p.get_muted(), "viewer transport follows mute")?;
            ui.set_viewer_section("viewer".into());
        }
        4 => {
            let size = p.get_frame().size();
            if size.width != 561 {
                return Ok(Wait);
            }
            check(
                size.height == 316 && !p.get_playing(),
                "paused scale change",
            )?;
            ui.global::<crate::bindings::ViewerOptions>()
                .set_quality(1.);
        }
        5 => {
            if p.get_frame().size().width != 1122 {
                return Ok(Wait);
            }
            let b = ui.global::<crate::bindings::Bookmarks>();
            if b.get_busy() {
                return Ok(Wait);
            }
            b.invoke_add("Review phrase".into());
        }
        6 => {
            let b = ui.global::<crate::bindings::Bookmarks>();
            if b.get_busy() {
                return Ok(Wait);
            }
            let mark = b.get_moments().row_data(0).ok_or("bookmark missing")?;
            check(
                mark.note == "Review phrase" && mark.time == (p.get_duration() / 2.).round() as i32,
                "bookmark note and time",
            )?;
            ui.set_viewer_section("bookmarks".into());
            b.invoke_remove(mark.time);
        }
        7 => {
            let b = ui.global::<crate::bindings::Bookmarks>();
            if b.get_busy() {
                return Ok(Wait);
            }
            check(b.get_moments().row_count() == 0, "bookmark removal")?;
            ui.set_viewer_section("viewer".into());
        }
        8 => {
            // The section-change handler pauses both transports on the next event turn.
            check(!p.get_playing(), "return from bookmarks paused")?;
            p.invoke_seek(1000.);
            p.invoke_mark_start();
            p.invoke_seek(1800.);
            p.invoke_mark_end();
            check(
                !p.get_looping() && p.get_loop_start() == 1000. && p.get_loop_end() == 1800.,
                "loop markers without activation",
            )?;
            p.invoke_toggle_loop();
            p.invoke_seek(1799.);
            p.set_playing(true);
        }
        9 => {
            if p.get_time() >= 1799. {
                return Ok(Wait);
            }
            if p.get_time() <= 1000. {
                return Ok(Wait);
            }
            check(
                p.get_playing() && p.get_time() < 1800.,
                "loop returned to selection and advanced",
            )?;
            p.set_playing(false);
            shared_profile()?.refresh_beatmaps()?;
            p.invoke_browse(1);
            p.set_library_query("no-such-map".into());
            p.invoke_library(0, 0);
            p.set_library_query("Harbor".into());
            p.invoke_library(0, 0);
        }
        10 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() == 2,
                "installed beatmaps and stale search rejection",
            )?;
            if std::env::args_os().any(|s| s == "--library-evidence") {
                let dir = tempfile::tempdir()?;
                crate::smoke::capture(ui, dir.path(), "library")?;
                eprintln!("Library evidence {}", dir.keep().display());
            }
            p.invoke_library(2, 0);
        }
        11 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                !p.get_library_visible() && p.get_title().contains("Harbor"),
                "installed Auto playback",
            )?;
            check(
                p.get_automatic()
                    && !p.get_looping()
                    && p.get_loop_start() == 0.
                    && p.get_loop_end() == 0.,
                "replacement resets loop",
            )?;
            p.invoke_browse(0);
        }
        12 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() > 0,
                "installed replay search",
            )?;
            check(
                p.get_library_rows()
                    .iter()
                    .all(|r| r.contains("★") && r.contains(" pp")),
                "verified replay rating or explicit unavailable",
            )?;
            let mut limits = vec![slint::SharedString::default(); 11];
            limits[0] = "99".into();
            p.set_limits(slint::ModelRc::from(limits.as_slice()));
            p.invoke_library(0, 0);
        }
        13 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() == 0
                    && p.get_library_offset() == 0
                    && p.get_constrained(),
                "replay filters exclude unavailable ratings",
            )?;
            p.set_limits(crate::play_filters::Filters::default().fields());
            p.invoke_library(0, 0);
        }
        14 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() > 0 && !p.get_constrained(),
                "reset replay filters restores playable IDs",
            )?;
            p.invoke_library(2, 0);
        }
        15 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                !p.get_library_visible() && p.get_title().contains("Normal") && !p.get_automatic(),
                "installed replay exact revision",
            )?;
            // This recording is only a few milliseconds long.
            p.invoke_seek(1.);
            check(p.get_time() == 1., "seek before Auto preview")?;
            p.invoke_open("toggle-auto".into());
        }
        16 => {
            if p.get_loading() {
                return Ok(Wait);
            }
            check(
                p.get_automatic() && p.get_can_return() && p.get_time() == 1.,
                "Watch Auto keeps position",
            )?;
            p.invoke_open("toggle-auto".into());
        }
        17 => {
            check(
                !p.get_automatic() && !p.get_can_return() && p.get_time() == 1.,
                "return from Auto keeps position",
            )?;
            if !std::env::args_os().any(|arg| arg == "--viewer-pages") {
                return Ok(Done);
            }
            evidence(ui, "playback")?;
            println!("Viewer click options");
        }
        18 => {
            if ui.get_viewer_section() != "options" {
                return Ok(Wait);
            }
            evidence(ui, "options")?;
            println!("Viewer click mute");
        }
        19 => {
            check(
                ui.get_viewer_section() == "options",
                "mute stays inside options",
            )?;
            if p.get_muted() {
                return Ok(Wait);
            }
            println!("Viewer click volume");
        }
        20 => {
            let options = ui.global::<crate::bindings::ViewerOptions>();
            if options.get_master() > 0.33 {
                return Ok(Wait);
            }
            evidence(ui, "volume")?;
            options.set_muted(true);
            println!("Viewer click close");
        }
        21 => {
            if ui.get_viewer_section() != "viewer" {
                return Ok(Wait);
            }
            println!("Viewer click search");
        }
        22 => {
            if !p.get_library_visible() || p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_kind() == 0 && p.get_library_rows().row_count() > 0,
                "sidebar opens installed replays",
            )?;
            println!("Viewer click include");
        }
        23 => {
            if !p.get_include_maps() || p.get_library_busy() {
                return Ok(Wait);
            }
            let results = p.get_library_summaries();
            check(
                results.iter().any(|r| r.automatic) && results.iter().any(|r| !r.automatic),
                "interleaved replay and Auto results",
            )?;
            evidence(ui, "blended")?;
            println!("Viewer click copy");
        }
        24 => {
            if !p.get_copy_visible() || p.get_copy_busy() {
                return Ok(Wait);
            }
            check(
                p.get_copy_revision().len() == 32
                    && p.get_copy_title().contains("Normal")
                    && p.get_copy_labels().row_count() > 0,
                "copy confirmation identifies difficulty",
            )?;
            p.set_copy_name("Replay search test".into());
            evidence(ui, "copy")?;
            p.invoke_save_copy();
        }
        25 => {
            if p.get_copy_busy() {
                return Ok(Wait);
            }
            check(
                p.get_copy_done() && p.get_copy_notice(),
                "new copy saved and acknowledged",
            )?;
            p.set_copy_visible(false);
            p.set_copy_notice(false);
            p.set_include_maps(false);
            p.invoke_library(0, 0);
        }
        26 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            let idx = p
                .get_collection_names()
                .iter()
                .position(|c| c.contains("Replay search test"))
                .ok_or("Missing picker copy")?;
            p.set_collection_index(idx as i32);
            p.set_collection_id(
                p.get_collection_ids()
                    .row_data(idx)
                    .ok_or("Missing copy ID")?,
            );
            p.set_collection_revision(
                p.get_collection_versions()
                    .row_data(idx)
                    .ok_or("Missing copy version")?,
            );
            p.set_library_origin(2);
            p.invoke_library(0, 0);
        }
        27 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_summaries().row_count() > 0
                    && p.get_library_summaries()
                        .iter()
                        .all(|r| r.revision == p.get_copy_revision() && !r.automatic),
                "export and copy filters constrain the exact revision",
            )?;
            p.set_collection_id(Default::default());
            p.set_collection_revision(Default::default());
            p.set_collection_index(0);
            p.set_library_origin(0);
            let player = p
                .get_library_players()
                .iter()
                .position(|name| name.contains("ABC"))
                .ok_or("no replay player")?;
            p.set_library_player(player as i32);
            p.set_library_client(1);
            p.set_library_query("ABC".into());
            p.invoke_library(0, 0);
        }
        28 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() > 0 && p.get_library_player() > 0,
                "filtered replay library",
            )?;
            evidence(ui, "search")?;
            println!("Viewer click filters");
        }
        29 => {
            if !p.get_editing_filters() {
                return Ok(Wait);
            }
            evidence(ui, "filters")?;
            p.set_editing_filters(false);
            println!("Viewer click windows");
        }
        30 => {
            if ui.get_viewer_section() != "compare" || p.get_library_visible() {
                return Ok(Wait);
            }
            evidence(ui, "windows")?;
            println!("Input {phase} -1");
        }
        31 => {
            if !p.get_library_visible() || p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() > 0
                    && p.get_library_query() == "ABC"
                    && p.get_library_player() > 0
                    && p.get_library_client() == 1,
                "back restores filtered replay library",
            )?;
            println!("Input {phase} 1");
        }
        32 => {
            if ui.get_viewer_section() != "compare" || p.get_library_visible() {
                return Ok(Wait);
            }
            p.set_paired(true);
            println!("Viewer click add");
        }
        33 => {
            if !p.get_library_visible() {
                return Ok(Wait);
            }
            crate::smoke::key(ui, "a".into());
            check(
                p.get_library_query() == "a",
                "replay search takes first key over previous query",
            )?;
        }
        34 => {
            if !p.get_library_visible() || p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_slot() == 1 && p.get_library_rows().row_count() > 0,
                "add replay targets B",
            )?;
            p.invoke_library(2, 0);
        }
        35 => {
            if p.get_library_busy() || p.get_library_visible() {
                return Ok(Wait);
            }
            check(
                p.get_compare() && p.get_linked() && p.get_label_b() == "ABC" && p.get_time() == 1.,
                "B opens in synced grid",
            )?;
            check(
                p.get_paired()
                    && p.get_results().row_count() == 4
                    && p.get_offsets().row_count() == 4,
                "paired layout and track metadata survive Add",
            )?;
            check(
                ui.get_viewer_section() == "compare",
                "select replay returns to Linked windows",
            )?;
            p.set_paired(false);
            p.set_linked(false);
            p.set_preview_slot(1);
        }
        36 => {
            if p.get_tile_a().size().width == 0 {
                return Ok(Wait);
            }
            evidence(ui, "track-b")?;
            let (root, _) = sandbox()?;
            let folder = root.join("fixture/Skins/Quartz");
            std::fs::create_dir(root.join("fixture/Skins"))?;
            std::fs::create_dir(&folder)?;
            std::fs::write(folder.join("skin.ini"), b"[General]\nName: Quartz")?;
            println!("Viewer click skin");
        }
        37 => {
            if !p.get_library_visible() {
                return Ok(Wait);
            }
            check(
                p.get_library_kind() == 2 && p.get_library_slot() == 1,
                "skin picker targets B",
            )?;
            crate::smoke::key(ui, "q".into());
            check(p.get_library_query() == "q", "skin search takes first key")?;
        }
        38 => {
            if p.get_library_busy() {
                return Ok(Wait);
            }
            check(
                p.get_library_rows().row_count() == 1,
                "skin search matches Quartz",
            )?;
            p.invoke_library(2, 0);
        }
        39 => {
            if p.get_library_busy() || p.get_library_visible() {
                return Ok(Wait);
            }
            check(
                ui.get_viewer_section() == "compare" && p.get_preview_slot() == 1,
                "apply skin returns to Linked windows on B",
            )?;
        }
        40 => {
            if p.get_stats_b().skin != "Quartz" {
                return Ok(Wait);
            }
            evidence(ui, "linked-skin")?;
            p.invoke_open("auto-b".into());
        }
        41 => {
            check(
                p.get_label_b() == "Auto" && p.get_name() == "ABC" && p.get_time() == 1.,
                "Auto replaces only B",
            )?;
            p.set_tile_a(Default::default());
            p.set_loop_start(0.);
            p.set_loop_end(p.get_duration());
            p.set_looping(true);
            p.set_playing(true);
        }
        42 => {
            if p.get_tile_a().size().width == 0 || p.get_time() < 120. {
                return Ok(Wait);
            }
            check(
                p.get_playing() && !p.get_linked() && p.get_preview_slot() == 1,
                "Auto B plays with grid closed",
            )?;
            evidence(ui, "playing-b")?;
            p.set_playing(false);
            p.set_looping(false);
            p.set_tile_a(Default::default());
            p.invoke_seek(1.);
        }
        43 => {
            if p.get_tile_a().size().width == 0 {
                return Ok(Wait);
            }
            evidence(ui, "paused-b")?;
            ui.set_viewer_section("inputs".into());
        }
        44 => {
            evidence(ui, "inputs")?;
            p.set_playing(true);
            p.set_looping(true);
            ui.set_viewer_section("viewer".into());
        }
        45 => {
            check(p.get_playing(), "All inputs to Viewer keeps playing")?;
            if p.get_time() < 80. {
                return Ok(Wait);
            }
            ui.set_viewer_section("compare".into());
        }
        46 => {
            check(p.get_playing(), "Viewer to Linked windows keeps playing")?;
            ui.set_viewer_section("inputs".into());
        }
        47 => {
            check(
                p.get_playing(),
                "Linked windows to All inputs keeps playing",
            )?;
            p.set_paired(true);
            p.set_linked(true);
            ui.set_viewer_section("compare".into());
        }
        48 => {
            if !p.get_linked() || p.get_tile_a().size().width == 0 {
                return Ok(Wait);
            }
            let grid = grid_window()?;
            let remote = grid.global::<Player>();
            if !remote.get_paired() || remote.get_tile_b().size().width == 0 {
                return Ok(Wait);
            }
            // The owner can publish both tile textures before the new FemtoVG
            // window has a device and queue. Retry on the next bounded workflow
            // tick, without skipping the screenshot or masking other failures.
            if let Err(error) = evidence(&grid, "grid-pair") {
                if error
                    .to_string()
                    .contains("take_snapshot is not supported by this FemtoVG backend")
                {
                    grid.window().request_redraw();
                    return Ok(Wait);
                }
                return Err(error);
            }
            p.set_playing(false);
            ui.window().set_minimized(true);
        }
        49 => {
            if !ui.window().is_minimized() {
                return Ok(Wait);
            }
            grid_window()?.global::<Player>().invoke_seek(1.);
        }
        50 => {
            let grid = grid_window()?;
            let remote = grid.global::<Player>();
            if remote.get_time() != 1. {
                return Ok(Wait);
            }
            remote.invoke_open("grid-four".into());
            remote.invoke_open("toggle".into());
        }
        51 => {
            let grid = grid_window()?;
            let remote = grid.global::<Player>();
            if remote.get_paired()
                || remote.get_time() < 100.
                || remote.get_tile_d().size().width == 0
            {
                return Ok(Wait);
            }
            check(
                ui.window().is_minimized() && p.get_playing() && p.get_linked(),
                "grid keeps time while owner is minimized",
            )?;
            evidence(&grid, "grid-four")?;
            ui.window().set_minimized(false);
        }
        _ => {
            if ui.window().is_minimized() {
                return Ok(Wait);
            }
            p.set_paired(false);
            p.set_linked(false);
            p.set_playing(false);
            p.set_looping(false);
            ui.set_viewer_section("viewer".into());
            return Ok(Done);
        }
    }
    Ok(Advance)
}

fn skin(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<SkinStudioState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    const EDIT: &str = "[General]\nName: Fixture\n";
    let command = match phase {
        0 => "New skin",
        1 => {
            check(
                s.get_selected() == "skin.ini" && s.get_content().contains("Name: New skin 1"),
                "new skin defaults",
            )?;
            s.set_content(EDIT.into());
            s.set_modified(true);
            "Apply"
        }
        2 => {
            check(
                s.get_content() == EDIT && s.get_undoable(),
                "apply skin text",
            )?;
            "Undo"
        }
        3 => {
            check(
                s.get_content().contains("Name: New skin 1") && s.get_redoable(),
                "undo skin text",
            )?;
            "Redo"
        }
        4 => {
            check(
                s.get_content() == EDIT && !s.get_redoable(),
                "redo skin text",
            )?;
            ui.set_viewer_section("studio".into());
            ui.global::<crate::bindings::StudioState>()
                .invoke_request("sample".into(), 3);
            return Ok(Advance);
        }
        _ => {
            let stage = ui.global::<crate::bindings::StudioState>();
            if stage.get_busy() || stage.get_drawing() || stage.get_frame().size().width == 0 {
                return Ok(Wait);
            }
            check(
                stage.get_duration() > 0. && s.get_content() == EDIT,
                "preview preserves working copy",
            )?;
            ui.set_viewer_section("viewer".into());
            return Ok(Done);
        }
    };
    s.invoke_run(command.into(), "".into());
    Ok(Advance)
}

fn tournament(ui: &Toolbox, _: usize) -> Result<Step> {
    let s = ui.global::<TournamentClientState>();
    s.set_left("Blue".into());
    s.set_right("Gold".into());
    s.invoke_act("start".into(), 0);
    s.set_title("Fixture".into());
    s.set_a("850000".into());
    s.set_b("720000".into());
    s.invoke_act("draft".into(), 0);
    check(s.get_started() && s.get_valid(), "match draft")?;
    s.invoke_act("record".into(), 0);
    check(
        (s.get_lp(), s.get_rp()) == (1, 0) && s.get_failure().is_empty(),
        "record result",
    )?;
    let name = if ui.get_standalone() {
        "tournament-standalone.json"
    } else {
        "tournament.json"
    };
    let path = crate::data_root()
        .ok_or("missing sandbox")?
        .join("osu-toolbox")
        .join(name);
    let saved: serde_json::Value = serde_json::from_slice(&osu_media::read_file(&path, 4 << 20)?)?;
    check(
        saved["games"][0]["totals"][0] == "850000",
        "persisted match score",
    )?;
    s.invoke_act("undo".into(), 0);
    check(
        s.get_lp() == 0 && s.get_a() == "850000",
        "restore draft after undo",
    )?;
    Ok(Done)
}

/// Drive the connected window on its UI thread, preserving the first failed assertion.
///
/// # Errors
/// Returns an error for unsafe storage, a failed check, timeout or premature window close.
pub fn run(ui: &Toolbox) -> Result<()> {
    seed_catalog()?;
    let standalone = ui.get_standalone();
    let route = ui.get_route();
    let artwork = std::env::args_os().any(|s| s == "--artwork-evidence");
    let scores = std::env::args_os().any(|s| s == "--score-evidence");
    if scores
        || artwork
        || !standalone
        || matches!(
            route.as_str(),
            "beatmap-auditor" | "beatmap-explorer" | "replay-manager" | "replay-viewer"
        )
    {
        if scores {
            let chart = NORMAL.replace(
                "[TimingPoints]",
                "[Events]\n0,0,\"0.png\",0,0\n[TimingPoints]",
            );
            seed_maps(&chart)?;
            seed_scores(&chart)?;
        } else {
            seed_maps(NORMAL)?;
        }
    }
    let viewer_pages = std::env::args_os().any(|s| s == "--viewer-pages");
    if viewer_pages || (standalone && route == "replay-viewer") {
        shared_profile()?.refresh_beatmaps()?;
    }
    if !artwork
        && !scores
        && (!standalone || matches!(route.as_str(), "replay-manager" | "replay-viewer"))
    {
        seed_recordings()?;
    }
    if artwork {
        seed_artwork()?;
        ui.global::<crate::bindings::ThemeState>().set_choice(
            if std::env::args_os().any(|s| s == "--light") {
                2
            } else {
                1
            },
        );
    }
    if scores {
        ui.global::<crate::bindings::ThemeState>().set_choice(
            if std::env::args_os().any(|s| s == "--light") {
                2
            } else {
                1
            },
        );
    }
    if !standalone && (scores || artwork || std::env::args_os().any(|s| s == "--navigation-test")) {
        // Evidence-only suites skip the viewer case but still verify preference restart.
        let options = ui.global::<crate::bindings::ViewerOptions>();
        options.set_muted(true);
        options.set_unlimited(true);
        options.set_flying_notes(false);
        options.set_cursor_size(1.5);
        options.set_quality(1.);
        ui.global::<crate::bindings::MetricsState>().set_corner(2);
    }
    let local = std::env::args_os().any(|s| s == "--score-snapshot");
    if local {
        check(
            standalone && route == "score-explorer" && !scores && !artwork,
            "snapshot requires standalone offline workflow",
        )?;
        let (_, home) = sandbox()?;
        let dest = home.join("score-explorer-v1");
        std::fs::create_dir(&dest)?;
        let from = std::path::PathBuf::from(
            std::env::var_os("TOOLBOX_SCORE_SNAPSHOT").ok_or("missing snapshot")?,
        );
        check(osu_media::pinned_directory(&from), "unsafe snapshot")?;
        for file in [".toolbox-profile", "library.sqlite"] {
            let source = osu_media::safe_file(&from, std::path::Path::new(file))
                .ok_or("invalid snapshot")?;
            std::fs::copy(source, dest.join(file))?;
        }
        if std::env::args_os().any(|s| s == "--score-snapshot-artwork") {
            // Use the copied catalog only with the corresponding grant list.
            // No scan, download, game write or publishing to a shared profile.
            for file in ["game-folders-v1.json", "beatmaps-v1.sqlite"] {
                let source = osu_media::safe_file(&from, std::path::Path::new(file))
                    .ok_or("invalid artwork snapshot")?;
                let mut target = File::create_new(home.join(file))?;
                std::io::copy(&mut File::open(source)?, &mut target)?;
            }
        }
    }
    let navigation = std::env::args_os().any(|s| s == "--navigation-test");
    let mut cases = (if navigation {
        if std::env::args_os().any(|s| s == "--link-home") {
            HOME_LINK
        } else if std::env::args_os().any(|s| s == "--link-medal") {
            MEDAL_LINK
        } else if std::env::args_os().any(|s| s == "--link-analyzer") {
            ANALYZER_LINK
        } else if std::env::args_os().any(|s| s == "--link-manager") {
            MANAGER_LINK
        } else {
            NAVIGATION
        }
    } else if local {
        LOCAL_CASES
    } else if scores {
        SCORE_CASES
    } else if artwork {
        ARTWORK_CASES
    } else {
        WORKFLOWS
    })
    .iter()
    .copied()
    .filter(move |(name, _)| {
        (!viewer_pages || *name == "replay-viewer") && (!standalone || route.as_str() == *name)
    });
    let mut current = cases.next().ok_or("unknown standalone workflow")?;
    let result = Rc::new(RefCell::new(None));
    let completed = Rc::clone(&result);
    let weak = ui.as_weak();
    let timer = Timer::default();
    let mut phase = 0;
    let mut start = Instant::now();
    ui.set_route(current.0.into());
    timer.start(TimerMode::Repeated, Duration::from_millis(50), move || {
        // Quit is queued. A pending timer tick must not repeat the terminal
        // step with the UI state left by the preceding assertions.
        if completed.borrow().is_some() {
            return;
        }
        let Some(ui) = weak.upgrade() else { return };
        let (name, step) = current;
        let outcome = if start.elapsed()
            > Duration::from_secs(if scores || local || viewer_pages {
                90
            } else {
                30
            }) {
            if local && phase == 2 && std::env::args_os().any(|s| s == "--score-snapshot-artwork") {
                Err("no matching cover loaded on page two".into())
            } else {
                if navigation {
                    let scores = ui.global::<ScoreExplorerState>();
                    eprintln!(
                        "Navigation stalled on {} back={} forward={} busy={} choosing={}",
                        ui.get_page_key(),
                        scores.get_can_back(),
                        scores.get_can_forward(),
                        scores.get_busy(),
                        scores.get_choosing()
                    );
                }
                Err("timed out waiting for callback".into())
            }
        } else {
            step(&ui, phase)
        };
        let finished = match outcome {
            Ok(Wait) => return,
            Ok(Advance) => {
                if scores || artwork || local {
                    eprintln!(
                        "Evidence {name} phase {phase} elapsed (ms) {}",
                        start.elapsed().as_millis()
                    );
                    start = Instant::now();
                }
                // Bound each external input separately. The software launcher
                // may need several seconds per paint in a debug build.
                if navigation {
                    start = Instant::now();
                }
                phase += 1;
                return;
            }
            Ok(Done) => {
                println!("Passed {name}");
                if let Some(next) = cases.next() {
                    current = next;
                    phase = 0;
                    start = Instant::now();
                    ui.set_route(current.0.into());
                    return;
                }
                Ok(())
            }
            Err(error) => Err(format!("{name} phase {phase}: {error}")),
        };
        completed.replace(Some(finished));
        if slint::quit_event_loop().is_err() {
            let _ = ui.hide();
        }
    });
    ui.run()?;
    result
        .take()
        .ok_or("window closed before workflows finished")??;
    Ok(())
}

const HOME_LINK: &[Workflow] = &[("", launcher_link)];
fn launcher_link(ui: &Toolbox, phase: usize) -> Result<Step> {
    match phase {
        0 => ui.set_home_query("Score Explorer".into()),
        1 => {
            if std::env::args_os().any(|s| s == "--link-screenshots") {
                evidence(ui, "home")?;
            }
            println!("Click home");
        }
        2 | 4 => {
            if ui.get_route().is_empty() {
                return Ok(Wait);
            }
            check(ui.get_route() == "score-explorer", "launcher destination")?;
            println!("Input {phase} -1");
        }
        3 | 5 => {
            if !ui.get_route().is_empty() {
                return Ok(Wait);
            }
            check(
                ui.get_home_query() == "Score Explorer",
                "launcher search restored",
            )?;
            if phase == 5 {
                return Ok(Done);
            }
            println!("Input {phase} 1");
        }
        _ => return Err("unexpected launcher test phase".into()),
    }
    Ok(Advance)
}

const MANAGER_LINK: &[Workflow] = &[("replay-manager", link)];
const ANALYZER_LINK: &[Workflow] = &[("playstyle-analyzer", link)];
const MEDAL_LINK: &[Workflow] = &[("medal-browser", link)];

// Replace only the native file chooser for this disposable navigation test.
pub(crate) fn analyzer_files() -> Option<Vec<std::path::PathBuf>> {
    if !std::env::args_os().any(|s| s == "--workflows")
        || !std::env::args_os().any(|s| s == "--navigation-test")
        || !std::env::args_os().any(|s| s == "--link-analyzer")
    {
        return None;
    }
    let (root, _) = sandbox().ok()?;
    Some(vec![
        root.join(SET).join("jump.osu"),
        root.join("fixture/Replays/jump.osr"),
    ])
}

fn link(ui: &Toolbox, phase: usize) -> Result<Step> {
    use sha2::{Digest, Sha256};
    let medal = std::env::args_os().any(|s| s == "--link-medal");
    let analyzer = std::env::args_os().any(|s| s == "--link-analyzer");
    let source = if medal {
        "medal-browser"
    } else if analyzer {
        "playstyle-analyzer"
    } else {
        "replay-manager"
    };
    let m = ui.global::<MedalBrowserState>();
    let a = ui.global::<PlaystyleAnalyzerState>();
    let r = ui.global::<ReplayManagerState>();
    let p = ui.global::<Player>();
    let s = ui.global::<ScoreExplorerState>();
    if m.get_busy() || m.get_updating() || r.get_busy() || a.get_busy() || p.get_loading() {
        return Ok(Wait);
    }
    match phase {
        0 if medal => {
            let key = Sha256::digest(b"demo");
            let path = sandbox()?.1.join(format!("medal-progress-v1-{key:x}.json"));
            File::create_new(path)?.write_all(br#"{"id":12345,"username":"Demo","updated":1700000000,"awards":[{"id":317,"earned":"2020-06-03T18:30:00Z"}]}"#)?;
            ui.global::<crate::bindings::Preferences>()
                .set_username("Demo".into());
            m.invoke_player_progress(false);
            m.invoke_load(false);
        }
        0 => {
            if analyzer {
                // Two successful hits 384 px apart, 300 ms apart. LZMA-alone:
                // 0|256|-500|0,500|64|192|5,30|64|192|0,270|448|192|10,30|448|192|0,
                const JUMP: &[u8] = &[
                    93, 0, 0, 4, 0, 255, 255, 255, 255, 255, 255, 255, 255, 0, 24, 31, 2, 67, 81,
                    3, 180, 0, 85, 87, 94, 164, 211, 124, 241, 182, 10, 42, 25, 247, 68, 210, 30,
                    245, 156, 75, 80, 69, 64, 66, 59, 106, 137, 33, 214, 150, 116, 85, 194, 220,
                    134, 64, 3, 150, 193, 79, 100, 255, 255, 182, 158, 64, 0,
                ];
                let chart = NORMAL.replace("Version:Normal", "Version:Jump") + "448,192,800,1,0\n";
                let (root, _) = sandbox()?;
                File::create_new(root.join(SET).join("jump.osu"))?.write_all(chart.as_bytes())?;
                File::create_new(root.join("fixture/Replays/jump.osr"))?
                    .write_all(&recording_with_frames(&chart, JUMP)?)?;
            }
            shared_profile()?.refresh_beatmaps()?;
            if analyzer {
                a.set_page(1);
                a.invoke_run("open".into());
            } else {
                if !r.get_loaded() {
                    return Ok(Wait);
                }
                r.set_query("ABC".into());
                r.invoke_filter(false);
            }
        }
        1 if medal => {
            m.set_query("fixture 317".into());
            m.invoke_filter();
            m.set_selected(0);
            check(
                m.get_known()
                    && m.get_nearby_available()
                    && m.get_awards().row_data(0).is_some_and(|v| !v.is_empty()),
                "cached award",
            )?;
        }
        1 if analyzer => {
            check(
                a.get_watchable().row_data(0) == Some(true),
                "analysis recording",
            )?;
        }
        1 => {
            r.invoke_inspect(0);
            r.invoke_choose_copy(1);
            check(
                r.get_current() == 0 && r.get_copy_index() == 1,
                "chosen copy",
            )?;
        }
        2 => {
            if std::env::args_os().any(|s| s == "--link-screenshots") {
                evidence(ui, source)?;
            }
            println!("Click {source}");
        }
        3 | 5 | 7 => {
            if ui.get_route() == source {
                return Ok(Wait);
            }
            if medal {
                check(
                    ui.get_route() == "score-explorer"
                        && s.get_nearby()
                        && s.get_award() == "Badge 317"
                        && s.get_award_id() == "12345",
                    "nearby award handoff",
                )?;
            } else {
                check(
                    ui.get_route() == "replay-viewer"
                        && ui.get_return_route() == source
                        && ui.get_viewer_section() == "viewer"
                        && p.get_ready()
                        && p.get_title()
                            .contains(if analyzer { "Jump" } else { "Normal" })
                        && p.get_name() == "ABC",
                    "recording handoff",
                )?;
            }
            if phase == 3 && std::env::args_os().any(|s| s == "--link-screenshots") {
                evidence(ui, "destination")?;
            }
            match phase {
                3 => println!("Input {phase} -1"),
                5 => println!("Return {source}"),
                _ => println!("Input {phase} 1"),
            }
        }
        4 | 6 | 8 => {
            if ui.get_route() != source {
                return Ok(Wait);
            }
            if medal {
                check(
                    m.get_selected() == 0
                        && m.get_query() == "fixture 317"
                        && m.get_names().row_data(0).is_some_and(|v| v == "Badge 317"),
                    "return to filtered medal",
                )?;
            } else if analyzer {
                check(
                    a.get_page() == 1
                        && a.get_recording() == 0
                        && a.get_watchable().row_data(0) == Some(true),
                    "return to analysis",
                )?;
            } else {
                check(
                    r.get_current() == 0
                        && r.get_copy_index() == 1
                        && r.get_query() == "ABC"
                        && r.get_files().row_count() == 1,
                    "return to filtered copy",
                )?;
            }
            if phase == 8 {
                if std::env::args_os().any(|s| s == "--link-screenshots") {
                    evidence(ui, "returned")?;
                }
                return Ok(Done);
            }
            let dir = if phase == 4 { 1 } else { -1 };
            println!("Input {phase} {dir}");
        }
        _ => return Err("unexpected link test phase".into()),
    }
    Ok(Advance)
}

const NAVIGATION: &[Workflow] = &[("score-explorer", navigation)];

/// Run with --workflows --navigation-test. Optional native input waits let a
/// desktop harness exercise the winit filter in the temporary profile.
fn navigation(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<ScoreExplorerState>();
    let external = std::env::args_os().any(|s| s == "--navigation-input");
    if s.get_busy() || s.get_searching() {
        return Ok(Wait);
    }
    let drive = |dir| {
        eprintln!(
            "History step {phase}: {} report {} page {} back {} forward {}",
            ui.get_page_key(),
            s.get_view(),
            s.get_page(),
            s.get_can_back(),
            s.get_can_forward()
        );
        if external {
            println!("Input {phase} {dir}");
        } else {
            s.invoke_traverse(dir);
        }
    };
    let verify = |ok: bool, reason| {
        if external && !ok {
            Ok(Wait)
        } else {
            check(ok, reason).map(|_| Advance)
        }
    };
    match phase {
        0 => {
            s.invoke_open_history(false);
            s.set_size(12);
            s.invoke_refresh(0);
        }
        1 => {
            s.invoke_checkpoint_page();
            s.invoke_refresh(1);
        }
        2 => {
            check(s.get_page() == 1, "second page")?;
            s.set_scroll_y(-70.);
            s.invoke_visit(1, Default::default(), -1);
        }
        3 => {
            check(s.get_view() == 1, "progression")?;
            ui.set_settings_open(true);
        }
        4 => {
            check(ui.get_settings_open(), "settings")?;
            drive(-1);
        }
        5 => {
            if let Wait = verify(
                !ui.get_settings_open() && s.get_view() == 1,
                "back to report",
            )? {
                return Ok(Wait);
            }
            drive(-1);
        }
        6 => {
            if let Wait = verify(s.get_view() == 0 && s.get_page() == 1, "back to page two")? {
                return Ok(Wait);
            }
            check(s.get_pending_y() == -70., "scroll restore")?;
            drive(-1);
        }
        7 => {
            if let Wait = verify(s.get_page() == 0, "back to first page")? {
                return Ok(Wait);
            }
            drive(1);
        }
        8 => {
            if let Wait = verify(s.get_page() == 1, "forward to page two")? {
                return Ok(Wait);
            }
            drive(1);
        }
        9 => {
            if let Wait = verify(s.get_view() == 1, "forward to progression")? {
                return Ok(Wait);
            }
            drive(1);
        }
        10 => {
            if let Wait = verify(ui.get_settings_open(), "forward to settings")? {
                return Ok(Wait);
            }
            drive(-1);
        }
        11 => {
            if let Wait = verify(
                !ui.get_settings_open() && s.get_view() == 1,
                "back to progression",
            )? {
                return Ok(Wait);
            }
            drive(-1);
        }
        12 => {
            if let Wait = verify(s.get_view() == 0 && s.get_page() == 1, "back to scores")? {
                return Ok(Wait);
            }
            s.set_mode(0);
            s.set_query("Afterglow".into());
            s.set_outcome(0);
            s.invoke_refresh(0);
            check(!s.get_can_forward(), "query clears abandoned branch")?;
            s.invoke_visit(2, Default::default(), -1);
        }
        13 => {
            s.set_query("other".into());
            s.invoke_refresh(0);
            drive(-1);
        }
        14 => {
            if let Wait = verify(
                s.get_view() == 0 && s.get_query() == "Afterglow" && s.get_total() == 3,
                "restore query and results",
            )? {
                return Ok(Wait);
            }
            if ui.get_standalone() {
                return Ok(Done);
            }
            ui.set_route("".into());
        }
        15 => {
            ui.set_route("replay-viewer".into());
        }
        16 => {
            ui.set_viewer_section("options".into());
        }
        17 => {
            ui.set_route("".into());
        }
        18 => {
            drive(-1);
        }
        19 => {
            if let Wait = verify(
                ui.get_route() == "replay-viewer" && ui.get_viewer_section() == "options",
                "back to options",
            )? {
                return Ok(Wait);
            }
            drive(-1);
        }
        20 => {
            if let Wait = verify(ui.get_viewer_section() == "viewer", "back to viewer")? {
                return Ok(Wait);
            }
            drive(-1);
        }
        21 => {
            if let Wait = verify(ui.get_route().is_empty(), "back to home")? {
                return Ok(Wait);
            }
            drive(-1);
        }
        22 => {
            if let Wait = verify(
                ui.get_route() == "score-explorer" && s.get_query() == "Afterglow",
                "back to filtered scores",
            )? {
                return Ok(Wait);
            }
            drive(1);
        }
        23 => {
            if let Wait = verify(ui.get_route().is_empty(), "forward to home")? {
                return Ok(Wait);
            }
            ui.set_route("chart".into());
        }
        24 => {
            check(!s.get_can_forward(), "new route discards forward")?;
            ui.global::<ChartState>().set_chart(true);
        }
        25 => {
            drive(-1);
        }
        _ => {
            if let Wait = verify(
                ui.get_route() == "chart" && !ui.global::<ChartState>().get_chart(),
                "chart tab history",
            )? {
                return Ok(Wait);
            }
            return Ok(Done);
        }
    }
    Ok(Advance)
}
