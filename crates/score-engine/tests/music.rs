//! Synthetic installations exercise audio without loading or importing a play.
use osu_db::{CollectionList, collection::Collection};
use score_engine::{Calculator, Installation, Profile, Scan, SongQuery, catalog::Query};
use std::{error::Error, fs, path::Path};
use tempfile::tempdir;
type Test = Result<(), Box<dyn Error>>;

fn map(root: &Path, name: &str, level: &str) -> Result<String, Box<dyn Error>> {
    let data = format!(
        "osu file format v14\n[General]\nAudioFilename: {name}.ogg\n[Metadata]\nArtist:Été\nTitle:{name}\nVersion:{level}\nCreator:Fixture\n"
    );
    fs::write(root.join(format!("{name}-{level}.osu")), data.as_bytes())?;
    fs::write(root.join(format!("{name}.ogg")), format!("OggS{name}"))?;
    Ok(format!("{:x}", md5::compute(data)))
}
fn collections(root: &Path, hashes: &[&str]) -> Test {
    let collection = |hashes: &[&str]| Collection {
        name: Some("原曲".into()),
        beatmap_hashes: hashes.iter().map(|s| Some((*s).to_owned())).collect(),
    };
    CollectionList {
        version: 20250107,
        collections: vec![collection(hashes), collection(&[])],
    }
    .to_file(root.join("collection.db"))?;
    Ok(())
}

#[test]
fn home_updates_songs_and_collections_without_scores_or_a_game_database() -> Test {
    let sandbox = tempdir()?;
    let root = sandbox.path();
    let shared = root.join("shared");
    let game = root.join("game");
    let songs = game.join("Songs");
    fs::create_dir_all(&songs)?;
    let host = Profile::open_suite(&shared, &[])?;
    host.select(Calculator::Rosu)?;
    let peer = Profile::open_shared(&root.join("peer"), &shared)?;
    let token = || Profile::published_music_revision(&shared);
    assert_eq!(token()?, None);
    let a = map(&songs, "First", "Easy")?;
    collections(&game, &[&a])?;
    host.add(Installation::Stable(&game, None))?;
    let query = SongQuery {
        limit: 12,
        ..Default::default()
    };
    let first = host.scan(Scan::Automatic)?;
    assert!(first.skipped && first.errors.is_empty(), "{first:?}");
    assert_eq!(peer.songs(&query)?.tracks[0].id, a);
    let initial = token()?.ok_or("no music publication")?;
    let previous = peer.collections()?.remove(0);
    // A new media reader has no local lists when a writer is replacing the file.
    fs::rename(game.join("collection.db"), game.join("collection.bak"))?;
    peer.refresh_collections()?;
    assert_eq!(peer.collections()?[0].revision, previous.revision);
    fs::rename(game.join("collection.bak"), game.join("collection.db"))?;
    // A no-op focus event must take the fast path without reserving the publisher.
    let lock = fs::File::open(shared.join("beatmaps-v1.lock"))?;
    lock.try_lock()?;
    assert!(host.scan(Scan::Automatic)?.skipped);
    drop(lock);
    assert_eq!(token()?.as_deref(), Some(initial.as_str()));

    let b = map(&songs, "Second", "Hard")?;
    collections(&game, &[&a, &b])?;
    let catalog = rusqlite::Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    catalog.execute_batch(
        "CREATE TRIGGER refuse BEFORE INSERT ON game_collections
        BEGIN SELECT RAISE(ABORT, 'test rollback'); END;",
    )?;
    assert!(!host.scan(Scan::Automatic)?.errors.is_empty());
    assert_eq!(token()?.as_deref(), Some(initial.as_str()));
    assert_eq!(peer.collections()?[0].revision, previous.revision);
    catalog.execute_batch("DROP TRIGGER refuse")?;
    let changed = host.scan(Scan::Automatic)?;
    assert!(changed.skipped && changed.errors.is_empty(), "{changed:?}");
    assert_ne!(token()?.as_deref(), Some(initial.as_str()));
    assert_eq!(peer.collections()?[0].count, 2);
    assert_eq!(peer.songs(&query)?.total, 1);
    let membership = token()?;
    assert!(host.scan(Scan::Maintenance)?.errors.is_empty());
    assert_ne!(token()?, membership);
    assert_eq!(peer.songs(&query)?.total, 2);
    assert_eq!(peer.beatmaps(&Query::default())?.total, 2);
    let both = token()?;
    fs::remove_file(songs.join("First.ogg"))?;
    assert!(host.scan(Scan::Maintenance)?.skipped);
    assert_eq!(peer.songs(&query)?.total, 1);
    assert_ne!(token()?, both);
    fs::write(songs.join("First.ogg"), b"OggSFirst")?;
    host.scan(Scan::Maintenance)?;
    assert_eq!(token()?, both);
    let warm = serde_json::to_value(peer.songs(&query)?)?;
    assert!(host.scan(Scan::Force)?.errors.is_empty());
    assert_eq!(serde_json::to_value(peer.songs(&query)?)?, warm);
    assert_eq!(token()?, both);

    let offline = root.join("away");
    fs::rename(&game, &offline)?;
    assert!(!host.scan(Scan::Maintenance)?.errors.is_empty());
    assert_eq!(token()?, both);
    assert_eq!(serde_json::to_value(peer.songs(&query)?)?, warm);
    assert!(peer.song_bytes(&a)?.is_none());
    fs::rename(offline, &game)?;
    fs::write(game.join("scores.db"), b"unfinished save")?;
    map(&songs, "Third", "Normal")?;
    let partial = host.scan(Scan::Maintenance)?;
    assert!(!partial.errors.is_empty());
    assert_eq!(peer.songs(&query)?.total, 3);
    assert_eq!(host.play_count()?, 0);
    assert_eq!(peer.play_count()?, 0);
    Ok(())
}

#[test]
fn stable_null_member_preserves_all_collections_and_a_bad_refresh_keeps_the_index() -> Test {
    let home = tempdir()?;
    let game = tempdir()?;
    fs::create_dir(game.path().join("Songs"))?;
    let path = game.path().join("collection.db");
    let mut lists = CollectionList {
        version: 20250107,
        collections: (0..49)
            .map(|i| Collection {
                name: Some(format!("List {i}")),
                beatmap_hashes: vec![Some("ab".repeat(16))],
            })
            .collect(),
    };
    lists.collections[48]
        .beatmap_hashes
        .extend([None, Some("cd".repeat(16))]);
    lists.to_file(&path)?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Stable(game.path(), None))?;
    assert_eq!(profile.refresh_collections()?.warnings, 0);
    let all = profile.collections()?;
    assert_eq!(all.len(), 49);
    let last = &all[48];
    let members = || profile.collection_members(&last.id, &last.revision);
    let expected = [[0xab; 16], [0xcd; 16]].concat();
    assert_eq!(members()?, expected);
    lists.collections[48].beatmap_hashes[1] = Some("zz".repeat(16));
    lists.to_file(&path)?;
    assert_eq!(profile.refresh_collections()?.warnings, 1);
    assert_eq!(profile.collections()?.len(), 49);
    assert_eq!(members()?, expected);
    Ok(())
}

#[test]
fn unplayed_tracks_deduplicate_real_audio_and_keep_exact_difficulties() -> Test {
    let home = tempdir()?;
    let install = tempdir()?;
    let songs = tempdir()?;
    let easy = map(songs.path(), "Afterglow", "Easy")?;
    let hard = map(songs.path(), "Afterglow", "Hard")?;
    let other = map(songs.path(), "Morning", "Easy")?;
    let missing = "ff".repeat(16);
    collections(
        install.path(),
        &[&other, &hard.to_uppercase(), &hard, &missing],
    )?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Stable(install.path(), Some(songs.path())))?;
    assert_eq!(profile.refresh_music()?.warnings, 0);
    assert_eq!(profile.play_count()?, 0);
    let all = SongQuery {
        limit: 25,
        ..Default::default()
    };
    let page = profile.songs(&all)?;
    assert_eq!(page.total, 2);
    assert_eq!(page.tracks[0].title, "Afterglow");
    assert_eq!(profile.song_bytes(&easy)?, Some(b"OggSAfterglow".to_vec()));
    assert_eq!(profile.song_bytes(&hard)?, profile.song_bytes(&easy)?);
    assert!(profile.song_bytes("../song.ogg").is_err());
    assert!(profile.song_bytes(&missing)?.is_none());
    assert!(
        profile
            .songs(&SongQuery {
                limit: 101,
                ..Default::default()
            })
            .is_err()
    );
    let results = profile.songs(&SongQuery {
        search: "ÉTÉ  glow".into(),
        limit: 20,
        ..Default::default()
    })?;
    assert_eq!(results.total, 1);
    let names = profile.collections()?;
    assert_eq!(names.len(), 2);
    assert_ne!(names[0].id, names[1].id);
    assert_eq!(names[0].count, 3);
    assert_eq!(names[1].count, 0);
    let keys = profile.collection_members(&names[0].id, &names[0].revision)?;
    let mut expected =
        [&hard, &other, &missing].map(|s| osu_source::revision_md5(s).expect("fixture"));
    expected.sort_unstable();
    assert_eq!(keys, expected.as_flattened());
    let selected = SongQuery {
        collection: names[0].id.clone(),
        limit: 25,
        ..Default::default()
    };
    let tracks = profile.songs(&selected)?;
    assert_eq!(tracks.total, 2);
    assert_eq!(tracks.tracks[0].title, "Morning");
    let shuffled = profile.songs(&SongQuery {
        search: "MORNING été".into(),
        collection: names[0].id.clone(),
        limit: 1,
        seed: 17,
        ..Default::default()
    })?;
    assert_eq!(shuffled.total, 1);
    assert_eq!(shuffled.tracks[0].id, other);
    assert_eq!(shuffled.revision, tracks.revision);
    assert_eq!(profile.refresh_music()?.warnings, 0);
    assert_eq!(profile.songs(&selected)?.revision, tracks.revision);
    assert_eq!(profile.songs(&all)?.revision, page.revision);
    assert!(!profile.calculating());
    assert_eq!(
        profile
            .songs(&SongQuery {
                collection: names[1].id.clone(),
                limit: 5,
                ..Default::default()
            })?
            .total,
        0
    );
    fs::write(install.path().join("collection.db"), b"truncated")?;
    assert_eq!(profile.refresh_collections()?.warnings, 1);
    assert_eq!(
        profile.collection_members(&names[0].id, &names[0].revision)?,
        keys
    );
    collections(install.path(), &[&easy])?;
    assert_eq!(profile.refresh_collections()?.warnings, 0);
    assert!(
        profile
            .collection_members(&names[0].id, &names[0].revision)
            .is_err()
    );
    assert_eq!(profile.songs(&selected)?.total, 1);
    assert_ne!(profile.songs(&selected)?.revision, tracks.revision);
    assert_eq!(profile.songs(&all)?.revision, page.revision);
    assert!(profile.scan(Scan::Incremental)?.errors.is_empty());
    assert_eq!(profile.play_count()?, 0);
    fs::write(songs.path().join("Afterglow.ogg"), b"not a track")?;
    assert!(profile.song_bytes(&easy).is_err());
    fs::remove_file(songs.path().join("Afterglow.ogg"))?;
    assert!(profile.song_bytes(&hard)?.is_none());
    profile.remove(0)?;
    assert!(profile.collections()?.is_empty());
    assert_eq!(profile.songs(&all)?.total, 0);
    assert!(profile.song_bytes(&other)?.is_none());
    Ok(())
}

#[test]
fn shuffled_pages_are_a_reproducible_permutation_and_search_is_literal() -> Test {
    let home = tempdir()?;
    let install = tempdir()?;
    let root = install.path().join("Songs");
    fs::create_dir(&root)?;
    for i in 0..47 {
        map(&root, &format!("Track {i}"), "Normal")?;
    }
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Stable(install.path(), None))?;
    assert_eq!(profile.refresh_music()?.warnings, 0);
    let order = |seed| -> Result<Vec<String>, Box<dyn Error>> {
        let mut ids = Vec::new();
        for offset in (0..47).step_by(7) {
            let page = profile.songs(&SongQuery {
                offset,
                limit: 7,
                seed,
                ..Default::default()
            })?;
            assert_eq!(page.total, 47);
            ids.extend(page.tracks.into_iter().map(|song| song.id));
        }
        Ok(ids)
    };
    let mut a = order(u32::MAX)?;
    let mut b = order(0)?;
    assert_ne!(a, b);
    assert_ne!(order(2)?, order(3)?);
    assert_eq!(a, order(u32::MAX)?);
    a.sort();
    a.dedup();
    b.sort();
    assert_eq!(a, b);
    assert_eq!(a.len(), 47);
    assert_eq!(
        profile
            .songs(&SongQuery {
                search: "%_".into(),
                limit: 20,
                ..Default::default()
            })?
            .total,
        0
    );
    Ok(())
}

#[test]
fn score_scan_reloads_only_changed_membership_for_each_source() -> Test {
    let home = tempdir()?;
    let profile = Profile::open(home.path())?;
    let a = tempdir()?;
    let b = tempdir()?;
    for folder in [a.path(), b.path()] {
        fs::create_dir(folder.join("Songs"))?;
        osu_db::ScoreList {
            version: 20250107,
            beatmaps: Vec::new(),
        }
        .save(folder.join("scores.db"))?;
        collections(folder, &[&"a".repeat(32)])?;
        profile.add(Installation::Stable(folder, None))?;
    }
    assert!(profile.scan(Scan::Incremental)?.errors.is_empty());
    let before = profile.collections()?;
    assert_eq!(before.len(), 4);
    assert_ne!(before[0].id, before[2].id);
    collections(b.path(), &[&"b".repeat(32)])?;
    let report = profile.scan(Scan::Incremental)?;
    assert!(report.errors.is_empty(), "{report:?}");
    let after = profile.collections()?;
    assert_eq!(before[0].revision, after[0].revision);
    assert_eq!(before[2].id, after[2].id);
    assert_ne!(before[2].revision, after[2].revision);
    assert_eq!(
        profile.collection_members(&after[2].id, &after[2].revision)?,
        vec![0xbb; 16]
    );
    fs::write(a.path().join("collection.db"), b"broken")?;
    fs::write(b.path().join("scores.db"), b"broken")?;
    let warnings = profile.scan(Scan::Incremental)?.errors;
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].starts_with("stable folder 1 "));
    assert!(warnings[1].starts_with("stable folder 2 "));
    assert_eq!(profile.collections()?[0].revision, before[0].revision);
    Ok(())
}

#[test]
fn a_music_folder_never_overrides_unsafe_scores() -> Test {
    let sandbox = tempdir()?;
    let install = sandbox.path().join("game");
    let outside = sandbox.path().join("outside");
    fs::create_dir_all(install.join("Songs"))?;
    fs::write(&outside, b"untouched")?;
    fs::hard_link(&outside, install.join("scores.db"))?;
    let home = tempdir()?;
    let profile = Profile::open(home.path())?;
    assert!(profile.add(Installation::Stable(&install, None)).is_err());
    assert!(profile.sources()?.is_empty());
    assert_eq!(fs::read(&outside)?, b"untouched");
    Ok(())
}

#[test]
#[ignore = "opt-in synthetic paging benchmark with 100,000 indexed songs"]
fn measure_large_library_pages() -> Test {
    use std::{hint::black_box, time::Instant};

    let home = tempdir()?;
    let profile = Profile::open(home.path())?;
    // Seed just the projection. No scores, audio, directories or file scans
    // contribute to this measurement of the public native paging API.
    let fixture = rusqlite::Connection::open(profile.database())?;
    fixture.execute_batch(
        "WITH RECURSIVE seq(i) AS (
           SELECT 0 UNION ALL SELECT i+1 FROM seq WHERE i < 99999
         )
         INSERT INTO music_songs
         SELECT printf('%032x',i),printf('%032x',i),printf('Track %d',i),
                printf('Artist%02d',i%100),printf('track %d artist%02d',i,i%100),
                (i*2654435761) & 2147483647
         FROM seq;",
    )?;
    drop(fixture);
    for (search, offset, limit, seed, expected) in [
        ("", 0, 12, 0, 100_000),
        ("artist07", 0, 12, 0, 1_000),
        ("", 0, 1, 713_579, 100_000),
        ("", 50_000, 1, 713_579, 100_000),
    ] {
        let query = SongQuery {
            search: search.into(),
            offset,
            limit,
            seed,
            ..Default::default()
        };
        let control = profile.songs(&query)?;
        assert_eq!(control.total, expected);
        assert_eq!(control.tracks.len(), limit);
        let mut samples = [std::time::Duration::ZERO; 7];
        for elapsed in &mut samples {
            let start = Instant::now();
            let result = black_box(profile.songs(black_box(&query))?);
            *elapsed = start.elapsed();
            assert_eq!(result.total, expected);
            assert_eq!(result.tracks[0].id, control.tracks[0].id);
        }
        samples.sort_unstable();
        eprintln!("{query:?} median {:?}", samples[3]);
    }
    Ok(())
}

#[test]
fn removing_an_installation_revokes_the_next_track_in_an_open_host() -> Test {
    let home = tempdir()?;
    let shared = home.path().join("shared");
    let first = Profile::open_shared(&home.path().join("one"), &shared)?;
    let second = Profile::open_shared(&home.path().join("two"), &shared)?;
    let install = tempdir()?;
    let songs = install.path().join("Songs");
    fs::create_dir(&songs)?;
    let hash = map(&songs, "Last Song", "Hard")?;
    first.add(Installation::Stable(install.path(), None))?;
    second.refresh_music()?;
    assert!(second.song_bytes(&hash)?.is_some());
    first.remove_source(&first.sources()?[0].id())?;
    assert!(second.song_bytes(&hash)?.is_none());
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn upgrading_a_macos_system_alias_preserves_collections_and_identity() -> Test {
    let home = tempdir()?;
    let game = tempfile::tempdir_in("/tmp")?;
    let songs = game.path().join("Songs");
    fs::create_dir(&songs)?;
    let easy = map(&songs, "Afterglow", "Easy")?;
    collections(game.path(), &[&easy])?;
    let legacy = Profile::open(home.path())?;
    legacy.add(Installation::Stable(game.path(), None))?;
    legacy.refresh_music()?;
    let id = legacy.collections()?[0].id.clone();
    let mut old = legacy.sources()?;
    old[0].root = game.path().display().to_string();
    let db = rusqlite::Connection::open(legacy.database())?;
    db.execute(
        "UPDATE metadata SET data=?1 WHERE key='game_sources'",
        [serde_json::to_string(&old)?],
    )?;
    drop((db, legacy));
    let shared = Profile::open_shared(home.path(), &home.path().join("shared"))?;
    assert_eq!(shared.collections()?[0].id, id);
    shared.add(Installation::Stable(&game.path().canonicalize()?, None))?;
    assert_eq!(shared.sources()?.len(), 1);
    Ok(())
}
