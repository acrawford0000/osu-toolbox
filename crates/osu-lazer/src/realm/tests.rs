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

#[test]
fn nullable_hash_slots_are_counted_without_fabricating_a_digest() {
    let mut bytes = fixture();
    bytes[888] = 1;
    node(&mut bytes, 896, 17, 1, &[0]);
    node(&mut bytes, 952, 1, 1, &[1]);
    let rows = parse(&bytes).expect("explicitly nullable membership");
    assert_eq!(rows[0].empty_slots, 1);
    assert!(rows[0].hashes.is_empty());

    // Remove nullability from both the spec and the column key.
    bytes[490] = 32;
    bytes[520..528].copy_from_slice(&(2u64 | 2 << 16 | 32 << 22).to_le_bytes());
    assert_eq!(parse(&bytes), Err(Error::Invalid));
}

#[test]
fn migrated_link_list_requires_both_list_flag_and_link_key() {
    fn valid(spec_type: u8, flags: u8, key_type: u64) -> Result<(), Error> {
        use schema::{Type, fields, require};
        let mut bytes = fixture();
        // Substitute a link list for the text list in this schema-only test.
        bytes[330] = spec_type;
        bytes[490] = flags;
        let key = 2 | (key_type << 16) | (u64::from(flags) << 22);
        bytes[520..528].copy_from_slice(&key.to_le_bytes());
        bytes[208..216].copy_from_slice(&1024u64.to_le_bytes());
        words(&mut bytes, 1024, 0, &[0, 0, 42, 0]);
        let mut file = tempfile::tempfile().expect("synthetic file");
        file.write_all(&bytes).expect("write tree");
        file.rewind().expect("rewind");
        let (mut reader, _) = Reader::open(file, || false)?;
        let table = reader.at(144)?;
        let columns = fields(&mut reader, &table)?;
        require(&columns, "BeatmapMD5Hashes", Type::Links)?;
        Ok(())
    }
    assert_eq!(valid(12, 32, 12), Ok(()));
    assert_eq!(valid(13, 32, 12), Ok(()));
    assert_eq!(valid(13, 0, 12), Err(Error::Invalid));
    assert_eq!(valid(13, 32, 13), Err(Error::Invalid));
}

#[test]
fn cluster_keys_use_sparse_offsets_and_reject_duplicate_ids() {
    fn keys(explicit: &[u64]) -> Result<Vec<u64>, Error> {
        let mut bytes = fixture();
        words(&mut bytes, 560, 0xc0, &[1024, 3, 7, 608, 1080]);
        words(&mut bytes, 1024, 0, &[0, 500]);
        words(&mut bytes, 1080, 0x40, &[1128]);
        words(&mut bytes, 1128, 0, explicit);
        let mut file = tempfile::tempfile().expect("synthetic file");
        file.write_all(&bytes).expect("write tree");
        file.rewind().expect("rewind");
        let (mut reader, _) = Reader::open(file, || false)?;
        let mut keys = Vec::new();
        reader.scan(560, 3, |_, leaf| {
            keys.extend(&leaf.keys);
            Ok(())
        })?;
        Ok(keys)
    }
    assert_eq!(keys(&[1, 30]), Ok(vec![0, 501, 530]));
    assert_eq!(keys(&[1, 1]), Err(Error::Invalid));
    assert_eq!(keys(&[1, u64::MAX]), Err(Error::Invalid));
}

#[test]
fn removed_table_slots_preserve_live_tables_and_reject_malformed_tags() {
    fn group_with_hole(generation: u64, padding: u8) -> Vec<u8> {
        let mut bytes = fixture();
        // Empty slot 0 precedes a live table at slot 1. Keep the collection's
        // columns, leaf and membership list unchanged.
        words(&mut bytes, 32, 0x40, &[1024, 1104, 4097]);
        node(&mut bytes, 1024, 0x0e, 2, &[]);
        bytes[1063] = padding;
        bytes.copy_within(88..120, 1064);
        words(&mut bytes, 1104, 0x40, &[generation * 2 + 1, 144]);
        bytes[176..184].copy_from_slice(&3u64.to_le_bytes()); // tagged table key 1
        bytes
    }

    fn game_catalog(bytes: &[u8]) -> Result<(), Error> {
        let mut file = tempfile::tempfile().expect("synthetic file");
        file.write_all(bytes).expect("write tree");
        file.rewind().expect("rewind");
        let (mut reader, group) = Reader::open(file, || false)?;
        let catalog = schema::Catalog::read(&mut reader, &group)?;
        let table = catalog.named(&mut reader, "class_BeatmapCollection")?;
        let mut count = 0;
        table.scan(&mut reader, 1, |p| {
            count += p.leaf.len();
            assert_eq!(p.text("Name")?.get(0)?, "Example");
            Ok(())
        })?;
        assert_eq!(count, 1);
        Ok(())
    }

    let original = parse(&fixture()).expect("original collection");
    for (generation, padding) in [(0, 31), (1, 32), (0x7fff, 31)] {
        let bytes = group_with_hole(generation, padding);
        assert_eq!(parse(&bytes).as_ref(), Ok(&original));
        assert_eq!(game_catalog(&bytes), Ok(()));
    }

    let mut named = group_with_hole(1, 30);
    named[1032] = b'X';
    for bytes in [named, group_with_hole(0x8000, 31), group_with_hole(1, 33)] {
        assert_eq!(parse(&bytes), Err(Error::Invalid));
        assert_eq!(game_catalog(&bytes), Err(Error::Invalid));
    }
}
