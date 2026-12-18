use super::{check_budget, features, mode, predict};
use std::fmt::Write;

fn fixture(m: u8, n: usize, step: u32, jump: bool) -> String {
    let mut file = format!(
        "osu file format v14\n[General]\nMode:{m}\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,400,4,2,0,100,1,0\n[HitObjects]\n"
    );
    for i in 0..n {
        let x = if jump && i % 2 == 1 { 448 } else { 64 };
        writeln!(file, "{x},192,{},1,0,0:0:0:0:", i as u32 * step).expect("format fixture");
    }
    file
}

#[test]
fn parses_only_valid_playable_native_modes() {
    for mode_text in ["4", "x", "1\nMode:2", "-1"] {
        let file = fixture(0, 33, 100, true).replace("Mode:0", &format!("Mode:{mode_text}"));
        assert!(mode(file.as_bytes()).is_none());
        assert!(predict(file.as_bytes()).is_none());
    }
    assert!(predict(b"not a map").is_none());
    assert!(predict(&vec![0; 8 * 1024 * 1024 + 1]).is_none());
    for m in 0..=3 {
        let file = fixture(m, 12, 125, true);
        assert_eq!(mode(file.as_bytes()), Some(m));
        assert_eq!(predict(file.as_bytes()), Some((m, vec![])));
    }
}

#[test]
fn limits_decode_expansion_and_rejects_partially_skipped_difficulties() {
    let mut file = fixture(0, 2, 100, false);
    for repeat in ["-2147483648", "9000", "-1", "0"] {
        let bad = format!("{file}100,100,1100,2,0,L|125:100,{repeat},25\n");
        assert_eq!(check_budget(bad.as_bytes()), None);
        assert_eq!(predict(bad.as_bytes()), None);
    }
    let invalid = format!("{file}NaN,100,1200,1,0\n");
    assert_eq!(predict(invalid.as_bytes()), None);
    file.push_str(&"100,100,1000,2,0,L|125:100,510,25\n".repeat(200));
    assert_eq!(check_budget(file.as_bytes()), None);
}

#[test]
fn timing_and_slider_exits_are_local() {
    let file =
        fixture(0, 1, 200, false).replace("[HitObjects]", "1000,200,4,2,0,100,1,0\n[HitObjects]");
    let m = super::parse(
        format!("{file}100,100,1000,2,0,L|200:100,1,100\n100,100,2000,2,0,L|200:100,2,100\n")
            .as_bytes(),
    )
    .expect("valid slider map");
    assert_eq!(super::beat(&m, 999.), 400.);
    assert_eq!(super::beat(&m, 1000.), 200.);
    let mut bufs = super::CurveBuffers::default();
    let once = super::slider(&m, 1, &mut bufs).expect("linear slider");
    let twice = super::slider(&m, 2, &mut bufs).expect("repeat");
    assert!((once.end.x - 200.).abs() < 0.01);
    assert!((twice.end.x - 100.).abs() < 0.01);
    assert!((twice.duration - 2. * once.duration).abs() < 0.01);
}

#[test]
fn no_votes_or_titles_in_inference() {
    let file = fixture(0, 160, 190, true);
    let renamed=file.replace("[Difficulty]", "[Metadata]\nTitle:Jumps\nTags:skillset/streams skillset/alt\nCreator:Someone\n[Difficulty]");
    let x = features(file.as_bytes()).expect("features");
    assert_eq!(features(renamed.as_bytes()), Some(x.clone()));
    let (m, tags) = predict(file.as_bytes()).expect("model compatible");
    assert_eq!(m, 0);
    assert!(tags.contains(&"skillset/jumps".to_owned()));
    assert_eq!(predict(renamed.as_bytes()), Some((m, tags)));
    let close = features(fixture(0, 160, 190, false).as_bytes()).expect("stack");
    assert_ne!(close.1, x.1);
    let smaller = features(file.replace("CircleSize:4", "CircleSize:6").as_bytes()).expect("size");
    // Median spacing grows with smaller circles.
    assert!(smaller.1[32] > x.1[32]);
}

#[test]
fn taiko_colour_and_tempo_are_independent() {
    let file = fixture(1, 240, 60, false);
    let (mode, labels) = predict(file.as_bytes()).expect("taiko");
    assert_eq!(mode, 1);
    for expected in [
        "streams/speed",
        "skillset/streams",
        "streams/stamina",
        "style/mono-heavy",
    ] {
        assert!(labels.iter().any(|tag| tag == expected));
    }
    let slow = fixture(1, 60, 300, false);
    let finishing = slow.replace(",1,0,0:", ",1,4,0:");
    assert_eq!(
        predict(finishing.as_bytes()),
        Some((1, vec!["style/finisher-heavy".into()]))
    );
    assert_eq!(predict(slow.as_bytes()), Some((1, vec![])));
}

#[test]
fn catch_sees_horizontal_changes_and_can_abstain() {
    let (mode, tags) = predict(fixture(2, 120, 200, true).as_bytes()).expect("fruit");
    assert_eq!(mode, 2);
    assert!(tags.iter().any(|tag| tag == "tech/wiggles"));
    assert!(tags.iter().any(|tag| tag == "tech/jump"));
    assert_eq!(
        predict(fixture(2, 120, 200, false).as_bytes()),
        Some((2, vec![]))
    );
}

#[test]
fn mania_collapses_chords_and_tracks_hold_occupancy() {
    let mut file = fixture(3, 0, 100, false);
    for i in 0..64 {
        writeln!(file, "64,192,{},128,0,{}:0:0:0:0:", i * 250, i * 250 + 200).expect("hold");
        writeln!(file, "192,192,{},1,0", i * 250).expect("chord");
        writeln!(file, "320,192,{},1,0", i * 250 + 120).expect("tap");
    }
    let (mode, x) = features(file.as_bytes()).expect("mania");
    assert_eq!(mode, 3);
    assert_eq!(&x[..4], &[4., 192., 128., 1.5]);
    assert_eq!(x[16], 0.5);
    assert_eq!(predict(file.as_bytes()).map(|r| r.0), Some(3));
}
