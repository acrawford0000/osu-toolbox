//! Hand-built score records exercise wire framing independently of osu-db's writer.
use osu_stable::{Error, MAX_REPLAY_BYTES, replay, scores};

const CURRENT: u32 = 20250107;
const TP: u32 = 1 << 23;
const FRAMES: [u8; 13] = [0xff; 13]; // deliberately not a usable LZMA stream

fn record(version: u32, standalone: bool, mods: u32, width: usize) -> Vec<u8> {
    let mut out = vec![3];
    out.extend(version.to_le_bytes());
    out.extend([11, 3, b'm', b'a', b'p']); // beatmap
    out.extend([11, 0x81, 1]); // 129 bytes, two-byte ULEB
    out.extend("音".repeat(43).bytes());
    out.push(0); // no replay hash
    out.extend([0xff; 12]);
    out.extend(123456_u32.to_le_bytes());
    out.extend(99_u16.to_le_bytes());
    out.push(1);
    out.extend(mods.to_le_bytes());
    out.push(0); // no life graph
    out.extend(637000000000000001_u64.to_le_bytes());
    if standalone {
        out.extend(13_u32.to_le_bytes());
        out.extend(FRAMES);
    } else {
        out.extend(u32::MAX.to_le_bytes());
    }
    out.extend(&42_u64.to_le_bytes()[..width]);
    out
}

fn database(version: u32, records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = version.to_le_bytes().to_vec();
    out.extend(1_u32.to_le_bytes());
    out.push(0); // group hash absent
    out.extend(
        u32::try_from(records.len())
            .expect("small fixture")
            .to_le_bytes(),
    );
    for bytes in records {
        out.extend(bytes);
    }
    out
}

#[test]
fn old_and_current_plays_in_one_group_remain_distinct() -> Result<(), Error> {
    let mut rows = vec![record(20110101, false, 0, 8); 4];
    rows[3] = record(CURRENT, false, 0, 8);
    for mode in 0_u8..4 {
        rows[usize::from(mode)][0] = mode;
    }
    let bytes = database(CURRENT, &rows);
    let data = scores(&bytes)?;
    assert_eq!(
        data,
        osu_db::ScoreList::from_bytes(&bytes).expect("known good fixture")
    );
    for (mode, play) in data.beatmaps[0].scores.iter().enumerate() {
        assert_eq!(usize::from(play.mode.raw()), mode);
        assert_eq!(play.count_300, u16::MAX);
        assert_eq!(play.score, 123456);
        assert!(play.raw_replay_data.is_none());
        assert_eq!(play.player_name, Some("音".repeat(43)));
    }
    Ok(())
}

#[test]
fn rejects_conflicting_group_hashes_and_large_shared_keys() {
    let mut db = database(CURRENT, &[record(CURRENT, false, 0, 8)]);
    db.splice(8..9, [11, 3, b'M', b'A', b'P']);
    assert!(scores(&db).is_ok());
    db[10] = b'1';
    assert_eq!(scores(&db), Err(Error::Invalid));
    db.splice(8..13, [11, 129, 1].into_iter().chain([b'a'; 129]));
    assert_eq!(scores(&db), Err(Error::Limit));
}

#[test]
fn historical_id_widths_and_reexported_replays() -> Result<(), Error> {
    for (version, width) in [
        (20121007, 0),
        (20121008, 4),
        (20140720, 4),
        (20140721, 8),
        (20110101, 8),
    ] {
        let expected = if width == 0 { 0 } else { 42 };
        let play = replay(&record(version, true, 0, width))?;
        assert_eq!(play.online_score_id, expected);
        assert_eq!(play.raw_replay_data.as_deref(), Some(FRAMES.as_slice()));
        assert!(play.replay_data.is_none());

        let entry = record(version, false, 0, width);
        let data = scores(&database(version, &[entry.clone(), entry]))?;
        assert_eq!(data.beatmaps[0].scores[1].online_score_id, expected);
    }
    Ok(())
}

#[test]
fn target_practice_and_lazer_extension_are_preserved_in_the_source() -> Result<(), Error> {
    let mut osr = record(CURRENT, true, TP, 8);
    osr.extend(0.9_f64.to_le_bytes());
    assert_eq!(replay(&osr)?.mods.bits(), TP);
    let mut entry = record(CURRENT, false, TP, 8);
    entry.extend(0.9_f64.to_le_bytes());
    let two = scores(&database(CURRENT, &[entry, record(CURRENT, false, 0, 8)]))?;
    assert_eq!(two.beatmaps[0].scores[1].mods.bits(), 0);
    let mut lazer = record(30_000_019, true, 0, 8);
    lazer.extend(b"opaque-extension");
    assert_eq!(replay(&lazer)?.online_score_id, 42);
    assert!(lazer.ends_with(b"opaque-extension"));
    Ok(())
}

#[test]
fn rejects_all_modern_truncations_trailing_bytes_and_wrong_record_kind() {
    let mut osr = record(CURRENT, true, 0, 8);
    let mut db = database(CURRENT, &[record(CURRENT, false, 0, 8)]);
    assert!(scores(&database(CURRENT, &[osr.clone()])).is_err());
    assert!(replay(&record(CURRENT, false, 0, 8)).is_err());
    for cut in 0..osr.len() {
        assert!(replay(&osr[..cut]).is_err(), "replay cut {cut}");
    }
    for cut in 0..db.len() {
        assert!(scores(&db[..cut]).is_err(), "scores cut {cut}");
    }
    osr.push(0);
    db.push(0);
    assert!(replay(&osr).is_err());
    assert!(scores(&db).is_err());
}

#[test]
fn rejects_invalid_rulesets_dates_and_replay_payload_lengths() {
    let valid = record(CURRENT, true, 0, 8);
    let mut bytes = valid.clone();
    bytes[0] = 4;
    assert_eq!(replay(&bytes), Err(Error::Invalid));
    let length_at = valid.len() - 8 - FRAMES.len() - 4;
    bytes.clone_from(&valid);
    bytes[length_at - 8..length_at].fill(0xff);
    assert_eq!(replay(&bytes), Err(Error::Invalid));
    bytes.clone_from(&valid);
    bytes[length_at..length_at + 4].fill(0xff);
    assert_eq!(replay(&bytes), Err(Error::Limit));
    assert_eq!(replay(&vec![0; MAX_REPLAY_BYTES + 1]), Err(Error::Limit));
}

#[test]
fn allocation_driving_counts_and_malformed_uleb_are_rejected() {
    let mut db = database(CURRENT, &[]);
    assert!(
        scores(&db).expect("empty group").beatmaps[0]
            .scores
            .is_empty()
    );
    db[9..13].fill(0xff);
    assert_eq!(scores(&db), Err(Error::Limit));
    db[4..8].fill(0xff);
    assert_eq!(scores(&db), Err(Error::Limit));
    let mut bad = record(CURRENT, true, 0, 8);
    bad[7] = 0xff;
    assert_eq!(replay(&bad), Err(Error::Invalid)); // UTF-8
    for length in [
        &[0x80, 0][..],
        &[0x80, 0x80, 0x80, 0x80, 8],
        &[0xff; 20],
        &[0x81, 0x80, 0x40],
    ] {
        let mut malformed = record(CURRENT, true, 0, 8);
        malformed.splice(6..7, length.iter().copied());
        assert!(replay(&malformed).is_err());
    }
}

#[test]
#[ignore = "release-mode synthetic import measurement"]
fn import_52113() {
    let mut db = CURRENT.to_le_bytes().to_vec();
    db.extend(52_113_u32.to_le_bytes());
    let group = database(CURRENT, &[record(CURRENT, false, 0, 8)]);
    for _ in 0..52_113 {
        db.extend(&group[8..]);
    }
    let start = std::time::Instant::now();
    let result = scores(&db).expect("benchmark fixture");
    let elapsed = start.elapsed();
    assert_eq!(result.beatmaps.len(), 52_113);
    eprintln!("{} bytes parsed in {elapsed:?}", db.len());
}

#[test]
fn viewer_borrows_both_lzma_sections_without_breaking_opaque_imports() -> Result<(), Error> {
    let mut bytes = record(30_000_019, true, 0, 8);
    let end = bytes.len();
    bytes.extend(6_u32.to_le_bytes());
    bytes.extend(b"opaque");
    let parts = osu_stable::replay_sections(&bytes)?;
    assert!(std::ptr::eq(
        parts.frames,
        &bytes[end - 8 - FRAMES.len()..end - 8]
    ));
    assert!(std::ptr::eq(
        parts.lazer.expect("lazer block"),
        &bytes[end + 4..]
    ));
    bytes.pop();
    assert_eq!(osu_stable::replay_sections(&bytes), Err(Error::Invalid));
    assert_eq!(replay(&bytes)?.online_score_id, 42);
    Ok(())
}
