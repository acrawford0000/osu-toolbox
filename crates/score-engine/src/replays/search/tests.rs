use super::*;
use crate::{
    library::{self, Score},
    replays::{
        stable_filename,
        tests::{replay_bytes, score},
    },
};
use std::fs;
use tempfile::TempDir;

struct Fixture {
    profile: Profile,
    db: Connection,
    root: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let profile = Profile::open(root.path()).unwrap();
        let db = library::db(profile.database()).unwrap();
        Self { profile, db, root }
    }

    fn add(&self, play: &Score) {
        self.db
            .execute(
                "INSERT INTO scores(id,data) VALUES(?1,?2)",
                params![play.id, serde_json::to_string(play).unwrap()],
            )
            .unwrap();
    }

    fn collection(&self, md5: &str) -> (&'static str, &'static str) {
        let list = "11111111111111111111111111111111";
        let version = "22222222222222222222222222222222";
        self.db
            .execute(
                "INSERT INTO game_collections VALUES(?1,'stable',0,'Winter',?2,1,'stable')",
                params![list, version],
            )
            .unwrap();
        self.db
            .execute(
                "INSERT INTO collection_entries VALUES(?1,0,?2)",
                params![list, osu_source::revision_md5(md5).unwrap()],
            )
            .unwrap();

        (list, version)
    }

    fn install(&self, kind: &str) -> std::path::PathBuf {
        let path = self.root.path().join(kind);
        fs::create_dir_all(&path).unwrap();
        let path = osu_media::selected_directory(&path).unwrap();
        sources::remember(&self.db, kind, &path, None).unwrap();
        path
    }
}

#[test]
#[ignore = "release measurement for 100,000 indexed scores with one rare player"]
fn player_search_latency() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    let mut rare = score("stable");
    rare.player = "Rare".into();
    fixture.add(&rare);
    fs::write(
        stable.join("Data/r").join(stable_filename(&rare).unwrap()),
        replay_bytes(&rare, 20_170_101),
    )
    .unwrap();
    fixture
        .db
        .execute(
            "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<99999)
         INSERT INTO scores(id,data)
         SELECT 'stable:'||i, json_set(?1, '$.id', 'stable:'||i,
             '$.date', strftime('%Y-%m-%dT%H:%M:%SZ',1600000000+i,'unixepoch')) FROM n",
            [serde_json::to_string(&score("stable")).unwrap()],
        )
        .unwrap();
    for player in [None, None, Some("Rare"), Some("Rare")] {
        let started = std::time::Instant::now();
        let page = fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    player,
                    ..ReplayScope::default()
                },
                Some("history"),
                0,
            )
            .unwrap();
        eprintln!(
            "player filter {}: {:?}",
            player.is_some(),
            started.elapsed()
        );
        assert_eq!(page.players.len(), 2);
        assert_eq!(page.rows.len(), usize::from(player.is_some()));
    }
}

#[test]
fn individual_lazer_fun_mods_match_the_score_filter_in_strict_mode() {
    let candidates = ["BR", "AD", "BRAD", "ADBRDT", "BRZZ", "Unknown"];
    for (values, strict, expected) in [
        (vec!["BR"], false, vec!["BR", "BRAD", "ADBRDT", "BRZZ"]),
        (vec!["BR"], true, vec!["BR"]),
        (vec!["AD", "BR"], false, vec!["BRAD", "ADBRDT"]),
        (vec!["AD", "BR"], true, vec!["BRAD"]),
    ] {
        let mods: ReplayModFilter =
            serde_json::from_value(serde_json::json!({ "values": values, "strict": strict }))
                .unwrap();
        assert!(mods.valid());
        assert_eq!(
            candidates
                .into_iter()
                .filter(|display| mods.matches(display, 0))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn lazer_fun_group_checks_each_played_ruleset_before_paging() {
    let group = |values: &[&str], strict: bool| {
        serde_json::from_value::<ReplayModFilter>(
            serde_json::json!({"values":values,"strict":strict,"anyFun":true}),
        )
        .unwrap()
    };
    let only = group(&[], false);
    assert!(only.valid());
    assert!(!group(&["NM"], false).valid());
    assert!(!group(&["BR"], true).valid());
    for (display, modes) in [
        ("BR", &[0][..]),
        ("AD", &[0]),
        ("FF", &[2]),
        ("SY", &[0, 2]),
        ("AS", &[0, 1, 3]),
        ("WU", &[0, 1, 2, 3]),
        ("NM", &[]),
        ("Unknown", &[]),
        ("ZZ", &[]),
    ] {
        for mode in 0..=4 {
            assert_eq!(
                only.matches(display, mode),
                modes.contains(&mode),
                "{display} {mode}"
            );
        }
    }
    let both = group(&["HD"], false);
    assert!(both.matches("HDADDT", 0));
    assert!(!both.matches("ADDT", 0));
    assert!(!both.matches("HDDT", 0));

    let fixture = Fixture::new();
    let lazer = fixture.install("lazer");
    super::super::table(&fixture.db).unwrap();
    fs::create_dir(lazer.join("files")).unwrap();
    for index in 0..=CANDIDATES + 1 {
        let mut play = score("lazer");
        play.id = format!("lazer:{index:04}");
        play.map_hash = format!("{index:032x}");
        play.mods = 8;
        play.mods_display = "HDBR".into();
        play.gameplay_lazer = true;
        if index <= CANDIDATES {
            play.mode = 1;
            play.date = "2018-01-01T00:00:00Z".into();
        } else {
            let file = lazer.join("files/verified");
            fs::write(&file, replay_bytes(&play, 30_000_000)).unwrap();
            fixture
                .db
                .execute(
                    "INSERT INTO replay_locations(id,source_key,path) VALUES(?1,?2,?3)",
                    params![
                        play.id,
                        sources::key("lazer", &lazer),
                        file.to_str().unwrap()
                    ],
                )
                .unwrap();
        }
        fixture.add(&play);
    }
    let page = fixture
        .profile
        .search_scoped_replays(
            "",
            None,
            None,
            ReplayScope {
                mods: Some(&both),
                ..Default::default()
            },
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].mode, 0);
    assert!(page.next.is_none());
}

#[test]
fn recorded_mods_filter_before_paging_and_are_part_of_the_sort_key() {
    let fixture = Fixture::new();
    let folder = fixture.install("stable").join("Data/r");
    fs::create_dir_all(&folder).unwrap();
    for mods in [0, 64, 576, 578, 72, 8] {
        let mut play = score("stable");
        play.id = format!("stable:{mods:04}");
        play.map_hash = format!("{mods:032x}");
        play.mods = mods;
        fs::write(
            folder.join(stable_filename(&play).unwrap()),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
        fixture.add(&play);
    }
    for by in [ReplaySort::Date, ReplaySort::Combo, ReplaySort::Stars] {
        let search = |values: &[&str], strict: bool| {
            let mods: ReplayModFilter =
                serde_json::from_value(serde_json::json!({ "values":values, "strict":strict }))
                    .unwrap();
            fixture
                .profile
                .search_scoped_replays(
                    "",
                    None,
                    None,
                    ReplayScope {
                        mods: Some(&mods),
                        order: ReplayOrder {
                            by,
                            ascending: false,
                        },
                        ..Default::default()
                    },
                    Some("history"),
                    0,
                )
                .map(|page| page.rows.len())
        };
        assert_eq!(search(&["DT"], false).unwrap(), 4);
        assert_eq!(search(&["DT"], true).unwrap(), 2);
        assert_eq!(search(&["DT", "EZ"], true).unwrap(), 1);
        assert_eq!(search(&["NM"], false).unwrap(), 1);
        assert!(search(&["NM", "HD"], false).is_err());
        assert!(search(&["HD", "HD"], false).is_err());
    }
}

#[test]
fn played_comparisons_precede_candidate_limits_and_invalidate_sorted_pages() {
    let fixture = Fixture::new();
    let folder = fixture.install("stable").join("Data/r");
    fs::create_dir_all(&folder).unwrap();
    fixture
        .db
        .execute(
            "INSERT OR REPLACE INTO metadata VALUES('calculator','rosu')",
            [],
        )
        .unwrap();
    for index in 0..=CANDIDATES + 1 {
        let mut play = score("stable");
        play.id = format!("stable:{index:04}");
        play.map_hash = format!("{index:032x}");
        play.mods = if index > CANDIDATES { 64 } else { 0 };
        play.map_stats = Some(library::MapStats {
            ar: if play.mods == 64 { 9. } else { 10. },
            od: 9.,
            cs: 4.,
            hp: 6.,
        });
        play.stars = Some(6.25);
        play.calculation_version = library::ENGINE.into();
        if play.mods == 0 {
            play.date = "2018-01-01T00:00:00Z".into();
        } else {
            fs::write(
                folder.join(stable_filename(&play).unwrap()),
                replay_bytes(&play, 20_170_101),
            )
            .unwrap();
        }
        fixture.add(&play);
    }
    let search = |by, ascending, threshold| {
        let comparisons: Vec<ReplayComparison> = serde_json::from_value(serde_json::json!([
            {"field":"ar","operator":">","value":10},
            {"field":"stars","operator":">","value":threshold}
        ]))
        .unwrap();
        fixture
            .profile
            .search_scoped_replays(
                "title",
                None,
                None,
                ReplayScope {
                    comparisons: &comparisons,
                    order: ReplayOrder { by, ascending },
                    ..Default::default()
                },
                Some("history"),
                0,
            )
            .unwrap()
    };
    for by in [ReplaySort::Date, ReplaySort::Stars, ReplaySort::Combo] {
        for ascending in [false, true] {
            let page = search(by, ascending, 6.);
            assert_eq!(page.rows.len(), 1);
            assert!(page.next.is_none());
            assert!((page.rows[0].played.unwrap().ar - 10.333333333).abs() < 1e-8);
            assert!(search(by, ascending, 6.25).rows.is_empty());
        }
    }
}

#[test]
fn filtered_history_continues_after_a_fully_rejected_candidate_batch() {
    let fixture = Fixture::new();
    let folder = fixture.install("stable").join("Data/r");
    fs::create_dir_all(&folder).unwrap();
    for index in 0..=CANDIDATES {
        let mut play = score("stable");
        play.id = format!("stable:{index}");
        play.map_hash = format!("{index:032x}");
        play.raw_score = index as u32;
        fixture.add(&play);
        fs::write(
            folder.join(stable_filename(&play).unwrap()),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
    }
    let read = |offset| {
        fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    order: ReplayOrder {
                        by: ReplaySort::Score,
                        ascending: false,
                    },
                    accepts: Some(&|row| row.raw_score == 0),
                    ..Default::default()
                },
                Some("history"),
                offset,
            )
            .unwrap()
    };
    let first = read(0);
    assert!(first.rows.is_empty());
    let mut next = first.next.unwrap();
    assert!(next > 0 && next <= CANDIDATES);
    let mut page = read(next);
    while let Some(cursor) = page.next {
        assert!(page.rows.is_empty());
        assert!(cursor > next);
        next = cursor;
        page = read(cursor);
    }
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].raw_score, 0);
}

#[test]
fn recording_order_merges_exports_and_history_before_paging_and_revalidates() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    let history = stable.join("Data/r");
    let exports = stable.join("Replays");
    fs::create_dir_all(&history).unwrap();
    fs::create_dir(&exports).unwrap();
    fixture
        .db
        .execute(
            "INSERT OR REPLACE INTO metadata VALUES('calculator','rosu')",
            [],
        )
        .unwrap();
    for index in 0..=14_u32 {
        let mut play = score("stable");
        play.map_hash = format!("{index:032x}");
        play.id = format!("stable:{index}");
        play.date = if index == 0 {
            "2020-05-01T10:30:00Z".into()
        } else {
            format!("2020-05-01T10:30:00.{index:03}+00:00")
        };
        play.misses = index;
        play.accuracy = Some(100.0 - f64::from(index));
        play.combo = 100 - index;
        play.raw_score = 1000 + index;
        play.pp = Some(10.0 * f64::from(index));
        play.stars = Some(1.0 + f64::from(index));
        if index != 14 {
            play.calculation_version = library::ENGINE.into();
        }
        fixture.add(&play);
        let bytes = replay_bytes(&play, 20_170_101);
        fs::write(history.join(stable_filename(&play).unwrap()), &bytes).unwrap();
        fs::write(exports.join(format!("{index}.osr")), bytes).unwrap();
    }
    let read = |by, ascending, offset| {
        let started = std::time::Instant::now();
        loop {
            let scope = ReplayScope {
                order: ReplayOrder { by, ascending },
                ..ReplayScope::default()
            };
            let page = fixture
                .profile
                .search_scoped_replays("", None, None, scope, None, offset)
                .unwrap();
            if !page.indexing {
                return page;
            }
            assert!(started.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    for (by, first, last, stale) in [
        (ReplaySort::Date, 14, 0, false),
        (ReplaySort::Pp, 13, 0, true),
        (ReplaySort::Stars, 13, 0, true),
        (ReplaySort::Accuracy, 0, 14, false),
        (ReplaySort::Combo, 0, 14, false),
        (ReplaySort::Score, 14, 0, false),
        (ReplaySort::Misses, 14, 0, false),
    ] {
        for ascending in [false, true] {
            let mut a = read(by, ascending, 0);
            assert_eq!(a.rows.len(), PAGE);
            let b = read(by, ascending, a.next.unwrap());
            assert_eq!(a.revision, b.revision);
            assert_eq!(b.next, None);
            a.rows.extend(b.rows);
            let ids = a.rows.iter().map(|r| &r.id).collect::<HashSet<_>>();
            assert_eq!(ids.len(), 30);
            let mut expected: Vec<_> = (0..=14_u32).collect();
            if stale {
                expected.pop();
            }
            if (first > last) != ascending {
                expected.reverse();
            }
            if stale {
                expected.push(14);
            }
            for (pair, index) in a.rows.as_chunks::<2>().0.iter().zip(expected) {
                assert_eq!(
                    [pair[0].misses, pair[1].misses],
                    [index, index],
                    "{by:?} asc={ascending}"
                );
                assert!(pair[0].filename.is_none() && pair[1].filename.is_some());
            }
        }
    }
    // The sole matching play is beyond an unfiltered first page. Verify
    // history and its export use the same rating and the cached order is reusable.
    let before = read(ReplaySort::Pp, false, 0);
    let scope = ReplayScope {
        order: ReplayOrder {
            by: ReplaySort::Pp,
            ascending: false,
        },
        accepts: Some(&|row| row.stars == Some(1.) && row.pp == Some(0.)),
        ..Default::default()
    };
    let filtered = fixture
        .profile
        .search_scoped_replays("", None, None, scope, None, 0)
        .unwrap();
    assert_eq!(filtered.rows.len(), 2);
    assert!(filtered.rows.iter().all(|r| r.misses == 0));
    assert!(filtered.rows[0].filename.is_none() && filtered.rows[1].filename.is_some());
    assert!(filtered.next.is_none());
    assert_eq!(read(ReplaySort::Pp, false, 0).rows.len(), PAGE);
    fixture
        .db
        .execute(
            "UPDATE scores SET data=json_set(data,'$.pp',500) WHERE id='stable:0'",
            [],
        )
        .unwrap();
    let after = read(ReplaySort::Pp, false, 0);
    assert_ne!(before.revision, after.revision);
    assert_eq!(after.rows[0].pp, Some(500.0));
    assert_eq!(after.rows[1].pp, Some(500.0));
    fixture
        .db
        .execute(
            "UPDATE metadata SET data='lazer' WHERE key='calculator'",
            [],
        )
        .unwrap();
    let pending = read(ReplaySort::Pp, false, 0);
    assert!(pending.rows.iter().all(|row| row.pp.is_none()));
    assert_eq!(pending.rows[0].misses, 14);
}

#[test]
fn replay_results_report_saved_judgements_and_highest_combo_for_all_rulesets() {
    let fixture = Fixture::new();
    fixture
        .db
        .execute("UPDATE metadata SET data='rosu' WHERE key='calculator'", [])
        .unwrap();
    let stable = fixture.install("stable");
    let lazer = fixture.install("lazer");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    fs::create_dir(stable.join("Replays")).unwrap();
    fs::create_dir(lazer.join("exports")).unwrap();

    for (mode, [n300, n100, n50, geki, katu, misses]) in [
        (0, [102, 5, 3, 12, 4, 1]),
        (1, [83, 9, 0, 0, 0, 4]),
        (2, [190, 22, 58, 0, 7, 3]),
        (3, [83, 12, 5, 390, 18, 6]),
    ] {
        let mut play = score("stable");
        play.mode = mode;
        play.id = format!("stable:mode-{mode}");
        play.map_hash = format!("{mode:032x}");
        play.n300 = n300;
        play.n100 = n100;
        play.n50 = n50;
        play.n_geki = geki;
        play.n_katu = katu;
        play.misses = misses;
        play.combo = 93 + u32::from(mode);
        play.max_combo = Some(600); // A difficulty limit is not the achieved max.
        play.calculation_version = library::ENGINE.into();
        play.pp = Some(f64::from(mode) * 50.0);
        play.stars = Some(4.2);
        fixture.add(&play);
        let bytes = replay_bytes(&play, 20_170_101);
        fs::write(
            stable.join("Data/r").join(stable_filename(&play).unwrap()),
            &bytes,
        )
        .unwrap();
        fs::write(stable.join(format!("Replays/{mode}.osr")), bytes).unwrap();
        fs::write(
            lazer.join(format!("exports/{mode}.osr")),
            replay_bytes(&play, 30_000_019),
        )
        .unwrap();
    }

    let started = std::time::Instant::now();
    let exports = loop {
        let page = fixture
            .profile
            .search_replays("", None, None, None, Some("exports"), 0)
            .unwrap();
        if !page.indexing {
            break page.rows;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let history = fixture
        .profile
        .search_replays("", None, None, None, Some("history"), 0)
        .unwrap()
        .rows;
    assert_eq!(history.len(), 4);
    assert_eq!(exports.len(), 8);
    for attempt in history.into_iter().chain(exports) {
        assert_eq!(attempt.pp, Some(f64::from(attempt.mode) * 50.0));
        assert_eq!(attempt.stars, Some(4.2));
        assert_eq!(attempt.raw_score, 12345);
        assert_eq!(attempt.accuracy, Some(99.0));
        let expected = match attempt.mode {
            0 => [102, 5, 3, 12, 4, 1, 93],
            1 => [83, 9, 0, 0, 0, 4, 94],
            2 => [190, 22, 58, 0, 7, 3, 95],
            3 => [83, 12, 5, 390, 18, 6, 96],
            _ => panic!("unknown ruleset"),
        };
        let row = serde_json::to_value(attempt).unwrap();
        let actual = ["n300", "n100", "n50", "nGeki", "nKatu", "misses", "combo"]
            .map(|key| row[key].as_u64().unwrap());
        assert_eq!(actual, expected);
    }
}

#[test]
fn settings_expose_only_numeric_difficulty_overrides() {
    let mut play = score("lazer");
    play.mods_json = r#"[{"acronym":"DA","settings":{"approach_rate":9.1,"drain_rate":5,"circle_size":-1,"other":"omitted"}},{"acronym":"DT","settings":{"speed_change":1.2}}]"#.into();
    let (rate, adjust) = crate::replays::score_settings(&play);
    assert_eq!(rate, Some(1.2));
    assert_eq!(
        adjust,
        Some(serde_json::json!({"approach_rate":9.1,"drain_rate":5}))
    );
}

#[test]
fn export_stats_follow_one_canonical_play_and_refresh_without_reindexing() {
    let fixture = Fixture::new();
    let folder = fixture.install("lazer").join("exports");
    fs::create_dir(&folder).unwrap();
    let mut play = score("lazer");
    play.date = "2026-02-20T01:55:59.492694300Z".into();
    play.mods = 64;
    play.mods_json =
        r#"[{"acronym":"DT","settings":{"speed_change":1.25}},{"acronym":"BR"}]"#.into();
    play.mods_display = "DTBR".into();
    // The first lazer header has no legacy accuracy or required extension.
    fs::write(folder.join("export.osr"), replay_bytes(&play, 30_000_000)).unwrap();
    let read = || {
        let start = std::time::Instant::now();
        loop {
            let mut page = fixture
                .profile
                .search_replays("", None, None, None, Some("exports"), 0)
                .unwrap();
            if !page.indexing {
                assert_eq!(page.rows.len(), 1);
                return page.rows.pop().unwrap();
            }
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let empty = read();
    let fun = || {
        let mods = serde_json::from_value(serde_json::json!({
            "values": ["DT"], "strict": false, "anyFun": true,
        }))
        .unwrap();
        fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    mods: Some(&mods),
                    ..Default::default()
                },
                Some("exports"),
                0,
            )
            .unwrap()
            .rows
            .len()
    };
    assert_eq!(fun(), 0);
    assert!(empty.pp.is_none() && empty.accuracy.is_none());
    assert!(empty.rate.is_none() && empty.mapper.is_empty());
    play.date = "2026-02-20T01:55:59.492+00:00".into();
    play.pp = Some(321.0);
    play.stars = Some(6.75);
    play.map_stats = Some(library::MapStats {
        ar: 10.,
        od: 9.,
        cs: 4.,
        hp: 6.,
    });
    play.calculation_version = crate::lazer::ENGINE.into();
    fixture.add(&play);
    // A pending selected calculator must never fall back to the base value.
    let pending = read();
    assert_eq!(fun(), 1);
    assert_eq!(pending.accuracy, play.accuracy);
    assert_eq!(pending.pp, None);
    assert_eq!(pending.rate, Some(1.25));
    let filtered = |field: &str, value: f64| {
        let term: ReplayComparison = serde_json::from_value(
            serde_json::json!({"field": field,"operator":">","value":value}),
        )
        .unwrap();
        fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    comparisons: &[term],
                    ..Default::default()
                },
                Some("exports"),
                0,
            )
            .unwrap()
            .rows
            .len()
    };
    assert_eq!(filtered("ar", 10.5), 1);
    assert_eq!(filtered("ar", 10.7), 0);
    assert_eq!(filtered("stars", 6.), 0);
    assert!(pending.difficulty_adjust.is_none());
    assert_eq!(pending.mapper, play.mapper);
    fixture
        .db
        .execute("UPDATE metadata SET data='rosu' WHERE key='calculator'", [])
        .unwrap();
    assert_eq!(read().pp, play.pp);
    assert_eq!(filtered("stars", 6.), 1);

    let mut alias = play.clone();
    alias.id = "stable:copy".into();
    alias.source = "stable".into();
    alias.pp = Some(10.0);
    fixture.add(&alias);
    let ambiguous = read();
    assert_eq!(fun(), 0);
    assert!(ambiguous.pp.is_none() && ambiguous.accuracy.is_none());
    assert_eq!(filtered("ar", 10.), 0);
    assert_eq!(filtered("stars", 6.), 0);
    fixture
        .db
        .execute(
            "INSERT INTO score_links VALUES(?1, ?2)",
            params![alias.id, play.id],
        )
        .unwrap();
    let linked = read();
    assert_eq!(linked.id, empty.id);
    assert_eq!(linked.pp, play.pp);
    for changed in ["mods", "combo", "rawScore", "n100"] {
        let mut wrong = linked.clone();
        match changed {
            "mods" => wrong.mods = 8,
            "combo" => wrong.combo += 1,
            "rawScore" => wrong.raw_score += 1,
            _ => wrong.n100 += 1,
        }
        assert!(exported_play(&fixture.db, &wrong).unwrap().is_none());
    }
    let mut different = linked.clone();
    different.player = "Different player".into();
    assert!(exported_play(&fixture.db, &different).unwrap().is_none());
    different = linked;
    different.date = "2026-02-20T01:55:59.495Z".into();
    assert!(exported_play(&fixture.db, &different).unwrap().is_none());
    assert!(
        fixture
            .profile
            .open_replay_result(&empty.id, Some("lazer"))
            .unwrap()
            .is_some()
    );
}

#[test]
fn replay_player_uses_recorded_identity_and_never_promotes_manual_aliases() {
    let confirmed = |id| {
        Some(ReplayPlayer {
            id,
            inferred: false,
        })
    };
    let inferred = |id| Some(ReplayPlayer { id, inferred: true });
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("shared");
    let mut play = score("stable");
    let mut replay = osu_replay::decode(&replay_bytes(&play, 20_170_101)).unwrap();
    assert_eq!(Profile::replay_player(&home, &replay).unwrap(), None);
    assert!(!home.exists());
    replay.lazer = Some(serde_json::json!({"user_id": 40}));
    assert_eq!(
        Profile::replay_player(&home, &replay).unwrap(),
        confirmed(40)
    );
    assert!(!home.exists());
    replay.lazer = None;

    let suite = Profile::open_suite(&home, &[]).unwrap();
    let db = library::db(suite.database()).unwrap();
    crate::players::save(
        &db,
        crate::players::Account {
            id: 30,
            name: "New display name".into(),
            aliases: vec![play.player.clone()],
        },
    )
    .unwrap();
    let save = |play: &Score| {
        db.execute(
            "INSERT OR REPLACE INTO scores(id,data) VALUES(?1,?2)",
            params![play.id, serde_json::to_string(play).unwrap()],
        )
        .unwrap();
    };
    play.player_id = Some(1);
    save(&play);
    let mut repurposed_name = play.clone();
    repurposed_name.id = "lazer:other".into();
    repurposed_name.date = "2024-01-01T00:00:00Z".into();
    repurposed_name.player_id = Some(50);
    save(&repurposed_name);
    assert_eq!(Profile::replay_player(&home, &replay).unwrap(), None);

    let mut linked = play.clone();
    linked.id = "lazer:exact".into();
    linked.source = "lazer".into();
    linked.player_id = Some(40);
    save(&linked);
    // A duplicate alone does not establish a unique canonical match.
    assert_eq!(Profile::replay_player(&home, &replay).unwrap(), None);
    db.execute(
        "INSERT INTO score_links VALUES(?1,?2)",
        params![linked.id, play.id],
    )
    .unwrap();
    assert_eq!(
        Profile::replay_player(&home, &replay).unwrap(),
        inferred(40)
    );
    replay.lazer = Some(serde_json::json!({"user_id": 43}));
    assert_eq!(
        Profile::replay_player(&home, &replay).unwrap(),
        confirmed(43)
    );
    replay.lazer = Some(serde_json::json!({"user_id": 40}));
    assert_eq!(
        Profile::replay_player(&home, &replay).unwrap(),
        confirmed(40)
    );
    play.player_id = Some(50);
    save(&play);
    replay.lazer = None;
    assert_eq!(Profile::replay_player(&home, &replay).unwrap(), None);
    crate::player_profiles::store(
        &db,
        &crate::player_profiles::Profile {
            id: 50,
            name: play.player,
            aliases: vec![],
            joined: "2024-02-01T00:00:00Z".into(),
            fetched: 0,
        },
    )
    .unwrap();
    // A cached account creation date after the replay disqualifies a weak ID.
    assert_eq!(
        Profile::replay_player(&home, &replay).unwrap(),
        inferred(40)
    );

    linked.solo_online_id = Some("9600".into());
    save(&linked);
    assert_eq!(
        Profile::replay_player(&home, &replay).unwrap(),
        confirmed(40)
    );
    replay.lazer = Some(serde_json::json!({"user_id": 43}));
    assert_eq!(Profile::replay_player(&home, &replay).unwrap(), None);
}

#[test]
fn player_filter_combines_exports_and_history_before_ranking_and_respects_client() {
    let fixture = Fixture::new();
    let data = fixture.install("stable").join("Data/r");
    let folder = fixture.install("lazer").join("exports");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir(&folder).unwrap();
    let mut play = score("stable");
    play.player = "A'B".into();
    play.mods = 256;
    play.player_aliases = vec!["Other".into()];
    play.mapper = "Painter".into();
    fixture.add(&play);
    fs::write(
        data.join(stable_filename(&play).unwrap()),
        replay_bytes(&play, 20_170_101),
    )
    .unwrap();
    for (index, name) in ["A'B", "AB", "Other"].into_iter().enumerate() {
        let mut exported = play.clone();
        exported.player = name.into();
        exported.combo = 200 + index as u32;
        fs::write(
            folder.join(format!("{index}.osr")),
            replay_bytes(&exported, 20_170_101),
        )
        .unwrap();
    }
    let find = |player: &str, kind, origin| {
        let start = std::time::Instant::now();
        loop {
            let page = fixture
                .profile
                .search_scoped_replays(
                    "",
                    kind,
                    None,
                    ReplayScope {
                        player: Some(player),
                        order: ReplayOrder {
                            by: ReplaySort::Combo,
                            ascending: false,
                        },
                        ..ReplayScope::default()
                    },
                    origin,
                    0,
                )
                .unwrap();
            if !page.indexing {
                return page;
            }
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let combined = find("A'B", None, None);
    assert_eq!(combined.players, ["A'B", "AB", "Other"]);
    assert_eq!(combined.next, None);
    assert_eq!(combined.rows.len(), 2);
    assert_eq!(combined.rows[0].source, "lazer");
    assert_eq!(combined.rows[1].mapper, "Painter");
    assert!(combined.rows.iter().all(|r| r.rate == Some(0.75)));
    // Same ranking key except player. General text folding removes apostrophes,
    // while the dedicated filter preserves exact recorded names.
    let alternate = find("AB", None, None);
    assert_eq!(alternate.rows.len(), 1);
    assert_eq!(alternate.rows[0].combo, 201);
    assert_eq!(find("A'B", Some("stable"), None).players, ["A'B"]);
    assert_eq!(find("A'B", None, Some("exports")).rows.len(), 1);
    assert!(find("Other", None, Some("history")).rows.is_empty());

    let mut new_play = score("stable");
    new_play.id = "stable:new".into();
    new_play.player = "New".into();
    fixture.add(&new_play);
    assert_eq!(find("Other", None, Some("history")).players, ["A'B", "New"]);
    for invalid in ["", "\0", &"é".repeat(129)] {
        assert!(
            fixture
                .profile
                .search_scoped_replays(
                    "",
                    None,
                    None,
                    ReplayScope {
                        player: Some(invalid),
                        ..ReplayScope::default()
                    },
                    None,
                    0,
                )
                .is_err()
        );
    }
}

#[test]
fn picker_groups_case_and_linked_names_across_sources_before_ranking_and_reloads_links() {
    let fixture = Fixture::new();
    let history = fixture.install("stable").join("Data/r");
    let exports = fixture.install("lazer").join("exports");
    fs::create_dir_all(&history).unwrap();
    fs::create_dir(&exports).unwrap();
    for i in 0..=26 {
        let mut play = score("stable");
        play.id = format!("stable:{i}");
        play.map_hash = format!("{i:032x}");
        play.combo = i + 100;
        play.player = match i {
            26 => "SnowDrop2",
            0..=3 => "Old Name",
            _ if i % 2 == 0 => "SnowDrop",
            _ => "snowdrop",
        }
        .into();
        let bytes = replay_bytes(&play, 20_170_101);
        if i % 2 == 0 {
            fixture.add(&play);
            fs::write(history.join(stable_filename(&play).unwrap()), bytes).unwrap();
        } else {
            fs::write(exports.join(format!("{i}.osr")), bytes).unwrap();
        }
    }
    let find = |player, origin, offset| {
        let started = std::time::Instant::now();
        loop {
            let scope = ReplayScope {
                player: Some(player),
                order: ReplayOrder {
                    by: ReplaySort::Combo,
                    ascending: false,
                },
                ..ReplayScope::default()
            };
            let page = fixture
                .profile
                .search_scoped_replays("", None, None, scope, origin, offset)
                .unwrap();
            if !page.indexing {
                return page;
            }
            assert!(started.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let before = find(" SNOWDROP ", None, 0);
    assert_eq!(before.players, ["Old Name", "SnowDrop", "SnowDrop2"]);
    assert_eq!(before.selected_player.as_deref(), Some("SnowDrop"));
    assert_eq!(before.rows.len(), 22);
    crate::players::save(
        &fixture.db,
        crate::players::Account {
            id: 42,
            name: "SnowDrop".into(),
            aliases: vec!["Old Name".into()],
        },
    )
    .unwrap();
    let mut linked = find("snowdrop", None, 0);
    assert_ne!(before.revision, linked.revision);
    assert_eq!(linked.players, ["SnowDrop", "SnowDrop2"]);
    assert_eq!(linked.rows.len(), PAGE);
    let end = find("OLD NAME", None, linked.next.unwrap());
    assert_eq!(end.selected_player.as_deref(), Some("SnowDrop"));
    assert_eq!(end.next, None);
    linked.rows.extend(end.rows);
    assert_eq!(
        linked.rows.iter().map(|r| r.combo).collect::<Vec<_>>(),
        (100..126).rev().collect::<Vec<_>>()
    );
    assert_eq!(linked.rows[0].player, "snowdrop");
    assert_eq!(linked.rows.last().unwrap().player, "Old Name");
    assert_eq!(find("SnowDrop", Some("exports"), 0).rows.len(), 13);
    assert_eq!(find("SnowDrop", Some("history"), 0).rows.len(), 13);
    crate::players::remove(&fixture.db, 42).unwrap();
    assert_eq!(find("snowdrop", None, 0).rows.len(), 22);
}

#[test]
fn local_name_links_project_only_existing_imported_keys_and_invalidate_sorted_pages() {
    let fixture = Fixture::new();
    let data = fixture.install("stable").join("Data/r");
    let exports = fixture.install("lazer").join("exports");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir(&exports).unwrap();
    for (i, name) in [
        "Keeper",
        "Former",
        "Other",
        "former",
        "Historical",
        "Only export",
    ]
    .into_iter()
    .enumerate()
    {
        let mut play = score("stable");
        play.id = format!("stable:{i}");
        play.map_hash = format!("{i:032x}");
        play.combo = 100 + i as u32;
        play.player = name.into();
        if i == 0 {
            play.player_id = Some(42);
            play.player_aliases = vec!["Historical".into()];
        }
        let bytes = replay_bytes(&play, 20_170_101);
        if i < 3 {
            fixture.add(&play);
            fs::write(data.join(stable_filename(&play).unwrap()), bytes).unwrap();
        } else {
            fs::write(exports.join(format!("{i}.osr")), bytes).unwrap();
        }
    }
    let find = |player, links: &[ReplayNameLink], origin| {
        let start = std::time::Instant::now();
        loop {
            let scope = ReplayScope {
                player: Some(player),
                name_links: links,
                order: ReplayOrder {
                    by: ReplaySort::Combo,
                    ascending: false,
                },
                ..ReplayScope::default()
            };
            let page = fixture
                .profile
                .search_scoped_replays("", None, None, scope, origin, 0)
                .unwrap();
            if !page.indexing {
                return page;
            }
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let link = |from: &str, to: &str| ReplayNameLink {
        from: from.into(),
        to: to.into(),
    };
    let links = [
        link("name:former", "id:42"),
        link("name:former", "name:other"),
        link("id:42", "name:other"),
        link("name:other", "name:former"),
        link("name:only export", "id:42"),
    ];
    let before = find("Keeper", &[], None);
    assert_eq!(before.rows.len(), 2);
    let merged = find("Keeper", &links, None);
    assert_ne!(merged.revision, before.revision);
    assert_eq!(merged.players, ["Keeper", "Only export", "Other"]);
    assert_eq!(
        merged
            .rows
            .iter()
            .map(|r| r.player.as_str())
            .collect::<Vec<_>>(),
        ["Historical", "former", "Former", "Keeper"]
    );
    let alias = find("Former", &links, Some("exports"));
    assert_eq!(alias.rows.len(), 2);
    assert_eq!(alias.players, ["Keeper", "Only export"]);
    assert_eq!(
        serde_json::to_value(&alias).unwrap()["selectedPlayer"],
        "Keeper"
    );
    assert_eq!(find("Keeper", &[], None).rows.len(), 2);
    // A newly discovered account using the historical name cannot inherit
    // a link that was created for the old unlinked name key.
    fixture
        .db
        .execute(
            "UPDATE scores SET data=json_set(data,'$.playerId',73) WHERE id='stable:1'",
            [],
        )
        .unwrap();
    assert_eq!(find("Keeper", &links[..1], None).rows.len(), 2);
}

#[test]
fn guest_ids_allow_linked_copies_and_known_names_to_resolve_without_claiming_other_guests() {
    let fixture = Fixture::new();
    let data = fixture.install("stable").join("Data/r");
    fs::create_dir_all(&data).unwrap();
    for (i, (name, id)) in [("Former", 1), ("Former", 0), ("Current", 1), ("Guest", 1)]
        .into_iter()
        .enumerate()
    {
        let mut play = score("stable");
        play.id = format!("stable:{i}");
        play.map_hash = format!("{i:032x}");
        play.player = name.into();
        play.player_id = Some(id);
        fixture.add(&play);
        fs::write(
            data.join(stable_filename(&play).unwrap()),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
    }
    let mut copy = score("lazer");
    copy.player_id = Some(42);
    copy.player = "Current".into();
    fixture.add(&copy);
    fixture
        .db
        .execute("INSERT INTO score_links VALUES(?1,'stable:0')", [copy.id])
        .unwrap();
    let links = [ReplayNameLink {
        from: "name:guest".into(),
        to: "id:42".into(),
    }];
    let find = |name_links: &[ReplayNameLink]| {
        fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    player: Some("Current"),
                    name_links,
                    ..ReplayScope::default()
                },
                Some("history"),
                0,
            )
            .unwrap()
    };
    let grouped = find(&[]);
    assert_eq!(grouped.players, ["Former", "Guest"]);
    assert_eq!(grouped.rows.len(), 3);
    assert!(grouped.rows.iter().all(|play| play.player != "Guest"));
    assert_eq!(find(&links).rows.len(), 4);
}

#[test]
fn same_name_account_filters_keep_wide_ids_across_clients_and_after_a_rescan() {
    let fixture = Fixture::new();
    let data = fixture.install("stable").join("Data/r");
    let lazer = fixture.install("lazer");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(lazer.join("files")).unwrap();
    super::super::table(&fixture.db).unwrap();
    let mut first = score("stable");
    first.player_id = Some(4_294_967_296);
    fixture.add(&first);
    fs::write(
        data.join(stable_filename(&first).unwrap()),
        replay_bytes(&first, 20_170_101),
    )
    .unwrap();
    let mut second = score("lazer");
    second.player_id = Some(99);
    fixture.add(&second);
    let file = lazer.join("files/copied");
    fs::write(&file, replay_bytes(&second, 20_170_101)).unwrap();
    fixture
        .db
        .execute(
            "INSERT INTO replay_locations VALUES(?1,?2,?3)",
            params![
                second.id,
                sources::key("lazer", &lazer),
                file.to_string_lossy()
            ],
        )
        .unwrap();
    let find = |kind, player| {
        fixture
            .profile
            .search_scoped_replays(
                "",
                Some(kind),
                None,
                ReplayScope {
                    player: Some(player),
                    ..ReplayScope::default()
                },
                Some("history"),
                0,
            )
            .unwrap()
    };
    let wide = "Fixture (ID 4294967296)";
    let stable = find("stable", wide);
    assert_eq!(stable.players, [wide]);
    assert_eq!(stable.rows[0].id, first.id);
    let switched = find("lazer", wide);
    assert_eq!(switched.players, ["Fixture (ID 99)"]);
    assert_eq!(switched.selected_player.as_deref(), Some(wide));
    assert!(switched.rows.is_empty());
    assert_eq!(find("lazer", "Fixture (ID 99)").rows[0].id, second.id);
    fixture
        .db
        .execute("DELETE FROM scores WHERE id=?1", [first.id])
        .unwrap();
    let removed = find("lazer", wide);
    assert_eq!(removed.players, ["Fixture"]);
    assert_eq!(removed.selected_player.as_deref(), Some(wide));
    assert!(removed.rows.is_empty());
}

#[test]
fn picker_keeps_reused_and_ambiguous_names_separate_from_recorded_ids() {
    let fixture = Fixture::new();
    let history = fixture.install("stable").join("Data/r");
    fs::create_dir_all(&history).unwrap();
    for (id, name, joined) in [(42, "Current", "2015"), (99, "Shared", "2019")] {
        crate::player_profiles::store(
            &fixture.db,
            &crate::player_profiles::Profile {
                id,
                name: name.into(),
                aliases: vec!["Shared".into()],
                joined: format!("{joined}-01-01T00:00:00Z"),
                fetched: 0,
            },
        )
        .unwrap();
    }
    for (n, (id, year)) in [
        (None, 2017),
        (Some(42), 2021),
        (Some(99), 2021),
        (None, 2022),
    ]
    .into_iter()
    .enumerate()
    {
        let mut play = score("stable");
        play.id = format!("stable:{n}");
        play.map_hash = format!("{n:032x}");
        play.player = "Shared".into();
        play.player_id = id;
        play.date = format!("{year}-01-01T00:00:00Z");
        fixture.add(&play);
        fs::write(
            history.join(stable_filename(&play).unwrap()),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
    }
    let find = |player| {
        fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    player: Some(player),
                    ..ReplayScope::default()
                },
                Some("history"),
                0,
            )
            .unwrap()
    };
    let first = find("Current");
    assert_eq!(
        first.players,
        ["Current", "Shared (ID 99)", "Shared (unlinked)"]
    );
    assert_eq!(
        first.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["stable:1", "stable:0"]
    );
    assert_eq!(find("Shared (ID 99)").rows[0].id, "stable:2");
    assert_eq!(find("Shared (unlinked)").rows[0].id, "stable:3");
}

#[test]
fn text_filter_finds_older_recordings_and_excludes_incorrect_headers() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    for i in 0..300 {
        let mut newer = score("stable");
        newer.id = format!("stable:{i:032x}");
        newer.map_hash = format!("{i:032x}");
        newer.date = "2024-01-01T00:00:00Z".into();
        newer.combo = 400;
        fixture.add(&newer);
    }
    let mut old = score("stable");
    old.player = "Étoile".into();
    old.title = "Étoile des neiges".into();
    old.difficulty = "Winter Very Hard".into();
    fixture.add(&old);
    let file = stable.join("Data/r").join(stable_filename(&old).unwrap());
    fs::write(&file, replay_bytes(&old, 20_170_101)).unwrap();
    let exact = fixture
        .profile
        .search_replays(
            "éTOILE WINTER",
            Some("stable"),
            Some(0),
            Some(&old.map_hash),
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(exact.rows.len(), 1);
    assert_eq!(exact.rows[0].id, old.id);
    assert_eq!(exact.next, None);
    let (list, version) = fixture.collection(&old.map_hash);
    let scoped = |rev| {
        fixture.profile.search_scoped_replays(
            "",
            None,
            None,
            ReplayScope {
                collection: Some((list, rev)),
                ..ReplayScope::default()
            },
            Some("history"),
            0,
        )
    };
    assert!(scoped(list).is_err());
    let matched = scoped(version).unwrap();
    assert_eq!(matched.rows.len(), 1);
    assert_eq!(matched.rows[0].id, old.id);
    fixture
        .db
        .execute("UPDATE collection_entries SET hash=?1", [[0xff_u8; 16]])
        .unwrap();
    assert!(scoped(version).unwrap().rows.is_empty());
    let wrong_mode = fixture
        .profile
        .search_replays("winter", None, Some(1), None, None, 0)
        .unwrap();
    assert!(wrong_mode.rows.is_empty());
    let first = fixture
        .profile
        .search_replays("", None, None, None, None, 0)
        .unwrap();
    assert!(first.rows.is_empty());
    assert_eq!(first.players, ["Fixture", "Étoile"]);
    let last = fixture
        .profile
        .search_replays("", None, None, None, None, first.next.unwrap())
        .unwrap();
    assert_eq!(last.rows[0].id, old.id);
    let sorted = |offset, player| {
        fixture
            .profile
            .search_scoped_replays(
                "",
                None,
                None,
                ReplayScope {
                    player,
                    order: ReplayOrder {
                        by: ReplaySort::Combo,
                        ascending: false,
                    },
                    ..ReplayScope::default()
                },
                Some("history"),
                offset,
            )
            .unwrap()
    };
    let missing = sorted(0, None);
    assert!(missing.rows.is_empty());
    assert_eq!(sorted(missing.next.unwrap(), None).rows[0].id, old.id);
    let selected = sorted(0, Some("Étoile"));
    assert_eq!(selected.rows[0].id, old.id);
    assert_eq!(selected.next, None);
    let mut different_play = old.clone();
    different_play.player = "Someone else".into();
    fs::write(&file, replay_bytes(&different_play, 20_170_101)).unwrap();
    let mismatch = fixture
        .profile
        .search_replays("winter", None, None, None, None, 0)
        .unwrap();
    assert!(mismatch.rows.is_empty());
}

#[test]
fn legacy_mod_flags_and_literal_names_are_searchable_across_fields() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    let mut play = score("stable");
    play.title = "SNOW \"Étoile\" \\Encore 夜の歌".into();
    play.player_aliases = vec!["One \"Nickname\"".into()];
    play.mods = (1 << 3) | (1 << 6);
    assert!(play.mods_display.is_empty());
    fixture.add(&play);
    let bytes = replay_bytes(&play, 20_170_101);
    fs::write(
        stable.join("Data/r").join(stable_filename(&play).unwrap()),
        bytes,
    )
    .unwrap();

    let page = fixture
        .profile
        .search_replays(
            "hd dt \"éTOILE\" \\encore \"nickname\" 2017-01-01",
            Some("stable"),
            Some(0),
            None,
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].id, play.id);
    assert_eq!(page.rows[0].mods_display, "DTHD");
    let query = |term| {
        fixture
            .profile
            .search_replays(term, None, None, None, Some("history"), 0)
            .unwrap()
            .rows
    };
    assert_eq!(query("snow nickname").len(), 1);
    assert_eq!(query("yorunouta nickname").len(), 1);
    assert_eq!(query("夜の歌 yoru").len(), 1);
    let peer = Connection::open(fixture.profile.database()).unwrap();
    peer.execute("UPDATE scores SET data=json_set(data,'$.title','Different','$.playerAliases',json_array('Fresh Alias'))",[]).unwrap();
    assert!(query("snow").is_empty());
    assert_eq!(query("different fresh hd")[0].id, play.id);

    let missing = fixture
        .profile
        .search_replays(
            "hr \"éTOILE\" 2017-01-01",
            Some("stable"),
            Some(0),
            None,
            Some("history"),
            0,
        )
        .unwrap();
    assert!(missing.rows.is_empty());
}

#[test]
fn linked_lazer_alias_is_searchable_by_hash_and_owns_the_fallback_file() {
    let fixture = Fixture::new();
    let lazer = fixture.install("lazer");
    super::super::table(&fixture.db).unwrap();
    fs::create_dir_all(lazer.join("files")).unwrap();
    let mut primary = score("stable");
    primary.title = "Old song".into();
    let mut alias = primary.clone();
    alias.id = "lazer:linked".into();
    alias.source = "lazer".into();
    alias.player = "fixture".into();
    let bytes = replay_bytes(&alias, 20_170_101);
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    let primary_bytes = replay_bytes(&primary, 20_170_102);
    fs::write(
        stable
            .join("Data/r")
            .join(stable_filename(&primary).unwrap()),
        &primary_bytes,
    )
    .unwrap();
    let file = lazer.join("files/verified");
    fs::write(&file, &bytes).unwrap();
    alias.map_hash = "a".repeat(64);
    fixture.add(&primary);
    fixture.add(&alias);
    fixture
        .db
        .execute(
            "INSERT INTO verified_revisions(sha,md5) VALUES(?1,?2)",
            params![alias.map_hash, primary.map_hash],
        )
        .unwrap();
    fixture
        .db
        .execute(
            "INSERT INTO score_links(alias_id,canonical_id) VALUES(?1,?2)",
            params![alias.id, primary.id],
        )
        .unwrap();
    fixture
        .db
        .execute(
            "INSERT INTO replay_locations(id,source_key,path) VALUES(?1,?2,?3)",
            params![
                alias.id,
                sources::key("lazer", &lazer),
                file.to_string_lossy()
            ],
        )
        .unwrap();
    let page = fixture
        .profile
        .search_scoped_replays(
            "old song",
            Some("lazer"),
            Some(0),
            ReplayScope {
                hash: Some(&primary.map_hash),
                player: Some(&primary.player),
                ..ReplayScope::default()
            },
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.players, ["Fixture"]);
    assert_eq!(page.rows[0].source, "lazer");
    assert_eq!(page.rows[0].id, primary.id);
    assert_eq!(
        fixture
            .profile
            .open_replay_result(&primary.id, None)
            .unwrap(),
        Some(primary_bytes)
    );
    assert_eq!(
        fixture
            .profile
            .open_replay_result(&page.rows[0].id, Some("lazer"))
            .unwrap(),
        Some(bytes)
    );
}

#[test]
fn collection_resolves_lazer_only_through_a_verified_revision() {
    let fixture = Fixture::new();
    let lazer = fixture.install("lazer");
    super::super::table(&fixture.db).unwrap();
    fs::create_dir_all(lazer.join("files")).unwrap();
    let mut play = score("lazer");
    let file = lazer.join("files/verified");
    fs::write(&file, replay_bytes(&play, 20_170_101)).unwrap();
    let md5 = std::mem::replace(&mut play.map_hash, "b".repeat(64));
    fixture.add(&play);
    fixture
        .db
        .execute(
            "INSERT INTO replay_locations(id,source_key,path) VALUES(?1,?2,?3)",
            params![
                play.id,
                sources::key("lazer", &lazer),
                file.to_string_lossy()
            ],
        )
        .unwrap();
    let scope = fixture.collection(&md5);
    let search = || {
        fixture
            .profile
            .search_scoped_replays(
                "",
                Some("lazer"),
                None,
                ReplayScope {
                    collection: Some(scope),
                    ..ReplayScope::default()
                },
                Some("history"),
                0,
            )
            .unwrap()
    };
    assert!(search().rows.is_empty());
    fixture
        .db
        .execute(
            "INSERT INTO verified_revisions(sha,md5) VALUES(?1,?2)",
            params![play.map_hash, md5],
        )
        .unwrap();
    assert_eq!(search().rows.len(), 1);
}

#[test]
fn mapset_search_applies_direct_published_membership_to_history_and_exports() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    fs::create_dir(stable.join("Replays")).unwrap();
    let hashes = ["a", "b", "c", "d"].map(|digit| digit.repeat(32));
    let [anchor, sibling, across, unrelated] = &hashes;
    for (i, hash) in hashes.iter().enumerate() {
        let mut play = score("stable");
        play.id = format!("stable:{hash}");
        play.map_hash.clone_from(hash);
        play.date = format!("2017-01-01T00:00:{i:02}Z");
        let bytes = replay_bytes(&play, 20_170_101);
        fs::write(
            stable.join("Data/r").join(stable_filename(&play).unwrap()),
            &bytes,
        )
        .unwrap();
        fs::write(stable.join(format!("Replays/{i}.osr")), bytes).unwrap();
        fixture.add(&play);
    }
    let anchors = anchor.to_uppercase();
    let find = |origin, hash, collection| {
        fixture.profile.search_scoped_replays(
            "",
            None,
            Some(0),
            ReplayScope {
                hash,
                mapset: Some(&anchors),
                collection,
                ..ReplayScope::default()
            },
            origin,
            0,
        )
    };
    let hashes_of = |page: ReplaySearchPage| {
        let mut hashes: Vec<_> = page.rows.into_iter().map(|row| row.hash).collect();
        hashes.sort_unstable();
        hashes
    };
    assert_eq!(
        hashes_of(find(Some("history"), None, None).unwrap()),
        std::slice::from_ref(anchor)
    );
    assert!(find(Some("history"), Some(sibling), None).is_err());

    let published = fixture.profile.catalog_connection().unwrap();
    published
        .execute_batch(
            "CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE catalog_sets(installation TEXT, set_key TEXT, hash TEXT,
             PRIMARY KEY(installation,set_key,hash)) WITHOUT ROWID;
         INSERT INTO metadata VALUES('catalog_commit','identity-1:fixture');",
        )
        .unwrap();
    sources::save(&published, sources::list(&fixture.db).unwrap()).unwrap();
    for (installation, key, hash) in [
        ("stable-one", "set-a", anchor),
        ("stable-one", "set-a", sibling),
        ("lazer-two", "set-b", anchor),
        ("lazer-two", "set-b", across),
        ("stable-three", "set-c", across),
        ("stable-three", "set-c", unrelated),
    ] {
        published
            .execute(
                "INSERT INTO catalog_sets VALUES(?1,?2,?3)",
                params![installation, key, hash],
            )
            .unwrap();
    }
    let matching = vec![anchor.clone(), sibling.clone(), across.clone()];
    assert_eq!(
        hashes_of(find(Some("history"), None, None).unwrap()),
        matching
    );
    let started = std::time::Instant::now();
    loop {
        let page = find(Some("exports"), None, None).unwrap();
        if !page.indexing {
            assert_eq!(hashes_of(page), matching);
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    crate::collections::schema(&published).unwrap();
    let (list, version) = fixture.collection(sibling);
    published
        .execute(
            "INSERT INTO game_collections VALUES(?1,'stable',0,'Winter',?2,2,'stable')",
            params![list, version],
        )
        .unwrap();
    for (ordinal, hash) in (0_i64..).zip([sibling, unrelated]) {
        published
            .execute(
                "INSERT INTO collection_entries VALUES(?1,?2,?3)",
                params![list, ordinal, osu_source::revision_md5(hash).unwrap()],
            )
            .unwrap();
    }
    for origin in ["history", "exports"] {
        assert_eq!(
            hashes_of(find(Some(origin), None, Some((list, version))).unwrap()),
            std::slice::from_ref(sibling),
        );
    }
    published
        .execute(
            "UPDATE metadata SET data='legacy' WHERE key='catalog_commit'",
            [],
        )
        .unwrap();
    assert_eq!(
        hashes_of(find(Some("history"), None, None).unwrap()),
        std::slice::from_ref(anchor)
    );
}

#[test]
fn loose_exports_page_and_revalidate_paths() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    let lazer = fixture.install("lazer");
    fs::create_dir(stable.join("Replays")).unwrap();
    fs::create_dir(lazer.join("exports")).unwrap();
    let mut play = score("stable");
    play.player = "Fixture".into();
    let bytes = replay_bytes(&play, 20_170_101);
    for i in 0..25 {
        play.date = format!("2017-01-01T00:00:{i:02}Z");
        fs::write(
            stable.join(format!("Replays/Uncommon {i}.osr")),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
    }
    fs::write(
        stable.join("Replays/Uncommon duplicate.osr"),
        replay_bytes(&play, 20_170_101),
    )
    .unwrap();
    let file = lazer.join("exports/Lazer Uncommon.OSR");
    fs::write(&file, &bytes).unwrap();

    let initial = fixture
        .profile
        .search_replays(
            "uncommon fixture 2017-01-01",
            None,
            Some(0),
            None,
            Some("exports"),
            0,
        )
        .unwrap();
    assert!(initial.indexing);
    let started = std::time::Instant::now();
    let page = loop {
        let page = fixture
            .profile
            .search_replays(
                "uncommon fixture 2017-01-01",
                None,
                Some(0),
                None,
                Some("exports"),
                0,
            )
            .unwrap();
        if !page.indexing {
            break page;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!((page.rows.len(), page.next), (24, Some(24)));
    let scope = fixture.collection(&play.map_hash);
    let scoped = || {
        fixture
            .profile
            .search_scoped_replays(
                "",
                Some("lazer"),
                None,
                ReplayScope {
                    collection: Some(scope),
                    ..ReplayScope::default()
                },
                Some("exports"),
                0,
            )
            .unwrap()
    };
    assert_eq!(scoped().rows.len(), 1);
    fixture
        .db
        .execute("UPDATE collection_entries SET hash=?1", [[0xff_u8; 16]])
        .unwrap();
    assert!(scoped().rows.is_empty());
    let last = fixture
        .profile
        .search_replays(
            "uncommon fixture 2017-01-01",
            None,
            Some(0),
            None,
            Some("exports"),
            page.next.unwrap(),
        )
        .unwrap();
    assert_eq!((last.rows.len(), last.next), (2, None));
    assert!(
        page.rows
            .iter()
            .all(|r| r.id.starts_with("export:") && r.id.len() == 71)
    );

    let lazer_only = fixture
        .profile
        .search_replays("uncommon", Some("lazer"), None, None, None, 0)
        .unwrap();
    assert_eq!(lazer_only.rows.len(), 1);
    let found = &lazer_only.rows[0];
    assert_eq!(found.filename.as_deref(), Some("Lazer Uncommon.OSR"));
    assert_eq!(
        fixture
            .profile
            .open_replay_result(&found.id, Some("lazer"))
            .unwrap(),
        Some(bytes)
    );
    assert!(
        fixture
            .profile
            .open_replay_result("export:../Uncommon.osr", None)
            .is_err()
    );
    fs::remove_file(file).unwrap();
    assert!(
        fixture
            .profile
            .open_replay_result(&found.id, Some("lazer"))
            .unwrap()
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn loose_replays_skip_symlinks_and_redirected_export_folders() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    let lazer = fixture.install("lazer");
    let private = fixture.root.path().join("ungranted");
    fs::create_dir(&private).unwrap();
    fs::create_dir(stable.join("Replays")).unwrap();
    let file = private.join("hidden.osr");
    fs::write(&file, replay_bytes(&score("stable"), 20_170_101)).unwrap();
    symlink(&file, stable.join("Replays/linked.osr")).unwrap();
    symlink(&private, lazer.join("exports")).unwrap();
    let started = std::time::Instant::now();
    let page = loop {
        let page = fixture
            .profile
            .search_replays("", None, None, None, Some("exports"), 0)
            .unwrap();
        if !page.indexing {
            break page;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(page.rows.is_empty());
    assert!(page.unavailable);
}
