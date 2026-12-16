use super::*;
use crate::parse;

fn map(mode: u8, tier: u8, objects: &str) -> Map {
    let mut m = parse(
        0,
        "fixture.osu",
        &format!(
            "osu file format v14\n[General]\nMode:{mode}\n[Metadata]\nVersion:Fixture\n[Difficulty]\nCircleSize:4\nOverallDifficulty:5\nApproachRate:5\nHPDrainRate:5\nSliderMultiplier:1\nSliderTickRate:1\n[TimingPoints]\n0,400,4,1,0,100,1,0\n[HitObjects]\n{objects}"
        ),
    );
    assert!(!m.incomplete);
    m.tier = tier;
    m
}

fn check(maps: &[Map], files: &[Asset]) -> Output {
    let mut out = Output::default();
    run(maps, files, &mut out, &|| false);
    out
}

fn issues(out: &Output, check: &str) -> Vec<(Level, Option<f64>)> {
    out.issues
        .iter()
        .filter(|i| i.check == check)
        .map(|i| (i.level, i.time))
        .collect()
}

#[test]
fn mania_hold_cutoffs_exclude_taps_and_exactly_thirty_ms() {
    let m = map(
        3,
        1,
        "64,192,5,1,0\n64,192,100,128,0,119:0:0:0:0:\n192,192,200,128,0,220:0:0:0:0:\n320,192,300,128,0,329:0:0:0:0:\n448,192,400,128,0,430:0:0:0:0:",
    );
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckSliderLength"),
        [
            (Level::Problem, Some(100.)),
            (Level::Warning, Some(200.)),
            (Level::Warning, Some(300.))
        ]
    );
}

fn file(name: &str) -> Asset {
    Asset {
        name: name.into(),
        ..Asset::default()
    }
}

fn timing(m: &mut Map, ms: f64, beat: f64, effects: i32) {
    if beat > 0. {
        m.red_indices.push(m.timing.len());
    }
    m.timing.push(Point {
        time: ms,
        beat,
        red: beat > 0.,
        effects,
        sample: 1,
        meter: 4,
        ..Point::default()
    });
}

#[test]
fn mania_samples_use_bank_and_index_with_five_ms_lookahead() {
    let mut m = map(
        3,
        2,
        "0,192,995,1,8,0:0:0:0:\n150,192,995,1,8,0:0:0:0:\n320,192,995,128,0,1200:0:0:0:0:custom.wav\n256,192,1300,1,8,0:0:0:0:",
    );
    timing(&mut m, 1000., -100., 0);
    m.timing[1].sample = 2;
    m.timing[1].index = 2;
    let mut files = vec![file("normal-hitnormal.wav"), file("soft-hitnormal2.ogg")];
    let out = check(std::slice::from_ref(&m), &files);
    assert_eq!(
        issues(&out, "CheckDoubleHitSounds"),
        [(Level::Warning, Some(995.))]
    );
    assert_eq!(issues(&out, "CheckSeven"), [(Level::Warning, Some(995.))]);
    assert_eq!(
        issues(&out, "CheckMissingHitSoundFiles"),
        [(Level::Warning, Some(995.)), (Level::Problem, Some(995.))]
    );
    assert!(
        out.issues
            .iter()
            .any(|i| i.message.contains("soft-hitclap2"))
    );
    files.extend([file("SOFT-HITCLAP2.ogg"), file("CUSTOM.WAV")]);
    let out = check(&[m], &files);
    assert!(issues(&out, "CheckMissingHitSoundFiles").is_empty());
    assert!(issues(&out, "CheckHitNormalUsage").is_empty());
}

#[test]
fn mania_columns_clamp_edges_and_flag_absent_keys() {
    let m = map(3, 4, "-30,192,50,1,0\n512,192,100,1,0");
    let out = check(&[m], &[]);
    let unused: Vec<_> = out
        .issues
        .iter()
        .filter(|i| i.check == "CheckColumnDistribution" && i.level == Level::Problem)
        .collect();
    assert_eq!(unused.len(), 2);
    assert!(unused[0].message.contains("Column 2"));
    assert!(unused[1].message.contains("Column 3"));
}

#[test]
fn mania_compares_only_shared_note_times_and_counts_storyboard_samples() {
    let m = map(3, 3, "60,192,1000,1,8\n60,192,2000,1,2");
    let mut n = map(3, 4, "192,192,1000,1,0\n192,192,1500,1,0");
    n.index = 1;
    n.cs = 7.;
    let out = check(&[m.clone(), n.clone()], &[]);
    assert_eq!(
        issues(&out, "CheckManiaHitSoundConsistency"),
        [(Level::Warning, Some(1000.))]
    );
    n.events
        .push(r#"Sample,1000,0,"normal-hitclap.ogg",100"#.into());
    let out = check(&[m, n], &[]);
    assert!(issues(&out, "CheckManiaHitSoundConsistency").is_empty());
}

#[test]
fn mania_velocity_checks_compare_normalized_speed_and_detect_late_changes() {
    let mut m = map(3, 1, "64,192,5000,1,0");
    timing(&mut m, 4000., 200., 0);
    timing(&mut m, 4010., -200., 0);
    timing(&mut m, 4200., -100., 0);
    let mut n = m.clone();
    n.index = 1;
    n.tier = 3;
    let out = check(&[m, n], &[]);
    assert_eq!(
        issues(&out, "CheckEasySliderVelocity"),
        [(Level::Problem, Some(4200.))]
    );
    assert_eq!(
        issues(&out, "CheckVariableBpm"),
        [(Level::Problem, Some(4010.))]
    );
}

#[test]
fn settings_limits_are_inclusive_and_depend_on_tier_and_drain_time() {
    let mut low = map(0, 1, "");
    low.ar = 5.;
    low.hp = 3.;
    low.od = 3.;
    let mut taiko = map(1, 1, "64,192,0,1,0\n64,192,60000,1,0");
    taiko.index = 1;
    taiko.hp = 9.;
    taiko.od = 3.;
    let mut catch = map(2, 2, "");
    catch.index = 2;
    catch.cs = 3.;
    catch.hp = 4.;
    let mut mania = map(3, 2, "");
    mania.index = 3;
    mania.hp = 7.5;
    let mut maps = [low, taiko, catch, mania];
    let clean = check(&maps, &[]);
    assert!(
        clean
            .issues
            .iter()
            .all(|i| !i.check.starts_with("CheckDiffSettings"))
    );
    maps[0].ar = 5.02;
    maps[1].objects[1].end = 60001.;
    maps[2].cs = 3.01;
    maps[3].hp = 7.51;
    let out = check(&maps, &[]);
    let levels: Vec<_> = out
        .issues
        .iter()
        .filter(|i| i.check.starts_with("CheckDiffSettings"))
        .map(|i| (i.map, i.level))
        .collect();
    assert_eq!(
        levels,
        [
            (Some(0), Level::Minor),
            (Some(1), Level::Minor),
            (Some(2), Level::Minor),
            (Some(3), Level::Warning)
        ]
    );
}

#[test]
fn taiko_finisher_and_pattern_thresholds_use_normalized_timing() {
    let m = map(
        1,
        1,
        "64,192,100,1,0\n64,192,200,1,4\n64,192,300,1,0\n64,192,800,1,0\n64,192,900,8,0,1800",
    );
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckUnrankableFinishers"),
        [(Level::Problem, Some(200.))]
    );
    assert_eq!(
        issues(&out, "CheckSmallestSnap"),
        [(Level::Warning, Some(100.))]
    );
    assert_eq!(
        issues(&out, "CheckPatternLength"),
        [(Level::Warning, Some(100.))]
    );
    assert_eq!(
        issues(&out, "CheckSpinnerReadability"),
        [(Level::Minor, Some(800.))]
    );
}

#[test]
fn taiko_long_pattern_uses_end_of_last_note_and_rest_boundary() {
    let sequence = (0..46)
        .map(|i| format!("128,192,{},1,0", i * 400))
        .collect::<Vec<_>>()
        .join("\n");
    let mut m = map(1, 1, &sequence);
    let out = check(std::slice::from_ref(&m), &[]);
    assert_eq!(
        issues(&out, "CheckRestMoments"),
        [(Level::Warning, Some(0.))]
    );
    m.objects.drain(20..22);
    let out = check(&[m], &[]);
    assert!(issues(&out, "CheckRestMoments").is_empty());
}

#[test]
fn taiko_checks_barline_intervals_without_expanding_measures() {
    let mut m = map(1, 1, "64,192,1599,1,0");
    timing(&mut m, 1595., -50., 0);
    timing(&mut m, 2000., 400., 0);
    let out = check(std::slice::from_ref(&m), &[]);
    assert!(issues(&out, "CheckBarlineUnaffectedBySv").is_empty());
    assert_eq!(
        issues(&out, "CheckLastNoteHidingBarline"),
        [(Level::Problem, Some(1599.))]
    );
    assert_eq!(
        issues(&out, "CheckCloseBarlines"),
        [(Level::Problem, Some(2000.))]
    );
    assert_eq!(
        issues(&out, "CheckLowDiffScrollSpeed"),
        [(Level::Warning, Some(1595.))]
    );
    m.timing[2].effects = 8;
    assert!(issues(&check(&[m], &[]), "CheckCloseBarlines").is_empty());
}

#[test]
fn taiko_23_last_object_uses_its_tail_and_the_earlier_of_the_two_next_barlines() {
    const CHECK: &str = "CheckLastNoteHidingBarline";
    for (time, expected) in [
        (3999., true),
        (3998.5, true),
        (3998., false),
        (4000., false),
        (3990., false),
        (5000., false),
    ] {
        let mut m = map(1, 4, &format!("64,192,1000,1,0\n64,192,{time},1,0"));
        m.timing[0].beat = 500.;
        let out = check(&[m], &[]);
        if expected {
            assert_eq!(issues(&out, CHECK), [(Level::Problem, Some(time))]);
            assert!(
                out.issues
                    .iter()
                    .any(|i| i.check == CHECK && i.message.contains("2.3"))
            );
        } else {
            assert!(issues(&out, CHECK).is_empty(), "{time}");
        }
    }
    let mut spinner = map(1, 4, "64,192,2000,8,0,3999");
    spinner.timing[0].beat = 500.;
    assert_eq!(
        issues(&check(&[spinner], &[]), CHECK),
        [(Level::Minor, Some(3999.))]
    );
    let mut roll = map(1, 4, "64,192,1000,2,0,L|189:192,1,125");
    timing(&mut roll, 1501., 500., 0);
    assert_eq!(
        issues(&check(&[roll], &[]), CHECK),
        [(Level::Minor, Some(1500.))]
    );
    let mut rounded = map(1, 4, "64,192,1599,1,0");
    rounded.timing[0].beat = 399.9999999999;
    assert_eq!(
        issues(&check(&[rounded], &[]), CHECK),
        [(Level::Warning, Some(1599.))]
    );
}

#[test]
fn taiko_23_sv_only_flags_visible_late_changes_when_the_bar_has_no_velocity() {
    const CHECK: &str = "CheckBarlineUnaffectedBySv";
    let run = |time: f64, beat: f64, earlier: Option<(f64, f64)>| {
        let mut m = map(1, 4, "64,192,1000,1,0");
        m.timing[0].beat = 500.;
        if let Some((t, v)) = earlier {
            timing(&mut m, t, v, 0);
        }
        timing(&mut m, time, beat, 0);
        check(&[m], &[])
    };
    for (time, expected) in [
        (4000., false),
        (3990., false),
        (5000., false),
        (4003., true),
        (4005., true),
        (4005.01, false),
    ] {
        let result = run(time, -50., None);
        assert_eq!(
            issues(&result, CHECK).len(),
            usize::from(expected),
            "{time}"
        );
        if time == 4003. {
            let issue = result.issues.iter().find(|i| i.check == CHECK).unwrap();
            assert_eq!((issue.level, issue.time), (Level::Warning, Some(4000.)));
            assert!(issue.message.contains("2.3") && issue.message.contains("3 ms before"));
        }
    }
    for (beat, expected) in [(-99.5, 0), (-100.5, 0), (-99., 1), (-101., 1)] {
        assert_eq!(
            issues(&run(4003., beat, None), CHECK).len(),
            expected,
            "{beat}"
        );
    }
    for (time, beat, expected) in [
        (4000., -200., 0),
        (3999.5, -200., 0),
        (3999., -200., 1),
        (3990., -200., 1),
        (4000., -100., 1),
    ] {
        assert_eq!(
            issues(&run(4001., -50., Some((time, beat))), CHECK).len(),
            expected,
            "{time}, {beat}"
        );
    }
    // A later line at the same timestamp overrides an earlier one.
    assert!(issues(&run(4003., -100., Some((4003., -200.))), CHECK).is_empty());
    let mut m = map(1, 4, "64,192,1000,1,0");
    m.timing[0].time = 25.;
    m.timing[0].beat = 416.666666666667;
    timing(&mut m, 70025., -50., 0);
    let out = check(&[m], &[]);
    assert!(
        out.issues
            .iter()
            .any(|i| i.check == CHECK && i.message.contains("rounding error"))
    );
}

#[test]
fn taiko_spread_compares_kiai_barlines_base_sv_and_backgrounds_only_in_mode() {
    let mut a = map(1, 1, "0,0,1000,1,0");
    a.events.push(r#"0,0,"bg,1.jpg",0,0"#.into());
    let mut b = a.clone();
    b.index = 1;
    b.tier = 2;
    b.slider_multiplier = 2.;
    b.timing[0].effects = 9;
    timing(&mut b, 134., -100., 0);
    b.events[0] = r#"0,0,"bg,1.jpg",5,0"#.into();
    let mut c = a.clone();
    c.index = 2;
    c.tier = 3;
    c.slider_multiplier = 1.5;
    a.fields.insert("Version".into(), "Kantan".into());
    b.fields.insert("Version".into(), "Futsuu".into());
    c.fields.insert("Version".into(), "Muzukashii".into());
    let mut other = map(0, 1, "");
    other.index = 3;
    let out = check(&[a, b, c, other], &[]);
    assert_eq!(issues(&out, "CheckKiaiFlash"), [(Level::Warning, Some(0.))]);
    assert_eq!(issues(&out, "CheckKiaiConsistency").len(), 2);
    assert_eq!(
        issues(&out, "CheckInconsistentBarLines"),
        [(Level::Problem, Some(0.))]
    );
    assert_eq!(issues(&out, "CheckBgOffsetIssues").len(), 3);
    let offsets = out
        .issues
        .iter()
        .filter(|i| i.check == "CheckBgOffsetIssues")
        .collect::<Vec<_>>();
    assert_eq!(offsets[0].map, Some(1));
    assert_eq!(offsets[1].map, None);
    assert_eq!(offsets[2].map, None);
    assert!(
        offsets[1]
            .message
            .contains("bg,1.jpg uses (0, 0) in Kantan, Muzukashii")
    );
    assert!(
        offsets[2]
            .message
            .contains("bg,1.jpg uses (5, 0) in Futsuu")
    );
    let progression = out
        .issues
        .iter()
        .find(|i| i.check == "CheckBaseSvProgression")
        .unwrap();
    assert_eq!(progression.map, Some(2));
    assert!(!out.states.contains_key(&("CheckKiaiConsistency", Some(3))));
}

#[test]
fn catch_dash_transition_and_spinner_reset_depend_on_tier() {
    let mut m = map(
        2,
        2,
        "0,192,100,1,0\n255,192,300,1,0\n0,192,500,1,0\n100,192,600,8,0,1000\n400,192,1100,1,0",
    );
    let out = check(std::slice::from_ref(&m), &[]);
    assert_eq!(
        issues(&out, "CheckHasEdgeDash"),
        [(Level::Problem, Some(100.)), (Level::Problem, Some(300.))]
    );
    assert!(issues(&out, "CheckHasHyperdash").is_empty());
    assert_eq!(issues(&out, "CheckSpinnerGap").len(), 2);
    assert!(issues(&out, "CheckHasSpinner").is_empty());
    m.objects[1].x = 260.;
    let out = check(std::slice::from_ref(&m), &[]);
    assert_eq!(
        issues(&out, "CheckHasHyperdash"),
        [(Level::Problem, Some(100.)), (Level::Problem, Some(300.))]
    );
    m.tier = 3;
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckConsecutiveHyperdash"),
        [(Level::Problem, Some(100.))]
    );
    assert!(issues(&out, "CheckHasHyperdash").is_empty());
}

#[test]
fn catch_hyperdash_interval_and_followup_reverse_are_independent() {
    let m = map(
        2,
        3,
        "0,192,0,1,0\n500,192,124,1,0\n0,192,249,1,0\n100,192,449,1,0",
    );
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckHyperdashSnap"),
        [(Level::Problem, Some(0.))]
    );
    assert!(issues(&out, "CheckConsecutiveHyperdash").is_empty());
    assert_eq!(
        issues(&out, "CheckPlatterHigherSnappedHyperdash"),
        [(Level::Warning, Some(124.))]
    );
    assert_eq!(issues(&out, "CheckHasSpinner"), [(Level::Minor, None)]);
}

#[test]
fn catch_counts_repeats_and_ticks_and_catches_internal_hyperdashes() {
    let m = map(2, 1, "0,192,100,2,0,L|400:192,2,400");
    let out = check(&[m], &[]);
    assert_eq!(issues(&out, "CheckMaxCombo"), [(Level::Minor, Some(100.))]);
    let mut rain = map(2, 4, "0,192,100,2,0,L|500:192,2,500");
    rain.objects[0].end = 300.;
    let out = check(std::slice::from_ref(&rain), &[]);
    assert!(issues(&out, "CheckRainHyperdashSlider").is_empty());
    rain.objects
        .push(map(2, 4, "0,192,1000,1,0").objects.remove(0));
    let out = check(&[rain], &[]);
    assert_eq!(
        issues(&out, "CheckRainHyperdashSlider"),
        [(Level::Warning, Some(100.))]
    );
    let rain = map(2, 4, "0,192,100,1,0\n500,192,300,1,0\n0,192,505,1,0");
    let out = check(&[rain], &[]);
    assert_eq!(
        issues(&out, "CheckRainConsistentHyperdashSnaps"),
        [(Level::Warning, Some(100.))]
    );
}

#[test]
fn standard_duration_and_recovery_thresholds_are_strict() {
    let m = map(
        0,
        1,
        "256,192,100,8,0,549\n256,192,550,1,0\n256,192,1800,8,0,2250\n256,192,3800,8,0,4300\n256,192,6000,2,0,L|265:192,3,9",
    );
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckNinjaSpinner"),
        [(Level::Problem, Some(100.)), (Level::Warning, Some(1800.))]
    );
    assert_eq!(issues(&out, "CheckSpinnerRecovery").len(), 4);
    assert_eq!(
        issues(&out, "CheckShortSliders"),
        [(Level::Warning, Some(6000.))]
    );
    assert_eq!(
        issues(&out, "CheckMultipleReverses"),
        [(Level::Problem, Some(6000.))]
    );
}

#[test]
fn standard_spacing_and_lowest_tier_overlap_do_not_cross_difficulties() {
    let a = map(
        0,
        1,
        "100,192,0,1,0\n130,192,100,1,0\n160,192,200,1,0\n190,192,300,1,0\n490,192,400,1,0",
    );
    let mut b = a.clone();
    b.index = 1;
    b.tier = 2;
    let out = check(&[a, b], &[]);
    assert_eq!(
        issues(&out, "CheckCloseOverlap"),
        [(Level::Problem, Some(300.))]
    );
    assert_eq!(
        issues(&out, "CheckAbnormalSpacing"),
        [(Level::Warning, Some(300.)); 2]
    );
    assert_eq!(
        issues(&out, "CheckSpaceVariation"),
        [(Level::Warning, Some(300.)); 2]
    );
}

#[test]
fn standard_broken_stack_and_low_leniency_perfect_stack() {
    let mut m = map(
        0,
        1,
        "100,192,0,1,0\n100,192,100,1,0\n105,192,200,1,0\n105,192,300,1,0",
    );
    let out = check(std::slice::from_ref(&m), &[]);
    assert_eq!(
        issues(&out, "CheckBrokenStacks"),
        [(Level::Warning, Some(0.))]
    );
    assert!(issues(&out, "CheckStackLeniency").is_empty());
    m.fields.insert("StackLeniency".into(), "0".into());
    let out = check(&[m], &[]);
    assert!(issues(&out, "CheckBrokenStacks").is_empty());
    assert_eq!(
        issues(&out, "CheckStackLeniency"),
        [(Level::Problem, Some(0.)), (Level::Problem, Some(200.))]
    );
}

#[test]
fn standard_hard_rock_uses_a_shorter_stack_window() {
    let mut m = map(0, 1, "100,192,0,1,0\n100,192,350,1,0");
    m.ar = 8.;
    let out = check(&[m], &[]);
    assert!(issues(&out, "CheckStackLeniency").is_empty());
    assert_eq!(
        issues(&out, "CheckHardRockPerfectStacks"),
        [(Level::Minor, Some(0.))]
    );
}

#[test]
fn standard_slider_path_checks_body_edges_and_reverses() {
    let m = map(
        0,
        2,
        "200,192,0,1,0\n100,192,100,2,0,L|200:192,2,100\n100,192,2500,2,0,L|100:480|100:192,1,576",
    );
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckObscuredReverse"),
        [(Level::Warning, Some(0.))]
    );
    assert_eq!(
        issues(&out, "CheckOffscreen"),
        [(Level::Problem, Some(2500.))]
    );
    assert!(!issues(&out, "CheckAmbiguity").is_empty());
}

#[test]
fn standard_slider_run_is_flushed_at_end_and_broken_by_a_circle() {
    let seq = (0..7)
        .map(|i| format!("100,192,{},2,0,L|200:192,1,100", i * 1000))
        .collect::<Vec<_>>()
        .join("\n");
    let mut m = map(0, 2, &seq);
    assert_eq!(
        issues(
            &check(std::slice::from_ref(&m), &[]),
            "CheckSliderOnlySections"
        ),
        [(Level::Minor, Some(0.))]
    );
    m.objects[3].kind = 1;
    assert!(issues(&check(&[m], &[]), "CheckSliderOnlySections").is_empty());
}

#[test]
fn unsupported_geometry_is_reported_instead_of_passing() {
    let m = map(0, 1, "0,192,0,2,0,B4|256:192|256:250,1,300");
    let out = check(&[m], &[]);
    assert!(out.states[&("CheckOffscreen", Some(0))].is_some());
    let mut m = map(2, 1, "0,192,0,2,0,L|512:192,1,512");
    m.tick_rate = 1e10;
    let out = check(&[m], &[]);
    assert!(out.states[&("CheckMaxCombo", Some(0))].is_some());
    assert!(out.states[&("CheckHasHyperdash", Some(0))].is_some());
}

#[test]
fn skin_checks_only_require_relevant_sets_and_animation_names() {
    let mut maps = [map(0, 1, ""), map(1, 1, ""), map(2, 1, ""), map(3, 1, "")];
    for (i, m) in maps.iter_mut().enumerate() {
        m.index = i;
    }
    let files = [
        file("cursortrail.png"),
        file("taikobigcircle.png"),
        file("fruit-apple.png"),
        file("MANIA-HIT300-1.jpg"),
    ];
    let out = check(&maps, &files);
    for name in ["Standard", "Taiko", "Catch", "Mania"] {
        assert!(out.issues.iter().any(|f| f.map.is_none()
            && f.check == format!("CheckSkinning{name}")
            && f.level == Level::Problem));
    }
    assert!(
        !out.issues
            .iter()
            .any(|i| i.message.contains("fruit-bananas"))
    );
    assert!(
        out.issues
            .iter()
            .any(|i| i.message.contains("MANIA-HIT300-1.jpg"))
    );
    let out = check(
        &maps,
        &[
            file("mania-note1.png"),
            file("spinner-warning.png"),
            file("fruit-bananas.png"),
            file("sliderb.png"),
        ],
    );
    assert!(
        !out.issues
            .iter()
            .any(|i| i.check.starts_with("CheckSkinning"))
    );
}

#[test]
fn empty_and_cancelled_maps_avoid_spurious_movement() {
    let m = map(2, 0, "");
    let out = check(std::slice::from_ref(&m), &[]);
    assert!(issues(&out, "CheckHasHyperdash").is_empty());
    assert!(out.states[&("CheckHasHyperdash", Some(0))].is_some());
    assert!(out.states[&("CheckDiffSettingsCatch", Some(0))].is_some());
    let mut out = Output::default();
    run(&[m], &[], &mut out, &|| true);
    assert!(out.states.is_empty());
}

#[test]
fn standard_burai_distinguishes_retraced_path_from_straight_bezier() {
    let m = map(
        0,
        3,
        "100,192,500,2,0,B|300:192|300:192|100:192,1,400\n100,192,5000,2,0,B|300:192,1,200\n100,100,7000,2,0,B|220:260|220:260|100:100|100:100|220:260,1,600",
    );
    let out = check(&[m], &[]);
    assert_eq!(issues(&out, "CheckBurai"), [(Level::Warning, Some(7000.))]);
    assert_eq!(
        issues(&out, "CheckAmbiguity")
            .iter()
            .filter(|(_, time)| *time == Some(500.))
            .count(),
        1
    );
}

#[test]
fn hybrid_set_checks_variable_bpm_on_the_first_mania_difficulty() {
    let standard = map(0, 1, "64,192,100,1,0");
    let mut mania = map(3, 2, "64,192,5000,1,0");
    mania.index = 1;
    timing(&mut mania, 4000., 200., 0);
    timing(&mut mania, 4500., 400., 0);
    let out = check(&[standard, mania], &[]);
    assert_eq!(
        issues(&out, "CheckVariableBpm"),
        [(Level::Warning, Some(4000.))]
    );
}

fn calculated(mode: u8, objects: &str) -> Output {
    let text = format!(
        "osu file format v14\n[General]\nMode:{mode}\n[Metadata]\nVersion:Insane\n[Difficulty]\nCircleSize:4\nOverallDifficulty:6\nApproachRate:8\nHPDrainRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n[TimingPoints]\n0,500,4,2,0,60,1,0\n[HitObjects]\n{objects}"
    );
    let m = parse(0, "fixture.osu", &text);
    let files = [Asset {
        name: m.file.clone(),
        size: text.len() as u64,
        bytes: Some(text.into_bytes().into()),
        hash: None,
    }];
    let mut out = Output::default();
    let ratings = advanced::ratings(std::slice::from_ref(&m), &files, &mut out, &|| false);
    advanced::run(&[m], &ratings, &mut out, &|| false);
    out
}

#[test]
fn score_overflow_matches_legacy_simulator_on_10005_circles() {
    use std::fmt::Write;
    let mut notes = String::new();
    for i in 0..10005 {
        writeln!(notes, "{},192,{},1,0", 128 + (i % 3) * 64, 250 * i).unwrap();
    }
    let out = calculated(0, &notes);
    assert!(out.stars[&0] > 0.);
    assert_eq!(issues(&out, "CheckScoreOverflow"), [(Level::Problem, None)]);
    assert!(out.issues.iter().any(|i| i.message.contains("3388034988")));
    assert!(issues(&out, "CheckWrongSnapping").is_empty());
}

#[test]
fn mania_combo_limit_includes_each_hundred_ms_of_held_duration() {
    let out = calculated(3, "128,192,0,128,0,6553400:0:0:0:0:");
    assert!(out.states[&("CheckScoreOverflow", Some(0))].is_none());
    assert!(issues(&out, "CheckScoreOverflow").is_empty());
    let out = calculated(3, "128,192,0,128,0,6553500:0:0:0:0:");
    assert_eq!(issues(&out, "CheckScoreOverflow"), [(Level::Problem, None)]);
    assert!(out.issues.iter().any(|i| i.message.contains("65536")));
}

#[test]
fn score_overflow_observes_slider_ticks_reverses_spinners_and_missing_ratings() {
    for mode in [0, 1, 2] {
        let out = calculated(
            mode,
            "64,192,0,1,0\n64,192,500,2,0,L|344:192,2,280\n256,192,3000,8,0,5000\n64,192,6000,1,4",
        );
        assert!(out.stars.contains_key(&0));
        assert_eq!(
            out.states[&("CheckScoreOverflow", Some(0))],
            None,
            "mode {mode}"
        );
        assert!(issues(&out, "CheckScoreOverflow").is_empty());
    }
    let out = calculated(0, "64,192,0,2,0,L|100:192,4096,256");
    assert!(out.stars.is_empty());
    assert!(out.states[&("CheckScoreOverflow", Some(0))].is_some());
}

#[test]
fn rare_divisor_filters_unsnapped_edges_and_groups_by_divisor() {
    let m = map(
        0,
        3,
        "64,192,0,1,0\n64,192,100,1,0\n64,192,101,1,0\n64,192,202,1,0\n64,192,400,1,0\n64,192,800,1,0\n64,192,1200,1,0",
    );
    let out = check(&[m], &[]);
    assert_eq!(
        issues(&out, "CheckWrongSnapping"),
        [(Level::Minor, Some(0.)), (Level::Warning, Some(100.))]
    );
    let quarter = out
        .issues
        .iter()
        .find(|i| i.check == "CheckWrongSnapping" && i.message.contains("1/4"))
        .unwrap();
    assert_eq!(quarter.evidence.len(), 2);
}

#[test]
fn rare_divisor_percentage_is_strict_at_half_a_percent() {
    for (count, level) in [(800, Level::Minor), (801, Level::Warning)] {
        let seq = (0..count)
            .map(|i| format!("64,192,{},1,0", 400 * i + if i < 4 { 100 } else { 0 }))
            .collect::<Vec<_>>()
            .join("\n");
        let m = map(0, 2, &seq);
        let out = check(&[m], &[]);
        assert_eq!(issues(&out, "CheckWrongSnapping"), [(level, Some(100.))]);
    }
}

#[test]
fn cross_difficulty_snapping_uses_star_order_and_the_strict_three_ms_boundary() {
    let m = map(0, 4, "64,192,0,1,0\n64,192,400,1,0");
    let mut other = map(
        0,
        1,
        "64,192,2,1,0\n64,192,66,1,0\n64,192,403,1,0\n64,192,466,1,0",
    );
    other.index = 1;
    other.fields.insert("Version".into(), "Other".into());
    let mut out = Output::default();
    out.stars.insert(0, 2.);
    out.stars.insert(1, 3.);
    advanced::run(&[m, other], &Default::default(), &mut out, &|| false);
    let mismatches: Vec<_> = out
        .issues
        .iter()
        .filter(|i| i.check == "CheckWrongSnapping" && i.message.contains("Other"))
        .collect();
    assert_eq!(mismatches.len(), 1);
    assert_eq!(mismatches[0].time, Some(400.));
    assert_eq!(mismatches[0].evidence[1][1], "466 ms");
}
