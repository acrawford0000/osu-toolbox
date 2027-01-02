use super::*;
use std::fs;

const MAP: &[u8] = include_bytes!("../../../crates/replay-renderer/src/demo.osu");
const STABLE: &[u8] = include_bytes!("../../../crates/osu-replay/tests/fixtures/stable.lzma");

fn sample_map(dir: &tempfile::TempDir) -> PathBuf {
    let path = dir.path().join("practice.osu");
    fs::write(&path, MAP).expect("write practice chart");
    path
}

#[test]
fn collection_auto_returns_to_unsaved_occurrence_and_preview_focus()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::collection_manager::finish_preview;
    use slint::platform::{Key, update_timers_and_animations};
    let dir = tempfile::tempdir()?;
    let map = sample_map(&dir);
    let revision = format!("{:x}", md5::compute(MAP));
    let prepare = || {
        let mut session = None;
        load_fixture(&mut session, map.clone(), &[]).expect("fixture");
        Preview(Box::new(session.expect("silent Auto")))
    };
    let ui = crate::smoke::headless()?;
    ui.set_standalone(true);
    ui.set_route("collection-manager".into());
    ui.show()?;
    let s = ui.global::<crate::CollectionManagerState>();
    s.set_dirty(true);
    s.set_name("Unsaved".into());
    s.set_query("Train".into());
    s.set_page_index(2);
    s.set_position(42);
    s.set_selected(1);
    s.set_preview_revision(revision.as_str().into());
    crate::navigation::connect(&ui);
    update_timers_and_animations();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    HANDOFF.set(Some(tx));
    let p = ui.global::<Player>();
    finish_preview(&ui, &revision, 41, false, Ok(prepare()));
    finish_preview(&ui, &revision, 42, true, Ok(prepare()));
    finish_preview(&ui, &revision, 42, false, Err("Missing map."));
    assert_eq!(s.get_status(), "Missing map.");
    p.set_loading(true);
    finish_preview(&ui, &revision, 42, false, Ok(prepare()));
    assert_eq!(ui.get_route(), "collection-manager");
    assert!(rx.try_recv().is_err());
    p.set_loading(false);
    s.set_busy(true);
    s.set_previewing(true);
    finish_preview(&ui, &revision, 42, false, Ok(prepare()));
    let Request::Library(selection) = rx.try_recv()? else {
        panic!("expected library preview")
    };
    let mut active = None;
    selection.apply(&mut active)?;
    let active = active.expect("map opened");
    assert_eq!(active.hash, revision);
    assert!(active.frames.is_empty());
    assert_eq!(ui.get_route(), "replay-viewer");
    assert_eq!(ui.get_return_route(), "collection-manager");
    p.set_loading(false);
    update_timers_and_animations();
    ui.global::<crate::ScoreExplorerState>().invoke_traverse(-1);
    update_timers_and_animations();
    assert_eq!(ui.get_route(), "collection-manager");
    assert!(s.get_dirty() && !s.get_busy());
    assert_eq!(s.get_name(), "Unsaved");
    assert_eq!(s.get_query(), "Train");
    assert_eq!(
        (s.get_page_index(), s.get_position(), s.get_selected()),
        (2, 42, 1)
    );
    let invoked = std::rc::Rc::new(std::cell::Cell::new(false));
    let triggered = invoked.clone();
    s.on_run(move |cmd, _| triggered.set(cmd == "preview"));
    crate::smoke::key(&ui, Key::Return.into());
    assert!(invoked.get(), "focus should be on Preview map");
    ui.global::<crate::ScoreExplorerState>().invoke_traverse(1);
    update_timers_and_animations();
    assert_eq!(ui.get_route(), "replay-viewer");
    p.set_playing(true);
    ui.invoke_navigate("return".into());
    update_timers_and_animations();
    assert_eq!(ui.get_route(), "collection-manager");
    assert!(s.get_dirty() && !p.get_playing());
    assert_eq!(s.get_position(), 42);
    invoked.set(false);
    crate::smoke::key(&ui, Key::Return.into());
    assert!(invoked.get(), "rail return should restore preview focus");
    HANDOFF.set(None);
    Ok(())
}

// Stable envelope around the decoder suite's synthetic frame stream.
pub(super) fn recording(dir: &tempfile::TempDir, mode: u8, mods: u32, chart: &[u8]) -> PathBuf {
    let mut bytes = vec![mode];
    bytes.extend(20250107_u32.to_le_bytes());
    bytes.extend([11, 32]);
    bytes.extend(format!("{:x}", md5::compute(chart)).bytes());
    bytes.extend([11, 3, b'A', b'B', b'C', 0]);
    for count in [9_u16, 0, 0, 0, 0, 1] {
        bytes.extend(count.to_le_bytes());
    }
    bytes.extend(456789_u32.to_le_bytes());
    bytes.extend(7_u16.to_le_bytes());
    bytes.push(0);
    bytes.extend(mods.to_le_bytes());
    bytes.push(0);
    bytes.extend(621_355_968_000_000_000_u64.to_le_bytes());
    bytes.extend((STABLE.len() as u32).to_le_bytes());
    bytes.extend(STABLE);
    bytes.extend(1234_u64.to_le_bytes());

    let path = dir
        .path()
        .join(format!("play-{mode}-{mods}-{}.osr", chart.len()));
    fs::write(&path, bytes).expect("write synthetic recording");
    path
}

#[test]
fn roster_keeps_signed_offsets_separate_from_nm_frame_times_and_clears_replaced_slots() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let map = sample_map(&dir);
    let play = recording(&dir, 0, 0, MAP);
    let offsets = [-150, 42, 0, 300];
    let mut session = None;

    let (title, duration) = load_roster(
        &mut session,
        map.clone(),
        [Some(play.clone()), None, None, Some(play)],
        offsets,
    )
    .expect("load NM and Auto slots");
    let loaded = session.as_ref().expect("installed roster");
    assert_eq!(title, loaded.title);
    assert_eq!(duration, loaded.renderer.duration_ms() as f32);
    assert!(duration > 0.0);
    assert_eq!(loaded.offsets, offsets);
    for i in [0, 1, 4] {
        assert_eq!(loaded.input(i)[0], (-100.0, 10.25, 30.0, 0));
        assert_eq!(loaded.input(i).len(), 5);
    }
    for i in [2, 3] {
        assert!(loaded.input(i).is_empty());
    }
    assert_eq!(
        loaded.art.players.each_ref().map(|p| p.label.as_str()),
        ["ABC", "", "", "ABC"]
    );

    load_roster(&mut session, map, Default::default(), [0; 4]).expect("replace with Auto");
    let auto = session.expect("installed Auto roster");
    assert!(auto.others.is_some());
    assert_eq!(auto.offsets, [0; 4]);
    assert!((0..=4).all(|i| auto.input(i).is_empty()));
    assert!(
        auto.art
            .players
            .iter()
            .all(|p| p.label.is_empty() && p.score.is_empty())
    );
}

#[test]
fn watch_auto_clears_and_restores_the_recording_and_its_judgements() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut session = None;
    // The decoder's stable fixture lasts only a few milliseconds. Put
    // the first circle under its key press at zero on the replay clock.
    let chart = std::str::from_utf8(MAP)
        .expect("practice map")
        .replace("115,124,1000,", "12,32,0,");
    let map = dir.path().join("early.osu");
    fs::write(&map, &chart).expect("write early circle");
    load_fixture(&mut session, map, &[]).expect("load practice chart");
    // Hold cursor input identical, so differences near the first strike
    // reflect the renderer's installed track, independent of Details.
    let pixels = |s: &mut Option<Session>| {
        let mut image = vec![0; 320 * 180 * 4];
        let view = &mut s.as_mut().expect("chart").renderer;
        assert!(view.render_into(65., &[], Strategy::Cached, 320, 180, &mut image));
        md5::compute(image)
    };
    let original_auto = pixels(&mut session);
    let bytes = fs::read(recording(&dir, 0, 0, chart.as_bytes())).expect("read synthetic play");
    open_recording(&mut session, &bytes).expect("open recording");
    let recorded = session.as_ref().expect("loaded");
    let frames = recorded.frames.clone();
    let events = recorded.art.players[0].live.index(9000.);
    assert!(events.0 > 0);
    let original_recorded = pixels(&mut session);
    assert_ne!(original_auto, original_recorded);
    for _ in 0..2 {
        open(&mut session, "toggle-auto").expect("watch Auto");
        let auto = session.as_ref().expect("preview");
        assert!(auto.frames.is_empty());
        assert_eq!(auto.art.players[0].live.index(9000.).0, 0);
        assert_eq!(pixels(&mut session), original_auto);
        open(&mut session, "toggle-auto").expect("return to recording");
        let restored = session.as_ref().expect("recording");
        assert_eq!(restored.frames, frames);
        assert_eq!(restored.art.players[0].live.index(9000.), events);
        assert_eq!(restored.art.players[0].label, "ABC");
        assert_eq!(pixels(&mut session), original_recorded);
    }
}

#[test]
fn invalid_final_slot_preserves_the_active_map_and_comparison() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let map = sample_map(&dir);
    let valid = recording(&dir, 0, 0, MAP);
    let mut session = None;
    open(&mut session, "sample").expect("demo");
    let active = session.as_mut().expect("sample installed");
    active.frames.push((42.0, 1.0, 2.0, 3));
    active.art.players[0].label = "Original".into();
    active.offsets = [3, 2, 1, -4];
    active.others = Some([vec![], vec![(88.0, 1.0, 2.0, 0)], vec![]]);
    let title = active.title.clone();

    let broken = dir.path().join("broken.osr");
    fs::write(&broken, b"truncated").expect("write invalid recording");
    for bad in [
        recording(&dir, 0, 0, b"other revision"),
        recording(&dir, 0, 8, MAP),
        recording(&dir, 1, 0, MAP),
        broken,
        dir.path().join("missing.osr"),
    ] {
        let slots = [Some(valid.clone()), None, None, Some(bad)];
        assert!(load_roster(&mut session, map.clone(), slots, [0; 4]).is_err());
        let current = session.as_ref().expect("previous session retained");
        assert_eq!(current.title, title);
        assert!(current.hash.is_empty());
        assert_eq!(current.offsets, [3, 2, 1, -4]);
        assert_eq!(current.art.players[0].label, "Original");
        assert_eq!(current.input(0), &[(42.0, 1.0, 2.0, 3)]);
        assert_eq!(current.input(3), &[(88.0, 1.0, 2.0, 0)]);
    }
}

#[test]
fn compare_requires_three_matching_recordings_and_commits_only_after_all_decode() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let valid = recording(&dir, 0, 0, MAP);
    let hidden = recording(&dir, 0, 8, MAP);
    let mut session = None;
    load_fixture(&mut session, sample_map(&dir), &[]).expect("practice chart");
    let mut s = session.expect("chart installed");
    s.offsets = [25; 4];

    let plays: [PathBuf; 4] = std::array::from_fn(|_| valid.clone());
    for count in [0, 1, 2, 4] {
        assert!(s.compare(&plays[..count]).is_err());
    }
    assert!(
        s.compare(&[plays[0].clone(), plays[1].clone(), hidden])
            .is_err()
    );
    assert!(s.frames.is_empty());
    assert!(s.art.players.iter().all(|p| p.label.is_empty()));
    assert_eq!(s.offsets, [25; 4]);

    s.compare(&plays[..3]).expect("three NM recordings");
    assert_eq!(s.offsets, [0; 4]);
    assert!((1..=3).all(|i| s.input(i).len() == 5));
    assert!(s.input(4).is_empty());
}

#[test]
fn input_mirrors_a_on_main_and_routes_each_remaining_view_independently() {
    let mut session = None;
    open(&mut session, "sample").expect("demo");
    let mut s = session.expect("sample installed");
    let track = |keys| vec![(0.0, 10.0, 20.0, keys)];
    s.frames = track(1);
    assert_eq!(s.input(0), s.input(1));
    assert!((2..=4).all(|i| s.input(i).is_empty()));

    s.others = Some([track(2), track(4), track(8)]);
    assert_eq!([0, 1, 2, 3, 4].map(|i| s.input(i)[0].3), [1, 1, 2, 4, 8]);
    assert!(s.input(5).is_empty());
}

#[test]
fn render_quality_scales_main_and_grid_dimensions_with_rounding() {
    let full = RenderSettings {
        solo_view: 0,
        cursor: 1.0,
        trails: true,
        flying_notes: true,
        mania: 0,
        quality: 1.0,
        gpu_hud: false,
    };
    let preview = RenderSettings {
        solo_view: 3,
        ..full
    };
    assert_eq!(preview.views(false), 3..4);
    assert_eq!(preview.views(true), 0..5);
    let balanced = RenderSettings {
        quality: 0.75,
        ..full
    };
    let half = RenderSettings {
        quality: 0.5,
        ..full
    };
    let (w, h) = dimensions(0);
    assert_eq!(full.size(0), (w, h));
    assert_eq!(half.size(0), (w.div_ceil(2), h.div_ceil(2)));
    for i in 1..=4 {
        assert_eq!(full.size(i), (960, 540));
        assert_eq!(balanced.size(i), (720, 405));
        assert_eq!(half.size(i), (480, 270));
    }
}

#[test]
fn transport_includes_linked_tail_and_applies_offsets_once() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut session = None;
    load_roster(
        &mut session,
        sample_map(&dir),
        [None, None, None, None],
        [0, 0, 0, -100],
    )
    .expect("Auto");
    let mut loaded = session.expect("roster");
    let end = loaded.renderer.duration_ms();
    loaded.frames.push((end + 300., 0., 0., 0));
    assert_eq!(loaded.duration(), (end + 300.) as f32);
    loaded.others.as_mut().expect("linked")[2].push((end + 2100., 0., 0., 0));
    assert_eq!(loaded.duration(), (end + 2200.) as f32);
    loaded.offsets[3] = 500;
    assert_eq!(loaded.duration(), (end + 1600.) as f32);
}

#[test]
fn installed_track_preserves_primary_and_rejects_a_different_revision() {
    let dir = tempfile::tempdir().expect("test directory");
    let mut session = None;
    load_fixture(&mut session, sample_map(&dir), &[]).expect("load sample chart");
    let read = |chart: &[u8]| {
        let path = recording(&dir, 0, 0, chart);
        Box::new(
            osu_replay::decode(&fs::read(path).expect("read replay fixture"))
                .expect("decode replay"),
        )
    };
    library::Selection::Track(read(MAP), 2)
        .apply(&mut session)
        .expect("attach compatible track");
    let prior = session.as_ref().expect("session before failed selection");
    assert!(prior.frames.is_empty());
    let c = prior.input(3).to_vec();
    assert!(!c.is_empty());
    assert!(
        library::Selection::Track(read(b"different"), 2)
            .apply(&mut session)
            .is_err()
    );
    let current = session.as_ref().expect("session after failed selection");
    assert_eq!(current.input(3), c);
    assert!(current.input(2).is_empty());
    assert!(current.input(4).is_empty());
}

#[test]
fn live_grid_restores_primary_and_auto_clears_only_requested_track() {
    let dir = tempfile::tempdir().expect("test directory");
    let mut session = None;
    let map = sample_map(&dir);
    let replay = recording(&dir, 0, 0, MAP);
    load_fixture(&mut session, map, &[]).expect("fixture");
    open_recording(&mut session, &fs::read(&replay).expect("read recording")).expect("single");
    assert!(open(&mut session, "auto-b").is_err());
    open(&mut session, "toggle-auto").expect("temporary Auto");
    open(&mut session, "grid").expect("open grid");
    let s = session.as_mut().expect("session");
    assert!(s.others.is_some() && !s.frames.is_empty() && s.art.saved_play.is_none());
    s.assign(
        [Some(&replay), Some(&replay), Some(&replay), None],
        [0, 37, -22, 0],
    )
    .expect("assign three tracks");
    let primary = s.frames.clone();
    let c = s.input(3).to_vec();
    open(&mut session, "auto-b").expect("reset B");
    let s = session.as_ref().expect("still loaded");
    assert!(s.input(2).is_empty() && s.art.players[1].label.is_empty());
    assert_eq!(s.offsets, [0, 0, -22, 0]);
    assert_eq!(s.frames, primary);
    assert_eq!(s.input(3), c);
    open(&mut session, "solo").expect("leave comparison");
    let s = session.as_ref().expect("kept main replay");
    assert!(s.others.is_none());
    assert_eq!(s.frames, primary);
    open(&mut session, "toggle-auto").expect("Auto available again");
}

#[test]
fn replay_input_lights_follow_each_ruleset() {
    let frames = [(0., 5., 0., 0), (16., 4., 0., 1), (32., 6., 0., 10)];
    assert_eq!(input_mask(3, &frames, 0), 5);
    assert_eq!(input_mask(2, &frames, 0), 2);
    assert_eq!(input_mask(2, &frames, 1), 5);
    assert_eq!(input_mask(1, &frames, 2), 10);
    assert_eq!(input_mask(0, &frames, 2), 10);
}
