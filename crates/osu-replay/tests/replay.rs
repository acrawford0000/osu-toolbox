//! Binary envelopes built separately from the production implementation.

#![cfg(feature = "playback")]

use osu_replay::{Error, beatmap, decode, decode_with_cancel, sections};
use std::{cell::Cell, fmt::Write, time::Instant};

const STABLE: &[u8] = include_bytes!("fixtures/stable.lzma");
const MANIA: &[u8] = include_bytes!("fixtures/mania.lzma");
const DETAILS: &[u8] = include_bytes!("fixtures/details.lzma");
const DENSE: &[u8] = include_bytes!("fixtures/dense.lzma");
const VERSION: u32 = 20250107;
const LAZER: u32 = 30000019;

fn osr(mode: u8, version: u32, bits: u32, frames: &[u8], details: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = vec![mode];
    bytes.extend(version.to_le_bytes());
    bytes.extend([11, 32]);
    bytes.extend(b"ABCDEF1234567890ABCDEF1234567890");
    bytes.extend([11, 3, b'A', b'B', b'C', 0]);
    for count in [9_u16, 0, 0, 0, 0, 1] {
        bytes.extend(count.to_le_bytes());
    }
    bytes.extend(456789_u32.to_le_bytes());
    bytes.extend(7_u16.to_le_bytes());
    bytes.push(0);
    bytes.extend(bits.to_le_bytes());
    bytes.push(0);
    bytes.extend(621_355_968_000_000_000_u64.to_le_bytes());
    bytes.extend((frames.len() as u32).to_le_bytes());
    bytes.extend(frames);
    if version >= 20140721 {
        bytes.extend(1234_u64.to_le_bytes());
    } else if version >= 20121008 {
        bytes.extend(1234_u32.to_le_bytes());
    }
    if let Some(data) = details {
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
    }
    bytes
}

#[test]
fn absolute_clock_preserves_ties_and_signs_and_skips_startup_and_seed() -> Result<(), Error> {
    let replay = decode(&osr(0, VERSION, 64, STABLE, None))?;
    assert_eq!(replay.hash, "abcdef1234567890abcdef1234567890");
    assert_eq!(replay.player, "ABC");
    assert_eq!(replay.date, "1970-01-01T00:00:00Z");
    assert_eq!((replay.misses, replay.combo, replay.score), (1, 7, 456789));
    assert_eq!(replay.accuracy, Some(90.0));
    assert_eq!(replay.rate, 1.5);
    assert_eq!(replay.seed, Some(-99));
    assert_eq!(
        replay.frames,
        [
            (-100.0, 10.25, 30.0, 0),
            (0.0, 12.0, 32.0, 5),
            (0.0, 14.0, 33.0, 0),
            (2.0, 15.0, 34.0, 3),
            (6.0, 90.0, 120.0, 10)
        ]
    );
    Ok(())
}

#[test]
fn life_graph_preserves_recorded_points_and_ignores_malformed_optional_data() -> Result<(), Error> {
    let empty = osr(0, VERSION, 0, STABLE, None);
    assert!(decode(&empty)?.life_graph.is_none());
    let life_offset = 5 + 34 + 5 + 1 + 12 + 4 + 2 + 1 + 4;
    for (raw, expected) in [
        (
            "-12|1,0|0.75,0|0.625,12.5|0,",
            Some(vec![(-12.0, 1.0), (0.0, 0.75), (0.0, 0.625), (12.5, 0.0)]),
        ),
        ("0|1,1|NaN,", None),
        ("0|1,1|1.1,", None),
        ("1|1,0|0.9", None),
        ("0|0.9,12.5", None),
    ] {
        let mut bytes = empty.clone();
        let mut encoded = vec![0x0b, u8::try_from(raw.len()).map_err(|_| Error::Limit)?];
        encoded.extend_from_slice(raw.as_bytes());
        bytes.splice(life_offset..=life_offset, encoded);
        assert_eq!(decode(&bytes)?.life_graph, expected);
    }
    Ok(())
}

#[test]
fn all_modes_old_ids_and_lazer_extensions() -> Result<(), Box<dyn std::error::Error>> {
    for mode in 0..=3 {
        let frames = if mode == 3 { MANIA } else { STABLE };
        for (version, expected) in [
            (20121007, None),
            (20121008, Some("1234")),
            (20140721, Some("1234")),
        ] {
            let play = decode(&osr(mode, version, 256, frames, None))?;
            assert_eq!(play.mode, mode);
            assert_eq!(play.online_id.as_deref(), expected);
            assert_eq!(play.rate, 0.75);
            assert_eq!(play.accuracy, Some(90.0));
            assert!(play.lazer.is_none());
        }
        let bytes = osr(mode, LAZER, 576, frames, Some(DETAILS));
        let parts = sections(&bytes)?;
        assert_eq!(parts.frames, frames);
        assert_eq!(parts.lazer, Some(DETAILS));
        let play = decode(&bytes)?;
        assert_eq!(play.mode, mode);
        assert_eq!(play.rate, 1.25);
        assert_eq!(play.accuracy, None);
        assert_eq!(play.legacy_id.as_deref(), Some("1234"));
        assert_eq!(play.online_id.as_deref(), Some("9007199254740993"));
        if mode == 3 {
            assert_eq!(
                play.frames,
                [(42.0, 524291.0, 0.0, 0), (300042.0, 0.0, 0.0, 0)]
            );
        }
        let json = serde_json::to_value(&play)?;
        assert_eq!(json["onlineId"], "9007199254740993");
        assert_eq!(json["lazer"]["mods"][1]["settings"]["circle_size"], 4.2);
        assert_eq!(json["lazer"]["mods"][2]["acronym"], "ZZ");
        assert_eq!(json["lazer"]["statistics"]["Great"], 9);
        assert_eq!(json["lazer"]["pauses"][1], 2600);
        assert_eq!(json["lazer"]["extra"], "future");
    }
    Ok(())
}

#[test]
fn lazer_mod_list_replaces_legacy_clock_flags_even_when_empty() -> Result<(), Error> {
    let missing: &[u8] = include_bytes!("fixtures/no_mod_field.lzma");
    for (bits, details, expected) in [
        (64, missing, 1.5),
        (256, missing, 0.75),
        (64, include_bytes!("fixtures/empty_mods.lzma"), 1.0),
        (256, include_bytes!("fixtures/hidden.lzma"), 1.0),
        (64, include_bytes!("fixtures/daycore.lzma"), 0.75),
        (256, DETAILS, 1.25),
    ] {
        let play = decode(&osr(0, LAZER, bits, STABLE, Some(details)))?;
        assert_eq!(play.rate, expected);
        assert_eq!(play.mods, bits);
    }
    Ok(())
}

#[test]
fn fixed_rate_distinguishes_variable_mods_and_rejects_bad_settings() {
    use osu_replay::fixed_rate;
    use serde_json::json;
    for acronym in ["WU", "WD", "AS"] {
        assert_eq!(
            fixed_rate(64, Some(&json!([{"acronym":acronym}]))),
            Ok(None)
        );
    }
    for mods in [
        json!([{"acronym":"DT","settings":{"speed_change":0}}]),
        json!([{"acronym":"DT"},{"acronym":"HT"}]),
        json!({}),
    ] {
        assert_eq!(fixed_rate(0, Some(&mods)), Err(Error::Extension));
    }
}

#[test]
fn empty_invalid_nonfinite_and_oversized_frames_fail_closed() {
    for (data, error) in [
        (&[][..], Error::Empty),
        (include_bytes!("fixtures/seeds.lzma"), Error::Empty),
        (include_bytes!("fixtures/nonfinite.lzma"), Error::Frames),
        (include_bytes!("fixtures/duplicate.lzma"), Error::Frames),
        (include_bytes!("fixtures/too_long.lzma"), Error::Limit),
        (include_bytes!("fixtures/too_late.lzma"), Error::Limit),
        (include_bytes!("fixtures/too_many.lzma"), Error::Limit),
    ] {
        assert_eq!(decode(&osr(0, VERSION, 0, data, None)), Err(error));
    }
    let mut bytes = osr(0, VERSION, 0, STABLE, None);
    bytes[8] = b'X';
    assert_eq!(decode(&bytes), Err(Error::Checksum));
    let mut data = STABLE.to_vec();
    data[1..5].copy_from_slice(&(1_u32 << 29).to_le_bytes());
    assert_eq!(decode(&osr(0, VERSION, 0, &data, None)), Err(Error::Limit));
    data.clone_from_slice(STABLE);
    data[5..13].copy_from_slice(&(1_u64 << 30).to_le_bytes());
    assert_eq!(decode(&osr(0, VERSION, 0, &data, None)), Err(Error::Limit));
    data[5..13].copy_from_slice(&10_u64.to_le_bytes());
    assert_eq!(decode(&osr(0, VERSION, 0, &data, None)), Err(Error::Frames));
}

#[test]
fn rejects_bad_extensions_and_all_truncations_even_with_corrected_lengths() {
    let bytes = osr(0, LAZER, 64, STABLE, Some(DETAILS));
    for cut in 0..bytes.len() {
        assert!(decode(&bytes[..cut]).is_err(), "envelope cut {cut}");
    }
    for cut in 0..STABLE.len() {
        assert!(
            decode(&osr(0, VERSION, 0, &STABLE[..cut], None)).is_err(),
            "frames cut {cut}"
        );
    }
    for cut in 1..DETAILS.len() {
        assert!(
            decode(&osr(0, LAZER, 0, STABLE, Some(&DETAILS[..cut]))).is_err(),
            "extension cut {cut}"
        );
    }
    for (data, error) in [
        (STABLE, Error::Extension),
        (include_bytes!("fixtures/too_deep.lzma"), Error::Limit),
        (include_bytes!("fixtures/too_big.lzma"), Error::Limit),
        (include_bytes!("fixtures/bad_rate.lzma"), Error::Extension),
    ] {
        assert_eq!(decode(&osr(0, LAZER, 0, STABLE, Some(data))), Err(error));
    }
}

#[test]
fn cancellation_between_lzma_chunks_discards_the_result() {
    let checks = Cell::new(0);
    let result = decode_with_cancel(&osr(2, VERSION, 0, DENSE, None), || {
        checks.set(checks.get() + 1);
        checks.get() > 3
    });
    assert_eq!(result, Err(Error::Cancelled));
}

fn measure(frames: &[u8], count: usize, map_size: usize) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = osr(0, LAZER, 64, frames, Some(DETAILS));
    let mut chart =
        String::from("osu file format v14\n[TimingPoints]\n0,500,4,2,1,50,1,0\n[HitObjects]\n");
    for i in 0..map_size {
        writeln!(chart, "128,100,{},2,0,B|200:120|256:80,1,140", i * 125)?;
    }
    for _ in 0..3 {
        let start = Instant::now();
        let replay = decode(&bytes)?;
        let decode_time = start.elapsed();
        assert_eq!(replay.frames.len(), count);
        let map = beatmap(chart.as_bytes())?;
        assert_eq!(map.objects.len(), map_size);
        eprintln!(
            "{count} frames in {decode_time:?}, {map_size} sliders included in {:?}",
            start.elapsed()
        );
    }
    Ok(())
}

#[test]
#[ignore = "release measurement for short synthetic input"]
fn short_fixture() -> Result<(), Box<dyn std::error::Error>> {
    measure(STABLE, 5, 40)
}

#[test]
#[ignore = "release measurement for dense synthetic input"]
fn dense_fixture() -> Result<(), Box<dyn std::error::Error>> {
    measure(DENSE, 300000, 8000)
}

#[test]
fn catch_motion_is_optional_and_aligned_after_normalization()
-> Result<(), Box<dyn std::error::Error>> {
    let frames = include_bytes!("fixtures/catch_motion.lzma");
    let variable = include_bytes!("fixtures/variable.lzma");
    let play = decode(&osr(2, LAZER, 0, frames, Some(DETAILS)))?;
    assert_eq!(play.frames.len(), 3);
    assert_eq!(play.frames[1], (10., 15.25, 0., 1));
    assert_eq!(
        serde_json::to_value(play)?["catchOffsets"],
        serde_json::json!([-250, 250, -250])
    );
    for bytes in [
        osr(2, VERSION, 0, frames, None),
        osr(0, LAZER, 0, frames, Some(DETAILS)),
        osr(2, LAZER, 0, frames, Some(variable)),
    ] {
        let value = serde_json::to_value(decode(&bytes)?)?;
        assert!(value.get("catchOffsets").is_none());
        assert_eq!(value["frames"][1][0], 10.);
    }
    Ok(())
}
