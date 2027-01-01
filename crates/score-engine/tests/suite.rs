//! Exercise the same SQLite connections and OS locks as independently installed hosts.
mod common;
use score_engine::{Calculator, Error, FolderRegistry, Installation, Profile, Scan};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tempfile::tempdir;
type Test = Result<(), Box<dyn std::error::Error>>;

fn history(profile: &Profile) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&profile.worker_snapshot()?)?)
}

fn progress(profile: &Profile) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&profile.worker_progress()?)?)
}

fn seed(home: &Path, game: &Path, count: u32) -> Result<PathBuf, Box<dyn std::error::Error>> {
    common::fixture(game, count)?;
    let p = Profile::open(home)?;
    p.add(Installation::Stable(game, None))?;
    assert_eq!(p.scan(Scan::Incremental)?.new_scores, count as usize);
    p.wait_for_calculator()?;
    Ok(p.database().into())
}

#[test]
fn title_readings_expand_existing_indexes_without_changing_sources() -> Test {
    use score_engine::{SongQuery, catalog::Query};
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    common::fixture(&game, 1)?;
    let template = fs::read_to_string(game.join("Songs/Sample/synthetic.osu"))?;
    for (index, supplied) in ["", "夜の歌", "Night song"].iter().enumerate() {
        let dir = game.join("Songs").join(index.to_string());
        fs::create_dir_all(&dir)?;
        let map = template.replace(
            "Title:Shared song",
            &format!(
                "Title:{supplied}\nTitleUnicode:夜の歌\nBeatmapID:{}",
                index + 1
            ),
        );
        fs::write(dir.join("map.osu"), map)?;
        fs::write(dir.join("audio.mp3"), format!("ID3{index}"))?;
    }
    let p = Profile::open(&tmp.path().join("profile"))?;
    p.add(Installation::Stable(&game, None))?;
    p.scan(Scan::Incremental)?;
    p.wait_for_calculator()?;
    // Model a previously saved score with unchanged Latin metadata.
    let db = rusqlite::Connection::open(p.database())?;
    assert_eq!(
        db.execute(
            "UPDATE scores SET data=json_set(data,'$.title',?1,'$.titleRomanized',?1)",
            ["夜の歌"]
        )?,
        1
    );
    let snapshot = history(&p)?;
    assert_eq!(snapshot["titleReadings"]["夜の歌"], "yoru no uta");
    assert_eq!(snapshot["scores"][0]["titleRomanized"], "夜の歌");
    let query = |text: &str| {
        p.songs(&SongQuery {
            search: text.into(),
            offset: 0,
            limit: 1,
            seed: 7,
            ..Default::default()
        })
    };
    let original = query("夜の歌")?;
    assert_eq!(original.total, 3);
    for text in ["yoru NO uta", "Yorunouta fixture", "夜 yoru"] {
        let page = query(text)?;
        assert_eq!(page.total, original.total);
        assert_eq!(page.revision, original.revision);
        assert_eq!(page.tracks[0].id, original.tracks[0].id);
        assert_eq!(page.tracks[0].title, "夜の歌");
        assert_eq!(page.tracks[0].title_reading.as_deref(), Some("yoru no uta"));
        let maps = p.beatmaps(&Query {
            search: text.into(),
            offset: 2,
            limit: 1,
            ..Default::default()
        })?;
        assert_eq!(maps.total, 3);
        assert_eq!(maps.items[0].title_reading.as_deref(), Some("yoru no uta"));
    }
    let supplied = query("Night yoru")?;
    assert_eq!(supplied.total, 1);
    assert_eq!(
        supplied.tracks[0].title_romanized.as_deref(),
        Some("Night song")
    );
    assert_eq!(query("yoru absent")?.total, 0);
    Ok(())
}

#[test]
fn preview_and_adopt_preserve_both_originals_and_live_wal() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("suite");
    let homes = [tmp.path().join("launcher"), tmp.path().join("solo")];
    let first = seed(&homes[0], &tmp.path().join("stable"), 3)?;
    rusqlite::Connection::open(&first)?
        .execute("DELETE FROM metadata WHERE key='catalog_epoch'", [])?;
    let original = fs::read(&first)?;
    let status = Profile::history_status(&shared, &homes)?;
    assert_eq!(status.choices[0].plays, 3);
    assert!(matches!(
        Profile::open_suite(&shared, &homes),
        Err(Error::Choice)
    ));
    assert!(Profile::adopt(&shared, &homes, "unknown").is_err());
    let second = seed(&homes[1], &tmp.path().join("different"), 5)?;
    let live = rusqlite::Connection::open(&second)?;
    let previous = Profile::history_status(&shared, &homes)?.choices.remove(1);
    live.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','rosu')",
        [],
    )?;
    assert!(matches!(
        Profile::adopt(&shared, &homes, &previous.token),
        Err(Error::Choice)
    ));
    let choices = Profile::history_status(&shared, &homes)?.choices;
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[1].plays, 5);
    Profile::adopt(&shared, &homes, &choices[1].token)?;
    assert!(Profile::adopt(&shared, &homes, &choices[0].token).is_err());
    let p = Profile::open_suite(&shared, &homes)?;
    assert_eq!(history(&p)?["calculator"], "rosu");
    assert_eq!(p.play_count()?, 5);
    assert_eq!(fs::read(first)?, original);
    assert!(second.is_file());
    assert!(Profile::history_status(&shared, &homes)?.choices.is_empty());
    Ok(())
}

#[cfg(unix)]
#[test]
fn shared_sqlite_opens_through_system_temp_but_refuses_custom_links() -> Test {
    // /tmp is an OS alias on macOS. SQLite's NOFOLLOW needs /private/tmp.
    let tmp = tempfile::tempdir_in("/tmp")?;
    let shared = tmp.path().join("suite");
    let first = Profile::open_suite(&shared, &[])?;
    assert_eq!(first.database(), first.database().canonicalize()?);
    let game = tmp.path().join("stable");
    common::fixture(&game, 1)?;
    first.add(Installation::Stable(&game, None))?;
    first.scan(Scan::Incremental)?;
    first.wait_for_calculator()?;
    drop(first);
    assert!(Profile::history_status(&shared, &[])?.ready);
    let second = Profile::open_suite(&shared, &[])?;
    assert_eq!(
        history(&second)?["scores"].as_array().map(Vec::len),
        Some(1)
    );
    second.cached_pattern_tags()?;

    let alias = tmp.path().join("user-link");
    std::os::unix::fs::symlink(&shared, &alias)?;
    assert!(matches!(
        Profile::open_suite(&alias, &[]),
        Err(Error::Unmanaged)
    ));
    Ok(())
}

#[test]
fn settings_first_and_newer_schema_are_safe() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("suite");
    let folders = FolderRegistry::open(&shared)?;
    let game = tmp.path().join("stable");
    common::fixture(&game, 3)?;
    folders.add(Installation::Stable(&game, None), true)?;
    assert_eq!(folders.sources()?.len(), 1);
    assert!(!Profile::history_status(&shared, &[])?.ready);
    assert!(!shared.join("score-explorer-v1").exists());
    let p = Profile::open_suite(&shared, &[])?;
    assert_eq!(p.sources()?.len(), 1);
    assert!(matches!(Profile::open(&shared), Err(Error::Unmanaged)));
    let db = p.database().to_owned();
    drop(p);
    let newer = rusqlite::Connection::open(&db)?;
    newer.execute_batch("PRAGMA user_version=999; DROP TABLE score_links;")?;
    drop(newer);
    assert!(matches!(
        Profile::open_suite(&shared, &[]),
        Err(Error::Version)
    ));
    assert!(matches!(
        Profile::history_status(&shared, &[]),
        Err(Error::Version)
    ));
    let db = rusqlite::Connection::open(&db)?;
    assert!(db.prepare("SELECT * FROM score_links").is_err());
    Ok(())
}

#[test]
fn sibling_process() -> Test {
    let Some(root) = std::env::var_os("OSU_TEST_SUITE_ROOT") else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let p = Profile::open_suite(&root, &[])?;
    assert_eq!(
        history(&p)?["scores"]
            .as_array()
            .ok_or("missing history")?
            .len(),
        4
    );
    p.select(Calculator::Rosu)?;
    let lock = fs::File::open(root.join("score-explorer-v1/jobs.lock"))?;
    lock.try_lock()?;
    let pending = serde_json::json!({"sources":p.sources()?,"force":true});
    rusqlite::Connection::open(p.database())?.execute(
        "INSERT OR REPLACE INTO metadata VALUES('pending_import_v1',?1)",
        [pending.to_string()],
    )?;
    fs::write(root.join("ready"), b"1")?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[test]
fn simultaneous_install_orders_and_process_termination() -> Test {
    for first in 0..2 {
        let tmp = tempdir()?;
        let homes = [tmp.path().join("launcher"), tmp.path().join("solo")];
        let game = tmp.path().join("stable");
        let root = tmp.path().join("shared");
        seed(&homes[first], &game, 4)?;
        let choice = Profile::history_status(&root, &homes)?.choices.remove(0);
        assert_eq!(choice.source, first);
        Profile::adopt(&root, &homes, &choice.token)?;
        let p = Profile::open_suite(&root, &homes)?;
        let initial = history(&p)?;
        assert_eq!(initial["calculator"], "lazer");
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--exact", "sibling_process", "--nocapture"])
            .env("OSU_TEST_SUITE_ROOT", &root)
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(20);
        while !root.join("ready").exists() {
            assert!(
                child.try_wait()?.is_none() && Instant::now() < deadline,
                "worker did not start"
            );
            std::thread::sleep(Duration::from_millis(30));
        }
        let second = Profile::open_suite(&root, &homes)?;
        assert_eq!(second.sources()?.len(), 1);
        assert_eq!(
            second
                .songs(&score_engine::SongQuery {
                    limit: 10,
                    ..Default::default()
                })?
                .total,
            1
        );
        assert_eq!(
            history(&second)?["scores"][0]["id"],
            initial["scores"][0]["id"]
        );
        assert_eq!(progress(&p)?["peerBusy"], true);
        assert!(matches!(p.scan(Scan::Automatic), Err(Error::Busy)));
        assert!(matches!(p.scan(Scan::Force), Err(Error::Busy)));
        child.kill()?;
        child.wait()?;
        assert_eq!(progress(&second)?["scan"]["phase"], "interrupted");
        for mode in [Scan::Automatic, Scan::Maintenance] {
            assert!(matches!(second.scan(mode), Err(Error::Busy)));
        }
        assert_eq!(progress(&second)?["scan"]["phase"], "interrupted");
        assert_eq!(progress(&p)?["changed"], true);
        assert_eq!(history(&p)?["calculator"], "rosu");
        assert_eq!(progress(&p)?["changed"], false);
        common::fixture(&game, 6)?;
        assert_eq!(p.scan(Scan::Resume)?.new_scores, 2);
        assert_eq!(progress(&second)?["changed"], true);
        assert_eq!(second.play_count()?, 6);
        assert_eq!(
            history(&second)?["scores"]
                .as_array()
                .ok_or("no scores")?
                .len(),
            6
        );
    }
    Ok(())
}

#[test]
fn broken_links_are_refused_before_publish() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("suite");
    let homes = [tmp.path().join("prior")];
    let file = seed(&homes[0], &tmp.path().join("game"), 2)?;
    rusqlite::Connection::open(&file)?
        .execute("INSERT INTO score_links VALUES('missing','other')", [])?;
    let status = Profile::history_status(&shared, &homes)?;
    assert!(Profile::adopt(&shared, &homes, &status.choices[0].token).is_err());
    assert!(!shared.join("score-explorer-v1").exists());
    assert!(file.exists());
    Ok(())
}

#[test]
fn compact_history_upgrades_old_rows_atomically_and_preserves_absent_maps() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("suite");
    let profile = Profile::open_suite(&shared, &[])?;
    let db = rusqlite::Connection::open(profile.database())?;
    drop(profile);
    db.execute_batch("PRAGMA user_version=1; DROP TABLE beatmap_files;
        CREATE TABLE beatmap_files(path TEXT PRIMARY KEY,root TEXT NOT NULL,stamp TEXT NOT NULL,hash TEXT NOT NULL,data TEXT NOT NULL,present INTEGER NOT NULL);
        CREATE INDEX beatmaps_hash ON beatmap_files(hash,present);
        INSERT INTO beatmap_files VALUES('A','root','stamp','first',json_object('path','A','root','root','hash','first'),1),
        ('B','root','old','second',json_object('path','invalid','root','root','hash','second'),0)")?;
    let version = || db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    assert!(Profile::open_suite(&shared, &[]).is_err());
    assert_eq!(version()?, 1);
    assert_eq!(
        db.execute(
            "UPDATE beatmap_files SET data=json_set(data,'$.path','B') WHERE path='B'",
            []
        )?,
        1
    );
    let upgraded = Profile::open_suite(&shared, &[])?;
    assert_eq!(version()?, 3);
    let rows = db
        .prepare("SELECT path,root,stamp,hash,present FROM beatmap_files ORDER BY rowid")?
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(
        rows,
        vec![
            (
                "A".into(),
                "root".into(),
                "stamp".into(),
                "first".into(),
                true
            ),
            (
                "B".into(),
                "root".into(),
                "old".into(),
                "second".into(),
                false
            )
        ]
    );
    drop(upgraded);
    assert_eq!(Profile::open_suite(&shared, &[])?.play_count()?, 0);
    Ok(())
}

#[test]
fn independent_publishers_keep_distinct_prior_revisions_and_duplicate_equal_rows() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("shared");
    let game = tmp.path().join("game");
    common::fixture(&game, 1)?;
    let map = game.join("Songs/Sample/synthetic.osu");
    let original = fs::read_to_string(&map)?;
    let middle = original.replace("Test difficulty", "Middle");
    let latest = original.replace("Test difficulty", "Latest difficulty");
    fs::write(
        map.with_file_name("steady.osu"),
        original.replace("Test difficulty", "Steady"),
    )?;
    let suite = Profile::open_suite(&shared, &[])?;
    suite.add(Installation::Stable(&game, None))?;
    suite.select(Calculator::Rosu)?;
    assert!(suite.scan(Scan::Incremental)?.errors.is_empty());
    suite.wait_for_calculator()?;

    fs::write(&map, &middle)?;
    let second = Profile::open_shared(&tmp.path().join("second"), &shared)?;
    second.refresh_beatmaps()?;
    fs::write(&map, &latest)?;
    let third = Profile::open_shared(&tmp.path().join("third"), &shared)?;
    third.refresh_beatmaps()?;

    let db = rusqlite::Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    db.execute(
        "ATTACH DATABASE ?1 AS second",
        [second.database().to_str().ok_or("path")?],
    )?;
    db.execute(
        "ATTACH DATABASE ?1 AS third",
        [third.database().to_str().ok_or("path")?],
    )?;
    let revision = |text: &str| format!("{:x}", md5::compute(text));
    let versions: (String, String, String) = db.query_row(
        "SELECT a.hash,b.hash,c.hash FROM main.suite_previous a
         JOIN second.beatmap_files b USING(path) JOIN main.beatmap_files c USING(path)
         WHERE a.hash=?1",
        [revision(&original)],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    assert_eq!(
        versions,
        (revision(&original), revision(&middle), revision(&latest))
    );
    let copies: (i64, i64) = db.query_row(
        "WITH staged AS (
           SELECT path,root,stamp,hash,data,present FROM second.beatmap_files UNION ALL
           SELECT path,root,stamp,hash,data,present FROM third.beatmap_files)
         SELECT count(*),count(p.path) FROM staged LEFT JOIN main.beatmap_files p
         USING(path,root,stamp,hash,data,present)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    // Both copies of Steady plus the latest revision match the publication.
    assert_eq!(copies, (4, 3));
    drop(db);
    drop(suite);
    fs::rename(&game, tmp.path().join("offline"))?;
    let reopened = Profile::open_suite(&shared, &[])?;
    assert_eq!(
        history(&reopened)?["scores"][0]["mapHash"],
        revision(&original)
    );
    Ok(())
}

#[test]
fn pins_survive_peer_changes_and_recover_from_separate_restores() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("shared");
    let game = tmp.path().join("game");
    common::fixture(&game, 1)?;
    let map = game.join("Songs/Sample/synthetic.osu");
    let catalog = shared.join("beatmaps-v1.sqlite");
    let earlier = tmp.path().join("earlier.sqlite");
    let p = Profile::open_suite(&shared, &[])?;
    p.add(Installation::Stable(&game, None))?;
    p.select(Calculator::Rosu)?;
    assert!(p.scan(Scan::Incremental)?.errors.is_empty());
    p.wait_for_calculator()?;
    let db = rusqlite::Connection::open(p.database())?;
    let count = |db: &rusqlite::Connection| {
        db.query_row("SELECT count(*) FROM beatmap_files", [], |r| {
            r.get::<_, i64>(0)
        })
    };
    assert_eq!(count(&db)?, 0);
    db.execute_batch("DELETE FROM score_artwork; UPDATE scores SET artwork=NULL")?;
    let id: String = db.query_row("SELECT id FROM scores", [], |r| r.get(0))?;
    drop(db);
    assert!(p.artwork(&id)?.is_some());
    let peer = rusqlite::Connection::open(&catalog)?;
    peer.execute("VACUUM INTO ?1", [earlier.to_str().ok_or("path")?])?;
    peer.execute_batch("UPDATE beatmap_files SET stamp='different'; DELETE FROM beatmap_files;")?;
    assert!(p.artwork(&id)?.is_some());
    assert_eq!(
        peer.query_row("SELECT count(*) FROM suite_previous", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    drop(peer);
    let extra = map.with_file_name("more.osu");
    fs::write(
        &extra,
        fs::read_to_string(&map)?.replace("Test difficulty", "More"),
    )?;
    p.refresh_beatmaps()?;
    p.refresh_beatmaps()?;
    assert_eq!(count(&rusqlite::Connection::open(&catalog)?)?, 2);
    drop(p);
    fs::copy(earlier, &catalog)?;
    let restored = Profile::open_suite(&shared, &[])?;
    assert_eq!(restored.play_count()?, 1);
    assert!(restored.artwork(&id)?.is_none());
    restored.refresh_beatmaps()?;
    assert_eq!(count(&rusqlite::Connection::open(&catalog)?)?, 2);
    assert!(restored.artwork(&id)?.is_some());
    fs::remove_file(extra)?;
    restored.refresh_beatmaps()?;
    assert_eq!(count(&rusqlite::Connection::open(&catalog)?)?, 1);
    let private = rusqlite::Connection::open(restored.database())?;
    assert_eq!(
        private.query_row(
            "SELECT count(*) FROM beatmap_files WHERE present=0",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        1
    );
    drop(private);
    drop(restored);
    fs::remove_file(&catalog)?;
    let recovered = Profile::open_suite(&shared, &[])?;
    assert_eq!(recovered.play_count()?, 1);
    recovered.refresh_beatmaps()?;
    assert!(recovered.artwork(&id)?.is_some());
    drop(recovered);
    fs::remove_file(map)?;
    fs::remove_file(catalog)?;
    let empty = Profile::open_suite(&shared, &[])?;
    empty.refresh_beatmaps()?;
    assert_eq!(
        empty
            .songs(&score_engine::SongQuery {
                limit: 10,
                ..Default::default()
            })?
            .total,
        0
    );
    assert_eq!(empty.play_count()?, 1);
    Ok(())
}

#[test]
fn interrupted_pin_cleanup_keeps_local_rows_and_retries_on_open() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("shared");
    let game = tmp.path().join("game");
    common::fixture(&game, 1)?;
    let p = Profile::open_suite(&shared, &[])?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    let path = p.database().to_path_buf();
    drop(p);
    let db = rusqlite::Connection::open(path)?;
    db.execute(
        "ATTACH DATABASE ?1 AS published",
        [shared.join("beatmaps-v1.sqlite").to_str().ok_or("path")?],
    )?;
    db.execute_batch("PRAGMA main.user_version=2;
        DELETE FROM main.metadata WHERE key='suite_base';
        INSERT INTO main.beatmap_files(stamp,data,present) SELECT stamp,data,present FROM published.beatmap_files;
        CREATE TRIGGER interrupt BEFORE DELETE ON main.beatmap_files BEGIN SELECT RAISE(ABORT,'interrupted'); END;")?;
    assert!(matches!(
        Profile::shared_worker_snapshot(&shared),
        Err(score_engine::Error::Version)
    ));
    assert_eq!(
        db.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i64>(0))?,
        2
    );
    assert!(Profile::open_suite(&shared, &[]).is_err());
    let rows = || {
        db.query_row("SELECT count(*) FROM main.beatmap_files", [], |r| {
            r.get::<_, i64>(0)
        })
    };
    assert_eq!(rows()?, 1);
    db.execute_batch("DROP TRIGGER interrupt")?;
    let recovered = Profile::open_suite(&shared, &[])?;
    assert_eq!(rows()?, 0);
    recovered.refresh_beatmaps()?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM published.beatmap_files", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    Ok(())
}
