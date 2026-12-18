use super::*;
use crate::Installation;
use rusqlite::{Connection, params};
use std::{fs, path::Path};
use tempfile::tempdir;

type Test = Result<(), Box<dyn std::error::Error>>;

fn score(db: &Connection, id: &str, hash: &str, mode: u8, client: &str) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO scores(id,data) VALUES(?1,json_object('mapHash',?2,'mode',?3,'source',?4))",
        params![id, hash, mode, client],
    )?;
    Ok(())
}

#[test]
fn bundled_names_and_hashes_are_canonical_and_sorted() {
    let mut last = "";
    for line in include_str!("../community.tsv").lines() {
        let (hash, tags) = line.split_once('\t').unwrap();
        assert!(hash > last && hash == hash.to_ascii_lowercase());
        assert!(osu_source::revision_md5(hash).is_some());
        assert!(!tags.is_empty() && tags.len() <= 2048);
        assert!(tags.split(',').is_sorted_by(|a, b| a < b));
        assert!(
            tags.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" /+,-".contains(&b))
        );
        last = hash;
    }
    assert!(!last.is_empty());
}

#[test]
fn scores_use_exact_verified_revisions_and_do_not_leak_history_to_the_catalog() -> Test {
    let home = tempdir()?;
    let profile = Profile::open(home.path())?;
    let db = Connection::open(profile.database())?;
    let sha = "a".repeat(64);
    let hash = "000282d3c6b6ef1d740b418540e98b78";
    db.execute(
        "INSERT INTO verified_revisions VALUES(?1,?2)",
        params![sha, hash],
    )?;
    score(&db, "canonical", &sha.to_ascii_uppercase(), 0, "lazer")?;
    score(&db, "converted", hash, 2, "stable")?;
    score(
        &db,
        "other",
        "00079298906a0d14f1c352d33f888985",
        3,
        "stable",
    )?;
    score(&db, "unsupported", &"b".repeat(32), 4, "stable")?;
    score(&db, "unverified", &"b".repeat(64), 0, "lazer")?;
    score(&db, "same SHA", &"B".repeat(64), 1, "lazer")?;
    score(&db, "invalid SHA", &"g".repeat(64), 0, "lazer")?;
    score(
        &db,
        "invalid suffix",
        &format!("{}\0extra", "d".repeat(64)),
        0,
        "lazer",
    )?;
    score(&db, "stable SHA", &"c".repeat(64), 0, "stable")?;
    score(&db, "malformed", &"h".repeat(32), 0, "stable")?;
    score(&db, "alias", &"c".repeat(32), 0, "lazer")?;
    db.execute("INSERT INTO score_links VALUES('alias','canonical')", [])?;
    let result = profile.cached_pattern_tags()?;
    assert_eq!((result.total, result.missing), (3, 2));
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].revision, hash);
    assert_eq!(result.items[0].mode, 0);
    assert_eq!(result.items[0].source, PatternSource::Community);
    assert_eq!(
        result.items[0].tags,
        ["streams/cutstreams", "tech/aim control"]
    );
    let catalog = super::super::checked_path(profile.catalog_home()?)?;
    assert!(!catalog.exists());
    let mut progress = (0, 0);
    let tags = profile.pattern_tags(|done, total| {
        progress = (done, total);
        false
    })?;
    assert_eq!(progress, (3, 3));
    assert_eq!((tags.total, tags.missing), (3, 2));
    assert_eq!(tags.items, result.items);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name LIKE 'pattern_%'",
            [],
            |r| r.get::<_, u32>(0)
        )?,
        0
    );
    let catalog = Connection::open(catalog)?;
    let invalid: u32 = catalog.query_row(
        "SELECT count(*) FROM (
             SELECT hash FROM pattern_community UNION ALL SELECT hash FROM pattern_estimates
         ) WHERE length(hash)<>32",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(invalid, 0);
    assert_eq!(
        catalog.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='scores'",
            [],
            |r| r.get::<_, u32>(0)
        )?,
        0
    );
    Ok(())
}

fn online(root: &Path, hash: &str) -> Test {
    fs::create_dir_all(root)?;
    fs::write(root.join("client.realm"), b"test")?;
    let db = Connection::open(root.join("online.db"))?;
    db.execute_batch(
        "CREATE TABLE schema_version(number INTEGER);
         INSERT INTO schema_version VALUES(3);
         CREATE TABLE tags(id INTEGER PRIMARY KEY,name TEXT);
         INSERT INTO tags VALUES (2,'skillset/streams'),(3,'music/jazz'),(4,'skillset/unknown'),
             (5,'style/N+1'),(75,'style/chordjack');
         CREATE TABLE osu_beatmaps(beatmap_id INTEGER PRIMARY KEY, checksum TEXT,
             beatmapset_id INTEGER, approved INTEGER, last_update TEXT);
         CREATE TABLE beatmap_tags(beatmap_id INTEGER,tag_id INTEGER);
         INSERT INTO beatmap_tags VALUES (1,2),(1,3),(1,4),(1,5),(1,75),(2,2),(1,2);",
    )?;
    db.execute(
        "INSERT INTO osu_beatmaps VALUES(1,?1,10,1,'2026-12-15 10:00:00+00:00'),
            (2,?2,10,0,'2026-12-14 00:00:00+00:00')",
        params![hash.to_ascii_uppercase(), "b".repeat(32)],
    )?;
    Ok(())
}

#[test]
fn removed_gameplay_tags_restore_estimates_offline_and_reject_older_snapshots() -> Test {
    let dir = tempdir()?;
    let game = dir.path().join("lazer");
    let hash = "000282d3c6b6ef1d740b418540e98b78";
    online(&game, hash)?;
    let path = game.join("online.db");
    let profile = Profile::open(dir.path())?;
    profile.add(Installation::Lazer(&game))?;
    score(
        &Connection::open(profile.database())?,
        "one",
        hash,
        0,
        "stable",
    )?;
    let cache = profile.catalog_connection()?;
    cache::initialize(&cache)?;
    cache.execute(
        "INSERT INTO pattern_estimates VALUES(?1,?2,0,'skillset/jumps')",
        params![hash, osu_patterns::VERSION],
    )?;
    let original = profile.pattern_tags(|_, _| false)?;
    assert_eq!(original.items[0].source, PatternSource::Community);
    Connection::open(&path)?.execute_batch(
        "UPDATE osu_beatmaps SET last_update='2026-12-16 00:00:00+00:00';
         DELETE FROM beatmap_tags;
         UPDATE osu_beatmaps SET checksum='aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' WHERE beatmap_id=1;",
    )?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, original.items);
    Connection::open(&path)?.execute(
        "UPDATE osu_beatmaps SET checksum=?1 WHERE beatmap_id=1",
        [hash],
    )?;
    Connection::open(&path)?.execute_batch("INSERT INTO beatmap_tags VALUES(1,999);")?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, original.items);
    Connection::open(&path)?.execute_batch("INSERT INTO tags VALUES(999,'malformed');")?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, original.items);
    Connection::open(&path)?
        .execute_batch("DELETE FROM beatmap_tags; INSERT INTO beatmap_tags VALUES(1,3);")?;
    let removed = profile.pattern_tags(|_, _| false)?;
    assert_eq!(removed.community_version, "2026-12-16");
    assert_eq!(removed.reused, 1);
    assert_eq!(removed.items[0].source, PatternSource::Estimated);
    assert_eq!(removed.items[0].tags, ["skillset/jumps"]);
    Connection::open(&path)?.execute_batch(
        "UPDATE osu_beatmaps SET last_update='2026-12-15 00:00:00+00:00';
         INSERT INTO beatmap_tags VALUES(1,2);",
    )?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, removed.items);
    fs::remove_file(&path)?;
    assert_eq!(profile.cached_pattern_tags()?.items, removed.items);
    cache.execute("DELETE FROM pattern_estimates", [])?;
    let missing = profile.cached_pattern_tags()?;
    assert_eq!((missing.missing, missing.items.len()), (1, 0));
    Ok(())
}

#[test]
fn newer_closed_snapshots_win_without_downgrades_sidecars_or_mixed_estimates() -> Test {
    let dir = tempdir()?;
    let game = dir.path().join("lazer #1 %");
    let hash = "000282d3c6b6ef1d740b418540e98b78";
    online(&game, hash)?;
    let path = game.join("online.db");
    let profile = Profile::open(dir.path())?;
    profile.add(Installation::Lazer(&game))?;
    let db = Connection::open(profile.database())?;
    score(&db, "first", hash, 0, "stable")?;
    score(&db, "unranked", &"b".repeat(32), 0, "stable")?;
    let cache = profile.catalog_connection()?;
    cache::initialize(&cache)?;
    cache.execute(
        "INSERT INTO pattern_estimates VALUES(?1,?2,0,'skillset/jumps')",
        params![hash, osu_patterns::VERSION],
    )?;
    let bundled = profile.cached_pattern_tags()?.items;
    fs::hard_link(&path, game.join("linked"))?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, bundled);
    fs::remove_file(game.join("linked"))?;
    fs::write(game.join("online.db-wal"), b"active")?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, bundled);
    fs::remove_file(game.join("online.db-wal"))?;
    let before = fs::read(&path)?;
    let result = profile.pattern_tags(|_, _| false)?;
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].source, PatternSource::Community);
    assert_eq!(result.community_version, "2026-12-15");
    assert_eq!(
        result.items[0].tags,
        ["skillset/streams", "style/chordjack"]
    );
    assert_eq!(fs::read(&path)?, before);
    assert_eq!(fs::read_dir(&game)?.count(), 2);
    for replacement in [
        "UPDATE osu_beatmaps SET last_update='2026-12-13 00:00:00+00:00'",
        "UPDATE osu_beatmaps SET last_update='2100-01-01 00:00:00+00:00'",
        "UPDATE schema_version SET number=999; UPDATE osu_beatmaps SET last_update='2026-12-16 00:00:00+00:00'",
    ] {
        Connection::open(&path)?.execute_batch(&format!(
            "DELETE FROM beatmap_tags WHERE tag_id=75; {replacement}"
        ))?;
        assert_eq!(profile.pattern_tags(|_, _| false)?.items, result.items);
    }
    fs::write(&path, b"truncated")?;
    assert_eq!(profile.pattern_tags(|_, _| false)?.items, result.items);
    profile.remove(0)?;
    assert_eq!(profile.cached_pattern_tags()?.items, result.items);
    Ok(())
}

fn map(mode: u8, id: usize) -> String {
    format!(
        "osu file format v14\n[General]\nMode:{mode}\n[Metadata]\nTitle:Song {id}\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n36,180,1000,1,0,0:0:0:0:\n"
    )
}

#[test]
fn nonstandard_community_requires_a_verified_native_mode_and_converts_are_excluded() -> Test {
    let dir = tempdir()?;
    let stable = dir.path().join("stable");
    let songs = stable.join("Songs");
    fs::create_dir_all(&songs)?;
    let profile = Profile::open(dir.path())?;
    profile.add(Installation::Stable(&stable, None))?;
    let history = Connection::open(profile.database())?;
    let cache = profile.catalog_connection()?;
    cache::initialize(&cache)?;
    for (id, mode) in [0, 1, 2, 3, 0].into_iter().enumerate() {
        let file = map(mode, id);
        let hash = format!("{:x}", md5::compute(&file));
        fs::write(songs.join(format!("{id}.osu")), file)?;
        score(
            &history,
            &id.to_string(),
            &hash,
            if id == 4 { 2 } else { mode },
            "stable",
        )?;
        cache.execute(
            "INSERT INTO pattern_community VALUES(?1,?2,NULL,'skillset/jumps')",
            params![hash, community::UPDATED + 1],
        )?;
    }
    profile.refresh_beatmaps()?;
    assert_eq!(profile.cached_pattern_tags()?.items.len(), 1);
    let result = profile.pattern_tags(|_, _| false)?;
    assert_eq!((result.total, result.converted, result.missing), (5, 1, 0));
    let mut modes: Vec<_> = result.items.iter().map(|v| v.mode).collect();
    modes.sort_unstable();
    assert_eq!(modes, [0, 1, 2, 3]);
    fs::remove_dir_all(songs)?;
    assert_eq!(profile.cached_pattern_tags()?.items, result.items);
    Ok(())
}

#[test]
fn taiko_estimates_reopen_offline_and_community_supersedes_the_entire_set() -> Test {
    use std::fmt::Write;

    let root = tempdir()?;
    let stable = root.path().join("stable");
    let songs = stable.join("Songs");
    fs::create_dir_all(&songs)?;
    let mut file = map(1, 9);
    for i in 1..81 {
        writeln!(file, "36,180,{},1,0,0:0:0:0:", 1000 + i * 125)?;
    }
    let hash = format!("{:x}", md5::compute(&file));
    let path = songs.join("drums.osu");
    fs::write(&path, &file)?;
    let profile = Profile::open(root.path())?;
    profile.add(Installation::Stable(&stable, None))?;
    let db = Connection::open(profile.database())?;
    score(&db, "one", &hash, 1, "stable")?;
    score(&db, "two", &hash, 1, "lazer")?;
    profile.refresh_beatmaps()?;
    let result = profile.pattern_tags(|_, _| false)?;
    assert_eq!((result.items.len(), result.total, result.reused), (1, 1, 0));
    let item = &result.items[0];
    assert_eq!((item.source, item.mode), (PatternSource::Estimated, 1));
    assert!(item.tags.iter().any(|name| name == "style/mono-heavy"));
    fs::remove_file(&path)?;
    let reopened = profile.cached_pattern_tags()?;
    assert_eq!(reopened.items, result.items);
    assert_eq!(reopened.reused, 1);
    let lazer = root.path().join("lazer");
    online(&lazer, &hash)?;
    profile.add(Installation::Lazer(&lazer))?;
    let promoted = profile.pattern_tags(|_, _| false)?;
    assert_eq!(promoted.items[0].source, PatternSource::Community);
    assert_eq!(
        promoted.items[0].tags,
        ["skillset/streams", "style/chordjack"]
    );
    assert_eq!(profile.cached_pattern_tags()?.items, promoted.items);
    // A map with no remaining tag rows can be analyzed in the same pass as
    // its removal. Changing the model must not restore stale community tags.
    profile
        .catalog_connection()?
        .execute("DELETE FROM pattern_estimates", [])?;
    fs::write(&path, file)?;
    Connection::open(lazer.join("online.db"))?.execute_batch(
        "UPDATE osu_beatmaps SET last_update='2026-12-16 00:00:00+00:00';
         DELETE FROM beatmap_tags;",
    )?;
    let analyzed = profile.pattern_tags(|_, _| false)?;
    assert_eq!(analyzed.items, result.items);
    assert_eq!(analyzed.reused, 0);
    fs::remove_file(lazer.join("online.db"))?;
    assert_eq!(profile.cached_pattern_tags()?.items, result.items);
    Ok(())
}

#[test]
fn published_misses_retry_the_private_index_only_under_its_own_grants() -> Test {
    let root = tempdir()?;
    let shared = root.path().join("shared");
    let stable = root.path().join("stable");
    let songs = stable.join("Songs");
    let recovered = root.path().join("recovered");
    fs::create_dir_all(&songs)?;
    fs::create_dir(&recovered)?;
    let bytes = map(2, 4);
    let hash = format!("{:x}", md5::compute(&bytes));
    fs::write(recovered.join("map.osu"), bytes)?;
    let host = Profile::open_shared(&root.path().join("host"), &shared)?;
    let peer = Profile::open_shared(&root.path().join("peer"), &shared)?;
    host.add(Installation::Stable(&stable, None))?;
    let db = Connection::open(host.database())?;
    db.execute(
        "INSERT INTO metadata VALUES('download_songs',?1)",
        [recovered.to_str().ok_or("path")?],
    )?;
    score(&db, "catch", &hash, 2, "stable")?;
    host.refresh_beatmaps()?;
    score(
        &Connection::open(peer.database())?,
        "also",
        &hash,
        2,
        "stable",
    )?;
    assert!(host.beatmap_bytes(&hash)?.is_none());
    assert_eq!(peer.pattern_tags(|_, _| false)?.missing, 1);
    assert_eq!(host.pattern_tags(|_, _| false)?.abstained, 1);
    assert!(peer.beatmap_bytes(&hash)?.is_none());
    assert_eq!(peer.cached_pattern_tags()?.reused, 1);
    Ok(())
}

#[test]
fn changed_files_and_revoked_grants_cannot_seed_a_prediction() -> Test {
    let root = tempdir()?;
    let suite = root.path().join("suite");
    let stable = root.path().join("stable");
    let songs = stable.join("Songs");
    fs::create_dir_all(&songs)?;
    let file = map(3, 4);
    let hash = format!("{:x}", md5::compute(&file));
    let path = songs.join("map.osu");
    fs::write(&path, &file)?;
    let host = Profile::open_suite(&suite, &[])?;
    let peer = Profile::open_suite(&suite, &[])?;
    host.add(Installation::Stable(&stable, None))?;
    let history = Connection::open(host.database())?;
    score(&history, "native", &hash, 3, "stable")?;
    host.refresh_beatmaps()?;
    fs::write(&path, map(0, 4))?;
    assert_eq!(peer.pattern_tags(|_, _| false)?.missing, 1);
    fs::write(&path, &file)?;
    host.remove(0)?;
    assert_eq!(peer.pattern_tags(|_, _| false)?.missing, 1);
    host.add(Installation::Stable(&stable, None))?;
    assert_eq!(peer.pattern_tags(|_, _| false)?.abstained, 1);
    fs::remove_file(&path)?;
    host.refresh_beatmaps()?;
    let result = host.pattern_tags(|_, _| false)?;
    assert_eq!((result.reused, result.abstained), (1, 1));
    let cache = host.catalog_connection()?;
    cache.execute("UPDATE pattern_estimates SET version='prior'", [])?;
    assert_eq!(peer.cached_pattern_tags()?.missing, 1);
    cache.execute(
        "UPDATE pattern_estimates SET version=?1,tags='invalid'",
        [osu_patterns::VERSION],
    )?;
    assert_eq!(peer.cached_pattern_tags()?.missing, 1);
    Ok(())
}

#[test]
fn cancellation_keeps_only_complete_batches_for_other_hosts_without_blocking_readers() -> Test {
    let root = tempdir()?;
    let suite = root.path().join("suite");
    let stable = root.path().join("stable");
    let songs = stable.join("Songs");
    fs::create_dir_all(&songs)?;
    let host = Profile::open_suite(&suite, &[])?;
    let peer = Profile::open_suite(&suite, &[])?;
    host.add(Installation::Stable(&stable, None))?;
    let history = Connection::open(host.database())?;
    for id in 0..40 {
        let file = map(0, id);
        let hash = format!("{:x}", md5::compute(&file));
        fs::write(songs.join(format!("{id}.osu")), file)?;
        score(&history, &id.to_string(), &hash, 0, "stable")?;
    }
    host.refresh_beatmaps()?;
    let stopped = host.pattern_tags(|done, total| {
        if done == 0 {
            return false;
        }
        assert!(done < total);
        assert_eq!(peer.play_count().unwrap(), 40);
        assert_eq!(peer.cached_pattern_tags().unwrap().reused, done as u32);
        assert!(matches!(peer.pattern_tags(|_, _| false), Err(Error::Busy)));
        true
    })?;
    assert!(stopped.cancelled && stopped.items.is_empty());
    let resumed = peer.pattern_tags(|_, _| false)?;
    assert!(resumed.reused > 0 && resumed.reused < resumed.total);
    assert_eq!(resumed.abstained, 40);
    Ok(())
}
