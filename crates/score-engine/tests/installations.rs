//! All folders and registrations in these tests are fictional.
mod common;
use score_engine::{Error, FolderError, Installation, Profile, Scan, discover};
use std::{fs, path::Path};
use tempfile::tempdir;
type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(windows)]
fn alias(real: &Path, link: &Path) -> Test {
    // Use the Windows junction operation (works without developer mode).
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(real)
        .output()?
        .status;
    assert!(status.success());
    Ok(())
}
#[cfg(unix)]
fn alias(real: &Path, link: &Path) -> Test {
    std::os::unix::fs::symlink(real, link)?;
    Ok(())
}

#[test]
fn explicit_root_alias_is_pinned_and_nested_links_are_rejected() -> Test {
    let dir = tempdir()?;
    let game = dir.path().join("Moved osu! 雪");
    let link = dir.path().join("osu");
    let next = dir.path().join("different");
    fs::create_dir(&game)?;
    fs::create_dir(&next)?;
    fs::write(game.join("client.realm"), b"first")?;
    alias(&game, &link)?;
    let profile = Profile::open(&dir.path().join("private"))?;
    profile.add(Installation::Lazer(&link))?;
    profile.add(Installation::Lazer(&game))?;
    let saved = profile.sources()?;
    assert_eq!(saved.len(), 1);
    assert_eq!(
        Path::new(&saved[0].root).canonicalize()?,
        game.canonicalize()?
    );
    let candidates = discover(&[], &[link.clone(), game.clone()]);
    assert_eq!(candidates, saved);
    #[cfg(unix)]
    fs::remove_file(&link)?;
    #[cfg(windows)]
    fs::remove_dir(&link)?;
    alias(&next, &link)?;
    fs::hard_link(game.join("client.realm"), next.join("client.realm"))?;
    assert_eq!(
        Installation::Lazer(&link).resolve(),
        Err(FolderError::Linked)
    );
    assert!(discover(&[], std::slice::from_ref(&link)).is_empty());
    fs::remove_file(next.join("client.realm"))?;
    fs::write(next.join("client.realm"), b"second")?;
    let replacement = discover(&[], &[link]);
    assert_ne!(replacement[0].id(), saved[0].id());
    assert_eq!(profile.sources()?, saved);
    assert!(saved[0].is_readable());
    Ok(())
}

#[test]
fn detect_resolves_moved_storage_and_preserves_both_clients() -> Test {
    let dir = tempdir()?;
    let game = dir.path().join("Rhythm = 音楽");
    let default = dir.path().join("osu");
    fs::create_dir(&game)?;
    fs::create_dir(&default)?;
    fs::write(game.join("client.realm"), b"db")?;
    fs::write(game.join("scores.db"), b"scores")?;
    fs::write(
        default.join("storage.ini"),
        format!("\u{feff}FullPath = {}\r\n", game.display()),
    )?;
    let results = discover(
        &[game.clone(), game.clone()],
        std::slice::from_ref(&default),
    );
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].kind, "stable");
    assert_eq!(results[1].kind, "lazer");
    assert_eq!(results[0].root, results[1].root);
    assert_ne!(results[0].id(), results[1].id());
    fs::write(default.join("storage.ini"), b"FullPath = ../other")?;
    assert!(discover(&[], std::slice::from_ref(&default)).is_empty());
    assert_eq!(
        Installation::Lazer(&default).resolve(),
        Err(FolderError::Lazer)
    );
    fs::write(default.join("client.realm"), b"")?;
    assert_eq!(
        Installation::Lazer(&default).resolve(),
        Err(FolderError::Empty)
    );
    assert!(
        Installation::Stable(Path::new("."), None)
            .resolve()
            .is_err()
    );
    Ok(())
}

#[test]
fn existing_desktop_profiles_merge_once_and_reconcile_removals_by_id() -> Test {
    let dir = tempdir()?;
    let home = dir.path().join("toolbox");
    let second = dir.path().join("explorer");
    let shared = dir.path().join("shared");
    let stable = dir.path().join("osu!");
    let songs = stable.join("Songs");
    common::fixture(&stable, 4)?;
    let lazer = dir.path().join("osu");
    fs::create_dir(&lazer)?;
    fs::write(lazer.join("client.realm"), b"example")?;
    let game = Installation::Stable(&stable, Some(&songs));
    let first = Profile::open(&home)?;
    first.add(game)?;
    let other = Profile::open(&second)?;
    other.add(game)?;
    other.add(Installation::Lazer(&lazer))?;
    drop((first, other));
    let first = Profile::open_shared(&home, &shared)?;
    let old_id = first.sources()?[0].id();
    first.remove_source(&old_id)?;
    let other = Profile::open_shared(&second, &shared)?;
    let migrated = first.sources()?;
    assert_eq!(migrated.len(), 1);
    assert_eq!(migrated[0].kind, "lazer");
    first.add(game)?;
    let found = Installation::Stable(&stable, None).resolve()?;
    other.add_detected(found)?;
    assert!(other.sources()?[1].songs.is_some());
    assert_eq!(first.sources()?, other.sources()?);
    first.remove_source(&migrated[0].id())?;
    assert!(matches!(
        other.remove_source(&migrated[0].id()),
        Err(Error::Folder(FolderError::Stale))
    ));
    // Scan without manually reloading settings in the second app.
    let report = other.scan(Scan::Incremental)?;
    assert_eq!(report.completed, 1);
    assert!(report.errors.is_empty());
    other.wait_for_calculator()?;
    assert_eq!(other.play_count()?, 4);
    assert_eq!(first.play_count()?, 0);
    first.remove_source(&old_id)?;
    assert!(other.sources()?.is_empty());
    assert_eq!(other.play_count()?, 4);
    drop(other);
    assert!(
        Profile::open_shared(&second, &shared)?
            .sources()?
            .is_empty()
    );
    Ok(())
}

#[test]
fn invalid_or_locked_shared_settings_cannot_replace_saved_sources() -> Test {
    let dir = tempdir()?;
    let shared = dir.path().join("shared");
    let profile = Profile::open_shared(&dir.path().join("profile"), &shared)?;
    let lock = fs::File::open(shared.join("game-folders.lock"))?;
    lock.try_lock()?;
    assert!(matches!(profile.remove_source("missing"), Err(Error::Busy)));
    drop(lock);
    let config = shared.join("game-folders-v1.json");
    let invalid = br#"{"folders":[{"kind":"stable","root":"relative","songs":null}],"removed":[]}"#;
    fs::write(&config, invalid)?;
    assert!(profile.sources().is_err());
    assert_eq!(fs::read(config)?, invalid);
    Ok(())
}

#[cfg(windows)]
#[test]
fn saving_a_folder_while_the_game_is_open_does_not_allow_a_live_scan() -> Test {
    use std::os::windows::fs::OpenOptionsExt;
    let game = tempdir()?;
    let file = game.path().join("client.realm");
    fs::write(&file, b"open")?;
    let writer = fs::OpenOptions::new()
        .write(true)
        .share_mode(7)
        .open(&file)?;
    assert!(Installation::Lazer(game.path()).resolve()?.is_readable());
    assert!(osu_media::open_file(&file).is_err());
    drop(writer);
    assert!(osu_media::open_file(&file).is_ok());
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_preserves_trailing_spaces_in_names_and_rejects_a_linked_database() -> Test {
    let dir = tempdir()?;
    let root = dir.path().join("osu ");
    fs::create_dir(&root)?;
    let db = root.join("client.realm");
    fs::write(&db, b"example")?;
    let profile = Profile::open(&dir.path().join("profile"))?;
    profile.add(Installation::Lazer(&root))?;
    assert!(profile.sources()?[0].root.ends_with("osu "));
    let other = dir.path().join("other");
    fs::rename(&db, &other)?;
    std::os::unix::fs::symlink(other, db)?;
    assert_eq!(
        Installation::Lazer(&root).resolve(),
        Err(FolderError::Linked)
    );
    Ok(())
}

#[test]
fn corrupt_legacy_configuration_cannot_poison_other_hosts() -> Test {
    let dir = tempdir()?;
    let shared = dir.path().join("shared");
    let healthy = Profile::open_shared(&dir.path().join("healthy"), &shared)?;
    let game = dir.path().join("stable");
    common::fixture(&game, 1)?;
    healthy.add(Installation::Stable(&game, None))?;
    let path = shared.join("game-folders-v1.json");
    let before = fs::read(&path)?;
    let home = dir.path().join("legacy");
    let legacy = Profile::open(&home)?;
    let db = rusqlite::Connection::open(legacy.database())?;
    db.execute(
        "INSERT OR REPLACE INTO metadata VALUES('game_sources',?1)",
        [r#"[{"kind":"stable","root":"broken","songs":null}]"#],
    )?;
    drop((legacy, db));
    assert!(Profile::open_shared(&home, &shared).is_err());
    assert_eq!(fs::read(&path)?, before);
    assert_eq!(healthy.sources()?.len(), 1);
    Ok(())
}

#[test]
fn replacing_a_saved_parent_cannot_redirect_import_or_removal() -> Test {
    let dir = tempdir()?;
    let parent = dir.path().join("one");
    let another = dir.path().join("two");
    let stable = parent.join("game");
    let replacement = another.join("game");
    common::fixture(&stable, 1)?;
    common::fixture(&replacement, 2)?;
    let profile = Profile::open_shared(&dir.path().join("home"), &dir.path().join("settings"))?;
    profile.add(Installation::Stable(&stable, None))?;
    let id = profile.sources()?[0].id();
    fs::rename(&parent, dir.path().join("moved"))?;
    alias(&another, &parent)?;
    assert!(!profile.sources()?[0].is_readable());
    let report = profile.scan(Scan::Incremental)?;
    assert_eq!(report.completed, 0);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(profile.play_count()?, 0);
    profile.add(Installation::Stable(&replacement, None))?;
    assert_eq!(profile.sources()?.len(), 2);
    profile.remove_source(&id)?;
    assert_eq!(
        profile.sources()?,
        [Installation::Stable(&replacement, None).resolve()?]
    );
    Ok(())
}

#[test]
fn upgrade_keeps_custom_songs_until_explicitly_reset() -> Test {
    let dir = tempdir()?;
    let shared = dir.path().join("settings");
    let game = dir.path().join("game");
    let songs = dir.path().join("separate Songs");
    common::fixture(&game, 1)?;
    fs::create_dir(&songs)?;
    for name in ["first", "second", "third"] {
        let legacy = Profile::open(&dir.path().join(name))?;
        legacy.add(Installation::Stable(
            &game,
            (name != "first").then_some(songs.as_path()),
        ))?;
    }
    let first = Profile::open_shared(&dir.path().join("first"), &shared)?;
    let second = Profile::open_shared(&dir.path().join("second"), &shared)?;
    assert!(first.sources()?[0].songs.is_some());
    second.add(Installation::Stable(&game, None))?;
    let third = Profile::open_shared(&dir.path().join("third"), &shared)?;
    assert!(third.sources()?[0].songs.is_none());
    assert_eq!(first.sources()?, third.sources()?);
    Ok(())
}

#[test]
fn starting_calculations_applies_remote_removals_before_loading_maps() -> Test {
    use score_engine::{Calculator, Control};
    let dir = tempdir()?;
    let shared = dir.path().join("shared");
    let first = Profile::open_shared(&dir.path().join("first"), &shared)?;
    let second = Profile::open_shared(&dir.path().join("second"), &shared)?;
    let game = dir.path().join("stable");
    common::fixture(&game, 1)?;
    let database = rusqlite::Connection::open(second.database())?;
    for step in 0..3 {
        second.add(Installation::Stable(&game, None))?;
        first.remove_source(&second.sources()?[0].id())?;
        match step {
            0 => second.select(Calculator::Lazer)?,
            1 => second.calculate()?,
            _ => second.control_calculator(Control::Resume)?,
        }
        second.wait_for_calculator()?;
        // Reading via sources() would itself synchronize and mask a stale worker.
        let local: String = database.query_row(
            "SELECT data FROM metadata WHERE key='game_sources'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(local, "[]");
    }
    Ok(())
}
