use super::*;
use crate::{
    library,
    replays::{
        stable_filename,
        tests::{replay_bytes, score},
    },
};
use std::fs;

fn scan(profile: &Profile) -> RecordingInventory {
    let cancel = false.into();
    let mut scan = profile.recording_inventory(&cancel).unwrap();
    let page = scan.batch(profile, &cancel).unwrap();
    assert!(!page.indexing);
    scan.publish(profile, &cancel).unwrap();
    page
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
    // Force a boundary after every score load, location and comparison.
    let flag = false.into();
    let mut tiny = profile.recording_inventory(&flag).unwrap();
    let mut exact = HashSet::new();
    loop {
        let batch = tiny.batch_steps(&profile, &flag, 1).unwrap();
        for item in batch.rows {
            if item.key == row.key {
                for occurrence in item.copies {
                    assert!(exact.insert(occurrence.id));
                }
            }
        }
        if !batch.indexing {
            break;
        }
    }
    assert_eq!(
        exact,
        row.copies.iter().map(|copy| copy.id.clone()).collect()
    );
    assert!(tiny.publish(&profile, &true.into()).is_err());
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

#[test]
fn continues_past_large_folders_and_history_without_publishing_cancelled_scans() {
    let home = tempfile::tempdir().unwrap();
    let profile = Profile::open(home.path()).unwrap();
    let db = library::db(profile.database()).unwrap();
    let game = home.path().join("stable");
    let exports = game.join("Replays");
    fs::create_dir_all(&exports).unwrap();
    fs::create_dir_all(game.join("Data/r")).unwrap();
    let game = osu_media::selected_directory(&game).unwrap();
    sources::remember(&db, "stable", &game, None).unwrap();
    let play = score("stable");
    let bytes = replay_bytes(&play, 20_170_101);
    fs::write(exports.join("original.osr"), &bytes).unwrap();
    let old = scan(&profile).rows.remove(0);
    let mut other = bytes.clone();
    let offset = bytes.len() - 8;
    for index in 2..=8200_u64 {
        other[offset..].copy_from_slice(&index.to_le_bytes());
        fs::write(exports.join(format!("{index}.osr")), &other).unwrap();
    }
    let late = home.path().join("lazer");
    fs::create_dir_all(late.join("exports")).unwrap();
    let late = osu_media::selected_directory(&late).unwrap();
    sources::remember(&db, "lazer", &late, None).unwrap();
    fs::write(late.join("exports/last-copy.osr"), &bytes).unwrap();
    for i in 0..2050 {
        fs::write(exports.join(format!("extra-{i}.txt")), []).unwrap();
    }
    let mut skipped = play.clone();
    skipped.map_hash.clear();
    db.execute(
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<50002)
        INSERT INTO scores(id,data) SELECT printf('000%06d',i),?1 FROM n",
        [serde_json::to_string(&skipped).unwrap()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        rusqlite::params![play.id, serde_json::to_string(&play).unwrap()],
    )
    .unwrap();
    fs::write(
        game.join("Data/r").join(stable_filename(&play).unwrap()),
        &bytes,
    )
    .unwrap();
    let cancel = false.into();
    let mut interrupted = profile.recording_inventory(&cancel).unwrap();
    assert!(interrupted.batch(&profile, &cancel).unwrap().indexing);
    let stopped = true.into();
    assert!(interrupted.batch(&profile, &stopped).is_err());
    assert!(interrupted.publish(&profile, &stopped).is_err());
    let mut stale = profile.recording_inventory(&cancel).unwrap();
    assert!(stale.batch(&profile, &cancel).unwrap().indexing);
    db.execute("DELETE FROM scores WHERE id='000000001'", [])
        .unwrap();
    assert!(matches!(stale.batch(&profile, &cancel), Err(Error::Busy)));

    assert_eq!(
        profile.open_recording(&old.key, &old.copies[0].id).unwrap(),
        Some(bytes.clone())
    );
    let mut traversal = profile.recording_inventory(&cancel).unwrap();
    let mut keys = HashSet::new();
    let mut ids = HashSet::new();
    let mut copies = Vec::new();
    let mut empty = false;
    loop {
        let page = traversal.batch(&profile, &cancel).unwrap();
        assert!(!page.partial);
        assert!(page.rows.len() <= 256);
        empty |= page.indexing && page.rows.is_empty();
        for row in page.rows {
            keys.insert(row.key.clone());
            for copy in row.copies {
                assert!(ids.insert(copy.id.clone()));
                if row.key == old.key {
                    copies.push(copy);
                }
            }
        }
        if !page.indexing {
            break;
        }
    }
    assert!(empty);
    assert_eq!(keys.len(), 8200);
    assert_eq!(ids.len(), 8202);
    assert_eq!(copies.len(), 3);
    assert!(copies.iter().any(|c| c.origin == "history"));
    let last = copies
        .iter()
        .find(|c| c.filename.as_deref() == Some("last-copy.osr"))
        .unwrap();
    assert!(
        profile
            .open_recording(&old.key, &last.id)
            .unwrap()
            .is_none()
    );
    traversal.publish(&profile, &cancel).unwrap();
    assert_eq!(
        profile.open_recording(&old.key, &last.id).unwrap(),
        Some(bytes)
    );
}

#[test]
fn large_display_labels_and_changed_representative_do_not_hide_later_copies() {
    let home = tempfile::tempdir().unwrap();
    let profile = Profile::open(home.path()).unwrap();
    let game = home.path().join("stable");
    let dir = game.join("Replays");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(game.join("Songs")).unwrap();
    profile
        .add(crate::Installation::Stable(&game, None))
        .unwrap();
    let mut play = score("stable");
    play.player = "名".repeat(340_000);
    let bytes = replay_bytes(&play, 20_170_101);
    for name in ["one.osr", "two.osr", "three.osr"] {
        fs::write(dir.join(name), &bytes).unwrap();
    }
    let cancel = false.into();
    let mut scan = profile.recording_inventory(&cancel).unwrap();
    let mut verified = Vec::new();
    let mut changed = false;
    loop {
        let batch = scan.batch_steps(&profile, &cancel, 1).unwrap();
        assert!(serde_json::to_vec(&batch).unwrap().len() < 8192);
        for row in batch.rows {
            assert!(row.attempt.player.ends_with('…'));
            verified.extend(row.copies);
        }
        if verified.len() == 2 && !changed {
            let first = verified.iter().min_by_key(|c| &c.id).unwrap();
            fs::write(dir.join(first.filename.as_ref().unwrap()), b"replaced").unwrap();
            changed = true;
        }
        if !batch.indexing {
            assert!(batch.partial);
            break;
        }
    }
    assert_eq!(verified.len(), 3);
    scan.publish(&profile, &cancel).unwrap();
    assert_eq!(
        profile
            .open_recording(&digest(&bytes), &verified[2].id)
            .unwrap(),
        Some(bytes)
    );
}

#[test]
fn map_that_exceeds_the_remainder_retries_on_the_next_budget() {
    let home = tempfile::tempdir().unwrap();
    let profile = Profile::open(home.path()).unwrap();
    let game = home.path().join("stable");
    fs::create_dir_all(game.join("Replays")).unwrap();
    fs::create_dir_all(game.join("Songs")).unwrap();
    profile
        .add(crate::Installation::Stable(&game, None))
        .unwrap();
    let mut limit = 0;
    for name in ["A", "B"] {
        let map = format!(
            "osu file format v14\n[General]\nAudioFilename: song.ogg\n[Metadata]\nArtist:Fake\nTitle:{name}\nVersion:Easy\nCreator:Test\n"
        );
        limit = map.len() as u64 + 1;
        fs::write(game.join("Songs").join(format!("{name}.osu")), &map).unwrap();
        let mut play = score("stable");
        play.map_hash = format!("{:x}", md5::compute(map));
        fs::write(
            game.join("Replays").join(format!("{name}.osr")),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
    }
    profile.refresh_beatmaps().unwrap();
    let mut batch = scan(&profile);
    let db = profile.read_published(false).unwrap();
    let remaining = HashSet::new();
    let cancel = false.into();
    assert_eq!(batch.maps(&db, &remaining, limit, &cancel).unwrap(), 1);
    assert_eq!(batch.rows[0].map_available, Some(true));
    assert_eq!(batch.rows[1].map_available, None);
    batch.rows.remove(0);
    assert_eq!(batch.maps(&db, &remaining, limit, &cancel).unwrap(), 1);
    assert_eq!(batch.rows[0].map_available, Some(true));
    assert!(!batch.partial);
}

#[test]
fn recording_lists_are_shared_atomic_and_recover_after_disconnection() {
    use RecordingListEdit::{Add, Create, Delete, Remove, Rename};
    let root = tempfile::tempdir().unwrap();
    let shared = root.path().join("shared");
    let first = root.path().join("first");
    let profile = Profile::open_shared(&first, &shared).unwrap();
    let game = root.path().join("game");
    let exports = game.join("Replays");
    fs::create_dir_all(&exports).unwrap();
    fs::create_dir_all(game.join("Songs")).unwrap();
    profile
        .add(crate::Installation::Stable(&game, None))
        .unwrap();
    for n in 0..2 {
        fs::write(
            exports.join(format!("{n}.osr")),
            replay_bytes(&score("stable"), 20_170_101 + n),
        )
        .unwrap();
    }
    let page = scan(&profile);
    let keys: Vec<_> = page.rows.iter().map(|r| r.key.clone()).collect();
    assert_eq!(keys.len(), 2);
    let save = |rev: &str, edit| {
        profile
            .recording_lists(Some((rev, edit)))
            .map(|r| serde_json::to_value(r).unwrap())
    };
    let create = |name: &str, keys: Vec<String>| Create {
        name: name.into(),
        keys,
    };
    assert!(save("0", create(" ", vec![])).is_err());
    assert!(save("0", create(&"x".repeat(65), vec![])).is_err());
    assert!(
        save(
            "0",
            create("Practice", vec![keys[0].clone(), "f".repeat(64)])
        )
        .is_err()
    );
    let saved = save("0", create(" Practice ", keys.clone())).unwrap();
    let id = saved["lists"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(saved["lists"][0]["name"], "Practice");
    assert_eq!(saved["lists"][0]["keys"].as_array().unwrap().len(), 2);
    assert_eq!(
        save(
            "1",
            Add {
                id: id.clone(),
                keys: keys.clone()
            }
        )
        .unwrap(),
        saved
    );
    assert!(save("1", create("PRACTICE", vec![])).is_err());
    assert!(
        save(
            "1",
            Remove {
                id: id.clone(),
                keys: vec![keys[0].clone(), "bad".into()]
            }
        )
        .is_err()
    );
    assert_eq!(
        profile
            .set_recording_favorite(&keys[0], true, &page.revision)
            .unwrap(),
        "1"
    );
    fs::rename(&exports, game.join("offline")).unwrap();
    let other = Profile::open_shared(&root.path().join("second"), &shared).unwrap();
    assert!(scan(&other).rows.is_empty());
    assert_eq!(
        serde_json::to_value(other.recording_lists(None).unwrap()).unwrap(),
        saved
    );
    other
        .recording_lists(Some((
            "1",
            Rename {
                id: id.clone(),
                name: "Finals".into(),
            },
        )))
        .unwrap();
    assert!(matches!(
        save("1", Delete { id: id.clone() }),
        Err(Error::Busy)
    ));
    drop(profile);
    let reopened = Profile::open_shared(&first, &shared).unwrap();
    fs::rename(game.join("offline"), &exports).unwrap();
    fs::rename(exports.join("0.osr"), exports.join("renamed.osr")).unwrap();
    let restored = scan(&reopened);
    assert!(restored.rows.iter().all(|r| keys.contains(&r.key)));
    assert_eq!(restored.rows.len(), 2);
    let current = serde_json::to_value(reopened.recording_lists(None).unwrap()).unwrap();
    assert_eq!(current["lists"][0]["name"], "Finals");
    assert_eq!(current["lists"][0]["keys"], saved["lists"][0]["keys"]);
    let removed = other
        .recording_lists(Some((
            "2",
            Remove {
                id: id.clone(),
                keys,
            },
        )))
        .unwrap();
    assert_eq!(
        serde_json::to_value(removed).unwrap()["lists"][0]["keys"],
        serde_json::json!([])
    );
    other.recording_lists(Some(("3", Delete { id }))).unwrap();
    assert_eq!(scan(&reopened).favorite_count, 1);
}

#[test]
fn blocked_list_store_does_not_block_recording_inventory() {
    let root = tempfile::tempdir().unwrap();
    let profile = Profile::open(root.path()).unwrap();
    fs::create_dir(
        profile
            .catalog_home()
            .unwrap()
            .join("replay-lists-v1.sqlite"),
    )
    .unwrap();
    assert!(profile.recording_lists(None).is_err());
    assert!(scan(&profile).rows.is_empty());
}
