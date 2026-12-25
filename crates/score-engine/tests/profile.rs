//! Profile ownership, transaction and standalone-reader compatibility.
mod common;
use score_engine::{Calculator, Control, Error, Installation, Profile, Scan, Service};
use serde_json::Value;
use std::{error::Error as StdError, fs, process::Command};
use tempfile::tempdir;
type Test = Result<(), Box<dyn StdError>>;

#[test]
fn renamed_stable_database_is_a_one_time_read_only_grant() -> Test {
    let dir = tempdir()?;
    let home = tempdir()?;
    common::fixture(dir.path(), 4)?;
    let selected = dir.path().join("Shared plays - copy.backup");
    fs::rename(dir.path().join("scores.db"), &selected)?;
    // A sibling with the conventional name is never a fallback.
    fs::write(dir.path().join("scores.db"), b"unrelated")?;
    let original = fs::read(&selected)?;
    let profile = Profile::open(home.path())?;
    profile.select(Calculator::Rosu)?;
    let report = profile.import_score_file(&selected)?;
    assert_eq!(report.new_scores, 4);
    assert_eq!(profile.play_count()?, 4);
    assert!(profile.sources()?.is_empty());
    assert_eq!(profile.import_score_file(&selected)?.unchanged, 4);
    assert!(
        profile
            .import_score_file(&dir.path().join("scores.db"))
            .is_err()
    );
    assert_eq!(fs::read(&selected)?, original);
    assert_eq!(profile.play_count()?, 4);
    assert!(profile.sources()?.is_empty());
    Ok(())
}

#[test]
fn warm_checks_defer_inventory_and_save_a_path_free_summary() -> Test {
    let game = tempdir()?;
    let home = tempdir()?;
    common::fixture(game.path(), 4)?;
    let profile = Profile::open(home.path())?;
    profile.select(Calculator::Rosu)?;
    profile.add(Installation::Stable(game.path(), None))?;
    assert_eq!(profile.scan(Scan::Automatic)?.new_scores, 4);
    let map = game.path().join("Songs/Sample/synthetic.osu");
    let saved = fs::read(&map)?;
    fs::remove_file(&map)?;
    assert!(profile.scan(Scan::Incremental)?.skipped);
    assert!(profile.scan(Scan::Automatic)?.skipped);
    let maintenance = profile.scan(Scan::Maintenance)?;
    assert!(!maintenance.skipped);
    let after: Value = serde_json::from_slice(&profile.snapshot()?)?;
    assert!(
        after["scores"][0]["status"]
            .as_str()
            .is_some_and(|s| s.contains("missing"))
    );
    fs::write(&map, saved)?;
    assert!(!profile.scan(Scan::Maintenance)?.skipped);
    common::fixture(game.path(), 7)?;
    let delta = profile.scan(Scan::Automatic)?;
    assert_eq!(
        (delta.new_scores, delta.unchanged, delta.calculated),
        (3, 4, 3)
    );
    drop(profile);
    let reopened = Profile::open(home.path())?;
    let progress: Value = serde_json::from_slice(&reopened.worker_progress()?)?;
    assert_eq!(progress["lastScan"]["newScores"], 3);
    assert_eq!(progress["lastScan"]["unchanged"], 4);
    assert_eq!(progress["lastScan"]["errors"], 0);
    assert_eq!(progress["lastScan"]["elapsedMs"], delta.elapsed_ms as u64);
    assert!(!progress["lastScan"].to_string().contains("Sample"));
    Ok(())
}

#[test]
fn coordinated_import_survives_reopen_and_is_readable_by_both_hosts() -> Test {
    let game = tempdir()?;
    let home = tempdir()?;
    common::fixture(game.path(), 4)?;
    let scores = game.path().join("scores.db");
    let original = fs::read(&scores)?;
    let session = Profile::open(home.path())?;
    assert!(matches!(Profile::open(home.path()), Err(Error::Locked)));
    session.add(Installation::Stable(game.path(), None))?;
    session.add(Installation::Stable(game.path(), None))?;
    assert_eq!(session.sources()?.len(), 1);
    let report = session.scan(Scan::Incremental)?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.new_scores, 4);
    session.wait_for_calculator()?;
    assert_eq!(session.play_count()?, 4);
    let data: Value = serde_json::from_slice(&session.snapshot()?)?;
    assert_eq!(data["calculator"], "lazer");
    let row = &data["scores"][0];
    let id = row["id"].as_str().ok_or("no id")?;
    assert_eq!(row["title"], "Shared song");
    assert!(row["pp"].is_number(), "{row}");
    assert!(session.artwork(id)?.is_some());
    let audio: Value = serde_json::from_slice(&session.request(Service::Track(id))?)?;
    assert!(
        audio["path"]
            .as_str()
            .is_some_and(|p| p.ends_with("audio.mp3"))
    );
    assert!(session.request(Service::OpenExport(&scores, None)).is_err());
    assert!(session.scan(Scan::Incremental)?.skipped);
    session.wait_for_calculator()?;
    assert_eq!(original, fs::read(&scores)?);
    session.select(Calculator::Rosu)?;
    let data: Value = serde_json::from_slice(&session.snapshot()?)?;
    assert_eq!(data["calculator"], "rosu");
    assert!(data["scores"][0]["pp"].is_number());
    assert!(session.control_calculator(Control::Resume).is_err());
    let db = session.database().to_owned();
    drop(session);
    let rows = score_cache::read(&db)?;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].calculator, Calculator::Rosu);
    let session = Profile::open(home.path())?;
    session.select(Calculator::Lazer)?;
    session.wait_for_calculator()?;
    session.compact()?;
    drop(session);
    let rows = score_cache::read(&db)?;
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter()
            .all(|r| r.calculator == Calculator::Lazer && r.pp.is_some())
    );
    Ok(())
}

#[test]
fn partial_failure_and_bad_replacement_keep_last_good_plays() -> Test {
    let game = tempdir()?;
    let other = tempdir()?;
    let home = tempdir()?;
    common::fixture(game.path(), 3)?;
    fs::write(other.path().join("scores.db"), b"bad source")?;
    let session = Profile::open(home.path())?;
    session.add(Installation::Stable(other.path(), None))?;
    session.add(Installation::Stable(game.path(), None))?;
    let report = session.scan(Scan::Incremental)?;
    assert_eq!(report.completed, 1);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(session.play_count()?, 3);
    session.remove(0)?;
    fs::write(game.path().join("scores.db"), b"truncated")?;
    assert_eq!(session.scan(Scan::Force)?.errors.len(), 1);
    assert_eq!(session.play_count()?, 3);
    common::fixture(game.path(), 4)?;
    let update = session.scan(Scan::Incremental)?;
    assert_eq!(update.new_scores, 1);
    assert_eq!(session.play_count()?, 4);
    assert!(session.scan(Scan::Resume).is_err());
    Ok(())
}

#[test]
fn alias_failure_rolls_back_records_and_stamps_in_same_transaction() -> Test {
    let game = tempdir()?;
    let home = tempdir()?;
    common::fixture(game.path(), 2)?;
    let session = Profile::open(home.path())?;
    session.add(Installation::Stable(game.path(), None))?;
    session.select(Calculator::Rosu)?;
    let c = rusqlite::Connection::open(session.database())?;
    c.execute_batch("INSERT INTO score_links VALUES('canary','keep');
        CREATE TRIGGER fail_links BEFORE DELETE ON score_links BEGIN SELECT RAISE(ABORT,'fixture rollback'); END;")?;
    let report = session.scan(Scan::Incremental)?;
    assert!(report.errors.iter().any(|e| e.contains("fixture rollback")));
    assert_eq!(session.play_count()?, 0);
    c.execute_batch("DROP TRIGGER fail_links")?;
    let retry = session.scan(Scan::Incremental)?;
    assert_eq!(retry.new_scores, 2);
    assert!(!retry.skipped);
    Ok(())
}

#[test]
fn never_adopts_an_external_database_or_linked_profile() -> Test {
    let home = tempdir()?;
    let root = home.path().join("score-explorer-v1");
    fs::create_dir(&root)?;
    let db = root.join("library.sqlite");
    fs::write(&db, b"standalone")?;
    assert!(matches!(Profile::open(home.path()), Err(Error::Unmanaged)));
    assert_eq!(fs::read(&db)?, b"standalone");
    let other = tempdir()?;
    let session = Profile::open(other.path())?;
    let private = session.database().to_owned();
    drop(session);
    fs::hard_link(&private, other.path().join("another.sqlite"))?;
    assert!(matches!(Profile::open(other.path()), Err(Error::Unmanaged)));
    Ok(())
}

#[test]
fn cli_exits_with_a_checkpointed_library_and_signals_bad_rescans() -> Test {
    let game = tempdir()?;
    let home = tempdir()?;
    common::fixture(game.path(), 2)?;
    let cmd = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_score-library"));
        c.arg(home.path());
        c
    };
    assert!(
        cmd()
            .args(["add", "stable"])
            .arg(game.path())
            .output()?
            .status
            .success()
    );
    let db = home.path().join("score-explorer-v1/library.sqlite");
    for action in ["scan", "scan", "status"] {
        let response = cmd().arg(action).output()?;
        assert!(response.status.success(), "{response:?}");
        assert_eq!(score_cache::read(&db)?.len(), 2);
    }
    fs::write(game.path().join("scores.db"), b"bad")?;
    assert!(!cmd().arg("scan").output()?.status.success());
    assert_eq!(score_cache::read(&db)?.len(), 2);
    Ok(())
}
