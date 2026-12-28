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
    let home = toolbox_storage::shared_home(&root.join(toolbox_storage::SCORE_HOSTS[0]));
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
                s.get_attempt_total() == 1 && other.play_id == "sample-9",
                "same-player same-map attempt",
            )?;
            s.set_inspected(Default::default());
            return Ok(Done);
        }
        s.set_size(12);
        s.invoke_open_history(false);
        check(
            s.get_total() == 16 && s.get_pages() == 2 && s.get_rows().row_count() == 12,
            "sample pagination",
        )?;
        s.invoke_refresh(1);
        check(
            s.get_page() == 1 && s.get_rows().row_count() == 4,
            "last sample page",
        )?;
        s.set_outcome(5);
        s.invoke_refresh(0);
        check(
            s.get_total() == 3 && s.get_rows().row_count() == 3,
            "sample outcome filter",
        )?;
        s.set_outcome(0);
        s.set_view(1);
        s.invoke_refresh(0);
        check(
            s.get_periods().row_count() > 0
                && s.get_periods().row_count() == s.get_summaries().row_count(),
            "progression summaries",
        )?;
        s.set_view(2);
        s.invoke_refresh(0);
        check(
            s.get_total() > 0 && s.get_total() <= s.get_retry_size(),
            "ranked retry suggestions",
        )?;
        s.invoke_toggle_pin("sample-1".into());
        s.set_view(3);
        s.invoke_refresh(0);
        let pin = s.get_rows().row_data(0).ok_or("pinned attempt missing")?;
        check(
            s.get_total() == 1 && pin.pinned && pin.play_id == "sample-1",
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

fn seed_maps() -> Result<()> {
    let (root, _) = sandbox()?;
    let installation = root.join("fixture");
    std::fs::create_dir(&installation)?;
    let set = root.join(SET);
    std::fs::create_dir(installation.join("Songs"))?;
    std::fs::create_dir(&set)?;
    check(osu_media::pinned_directory(&set), "unsafe fixture folder")?;
    File::create_new(set.join("normal.osu"))?.write_all(NORMAL.as_bytes())?;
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
    const FRAMES: &[u8] = include_bytes!("../../../crates/osu-replay/tests/fixtures/stable.lzma");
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

    let mut bytes = vec![0];
    bytes.extend(20250107_u32.to_le_bytes());
    bytes.extend([11, 32]);
    bytes.extend(format!("{:x}", md5::compute(NORMAL.as_bytes())).bytes());
    bytes.extend([11, 3, b'A', b'B', b'C', 0]);
    for count in [9_u16, 0, 0, 0, 0, 1] {
        bytes.extend(count.to_le_bytes());
    }
    bytes.extend(456789_u32.to_le_bytes());
    bytes.extend(7_u16.to_le_bytes());
    bytes.extend([0; 6]); // full combo, mods, life graph
    bytes.extend(638_712_864_000_000_000_u64.to_le_bytes());
    bytes.extend(u32::try_from(FRAMES.len())?.to_le_bytes());
    bytes.extend_from_slice(FRAMES);
    bytes.extend(1234_u64.to_le_bytes());
    for name in ["first.osr", "second.osr"] {
        File::create_new(exports.join(name))?.write_all(&bytes)?;
    }
    Ok(())
}

fn replay_manager(ui: &Toolbox, phase: usize) -> Result<Step> {
    let s = ui.global::<ReplayManagerState>();
    if s.get_busy() {
        return Ok(Wait);
    }
    if phase == 0 {
        seed_recordings()?;
        let preference = sandbox()?.0.join("replay-manager.view.v1");
        for (cards, expected) in [(true, b"cards"), (false, b"table")] {
            s.invoke_change_view(cards);
            check(
                s.get_cards() == cards
                    && osu_media::read_file(&preference, 5)?.as_slice() == expected,
                "persist replay view preference",
            )?;
        }
        s.invoke_refresh();
        check(s.get_busy(), "start replay inventory")?;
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
            p.set_loop_start(1000.);
            p.set_loop_end(1800.);
            p.set_looping(true);
            p.invoke_seek(1799.);
            p.set_playing(true);
        }
        _ => {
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
            p.set_looping(false);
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
    if !standalone
        || matches!(
            route.as_str(),
            "beatmap-auditor" | "beatmap-explorer" | "replay-manager"
        )
    {
        seed_maps()?;
    }
    let mut cases = WORKFLOWS
        .iter()
        .copied()
        .filter(move |(name, _)| !standalone || route.as_str() == *name);
    let mut current = cases.next().ok_or("unknown standalone workflow")?;
    let result = Rc::new(RefCell::new(None));
    let completed = Rc::clone(&result);
    let weak = ui.as_weak();
    let timer = Timer::default();
    let mut phase = 0;
    let mut start = Instant::now();
    ui.set_route(current.0.into());
    timer.start(TimerMode::Repeated, Duration::from_millis(50), move || {
        let Some(ui) = weak.upgrade() else { return };
        let (name, step) = current;
        let outcome = if start.elapsed() > Duration::from_secs(30) {
            Err("timed out waiting for callback".into())
        } else {
            step(&ui, phase)
        };
        let finished = match outcome {
            Ok(Wait) => return,
            Ok(Advance) => {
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
