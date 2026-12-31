//! Byte preservation and validation for the detached circle transform.
#![cfg(feature = "playback")]
#![allow(clippy::unwrap_used)]
use osu_replay::mapping::{Failure, shift};

const HEADER: &str = "\u{feff}osu file format v14\r\n[General]\r\nMode:0\r\n[Editor]\r\nBookmarks:100,200\r\n[TimingPoints]\r\n0,500,4,2,0,70,1,0\r\n100,-50,4,2,0,70,0,0\r\n[HitObjects]\r\n";
#[test]
fn preserves_source_order_and_every_non_time_byte() {
    let map = |a, b| {
        format!(
            "{HEADER}// 100\r\n64,64,{a},5,0,0:0:0:0:\r\n  32,32,{b},1,0 // note\r\n48,88,{b},1,0\r\n[Custom]\r\nkeep:三"
        )
    };
    let original = map(1000, 100);
    for offset in [-100, -4, 0, 12, 999, 1_000_000] {
        let edit = shift(original.as_bytes(), offset, || false).unwrap();
        assert_eq!(edit.bytes, map(1000 + offset, 100 + offset).as_bytes());
        assert_eq!(
            edit.times,
            [1000 + offset, 100 + offset, 100 + offset].map(f64::from)
        );
        assert_eq!(
            shift(&edit.bytes, -offset, || false).unwrap().bytes,
            original.as_bytes()
        );
    }
}
#[test]
fn rejects_the_whole_operation() {
    for bad in [
        "",
        "0,0,1.2,1,0",
        "0,0,2,2,0",
        "0,0,2,8,0,1",
        "1,2,3,1",
        "[HitObjects]\n1,1,1,1,0",
        "0,0,2147483648,1,0",
    ] {
        let extra = if bad.is_empty() {
            ""
        } else {
            "64,64,100,1,0\n"
        };
        assert!(
            shift(format!("{HEADER}{extra}{bad}").as_bytes(), 12, || false).is_err(),
            "{bad}"
        );
    }
    let m = format!("{HEADER}64,64,100,1,0");
    for delta in [-101, i32::MIN, i32::MAX, 21_600_000] {
        assert!(shift(m.as_bytes(), delta, || false).is_err())
    }
    for bad in [
        m.replace("v14", "v129"),
        m.replace("Mode:0", "Mode:4"),
        format!("{m}\n//{}", "x".repeat(65536)),
    ] {
        assert!(shift(bad.as_bytes(), 12, || false).is_err());
    }
    assert!(matches!(
        shift(m.as_bytes(), 12, || true),
        Err(Failure::Cancelled)
    ));
    assert!(shift(&vec![0; (8 << 20) + 1], 12, || false).is_err());
}

fn chart(format: u8, mode: u8, rows: &str) -> String {
    format!(
        "osu file format v{format}\n[General]\nMode:{mode}\n[Metadata]\nTitle:Test\n[Difficulty]\nSliderMultiplier:1\n[TimingPoints]\n0,500,4,2,0,80,1,0\n[HitObjects]\n{rows}"
    )
}

#[test]
fn shifts_every_mode_without_rewriting_other_fields() {
    for format in [3, 6, 12, 13, 14, 128] {
        for mode in 0..=3 {
            let (source, expected, kinds, ends) = if mode == 3 {
                (
                    "64,192,2000,128,2,2500:1:0:0:0:test.wav\n128,192,1000,1,0\n192,192,1000,128,0,1700:0:0:0:0:",
                    "64,192,2012,128,2,2512:1:0:0:0:test.wav\n128,192,1012,1,0\n192,192,1012,128,0,1712:0:0:0:0:",
                    ["hold", "circle", "hold"],
                    [2512., 1012., 1712.],
                )
            } else {
                (
                    "256,192,2000,12,0,2500,0:0:0:0:\n0,0,1000,1,0\n0,0,1000,6,0,L|100:0,2,100",
                    "256,192,2012,12,0,2512,0:0:0:0:\n0,0,1012,1,0\n0,0,1012,6,0,L|100:0,2,100",
                    ["spinner", "circle", "slider"],
                    [2512., 1012., 2012.],
                )
            };
            let input = chart(format, mode, source);
            let edit = shift(input.as_bytes(), 12, || false).unwrap();
            assert_eq!(edit.bytes, chart(format, mode, expected).as_bytes());
            assert_eq!(edit.kinds, kinds);
            assert_eq!(edit.ends, ends);
            assert_eq!(edit.times, [2012., 1012., 1012.]);
            assert_eq!(
                shift(&edit.bytes, -12, || false).unwrap().bytes,
                input.as_bytes()
            );
        }
    }
}

#[test]
fn lazer_retains_fractional_times_and_positions() {
    let source = chart(
        128,
        0,
        "100.5,128.25,999.50,2,0,L|200.5:128.25,1,100\n256,192,2000.125,8,0,2300.75",
    );
    let expected = chart(
        128,
        0,
        "100.5,128.25,1011.50,2,0,L|200.5:128.25,1,100\n256,192,2012.125,8,0,2312.75",
    );
    let edit = shift(source.as_bytes(), 12, || false).unwrap();
    assert_eq!(edit.bytes, expected.as_bytes());
    assert_eq!(edit.ends, [1511.5, 2312.75]);
    let holds = chart(128, 3, "64,192,59999.50,128,0,61200.125:0:0:0:0:");
    let edit = shift(holds.as_bytes(), 12, || false).unwrap();
    assert_eq!(edit.times, [60011.5]);
    assert_eq!(edit.ends, [61212.125]);
    assert_eq!(
        edit.bytes,
        chart(128, 3, "64,192,60011.50,128,0,61212.125:0:0:0:0:").as_bytes()
    );
}

#[test]
fn rejects_invalid_endpoints_and_duration_changes() {
    for row in [
        "64,192,10,128,0",
        "64,192,10,128,0,9:0:0:0:0:",
        "64,192,10,128,0,21600000:0:0:0:0:",
        "64,192,10,8,0,NaN",
        "64,192,10,3,0,L|64:64,1,20",
    ] {
        assert!(shift(chart(128, 3, row).as_bytes(), 12, || false).is_err());
    }
    for (time, delta) in [(995, 12), (1005, -12)] {
        let file = chart(14, 0, &format!("0,0,{time},2,0,L|100:0,1,100"))
            .replace("[HitObjects]", "1000,-50,4,2,0,80,0,0\n[HitObjects]");
        assert_eq!(
            shift(file.as_bytes(), 0, || false).unwrap().bytes,
            file.as_bytes()
        );
        let err = shift(file.as_bytes(), delta, || false).unwrap_err();
        assert!(err.to_string().contains("slider's duration"));
    }
}
