//! All installations, revisions and users in these tests are synthetic.
use osu_db::{CollectionList, collection::Collection};
use score_engine::{
    Installation, Profile,
    catalog::{Query, Sort},
};
use std::{error::Error, fs, path::Path};
use tempfile::tempdir;

type Test = Result<(), Box<dyn Error>>;

fn lists(game: &Path, hashes: &[String]) -> Test {
    fs::create_dir_all(game.join("Songs"))?;
    let make = |items: &[String]| Collection {
        name: Some("Night drive".into()),
        beatmap_hashes: items.iter().cloned().map(Some).collect(),
    };
    CollectionList {
        version: 20250107,
        collections: vec![make(hashes), make(&[])],
    }
    .to_file(game.join("collection.db"))?;
    Ok(())
}

#[test]
fn collection_copy_preserves_occurrences_across_hosts_restart_and_offline_restore() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let shared = tmp.path().join("shared");
    let home = tmp.path().join("first");
    let profile = Profile::open_shared(&home, &shared)?;
    let peer = Profile::open_shared(&tmp.path().join("second"), &shared)?;
    let mut hashes: Vec<_> = (1..=5).map(|n| format!("{n:032x}")).collect();
    hashes.push(hashes[0].clone());
    lists(&game, &hashes)?;
    let original = fs::read(game.join("collection.db"))?;
    profile.add(Installation::Stable(&game, None))?;
    profile.refresh_beatmaps()?;
    let entries = peer.collections()?;
    assert_eq!(entries.len(), 2);
    let entry = &entries[0];
    assert_ne!(entry.id, entries[1].id);
    assert_eq!(entry.count, 5);
    let preview = profile.collection_page(&entry.id, &entry.revision, 0, 3)?;
    assert_eq!(preview.total, 6);
    assert_eq!(preview.origin, entry.source);
    assert_eq!(preview.hashes, hashes[..3]);
    assert_eq!(
        peer.collection_page(&entry.id, &entry.revision, 3, 3)?
            .hashes,
        hashes[3..]
    );
    assert_eq!(
        peer.collection_page(&entries[1].id, &entries[1].revision, 0, 1)?
            .total,
        0
    );
    assert!(
        profile
            .collection_page(&entry.id, &entry.revision, 0, 501)
            .is_err()
    );
    assert!(
        profile
            .collection_page(&entry.id, &entry.revision, 7, 1)
            .is_err()
    );
    let first = profile.create_collection_copy(&entry.id, &entry.revision, "Night drive")?;
    let id = &first.version.id;
    assert_eq!(first.hashes, hashes);
    assert!(
        peer.collection_maps(&first.hashes, &preview.source)?
            .is_empty()
    );
    assert_eq!(
        peer.collection_copies()?,
        std::slice::from_ref(&first.version)
    );
    let pin = format!("copy:{id}:1");
    let original_members = peer.collection_members(&entry.id, &entry.revision)?;
    assert_eq!(peer.collection_members(&pin, "1")?, original_members);
    assert!(peer.collection_members(&pin, "2").is_err());
    assert!(
        peer.collection_members(&format!("copy:{id}:01"), "01")
            .is_err()
    );
    let mut edited = hashes.clone();
    edited[1..].rotate_right(1);
    edited.push("ef".repeat(16));
    let second = peer.save_collection_copy(id, 1, "Night drive +", &edited)?;
    assert_eq!(second.hashes, edited);
    assert!(profile.save_collection_copy(id, 1, "Stale", &[]).is_err());
    assert!(profile.restore_collection_copy(id, 1, 1).is_err());
    assert!(
        profile
            .save_collection_copy(id, 2, "Broken", &["invalid".into()])
            .is_err()
    );
    assert!(profile.save_collection_copy(id, 2, "  ", &[]).is_err());
    assert!(
        profile
            .save_collection_copy(id, 2, "Overflow", &vec![String::new(); 100_001])
            .is_err()
    );
    assert_eq!(fs::read(game.join("collection.db"))?, original);
    lists(&game, &[])?;
    profile.refresh_beatmaps()?;
    assert!(
        peer.collection_page(&entry.id, &entry.revision, 0, 1)
            .is_err()
    );
    assert!(
        peer.create_collection_copy(&entry.id, &entry.revision, "Stale")
            .is_err()
    );
    profile.remove(0)?;
    drop(profile);
    drop(peer);
    let restarted = Profile::open_shared(&tmp.path().join("third"), &shared)?;
    assert_eq!(restarted.collection_members(&pin, "1")?, original_members);
    assert_eq!(restarted.collection_copy(id, 2)?, second);
    assert_eq!(restarted.collection_history(id)?.len(), 2);
    let restored = restarted.restore_collection_copy(id, 2, 1)?;
    assert_eq!(restored.hashes, hashes);
    assert_eq!(restored.version.name, "Night drive");
    let recovered = restarted.restore_collection_copy(id, 3, 2)?;
    assert_eq!(recovered.hashes, edited);
    assert_eq!(recovered.version.name, "Night drive +");
    let counts: Vec<_> = restarted
        .collection_history(id)?
        .into_iter()
        .map(|v| v.count)
        .collect();
    assert_eq!(counts, [7, 6, 7, 6]);
    assert_eq!(restarted.collection_copy(id, 1)?, first);
    Ok(())
}

#[test]
fn corruption_and_failed_publication_cannot_advance_a_copy() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    let shared = tmp.path().join("shared");
    lists(&game, &["4a".repeat(16)])?;
    let profile = Profile::open_shared(&tmp.path().join("host"), &shared)?;
    profile.add(Installation::Stable(&game, None))?;
    profile.refresh_beatmaps()?;
    let entry = profile.collections()?.remove(0);
    let first = profile.create_collection_copy(&entry.id, &entry.revision, "Copy")?;
    let id = &first.version.id;
    let second = profile.save_collection_copy(id, 1, "Cleared", &[])?;
    assert!(
        profile
            .collection_members(&format!("copy:{id}:2"), "2")?
            .is_empty()
    );
    let db = rusqlite::Connection::open(shared.join("collection-copies-v1.sqlite"))?;
    db.execute_batch(
        "CREATE TRIGGER simulate_disk_failure BEFORE UPDATE ON heads
        BEGIN SELECT RAISE(ABORT,'disk full'); END;",
    )?;
    assert!(
        profile
            .save_collection_copy(id, 2, "New", &first.hashes)
            .is_err()
    );
    assert_eq!(profile.collection_history(id)?.len(), 2);
    assert_eq!(profile.collection_copy(id, 2)?, second);
    db.execute_batch(
        "DROP TRIGGER simulate_disk_failure;
        CREATE TRIGGER corrupt_new AFTER INSERT ON snapshots BEGIN
        UPDATE snapshots SET checksum=zeroblob(32) WHERE id=NEW.id AND version=NEW.version; END;",
    )?;
    assert!(profile.restore_collection_copy(id, 2, 1).is_err());
    assert_eq!(profile.collection_copy(id, 2)?, second);
    assert_eq!(profile.collection_history(id)?.len(), 2);
    db.execute_batch(
        "DROP TRIGGER corrupt_new;
        UPDATE snapshots SET entries=zeroblob(16) WHERE version=1;",
    )?;
    assert!(profile.collection_copy(id, 1).is_err());
    assert!(profile.restore_collection_copy(id, 2, 1).is_err());
    assert_eq!(profile.collection_copy(id, 2)?, second);
    db.execute_batch("UPDATE snapshots SET checksum=zeroblob(32) WHERE version=2;")?;
    assert!(
        profile
            .save_collection_copy(id, 2, "No backup", &[])
            .is_err()
    );
    assert_eq!(profile.collection_history(id)?.len(), 2);
    Ok(())
}

#[test]
fn catalog_uses_installation_scoped_sets_and_sorts_before_paging() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    let mut hashes = Vec::new();
    for (set, artist, title, difficulty) in [
        ("One", "Zulu", "Blue Hour", "Hard"),
        ("One", "Zulu", "Blue Hour", "Easy"),
        ("Two", "Able", "Blue Hour", "Another"),
        ("Three", "Mono", "After rain", "Insane"),
    ] {
        let dir = game.join("Songs").join(set);
        fs::create_dir_all(&dir)?;
        let text = format!(
            "osu file format v14\n[General]\nAudioFilename: song.ogg\n[Metadata]\nArtist:{artist}\nTitle:{title}\nVersion:{difficulty}\nCreator:Player\n"
        );
        fs::write(dir.join(format!("{difficulty}.osu")), &text)?;
        hashes.push(format!("{:x}", md5::compute(text)));
    }
    let profile = Profile::open(&tmp.path().join("app"))?;
    profile.add(Installation::Stable(&game, None))?;
    profile.refresh_beatmaps()?;
    hashes.push("7f".repeat(16));
    hashes.push(hashes[0].clone());
    let rows = profile.collection_maps(&hashes, "")?;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].beatmap.revision, hashes[0]);
    assert!(rows[0].set_key.is_some());
    assert_eq!(rows[0].set_key, rows[1].set_key);
    assert_ne!(rows[0].set_key, rows[2].set_key);
    assert!(
        profile
            .collection_maps(&vec![hashes[0].clone(); 101], "")
            .is_err()
    );
    let mut query = Query {
        sort: Sort::Artist,
        limit: 1,
        ..Default::default()
    };
    let page = profile.beatmaps(&query)?;
    assert_eq!(page.total, 4);
    assert_eq!(page.items[0].artist, "Able");
    query.offset = 1;
    assert_eq!(profile.beatmaps(&query)?.items[0].artist, "Mono");
    query.sort = Sort::Difficulty;
    query.descending = true;
    query.installation = rows[0].beatmap.installations[0].clone();
    query.search = "blue".into();
    let result = profile.beatmaps(&query)?;
    assert_eq!(result.total, 3);
    assert_eq!(result.items[0].difficulty, "Easy");
    query.offset = 0;
    query.sort = Sort::Title;
    query.search.clear();
    query.descending = false;
    assert_eq!(profile.beatmaps(&query)?.items[0].title, "After rain");

    // A second installation has the same bytes in separate folders. The
    // collection owner selects the grouping even if another sorts first.
    let other = tmp.path().join("peer");
    for difficulty in ["Hard", "Easy"] {
        let directory = other.join("Songs").join(difficulty);
        fs::create_dir_all(&directory)?;
        let file = format!("{difficulty}.osu");
        fs::copy(
            game.join("Songs").join("One").join(&file),
            directory.join(file),
        )?;
    }
    profile.add(Installation::Stable(&other, None))?;
    profile.refresh_beatmaps()?;
    let installations = profile.sources()?;
    let from_original = profile.collection_maps(&hashes, &installations[0].id())?;
    let from_other = profile.collection_maps(&hashes, &installations[1].id())?;
    assert_eq!(from_original[0].set_key, from_original[1].set_key);
    assert!(from_original[0].set_key.is_some());
    assert_ne!(from_other[0].set_key, from_other[1].set_key);
    let ambiguous = profile.collection_maps(&hashes, "")?;
    assert!(ambiguous[0].set_key.is_none());
    assert!(ambiguous[1].set_key.is_none());
    assert!(ambiguous[2].set_key.is_some());
    Ok(())
}

#[test]
fn racing_writers_cannot_publish_the_same_precondition_twice() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let shared = tmp.path().join("shared");
    lists(&game, &["ab".repeat(16)])?;
    let profile = Profile::open_shared(&tmp.path().join("desktop"), &shared)?;
    profile.add(Installation::Stable(&game, None))?;
    profile.refresh_beatmaps()?;
    let entry = profile.collections()?.remove(0);
    let first = profile.create_collection_copy(&entry.id, &entry.revision, "Original")?;
    let a = Profile::open_shared(&tmp.path().join("embedded"), &shared)?;
    let b = Profile::open_shared(&tmp.path().join("standalone"), &shared)?;
    let gate = std::sync::Barrier::new(2);
    let id = &first.version.id;
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            gate.wait();
            a.save_collection_copy(id, 1, "embedded", &first.hashes)
        });
        let b = scope.spawn(|| {
            gate.wait();
            b.save_collection_copy(id, 1, "standalone", &first.hashes)
        });
        (a.join(), b.join())
    });
    let (a, b) = (
        results.0.map_err(|_| "writer A failed")?,
        results.1.map_err(|_| "writer B failed")?,
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let winner = a.or(b)?;
    assert_eq!(profile.collection_history(id)?.len(), 2);
    assert_eq!(profile.collection_copy(id, 1)?, first);
    assert_eq!(profile.collection_copy(id, 2)?, winner);
    Ok(())
}
