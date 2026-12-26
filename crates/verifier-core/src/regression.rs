use super::*;

const BASE: &str = "osu file format v14\n[General]\nMode:0\nAudioFilename:demo.mp3\n[Metadata]\nTitle:Afterimage\nArtist:Luma Tide\nCreator:nori\nVersion:Insane\n[Difficulty]\nSliderMultiplier:1.4\n[TimingPoints]\n0,500,4,2,0,70,1,0\n";
const END: &str = "\n[HitObjects]\n128,96,52000,5,0,0:0:0:0:\n320,160,85000,1,0,0:0:0:0:\n";
const GREEN: &str = "84375,-100,4,2,0,70,0,0";
const RED: &str = "84375,500,4,2,0,70,1,0";
fn asset(file: &str, s: &str) -> Asset {
    Asset {
        name: file.to_owned(),
        size: s.len() as u64,
        bytes: Some(s.as_bytes().into()),
        hash: None,
    }
}
fn issues(s: &str) -> Vec<Issue> {
    let m = parse(0, "a.osu", &format!("{BASE}{s}{END}"));
    let mut out = Output::default();
    timing::run(&[m], &[], &mut out, &|| false);
    out.issues
        .into_iter()
        .filter(|i| i.check == "CheckConcurrentLines")
        .collect()
}
#[test]
fn compares_both_lines_and_preserves_raw_times() {
    let v = issues(&format!("{GREEN}\n84375,-80,4,2,0,60,0,0"));
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].level, Level::Problem);
    assert_eq!(v[0].time, Some(84375.));
    assert_eq!(v[0].evidence[0][0], "Line 14");
    assert_eq!(v[0].evidence[1][1], "1.25× SV");
    assert_eq!(timestamp(84375.99).as_deref(), Some("01:24:375"));
    for t in [-1., f64::INFINITY, f64::NAN, 36000000.] {
        assert!(timestamp(t).is_none())
    }
    assert_eq!(timestamp(35999999.).as_deref(), Some("599:59:999"));
}
#[test]
fn coincident_points_follow_type_then_source_order() {
    assert!(issues(&format!("{RED}\n{GREEN}")).is_empty());
    assert_eq!(
        issues(&format!("{RED}\n84375,-100,4,2,0,60,0,0"))[0].level,
        Level::Minor
    );
    assert_eq!(issues(&format!("{GREEN}\n{RED}\n{GREEN}")).len(), 1);
    assert_eq!(issues(&format!("{GREEN}\n{GREEN}\n{GREEN}")).len(), 2);
    assert!(issues(&format!("{GREEN}\n84375.0005,-100,4,2,0,60,0,0")).is_empty());
}
#[test]
fn rejects_record_bombs_and_cancellation_before_geometry() {
    let huge = asset("large.osu", &"x\n".repeat(150001));
    assert!(
        verify(&[huge], vec![], &BTreeMap::new(), || false)
            .err()
            .is_some_and(|e| e.contains("Too many records"))
    );
    assert!(verify(&[asset("a.osu", BASE)], vec![], &BTreeMap::new(), || true).is_err())
}
#[test]
fn preserved_nodes_and_dropped_objects_have_distinct_coverage() {
    let m = parse(
        0,
        "x.osu",
        &format!("{BASE}[HitObjects]\n256,192,84000,2,0,B,1,50\n"),
    );
    assert!(m.incomplete && !m.dropped_objects);
    let mut out = Output::default();
    timing::run(&[m], &[], &mut out, &|| false);
    assert_eq!(
        out.states.get(&("CheckInvisibleSlider", Some(0))),
        Some(&None)
    );
    assert!(
        out.issues
            .iter()
            .any(|i| i.check == "CheckUnsnaps" && i.time.is_some_and(|t| t.trunc() == 84178.))
    );
    let m = parse(0, "x.osu", &format!("{BASE}[HitObjects]\nmalformed\n"));
    assert!(m.dropped_objects);
}
#[test]
fn kiai_uses_first_visible_flash_in_declared_colour_order() {
    let m = parse(
        0,
        "a.osu",
        &format!(
            "{BASE}53000,-100,4,2,0,70,0,1\n[Colours]\nCombo9: 80,90,100\nCombo2: 255,255,255\n[HitObjects]\n128,96,52000,5,0\n128,96,53000,12,0,53200\n128,96,54000,1,0\n128,96,55000,1,0\n"
        ),
    );
    let mut out = Output::default();
    timing::run(&[m], &[], &mut out, &|| false);
    let found: Vec<_> = out
        .issues
        .iter()
        .filter(|i| i.check == "CheckLuminosity")
        .map(|i| (i.level, i.time))
        .collect();
    assert_eq!(found, vec![(Level::Warning, Some(54000.))]);
}
#[test]
fn incomplete_slider_remains_reviewable() {
    let m = parse(
        0,
        "a.osu",
        &format!(
            "{BASE}[HitObjects]\n256,192,500,2,0,L,1,50\n256,192,1500,2,0,L|360:192,1,-20\n256,192,2500,2,0,L|260:192,1,4\n"
        ),
    );
    assert!(m.incomplete);
    let mut out = Output::default();
    timing::run(&[m], &[], &mut out, &|| false);
    let found: Vec<_> = out
        .issues
        .iter()
        .filter(|i| i.check == "CheckInvisibleSlider")
        .map(|i| i.time)
        .collect();
    assert_eq!(found, vec![Some(500.), Some(1500.)]);
}
#[test]
fn break_counts_the_whole_play_gap() {
    let m = parse(0, "a.osu", &format!("{BASE}[Events]\n2,52500,53149\n{END}"));
    assert_eq!(timing::drain(&m), 0.);
}
#[test]
fn override_reorders_the_spread_and_repeat_runs_are_deterministic() {
    let file = |name: &str| {
        asset(
            &format!("{name}.osu"),
            &format!("{BASE}{GREEN}{END}").replace("Insane", name),
        )
    };
    let files = [file("Easy"), file("Normal")];
    let run = || {
        verify(
            &files,
            vec![],
            &BTreeMap::from([("Easy.osu".to_owned(), 5)]),
            || false,
        )
        .unwrap()
    };
    let result = run();
    assert_eq!(result.maps[0].name, "Normal");
    assert_eq!(result.maps[1].inferred, 1);
    assert_eq!(result.maps[1].tier, 5);
    assert!(result.issues.iter().all(|i| i.check != "CheckLowestDiff"));
    assert_eq!(
        serde_json::to_string(&result).unwrap(),
        serde_json::to_string(&run()).unwrap()
    );
}

#[test]
fn snapshot_records_preserve_positions_and_skip_over_budget_maps_atomically() {
    let map = parse(0, "a.osu", &format!("{BASE}{END}"));
    let mut detail_bytes = 1024;
    let mut remaining = 2;
    assert!(Records::capture(&map, &mut remaining, &mut detail_bytes).is_none());
    assert_eq!(remaining, 2);
    remaining = 3;
    let records = Records::capture(&map, &mut remaining, &mut detail_bytes).unwrap();
    assert_eq!(remaining, 0);
    assert_eq!(records.hits[0], (52000., 52000., 128., 96., 5, 0, 0, 0.));
    assert_eq!(records.points[0], (0., 500., true, 4, 2, 0, 70, 0));
}

#[test]
fn snapshot_details_preserve_curve_segments_edges_and_each_sample_location() {
    let map = parse(
        0,
        "a.osu",
        &format!(
            "{BASE}[HitObjects]\n\
        10,20,100,1,0,0:0:0:0:\n\
        10,20,200,5,0,1:2:3:45:fx\\hit,1.wav\n\
        10,20,300,2,0,B|20:30|L|40:50,1,50,0|4,0:0|1:2,2:0:0:0:slide.wav\n\
        10,20,600,8,0,700,0:0:0:0:spin.wav\n\
        10,20,800,128,0,900:0:0:0:0:hold.wav\n"
        ),
    );
    let mut bytes = 1024;
    let details = Records::capture(&map, &mut 6, &mut bytes)
        .unwrap()
        .details
        .unwrap();
    assert_eq!(details[0], None);
    assert_eq!(details[1].as_ref().unwrap()[1], "1:2:3:45:fx/hit,1.wav");
    assert_eq!(
        details[2].as_ref().unwrap(),
        &["B|20:30|L|40:50", "2:0:0:0:slide.wav", "0|4", "0:0|1:2"]
    );
    assert!(details[3].as_ref().unwrap()[1].ends_with("spin.wav"));
    assert!(details[4].as_ref().unwrap()[1].ends_with("hold.wav"));
    let mut bytes = 10;
    let limited = Records::capture(&map, &mut 6, &mut bytes).unwrap();
    assert!(limited.details.is_none());
    assert_eq!(limited.hits.len(), 5);
    assert_eq!(bytes, 10);
}

#[test]
fn snapshot_details_exclude_unsafe_sample_paths() {
    for name in [
        "../outside.wav",
        "X:\\private.wav",
        "/root.wav",
        "\\\\host\\share.wav",
    ] {
        let map = parse(
            0,
            "a.osu",
            &format!("{BASE}[HitObjects]\n10,20,100,1,0,0:0:0:0:{name}\n"),
        );
        assert!(
            Records::capture(&map, &mut 2, &mut 1024)
                .unwrap()
                .details
                .is_none()
        );
    }
}

#[test]
fn snapshot_distinguishes_inherited_slider_sounds_and_limits_raw_fields() {
    let map = parse(
        0,
        "a.osu",
        &format!(
            "{BASE}[HitObjects]\n\
        10,20,100,2,4,L|30:20,1,20\n\
        10,20,200,2,4,L|30:20,1,20,0|0\n"
        ),
    );
    let records = Records::capture(&map, &mut 3, &mut 1024).unwrap();
    let details = records.details.unwrap();
    assert_eq!(details[0].as_ref().unwrap()[2], "inherit");
    assert_eq!(details[1].as_ref().unwrap()[2], "");
    let mut object = map.objects[0].clone();
    object.raw.push_str(&"0".repeat(16_385));
    assert!(hit_detail(&object, &mut 100_000).is_none());
}
