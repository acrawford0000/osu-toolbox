use super::*;
use crate::{
    downloads::tests::{fixture, map, score},
    library,
};
#[test]
fn single_play_projection_uses_original_store_hash_and_rejects_stale_inputs() {
    let home = tempfile::tempdir().unwrap();
    let db = library::db(&home.path().join("library.sqlite")).unwrap();
    let mut play = crate::replays::tests::score("lazer");
    let md5 = play.map_hash.clone();
    play.map_hash = "ab".repeat(32);
    let native = r#"{"sliderTicks":3}"#;
    db.execute(
        "INSERT INTO metadata VALUES(?1, ?2)",
        params![format!("lazer-input:{}", play.id), native],
    )
    .unwrap();
    db.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        params![play.id, serde_json::to_string(&play).unwrap()],
    )
    .unwrap();
    let result = Cached {
        result: Some(ResultData {
            pp: 300.25,
            stars: 6.92,
            max_combo: 200,
            fc: false,
            fc_pp: 427.0,
        }),
        status: "Ready".into(),
    };
    db.execute(
        "INSERT INTO calculator_results VALUES(?1,?2,?3,?4)",
        params![
            play.id,
            ENGINE,
            input(&play, Some(native)).unwrap(),
            serde_json::to_string(&result).unwrap()
        ],
    )
    .unwrap();
    let ranked = |mut original: Score| {
        db.query_row(
            "SELECT r.input_key,r.data AS result_data,m.data AS native_input
             FROM calculator_results r LEFT JOIN metadata m ON m.key='lazer-input:' || r.score_id
             WHERE r.score_id=?1 AND r.engine=?2",
            params![original.id.clone(), ENGINE],
            |row| {
                project_joined_play(&mut original, row, true);
                Ok((original.pp, original.stars))
            },
        )
        .unwrap()
    };
    assert_eq!(ranked(play.clone()), (Some(300.25), Some(6.92)));
    let mut changed = play.clone();
    changed.combo -= 1;
    assert_eq!(ranked(changed), (None, None));
    play.map_hash = md5;
    project_play(&db, &mut play, true).unwrap();
    assert_eq!((play.pp, play.stars), (Some(300.25), Some(6.92)));
    play.combo -= 1;
    project_play(&db, &mut play, true).unwrap();
    assert_eq!((play.pp, play.stars), (None, None));
    play.pp = Some(20.0);
    play.calculation_version = "obsolete".into();
    project_play(&db, &mut play, false).unwrap();
    assert_eq!(play.pp, None);
}

#[test]
fn calculator_switch_preserves_original_results_and_rejects_stale_inputs() {
    let (root, songs, path) = fixture("calculators");
    let mut c = library::db(&path).unwrap();
    c.execute(
        "INSERT INTO metadata VALUES('download_songs',?1)",
        [songs.to_str().unwrap()],
    )
    .unwrap();
    let text = String::from_utf8(map("Engine fixture")).unwrap();
    let header = text.split("[HitObjects]").next().unwrap();
    let objects = (0..100)
        .map(|i| {
            format!(
                "{},{},{},1,0,0:0:0:0:",
                64 + (i % 5) * 90,
                64 + (i % 3) * 90,
                1000 + i * 150
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = format!("{header}[HitObjects]\n{objects}\n").into_bytes();
    let hash = format!("{:x}", md5::compute(&bytes));
    score(&c, "fixture", &hash, "Player");
    c.execute(
        "UPDATE scores SET data=json_set(data,'$.n300',99,'$.combo',90,'$.rawScore',320000)",
        [],
    )
    .unwrap();
    c.execute("UPDATE scores SET data=json_set(data,'$.pp',999,'$.fcPp',1000,'$.stars',9,'$.calculationVersion',?1)",[library::ENGINE]).unwrap();
    let raw: String = c
        .query_row("SELECT data FROM scores", [], |r| r.get(0))
        .unwrap();
    let s: Score = serde_json::from_str(&raw).unwrap();
    cache(&c, &s, &mut Map::new(&bytes).unwrap()).unwrap();
    assert_eq!(
        c.query_row::<String, _, _>("SELECT data FROM scores", [], |r| r.get(0))
            .unwrap(),
        raw
    );
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','lazer')",
        [],
    )
    .unwrap();
    let l = library::load(&path).unwrap();
    assert!(l.scores[0].pp.is_some(), "{}", l.scores[0].status);
    assert_ne!(l.scores[0].pp, Some(999.0));
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','rosu')",
        [],
    )
    .unwrap();
    assert_eq!(library::load(&path).unwrap().scores[0].pp, Some(999.0));
    c.execute("UPDATE scores SET data=json_set(data,'$.rawScore',321)", [])
        .unwrap();
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','lazer')",
        [],
    )
    .unwrap();
    assert!(library::load(&path).unwrap().scores[0].pp.is_none());
    let file = songs.join("map.osu");
    std::fs::write(&file, &bytes).unwrap();
    crate::recovery::installed(&mut c, &songs, &[file]).unwrap();
    assert!(library::load(&path).unwrap().scores[0].pp.is_some());
    drop(c);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "manual release-mode queue benchmark"]
fn benchmark_status_queue() {
    let mut timings = Vec::new();
    for _ in 0..5 {
        let ctl = Controller::default();
        let template = crate::replays::tests::score("stable");
        ctl.state.lock().unwrap().updates = (0..60_000)
            .map(|i| {
                let mut s = template.clone();
                s.id = i.to_string();
                s
            })
            .collect();
        let start = std::time::Instant::now();
        let mut count = 0;
        let mut checksum = 0usize;
        loop {
            let result = std::hint::black_box(ctl.status());
            if result.updates.is_empty() {
                break;
            }
            for s in result.updates {
                count += 1;
                checksum += s.id.parse::<usize>().unwrap();
            }
        }
        timings.push(start.elapsed().as_micros());
        assert_eq!(count, 60_000);
        assert_eq!(checksum, 1_799_970_000);
    }
    timings.sort();
    println!(
        "60000 updates, five runs (microseconds): {timings:?}; median {}",
        timings[2]
    );
}

#[test]
fn progress_batches_are_bounded_ordered_and_keep_the_wire_contract() {
    for size in [0, 1, 1000, 1001, 60000] {
        let ctl = Controller::default();
        let template = crate::replays::tests::score("stable");
        {
            let mut state = ctl.state.lock().unwrap();
            state.status.total = size;
            state.status.processed = size;
            state.status.calculated = size;
            state.status.message = "complete".into();
            state.updates.extend((0..size).map(|i| {
                let mut s = template.clone();
                s.id = i.to_string();
                s
            }));
        }
        let mut ids = Vec::new();
        loop {
            let batch = ctl.status();
            assert!(batch.updates.len() <= 1000);
            assert_eq!(batch.total, size);
            assert_eq!(batch.processed, size);
            assert_eq!(batch.calculated, size);
            assert_eq!(batch.message, "complete");
            let json = serde_json::to_value(&batch).unwrap();
            assert!(json["updates"].is_array());
            assert_eq!(json.as_object().unwrap().len(), 10);
            assert!(json["phase"].is_string());
            assert!(json["workers"].is_number());
            assert!(json["difficultyCalculations"].is_number());
            if batch.updates.is_empty() {
                break;
            }
            ids.extend(
                batch
                    .updates
                    .into_iter()
                    .map(|s| s.id.parse::<usize>().unwrap()),
            );
        }
        assert_eq!(ids, (0..size).collect::<Vec<_>>());
        assert_eq!(ctl.state.lock().unwrap().updates.capacity(), 0);
    }
}
#[test]
fn newly_produced_updates_follow_the_existing_backlog() {
    let ctl = Controller::default();
    let template = crate::replays::tests::score("stable");
    ctl.state.lock().unwrap().updates.extend((0..1001).map(|i| {
        let mut s = template.clone();
        s.id = i.to_string();
        s
    }));
    assert_eq!(ctl.status().updates.len(), 1000);
    let mut next = template;
    next.id = "1001".into();
    ctl.state.lock().unwrap().updates.push_back(next);
    assert_eq!(
        ctl.status()
            .updates
            .into_iter()
            .map(|s| s.id)
            .collect::<Vec<_>>(),
        vec!["1000", "1001"]
    );
    assert!(ctl.status().updates.is_empty());
}

struct TempFixture(PathBuf);

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wait_until_idle(ctl: &Controller) -> (Status, Vec<Score>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut updates = Vec::new();
    loop {
        let mut status = ctl.status();
        updates.append(&mut status.updates);
        if !status.running {
            // Drain any remaining progress published between status snapshots.
            loop {
                let mut more = ctl.status().updates;
                if more.is_empty() {
                    break;
                }
                updates.append(&mut more);
            }
            return (status, updates);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "calculation did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn paused_and_cancelled_work_stay_held_after_reopen_and_resume_uses_committed_cache() {
    let (root, songs, path) = fixture("calculators-pause");
    let _cleanup = TempFixture(root);
    let mut c = library::db(&path).unwrap();
    c.execute(
        "INSERT INTO metadata VALUES('download_songs',?1)",
        [songs.to_str().unwrap()],
    )
    .unwrap();
    let bytes = map("Queued fixture");
    let hash = format!("{:x}", md5::compute(&bytes));
    let map_file = songs.join("map.osu");
    std::fs::write(&map_file, &bytes).unwrap();
    crate::recovery::installed(&mut c, &songs, &[map_file]).unwrap();
    for id in ["s1", "s2", "s3"] {
        score(&c, id, &hash, "Player");
    }
    assert_eq!(
        c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0,
    );
    let ctl = Arc::new(Controller::default());
    ctl.control(path.clone(), Action::Pause).unwrap();
    let reopened = Arc::new(Controller::default());
    reopened.start(path.clone());
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Paused);
    assert!(updates.is_empty());

    reopened.control(path.clone(), Action::Resume).unwrap();
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Finished);
    assert_eq!(status.processed, 3);
    assert_eq!(status.difficulty_calculations, 1);
    assert_eq!(updates.len(), 3);
    assert_eq!(
        c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        3,
    );

    score(&c, "new", &hash, "Player");
    reopened.control(path.clone(), Action::Cancel).unwrap();
    reopened.start(path.clone());
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Cancelled);
    assert!(updates.is_empty());

    reopened.control(path, Action::Resume).unwrap();
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Finished);
    assert_eq!(status.processed, 1);
    assert_eq!(
        updates.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["new"]
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        4,
    );
}

fn dt_fixture(mode: u8) -> String {
    let mut chart = format!(
        "osu file format v14\n[General]\nMode:{mode}\n[Difficulty]\nOverallDifficulty:8\nApproachRate:9\nCircleSize:4\nSliderMultiplier:1.4\nSliderTickRate:1\n[TimingPoints]\n0,500,4,2,1,100,1,0\n[HitObjects]\n"
    );
    for i in 0..100 {
        chart.push_str(&format!(
            "{},192,{},1,0\n",
            64 + i % 2 * 384,
            1000 + i * 200
        ));
    }
    match mode {
        0 | 2 => chart.push_str("64,192,21500,2,0,L|344:192,1,280\n"),
        3 => chart.push_str("64,192,21500,128,0,22500:0:0:0:0:\n"),
        _ => {}
    }
    chart
}

// Synthetic charts scored by osu! 2026.1223.1-lazer's C# difficulty and
// performance calculators. Compare before display rounding.
#[test]
fn dt_matches_lazer_with_misses_lost_combo_and_an_uncollected_slider() {
    let bytes = dt_fixture(0);
    let mut map = Map::new(bytes.as_bytes()).unwrap();
    let mut s = crate::replays::tests::score("lazer");
    s.mode = 0;
    s.gameplay_lazer = true;
    s.mods = 64;
    s.mods_json.clear();
    s.combo = 64;
    s.n300 = 95;
    s.n100 = 3;
    s.n50 = 1;
    s.misses = 2;
    s.accuracy = Some(94.75);
    let stats = serde_json::json!({"LargeTickMiss":1});
    let a = map.calculate(&s, Some(&stats), None).unwrap();
    assert!(matches!(
        map.diffs.values().next(),
        Some(Attributes::Native(_))
    ));
    assert_eq!(a.max_combo, 103);
    assert!(!a.fc);
    assert!((a.stars - 7.312825423506978).abs() < 1e-10);
    assert!((a.pp - 321.10083276648913).abs() < 1e-8);
    assert!((a.fc_pp - 404.0875084560899).abs() < 1e-8);
    assert!(map.calculate(&s, None, None).is_err());
    let invalid = serde_json::json!({"LargeTickHit": 3, "SliderTailHit":1});
    assert!(map.calculate(&s, Some(&invalid), None).is_err());
    let historical = serde_json::json!({"LargeTickHit":2});
    assert!(map.calculate(&s, Some(&historical), None).is_ok());
    let short = serde_json::json!({"Great":101,"LargeTickHit":1});
    let maximum = serde_json::json!({"Great":101,"LargeTickHit":2});
    // A score from before slider ends had separate judgements can omit tick
    // misses. The recorded maximum disambiguates that case from incomplete input.
    let omitted = serde_json::json!({"LargeTickHit":0});
    assert!(map.calculate(&s, Some(&omitted), Some(&maximum)).is_ok());
    assert!(map.calculate(&s, Some(&omitted), Some(&short)).is_err());
    let modern = serde_json::json!({"LargeTickHit":0,"SliderTailHit":0});
    assert!(map.calculate(&s, Some(&modern), Some(&maximum)).is_err());
    s.accuracy = None;
    assert!(map.calculate(&s, Some(&omitted), Some(&maximum)).is_err());

    s.gameplay_lazer = false;
    s.raw_score = 453921;
    s.accuracy = Some(28850. / 30300. * 100.);
    let classic = map.calculate(&s, None, None).unwrap();
    assert!((classic.pp - 322.16089108199793).abs() < 1e-8);
    s.n300 -= 1;
    assert!(map.calculate(&s, None, None).is_err());
}

#[test]
fn dt_matches_lazer_for_taiko_catch_and_mania() {
    for (mode, counts, combo, expected) in [
        (1, [97, 1, 0, 0, 0, 2], 100, 259.30030033830764),
        (2, [99, 1, 12, 0, 2, 3], 103, 309.48912449807335),
        (3, [0, 1, 0, 99, 0, 2], 111, 26.921074908773118),
    ] {
        let bytes = dt_fixture(mode);
        let mut map = Map::new(bytes.as_bytes()).unwrap();
        let mut s = crate::replays::tests::score("lazer");
        s.mode = mode;
        s.gameplay_lazer = true;
        s.mods = 64;
        s.mods_json.clear();
        s.combo = 64;
        s.accuracy = Some(97.3);
        [s.n300, s.n100, s.n50, s.n_geki, s.n_katu, s.misses] = counts;
        let result = map
            .calculate(&s, Some(&serde_json::json!({})), None)
            .unwrap();
        let cached = map.diffs.values().next().unwrap();
        assert!(matches!(cached, Attributes::Native(_)));
        assert_eq!(result.max_combo, combo);
        assert!(
            (result.pp - expected).abs() < 1e-8,
            "mode {mode}: {}",
            result.pp
        );
    }
}

#[test]
fn catch_keeps_the_pre_v5_timing_offset_for_native_maps_and_converts() {
    // Official lazer applies the 24 ms offset before grouping strain into sections.
    // The same objects without that offset produce 4.866825295472952 stars.
    for (source, version) in [(0, "v3"), (0, "v4"), (2, "v3"), (2, "v4")] {
        let chart = dt_fixture(source).replacen("v14", version, 1);
        let mut map = Map::new(chart.as_bytes()).unwrap();
        let (_, attrs) = map.attributes(2, 0, "", false).unwrap();
        let Attributes::Native(d) = attrs else {
            panic!("expected ParseCore for catch on source {source}")
        };
        assert!((d.stars() - 4.871063152320535).abs() < 1e-10);
        assert!((d.perfect_pp() - 237.37427531436146).abs() < 1e-8);
        let preview = play_rating(chart.as_bytes(), 2, 0, "", false).unwrap();
        assert_eq!(preview.stars, d.stars());
    }
}

#[test]
fn catch_converts_repair_fruit_and_droplet_misses_but_keep_tiny_misses() {
    let bytes = dt_fixture(0);
    let mut map = Map::new(bytes.as_bytes()).unwrap();
    let mut s = crate::replays::tests::score("lazer");
    s.mode = 2;
    s.mods = 0;
    s.mods_json.clear();
    s.combo = 64;
    s.accuracy = Some(112. / 117. * 100.);
    // Two missed fruit and one missed droplet are already combined on import.
    [s.n300, s.n100, s.n50, s.n_geki, s.n_katu, s.misses] = [100, 0, 12, 0, 2, 3];
    let stats = serde_json::json!({
        "Great":100, "Miss":2, "LargeTickMiss":1, "SmallTickHit":12, "SmallTickMiss":2
    });
    for lazer in [false, true] {
        s.gameplay_lazer = lazer;
        let a = map.calculate(&s, lazer.then_some(&stats), None).unwrap();
        assert_eq!(a.max_combo, 103);
        assert!(!a.fc);
        assert!((a.pp - 143.99223934855436).abs() < 1e-8);
        assert!((a.fc_pp - 215.52264985242638).abs() < 1e-8);
    }
    assert!(map.native_rating.is_none());
    s.combo = 103;
    assert!(map.calculate(&s, None, None).is_err());
    s.accuracy = Some(115. / 117. * 100.);
    [s.n300, s.n100, s.misses] = [102, 1, 0];
    let fc = map.calculate(&s, None, None).unwrap();
    assert!(fc.fc);
    assert_eq!(fc.pp, fc.fc_pp);
    assert!((fc.pp - 215.52264985242638).abs() < 1e-8);

    // The correct total cannot make an impossible split valid.
    for counts in [[103, 0, 12], [101, 2, 12], [102, 1, 11], [102, 1, u32::MAX]] {
        [s.n300, s.n100, s.n50] = counts;
        assert!(map.calculate(&s, None, None).is_err());
    }
}

#[test]
fn custom_rates_and_difficulty_settings_match_lazer_and_keep_separate_keys() {
    let bytes = dt_fixture(0);
    let mut map = Map::new(bytes.as_bytes()).unwrap();
    let slow = r#"[{"acronym":"DT","settings":{"speed_change":1.2}}]"#;
    let fast = r#"[{"acronym":"DT","settings":{"speed_change":1.3}}]"#;
    let cs = r#"[{"acronym":"DA","settings":{"circle_size":5.4}}]"#;
    let ar =
        r#"[{"acronym":"NC"},{"acronym":"HD"},{"acronym":"DA","settings":{"approach_rate":8.5}}]"#;
    let spin = r#"[{"acronym":"BR","settings":{"spin_speed":2.71}},{"acronym":"AD"}]"#;
    for (settings, stars, pp) in [
        (slow, 6.008730080135926, 263.1080794018582),
        (fast, 6.444437515835922, 319.9204030330949),
        (slow, 6.008730080135926, 263.1080794018582),
        (cs, 5.661731782524694, 211.7645123965112),
        (ar, 7.386526418052892, 465.78115053916633),
        (spin, 5.121047585936886, 167.07420439222875),
    ] {
        let (_, attr) = map.attributes(0, 0, settings, true).unwrap();
        let Attributes::Native(d) = attr else {
            panic!("expected ParseCore for {settings}")
        };
        assert!((d.stars() - stars).abs() < 1e-9);
        assert!((d.perfect_pp() - pp).abs() < 1e-8);
        let preview = play_rating(bytes.as_bytes(), 0, 0, settings, true).unwrap();
        assert!((preview.stars - stars).abs() < 1e-9);
    }
    assert_eq!(map.diffs.len(), 5);
    assert!(map.native_rating.is_none());
    let drums = dt_fixture(1);
    let mut taiko = Map::new(drums.as_bytes()).unwrap();
    let half = r#"[{"acronym":"HT","settings":{"adjust_pitch":true,"speed_change":0.85}}]"#;
    let (_, attr) = taiko.attributes(1, 256, half, true).unwrap();
    assert!(matches!(attr, Attributes::Native(_)));
    assert!((attr.stars() - 2.7058102776613318).abs() < 1e-9);
}

#[test]
fn converted_plays_use_target_judgements_and_never_publish_as_original_chart() {
    let bytes = dt_fixture(0);
    let mut map = Map::new(bytes.as_bytes()).unwrap();
    let (_, drums) = map.attributes(1, 0, "", true).unwrap();
    assert!(matches!(drums, Attributes::Native(_)));
    assert_eq!(drums.max_combo(), 100);
    assert!((drums.stars() - 1.4969967781542837).abs() < 1e-9);
    // Lazer counts hold releases. Classic uses only the converted heads.
    for (bits, lazer, total, combo, pp) in [
        (32768, true, 134, 143, 36.21868930644209),
        (65536, false, 173, 183, 50.80068783912791),
        (131072 | 33554432, false, 175, 195, 45.211272075683006),
    ] {
        let mut s = crate::replays::tests::score("lazer");
        s.mode = 3;
        s.mods = bits;
        s.mods_json.clear();
        s.gameplay_lazer = lazer;
        s.combo = 54;
        s.raw_score = 123456;
        s.accuracy = Some(95.2);
        [s.n300, s.n100, s.n50, s.n_geki, s.n_katu, s.misses] = [2, 1, 0, total - 5, 0, 2];
        let a = map
            .calculate(&s, Some(&serde_json::json!({})), None)
            .unwrap();
        assert_eq!(a.max_combo, combo);
        assert!((a.pp - pp).abs() < 1e-8);
        s.n_geki -= 1;
        assert!(
            map.calculate(&s, Some(&serde_json::json!({})), None)
                .is_err()
        );
    }
    assert!(
        map.diffs
            .values()
            .all(|a| matches!(a, Attributes::Native(_)))
    );
    assert!(map.native_rating.is_none());
    let (_, original) = map.attributes(0, 0, "", true).unwrap();
    assert_eq!(map.native_rating, Some((original.stars(), 103)));
}

#[test]
fn unsupported_settings_and_conversions_keep_checked_calculator() {
    let bytes = dt_fixture(0);
    let mut map = Map::new(bytes.as_bytes()).unwrap();
    let settings = r#"[{"acronym":"DT","settings":{"speed_change":1.2}}]"#;
    for (mode, bits, json) in [
        (1, 64, settings),
        (2, 64, settings),
        (0, 2, ""),
        (
            0,
            64,
            r#"[{"acronym":"DT","settings":{"speed_change":1.234}}]"#,
        ),
        (
            0,
            0,
            r#"[{"acronym":"DA","settings":{"overall_difficulty":8.0}}]"#,
        ),
        (
            0,
            0,
            r#"[{"acronym":"CL","settings":{"no_slider_head_accuracy":true}}]"#,
        ),
        (0, 0, r#"[{"acronym":"RD","settings":{"seed":123}}]"#),
    ] {
        let (_, attr) = map.attributes(mode, bits, json, true).unwrap();
        assert!(matches!(attr, Attributes::Gemini(_)));
    }
    let (_, legacy) = map.attributes(0, 64, settings, false).unwrap();
    assert!(matches!(legacy, Attributes::Gemini(_)));
    assert!(
        map.attributes(0, 64, r#"[{"acronym":"DT","settings":{"typo":1.5}}]"#, true)
            .is_err()
    );
}

#[test]
fn local_star_preview_uses_exact_mod_settings() {
    let mut chart = String::from(
        "osu file format v14\n[General]\nMode:0\n[Difficulty]\nOverallDifficulty:8\nApproachRate:9\nCircleSize:4\n[HitObjects]\n",
    );
    for i in 0..100 {
        chart.push_str(&format!(
            "{},192,{},1,0\n",
            64 + i % 2 * 384,
            1000 + i * 200
        ));
    }
    let stars = |bits, json| {
        super::play_rating(chart.as_bytes(), 0, bits, json, true)
            .unwrap()
            .stars
    };
    let base = stars(0, "");
    let dt = stars(64, "");
    let custom = stars(0, r#"[{"acronym":"DT","settings":{"speed_change":1.2}}]"#);
    assert!(base < custom && custom < dt);
    assert_eq!(dt, stars(0, r#"[{"acronym":"DT"}]"#));
    assert!(stars(16, "") > base);
    assert!(stars(256, "") < base);
    assert!(stars(2, "") < base);
    for settings in [
        "invalid",
        r#"[{"acronym":"RX"}]"#,
        r#"[{"acronym":"ZZ"}]"#,
        r#"[{"acronym":"WU"}]"#,
    ] {
        assert!(super::play_rating(chart.as_bytes(), 0, 0, settings, true).is_none());
    }
    assert!(super::play_rating(chart.as_bytes(), 0, 128, "", true).is_none());
    let preview = super::play_rating(
        chart.as_bytes(),
        0,
        0,
        r#"[{"acronym":"DT","settings":{"speed_change":1.2}}]"#,
        true,
    )
    .unwrap();
    assert_eq!(preview.base.ar, 9.0);
    assert_eq!(preview.rate, 1.2);
    assert_eq!(preview.mods, 64);
}

#[test]
fn repeated_attempts_share_difficulty_but_gameplay_and_custom_rates_do_not() {
    let bytes = map("Difficulty keys");
    let mut map = Map::new(&bytes).unwrap();
    let mut score = crate::replays::tests::score("stable");
    score.mode = 0;
    let _first = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 1);
    score.raw_score += 1;
    let _repeat = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 1);
    score.mods_json = "[{\"acronym\":\"DT\",\"settings\":{\"speed_change\":1.2}}]".into();
    let _slower = map.calculate(&score, None, None);
    score.mods_json = "[{\"acronym\":\"DT\",\"settings\":{\"speed_change\":1.4}}]".into();
    let _faster = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 3);
    score.gameplay_lazer = true;
    let _native = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 4);
}

#[test]
fn stopping_before_import_waits_for_pending_writes_and_clears_restart() {
    let ctl = Controller::default();
    {
        let mut state = lock(&ctl.state);
        Controller::prepare(&mut state, &ctl.interrupted);
        state.restart = true;
    }
    std::thread::scope(|scope| {
        let waiter = scope.spawn(|| ctl.stop_and_wait());
        while !ctl.interrupted.load(Ordering::Relaxed) {
            std::thread::yield_now();
        }
        {
            let mut state = lock(&ctl.state);
            assert!(!state.restart);
            assert!(!waiter.is_finished());
            Controller::finish(&mut state, Ok(()));
            ctl.idle.notify_all();
        }
        waiter.join().unwrap();
    });
    assert!(!ctl.status().running);
}

#[test]
fn cache_fingerprints_include_recorded_accuracy_and_native_judgements() {
    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch(
        "CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT NOT NULL);
         INSERT INTO metadata VALUES('lazer-input:lazer:one','[1,2,3]');",
    )
    .unwrap();
    let stats = native_inputs(&c).unwrap();
    assert_eq!(stats["lazer:one"], "[1,2,3]");
    let s = crate::replays::tests::score("lazer");
    for extra in [None, Some(stats["lazer:one"].as_str())] {
        let serialized = serde_json::json!([
            s.map_hash,
            s.mode,
            s.mods,
            s.mods_json,
            s.gameplay_lazer,
            s.raw_score,
            s.combo,
            s.n300,
            s.n100,
            s.n50,
            s.n_geki,
            s.n_katu,
            s.misses,
            s.accuracy,
            extra
        ])
        .to_string();
        assert_eq!(
            input(&s, extra).unwrap(),
            format!("{:x}", md5::compute(serialized))
        );
        let mut changed = s.clone();
        changed.accuracy = Some(73.125);
        assert_ne!(input(&s, extra), input(&changed, extra));
    }
}

#[test]
fn sorted_projection_streams_past_orphans_gaps_stale_and_custom_inputs() {
    let c = Connection::open_in_memory().unwrap();
    schema(&c).unwrap();
    c.execute_batch(
        "CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT NOT NULL);
        INSERT INTO metadata VALUES ('calculator','lazer'),('lazer-input:d','[1,2,3]');",
    )
    .unwrap();
    let mut scores = ["a", "b", "d", "e", "g"].map(|id| {
        let mut score = crate::replays::tests::score("lazer");
        score.id = id.into();
        score
    });
    for (id, key) in [
        ("f", "orphan".into()),
        ("b", input(&scores[1], None).unwrap()),
        ("0", "orphan".into()),
        ("d", input(&scores[2], Some("[1,2,3]")).unwrap()),
        ("e", "stale".into()),
    ] {
        let data = serde_json::to_string(&Cached {
            result: None,
            status: format!("cached {id}"),
        })
        .unwrap();
        c.execute(
            "INSERT INTO calculator_results VALUES(?1,?2,?3,?4)",
            params![id, ENGINE, key, data],
        )
        .unwrap();
    }
    project_in_id_order::<false>(&c, &mut scores).unwrap();
    assert_eq!(scores[1].status, "cached b");
    assert_eq!(scores[2].status, "cached d");
    for i in [0, 3, 4] {
        assert!(scores[i].status.contains("pending"));
    }
}
