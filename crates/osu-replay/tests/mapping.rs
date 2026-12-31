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
        assert_eq!(edit.times, [1000 + offset, 100 + offset, 100 + offset]);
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
        "0,0,2,2,0,L|1:1,1,20",
        "0,0,2,8,0,6",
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
        m.replace("v14", "v128"),
        m.replace("Mode:0", "Mode:3"),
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
