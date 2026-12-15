//! Tiny hand-built tree for corruption tests. Realm-generated files are covered
//! separately by the opt-in integration tests.

use super::*;
use std::io::{Seek, Write};

fn node(bytes: &mut [u8], at: usize, flags: u8, count: u8, payload: &[u8]) {
    bytes[at..at + 8].copy_from_slice(&[65, 65, 65, 65, flags, 0, 0, count]);
    bytes[at + 8..at + 8 + payload.len()].copy_from_slice(payload);
}

fn words(bytes: &mut [u8], at: usize, flags: u8, values: &[u64]) {
    let data: Vec<_> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    node(bytes, at, flags | 7, values.len() as u8, &data);
}

fn fixture() -> Vec<u8> {
    let mut b = vec![0; 2048];
    b[8] = 32;
    b[16..24].copy_from_slice(b"T-DB\x00\x18\x00\x01");
    words(&mut b, 32, 0x40, &[80, 128, 4097]);
    node(&mut b, 80, 0x0e, 1, b"class_BeatmapCollection");
    b[119] = 8;
    words(&mut b, 128, 0x40, &[144]);
    let id = 17 << 16;
    let name = 1 | 2 << 16 | 16 << 22;
    let list = 2 | 2 << 16 | 48 << 22;
    let date = 3 | 8 << 16;
    words(
        &mut b,
        144,
        0x40,
        &[256, 0, 560, 0, 0, 0, 0, 0, 0, 0, 0, id * 2 + 1],
    );
    words(&mut b, 256, 0x40, &[320, 336, 480, 0, 0, 496]);
    // Deliberately store columns in a different order from their leaf slots.
    node(&mut b, 320, 4, 4, &[2, 17, 2, 8]);
    node(&mut b, 336, 0x0e, 4, &[]);
    for (i, field) in ["Name", "ID", "BeatmapMD5Hashes", "LastModified"]
        .iter()
        .enumerate()
    {
        let start = 344 + i * 32;
        b[start..start + field.len()].copy_from_slice(field.as_bytes());
        b[start + 31] = 31 - field.len() as u8;
    }
    node(&mut b, 480, 4, 4, &[16, 0, 48, 0]);
    words(&mut b, 496, 0, &[name, id, list, date]);
    words(&mut b, 560, 0xc0, &[0, 3, 3, 608]);
    words(&mut b, 608, 0x40, &[3, 672, 704, 720, 736]);
    node(&mut b, 672, 9, 17, &[0; 17]);
    node(&mut b, 704, 12, 1, b"Example\0");
    words(&mut b, 720, 0x40, &[816]);
    words(&mut b, 736, 0x40, &[768, 800]);
    words(&mut b, 768, 0, &[0, 123]);
    node(&mut b, 800, 0, 1, &[]);
    words(&mut b, 816, 0xc0, &[3, 848, 3]);
    words(&mut b, 848, 0x40, &[880, 896, 952]);
    node(&mut b, 880, 4, 1, &[33]);
    node(&mut b, 896, 17, 33, &[b'f'; 32]);
    node(&mut b, 952, 0, 1, &[]);
    b
}

fn parse(bytes: &[u8]) -> Result<Vec<Collection>, Error> {
    let mut file = tempfile::tempfile().expect("temporary Realm");
    file.write_all(bytes).expect("write tree");
    file.rewind().expect("rewind");
    read(file, &mut || false)
}

#[test]
fn selects_active_slot_and_uses_column_keys() {
    let rows = parse(&fixture()).expect("format 24");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Example");
    assert_eq!(rows[0].last_modified_ms, 123000);
    assert_eq!(rows[0].hashes, [[255; 16]]);
}

#[test]
fn rejects_truncation_tags_overflow_cycles_bad_text_and_incomplete_trees() {
    let bytes = fixture();
    for len in [0, 1, 23, 24, 40, 904, 2040] {
        assert_eq!(parse(&bytes[..len]), Err(Error::Invalid));
    }
    for (at, value) in [
        (8, 33),    // unaligned active root
        (32, 0),    // node marker
        (36, 31),   // unknown width scheme
        (520, 1),   // two columns share a slot
        (584, 5),   // incorrect subtree count
        (680, 1),   // null UUID
        (712, 255), // invalid UTF-8
        (719, 9),   // excessive short-string padding
        (840, 5),   // incorrect list count
        (888, 32),  // length mismatch
        (904, 255), // invalid member UTF-8
        (936, 1),   // missing NUL
    ] {
        let mut bad = bytes.clone();
        bad[at] = value;
        assert_eq!(parse(&bad), Err(Error::Invalid), "offset {at}");
    }
    for (at, reference) in [(8, u64::MAX), (592, 560), (832, 816), (832, 0)] {
        let mut bad = bytes.clone();
        bad[at..at + 8].copy_from_slice(&reference.to_le_bytes());
        assert_eq!(parse(&bad), Err(Error::Invalid), "ref {at}");
    }
}

#[test]
fn caps_allocations_and_depth_and_honors_cancellation() {
    for (at, value) in [(37, 255), (576, 19), (620, 1), (844, 1)] {
        let mut bad = fixture();
        bad[at] = value;
        assert_eq!(parse(&bad), Err(Error::Limit), "offset {at}");
    }
    let mut deep = fixture();
    for i in 0..10 {
        words(&mut deep, 816 + i * 32, 0xc0, &[3, 848 + i as u64 * 32, 3]);
    }
    assert_eq!(parse(&deep), Err(Error::Limit));
    let mut file = tempfile::tempfile().expect("temporary Realm");
    file.write_all(&fixture()).expect("write tree");
    file.rewind().expect("rewind");
    assert_eq!(read(file, &mut || true), Err(Error::Cancelled));
}
