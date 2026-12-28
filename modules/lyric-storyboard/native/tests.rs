use super::*;

fn draft(source: &str) -> Project {
    Project {
        source: source.into(),
        ..Project::default()
    }
}

#[test]
fn repeated_lrc_stamps_blanks_and_opposing_offsets() {
    let mut p =
        draft("[offset: 100]\r\n[00:01.10][00:05.10]Lift 2\r\n[00:02.10]\r\n[00:03.10]Hall 東");
    p.offset = "+250".into();
    let t = parse(&p).expect("valid storyboard fixture");
    assert_eq!(t.format, "LRC");
    assert_eq!(
        t.cues
            .iter()
            .map(|c| (c.start, c.end, c.line))
            .collect::<Vec<_>>(),
        [(1250, 2250, 2), (3250, 5250, 4), (5250, 8250, 2)]
    );
    assert_eq!(t.duration, 8250);
    assert_eq!(t.previous(2250), t.cues.first());
    assert_eq!(t.next(2250), t.cues.get(1));
    assert_eq!(t.previous(3500), t.cues.first());
    assert_eq!(t.next(3500), t.cues.last());
    assert!(t.current(2250).is_none());
    assert!(t.previous(1450).is_none());
    assert!(t.next(5250).is_none());
    assert_eq!(t.cues[0].jump(&p), 1450);
    p.offset = "-1001".into();
    assert_eq!(
        parse(&p).expect_err("invalid or cancelled fixture must fail"),
        "Line 2 · Starts before zero. Increase the offset."
    );
}

#[test]
fn srt_multiline_and_short_fades() {
    let mut p = draft(
        "1\n00:00:01,000 --> 00:00:01,100\nDoor\n二\n\n00:00:02.000-->00:00:03.000\n<b>literal</b>",
    );
    p.tail = "".into();
    let t = parse(&p).expect("valid storyboard fixture");
    assert_eq!(t.format, "SRT");
    assert_eq!(t.cues[1].text, "<b>literal</b>");
    let c = t.current(1000).expect("valid storyboard fixture");
    assert_eq!(c.text, "Door\n二");
    assert_eq!(
        [999, 1000, 1025, 1050, 1099, 1100].map(|ms| alpha(c, ms, &p)),
        [0., 0., 0.5, 1., 0.02, 0.]
    );
    assert_eq!(c.jump(&p), 1050);
    p.style = "cut".into();
    assert_eq!(c.jump(&p), 1000);
    assert_eq!(alpha(c, 1000, &p), 1.);
    assert_eq!(clock(6000123), "100:00.123");
}

#[test]
fn unfinished_json_round_trip_and_strict_file_import() {
    let raw = r##"{"version":1,"source":"draft","offset":"-","tail":"","style":"bold","position":"top","color":"#00FFab"}"##;
    let p = open_file("a.JSON", raw.as_bytes()).expect("valid storyboard fixture");
    assert_eq!(p.to_json().expect("valid storyboard fixture"), raw);
    assert!(parse(&p).is_err());
    assert!(open_file("a.txt", b"draft").is_err());
    assert!(open_file("a.lrc", &[255]).is_err());
    assert!(open_file("a.srt", &vec![32; 131073]).is_err());
    assert!(open_file("a.osb", b"[00:01]A").is_err());
    assert!(read_project(&" ".repeat(1048577)).is_err());
    assert_eq!(
        read_project("{").expect_err("invalid or cancelled fixture must fail"),
        "Invalid project JSON."
    );
    for invalid in [
        raw.replace("1", "2"),
        raw.replace("bold", "normal"),
        raw.replace("top", "left"),
        raw.replace("#00FFab", "#00FFag"),
        raw.replace("-", &"x".repeat(33)),
    ] {
        assert_eq!(
            read_project(&invalid).expect_err("invalid or cancelled fixture must fail"),
            INVALID
        );
    }
}

#[test]
fn line_diagnostics_and_limits() {
    for (source, message) in [
        ("[00:01]A\n[00:01]B", "Line 2 · Two cues"),
        ("[00:01][00:61]A", "Line 1 · Start each"),
        ("[00:01]<00:01.5>X", "Line 1 · Remove word"),
        ("[offset:0]\n[offset:1]", "Line 2 · Use only one"),
        ("1", "Line 2 · Expected"),
        ("00:00:02,000 --> 00:00:01,000\nA", "Line 1 · End after"),
        (
            "00:00:00,000 --> 00:00:01,000\nA\n00:00:01,000 --> 00:00:02,000",
            "Line 3 · Separate",
        ),
        (
            "00:00:00,000 --> 00:00:01,000\nA\n\n00:00:00,500 --> 00:00:02,000\nB",
            "Line 4 · Overlapping",
        ),
        (
            "00:00:00,000 --> 00:00:01,000\nA\nB\nC\nD",
            "Line 1 · Use up to three",
        ),
        ("[240:00]A", "Line 1 · End after"),
        ("[0:01]\0", "Use plain"),
    ] {
        assert!(
            parse(&draft(source))
                .expect_err("invalid or cancelled fixture must fail")
                .starts_with(message),
            "{source}"
        );
    }
    assert!(
        parse(&draft(&"[00:01]".repeat(501)))
            .expect_err("invalid or cancelled fixture must fail")
            .contains("500 timestamps")
    );
    assert!(
        parse(&draft(&"00:00:01,000 --> 00:00:02,000\nX\n\n".repeat(501)))
            .expect_err("invalid or cancelled fixture must fail")
            .contains("500 cues")
    );
    assert!(
        parse(&draft(&"東".repeat(131073)))
            .expect_err("invalid or cancelled fixture must fail")
            .contains("131,072")
    );
    assert!(parse(&draft(&format!("[0:01]{}", "🚪".repeat(160)))).is_ok());
    assert!(parse(&draft(&format!("[0:01]{}", "🚪".repeat(161)))).is_err());
}

#[test]
fn metadata_bom_colon_fractions_and_blank_at_next_start() {
    let p = open_file(
        "a.LRC",
        "\u{feff}[AR:test]\r[0:01:1]A\r[0:02]\r[0:02]B\r[0:02.001]".as_bytes(),
    )
    .expect("valid storyboard fixture");
    let t = parse(&p).expect("valid storyboard fixture");
    assert_eq!(t.cues[0].start, 1100);
    assert_eq!(t.cues[0].end, 2000);
    assert_eq!(t.duration, 2001);
    assert_eq!(alpha(&t.cues[1], 2000, &p), 1.);
}

#[test]
fn reject_positional_arrays_and_invalid_edit_values() {
    assert_eq!(
        read_project(r##"[1,"","0","3000","fade","bottom","#ffffff"]"##)
            .expect_err("invalid or cancelled fixture must fail"),
        INVALID
    );
    let mut p = draft("[0:00]X");
    p.offset = "+600001".into();
    assert_eq!(
        parse(&p).expect_err("invalid or cancelled fixture must fail"),
        "Offset must be a whole number from -600000 to 600000 ms."
    );
    p.offset = "0".into();
    p.tail = "1.5".into();
    assert_eq!(
        parse(&p).expect_err("invalid or cancelled fixture must fail"),
        "Last cue must be a whole number from 1 to 60000 ms."
    );
    p.tail = "60000".into();
    assert_eq!(parse(&p).expect("valid storyboard fixture").duration, 60000);
}
