//! Explicit opt-in integration tests against real Realm JS and a private fixture.
use osu_lazer::{Error, collections, media, media_and_collections, scores};
use std::{
    fs,
    path::{Path, PathBuf},
};
mod common;
use common::fixture;

#[test]
#[ignore = "requires the prepared Node and Realm runtime"]
fn custom_skin_lists_and_resolves_its_own_files() {
    let root = fixture("skins");
    let root = root.path();
    let rows = osu_lazer::skins(root, || false).expect("skin list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Custom skin");
    assert_eq!(rows[0].author, "Fixture");
    assert_eq!(rows[0].id, "01234567-89ab-4def-89ab-000000000001");
    assert_eq!(
        osu_lazer::skin_manifest(root, &rows[0].id, || false).expect("files"),
        Some(vec![
            osu_lazer::NamedFile {
                name: "playfield.json".into(),
                hash: Some("a".repeat(64))
            },
            osu_lazer::NamedFile {
                name: "Overlay/Glow.png".into(),
                hash: Some("b".repeat(64))
            },
        ]),
    );
    assert_eq!(
        osu_lazer::skin_manifest(root, "01234567-89ab-4def-89ab-000000000003", || false),
        Ok(None),
    );
    let selected = [
        "01234567-89ab-4def-89ab-000000000003",
        rows[0].id.as_str(),
        "01234567-89ab-4def-89ab-000000000002",
    ];
    let batch = osu_lazer::skin_manifests(root, &selected, || false).expect("batch");
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[&rows[0].id][1].name, "Overlay/Glow.png");
}

fn files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = root
        .read_dir()
        .expect("read fixture directory")
        .map(|entry| entry.expect("file").path())
        .collect();
    files.sort();
    files
}

#[test]
#[ignore = "requires the prepared Node and Realm runtime"]
fn real_realm_scores_media_and_cancellation_leave_original_untouched() {
    let root = fixture("scores");
    let root = root.path();
    let db = root.join("client.realm");
    let original = fs::read(&db).expect("read original fixture");
    let timestamp = db
        .metadata()
        .expect("metadata")
        .modified()
        .expect("timestamp");
    let initial = files(root);
    let scores = scores(root, || false).expect("score export");
    assert_eq!(scores.schema, 42);
    assert_eq!(scores.rows.len(), 1);
    let row = &scores.rows[0];
    assert_eq!(row.player_id, Some(42));
    assert_eq!(row.title, "曲");
    assert_eq!(row.title_romanized.as_deref(), Some("Synthetic"));
    assert_eq!(row.stats["Ok"], 3);
    assert_eq!(row.maximum["SliderTailHit"], 10);
    assert_eq!(row.accuracy, 98.0);
    assert_eq!(row.mods[0]["acronym"], "HD");
    assert_eq!(row.legacy_score, Some(98765));
    let stored = |s: &str| {
        root.join("files")
            .join(s)
            .join(s.repeat(2))
            .join(s.repeat(64))
    };
    assert_eq!(row.map_path.as_deref(), stored("a").to_str());
    assert_eq!(row.artwork.as_deref(), stored("c").to_str());

    let index = media(root, || false).expect("media export");
    assert_eq!(index.schema, 42);
    assert_eq!(index.rows.len(), 1);
    assert_eq!(index.rows[0].id, format!("lazer:{}", row.id));
    assert_eq!(index.rows[0].path.as_deref(), stored("d").to_str());
    assert_eq!(index.audio.len(), 1);
    assert_eq!(index.audio[0].hash, "e".repeat(32));
    assert_eq!(Path::new(&index.audio[0].path), stored("b"));
    assert_eq!(index.maps.len(), 1);
    assert_eq!(index.maps[0].audio.as_deref(), stored("b").to_str());
    assert_eq!(index.maps[0].background.as_deref(), stored("c").to_str());
    let (combined, rows) = media_and_collections(root, || false).expect("same snapshot");
    assert_eq!(combined.maps.len(), 1);
    let rows = rows.expect("collections");
    assert_eq!(
        rows,
        collections(root, || false).expect("collection-only scan")
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "練習 🎵");
    assert_eq!(rows[0].id, "01234567-89ab-4def-89ab-000000000001");
    assert_eq!(rows[0].last_modified_ms, 1_735_689_600_123);
    assert_eq!(rows[0].hashes, [[0xee; 16], [0; 16], [0xee; 16]]);
    assert_eq!(rows[1].name, rows[0].name);
    assert_ne!(rows[1].id, rows[0].id);
    assert!(rows[1].hashes.is_empty());
    let mut calls = 0;
    assert!(matches!(
        media(root, || {
            calls += 1;
            calls == 4
        }),
        Err(Error::Cancelled)
    ));
    assert_eq!(fs::read(&db).expect("read original after export"), original);
    assert_eq!(
        db.metadata()
            .expect("metadata")
            .modified()
            .expect("timestamp"),
        timestamp
    );
    assert_eq!(files(root), initial);
}

#[test]
#[ignore = "requires the prepared Node and Realm runtime"]
fn native_reader_accepts_extra_columns_and_multi_leaf_lists_without_game_tables() {
    let root = fixture("collection-only");
    let native = collections(root.path(), || false).expect("native tree");
    let extended =
        collections(fixture("collection-fallback").path(), || false).expect("extended schema");
    assert_eq!(native, extended);
    assert_eq!(native[0].hashes.len(), 10_001);
    for (i, hash) in native[0].hashes.iter().enumerate() {
        assert_eq!(*hash, (i as u128).to_be_bytes());
    }

    let edited = collections(fixture("collection-edit").path(), || false).expect("changed tree");
    assert_eq!(edited.len(), 300);
    assert_eq!(edited[0].name, "Renamed");
    assert_eq!(edited[0].hashes.len(), 9901);
    assert_eq!(&edited[0].hashes[2..], &native[0].hashes[102..]);
    assert_eq!(edited[1].name, "Batch 3");
    assert_eq!(edited[299].name, "Batch 301");
}

#[test]
#[ignore = "requires the prepared Node and Realm runtime"]
fn collection_failure_is_not_an_empty_snapshot_and_media_remains_readable() {
    assert!(
        collections(fixture("empty").path(), || false)
            .expect("empty")
            .is_empty()
    );
    let rows = collections(fixture("null-member").path(), || false).expect("nullable list");
    assert_eq!(rows[0].hashes, [[0xee; 16], [0xee; 16]]);
    assert_eq!(rows[0].empty_slots, 1);
    let rows = collections(fixture("long-name").path(), || false).expect("large string storage");
    assert_eq!(rows[0].name, "曲".repeat(5000));
    for (input, expected) in [
        ("bad-member", Error::Invalid),
        ("null-name", Error::Invalid),
        ("large-name", Error::Limit),
        ("no-collections", Error::Schema),
    ] {
        let root = fixture(input);
        let (media, rows) = media_and_collections(root.path(), || false).expect("media export");
        assert_eq!(media.rows.len(), 1);
        assert_eq!(rows, Err(expected));
    }
}

#[test]
#[ignore = "requires the prepared Node and Realm runtime"]
fn real_realm_distinguishes_empty_unsupported_invalid_and_excessive_inputs() {
    assert!(
        scores(fixture("empty").path(), || false)
            .expect("empty Realm")
            .rows
            .is_empty()
    );
    for (scenario, expected) in [
        ("unsupported", Error::Schema),
        ("malformed", Error::Invalid),
        ("large", Error::Limit),
    ] {
        let source = fixture(scenario);
        assert_eq!(scores(source.path(), || false).err(), Some(expected));
    }
}
