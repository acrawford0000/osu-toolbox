use super::*;
use crate::{
    library,
    replays::{
        stable_filename,
        tests::{replay_bytes, score},
    },
};
use std::{
    fs,
    time::{Duration, Instant},
};

fn scan(profile: &Profile) -> RecordingInventory {
    profile.refresh_replay_search().unwrap();
    let started = Instant::now();
    loop {
        let page = profile.recording_inventory(&false.into()).unwrap();
        if !page.indexing {
            return page;
        }
        assert!(started.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn recording_inventory_groups_by_full_bytes_and_never_substitutes_a_surviving_copy() {
    let root = tempfile::tempdir().unwrap();
    let profile = Profile::open(root.path()).unwrap();
    let db = library::db(profile.database()).unwrap();
    let play = score("stable");
    db.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        rusqlite::params![play.id, serde_json::to_string(&play).unwrap()],
    )
    .unwrap();
    let bytes = replay_bytes(&play, 20_170_101);
    let mut retry = bytes.clone();
    let offset = bytes.len() - 14;
    retry[offset] ^= 1;
    let mut paths = Vec::new();
    for name in ["first", "second"] {
        let game = root.path().join(name);
        fs::create_dir_all(game.join("Data/r")).unwrap();
        let game = osu_media::selected_directory(&game).unwrap();
        sources::remember(&db, "stable", &game, None).unwrap();
        let path = game.join("Data/r").join(stable_filename(&play).unwrap());
        fs::write(&path, &bytes).unwrap();
        paths.push(path);
    }
    let exports = root.path().join("lazer/exports");
    fs::create_dir_all(&exports).unwrap();
    let lazer = osu_media::selected_directory(exports.parent().unwrap()).unwrap();
    sources::remember(&db, "lazer", &lazer, None).unwrap();
    super::super::table(&db).unwrap();
    let mut alias = score("lazer");
    alias.map_hash = "a".repeat(64);
    db.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        rusqlite::params![alias.id, serde_json::to_string(&alias).unwrap()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO verified_revisions(sha,md5) VALUES(?1,?2)",
        rusqlite::params![alias.map_hash, play.map_hash],
    )
    .unwrap();
    db.execute(
        "INSERT INTO score_links(alias_id,canonical_id) VALUES(?1,?2)",
        rusqlite::params![alias.id, play.id],
    )
    .unwrap();
    fs::create_dir_all(lazer.join("files")).unwrap();
    let file = lazer.join("files/linked");
    fs::write(&file, &bytes).unwrap();
    db.execute(
        "INSERT INTO replay_locations(id,source_key,path) VALUES(?1,?2,?3)",
        rusqlite::params![
            alias.id,
            sources::key("lazer", &lazer),
            file.to_string_lossy()
        ],
    )
    .unwrap();
    let chosen = exports.join("chosen.osr");
    fs::write(&chosen, &bytes).unwrap();
    fs::write(exports.join("retry.osr"), &retry).unwrap();
    let page = scan(&profile);
    assert_eq!(page.rows.len(), 2);
    assert!(
        page.unavailable_installations
            .iter()
            .any(|name| name == "Stable 1")
    );
    let row = page
        .rows
        .iter()
        .find(|row| row.key == digest(&bytes))
        .unwrap();
    assert_eq!(row.copies.len(), 4);
    assert!(
        row.copies
            .iter()
            .any(|c| c.origin == "history" && c.source == "lazer")
    );
    assert_eq!(row.map_available, Some(false));
    assert!(!serde_json::to_string(&page).unwrap().contains("Data/r"));
    let export = row.copies.iter().find(|c| c.origin == "exports").unwrap();
    assert_eq!(
        profile
            .open_recording(&row.key, &export.id)
            .unwrap()
            .as_deref(),
        Some(bytes.as_slice())
    );
    fs::write(&chosen, &retry).unwrap();
    assert!(
        profile
            .open_recording(&row.key, &export.id)
            .unwrap()
            .is_none()
    );
    let sibling = row.copies.iter().find(|c| c.origin == "history").unwrap();
    assert_eq!(
        profile
            .open_recording(&row.key, &sibling.id)
            .unwrap()
            .unwrap(),
        bytes
    );
    assert!(
        profile
            .open_recording(&digest(&retry), &sibling.id)
            .unwrap()
            .is_none()
    );
    sources::save(&db, vec![]).unwrap();
    assert!(
        profile
            .open_recording(&row.key, &sibling.id)
            .unwrap()
            .is_none()
    );
    assert!(
        profile
            .set_recording_favorite(&row.key, true, &page.revision)
            .is_err()
    );
    assert!(profile.recording_inventory(&true.into()).is_err());
    for path in paths {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn recording_inventory_favorite_survives_a_rename_restart_and_rejects_stale_undo() {
    let root = tempfile::tempdir().unwrap();
    let shared = root.path().join("shared");
    let profile = Profile::open_shared(&root.path().join("first"), &shared).unwrap();
    let game = root.path().join("game");
    fs::create_dir_all(game.join("Replays")).unwrap();
    fs::create_dir_all(game.join("Songs")).unwrap();
    profile
        .add(crate::Installation::Stable(&game, None))
        .unwrap();
    let old = game.join("Replays/before.osr");
    let renamed = game.join("Replays/renamed.osr");
    let map = b"osu file format v14\n[General]\nAudioFilename: song.ogg\n[Metadata]\nArtist:Fake\nTitle:Map\nVersion:Easy\nCreator:Test\n";
    let path = game.join("Songs/map.osu");
    fs::write(&path, map).unwrap();
    profile.refresh_beatmaps().unwrap();
    let mut play = score("stable");
    play.map_hash = format!("{:x}", md5::compute(map));
    fs::write(&old, replay_bytes(&play, 20_170_101)).unwrap();
    let page = scan(&profile);
    assert_eq!(page.rows[0].map_available, Some(true));
    assert_eq!(page.rows[0].map_installation.as_deref(), Some("Stable 1"));
    let key = &page.rows[0].key;
    let version = profile
        .set_recording_favorite(key, true, &page.revision)
        .unwrap();
    assert_eq!(
        profile.set_recording_favorite(key, true, &version).unwrap(),
        version
    );
    fs::rename(&old, &renamed).unwrap();
    let other = Profile::open_shared(&root.path().join("second"), &shared).unwrap();
    let updated = scan(&other);
    assert_eq!(updated.rows[0].key, *key);
    assert!(updated.rows[0].favorite);
    assert_eq!(updated.favorite_count, 1);
    fs::write(&path, b"new revision").unwrap();
    let mut changed_map = scan(&other);
    assert_eq!(changed_map.rows[0].map_available, Some(false));
    assert!(changed_map.rows[0].map_installation.is_none());
    changed_map
        .maps(
            &other.read_published(false).unwrap(),
            &HashSet::new(),
            0,
            &false.into(),
        )
        .unwrap();
    assert_eq!(changed_map.rows[0].map_available, None);
    assert!(changed_map.partial);
    let changed = other.set_recording_favorite(key, false, &version).unwrap();
    other.set_recording_favorite(key, true, &changed).unwrap();
    assert!(matches!(
        profile.set_recording_favorite(key, false, &version),
        Err(Error::Busy)
    ));
    drop(other);
    drop(profile);
    let profile = Profile::open_shared(&root.path().join("first"), &shared).unwrap();
    let page = scan(&profile);
    assert!(page.rows[0].favorite);
    fs::remove_file(&renamed).unwrap();
    let offline = scan(&profile);
    assert!(offline.rows.is_empty());
    assert_eq!(offline.favorite_count, 1);
}
