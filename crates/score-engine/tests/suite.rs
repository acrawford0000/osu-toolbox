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
        assert!(matches!(p.scan(Scan::Force), Err(Error::Busy)));
        child.kill()?;
        child.wait()?;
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
    assert_eq!(version()?, 2);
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
