//! Full native profile workflow using only generated fixture directories.
mod common;
use score_engine::{Calculator, Installation, Profile, Scan};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{error::Error, fs, path::Path, process::Command};
use tempfile::tempdir;

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn home_maintenance_matches_force_with_identical_scores_and_changed_media()
-> Result<(), Box<dyn Error>> {
    let sandbox = tempdir()?;
    let root = sandbox.path();
    let shared = root.join("suite");
    let stable = root.join("stable");
    let lazer = root.join("lazer");
    fs::create_dir_all(&lazer)?;
    common::fixture(&stable, 3)?;
    let realm = lazer.join("client.realm");
    fs::write(&realm, fixture("scores")?)?;
    let host = Profile::open_suite(&shared, &[])?;
    host.select(Calculator::Rosu)?;
    host.add(Installation::Stable(&stable, None))?;
    host.add(Installation::Lazer(&lazer))?;
    let peer = Profile::open_suite(&shared, &[])?;
    let initial = host.scan(Scan::Automatic)?;
    assert!(initial.errors.is_empty(), "{initial:?}");
    assert_eq!(initial.new_scores, 4);
    assert_eq!(peer.collections()?[0].count, 2);
    let old = Profile::published_music_revision(&shared)?;
    assert!(peer.scan(Scan::Automatic)?.skipped);
    let songs = stable.join("Songs/Sample");
    let file = songs.join("synthetic.osu");
    let before = fs::read_to_string(&file)?;
    fs::write(&file, before.replace("Shared song", "New song title"))?;
    // This synthetic Realm has the same lone play and one fewer distinct member.
    fs::write(&realm, fixture("null-member")?)?;
    assert_eq!(host.scan(Scan::Automatic)?.new_scores, 0);
    let inventory = host.scan(Scan::Maintenance)?;
    assert!(inventory.errors.is_empty(), "{inventory:?}");
    assert_eq!(inventory.new_scores, 0);
    assert_ne!(Profile::published_music_revision(&shared)?, old);
    let projected = || -> Result<Value, Box<dyn Error>> {
        let scores: Value = serde_json::from_slice(&peer.snapshot()?)?;
        Ok(serde_json::json!({
            "scores":scores["scores"],
            "maps":peer.beatmaps(&score_engine::catalog::Query::default())?,
            "music":peer.songs(&score_engine::SongQuery {limit: 12, ..Default::default()})?,
            "lists":peer.collections()?,
        }))
    };
    let incremental = projected()?;
    assert_eq!(incremental["music"]["tracks"][0]["title"], "New song title");
    assert_eq!(incremental["lists"][0]["count"], 1);
    assert_eq!(incremental["scores"].as_array().map(Vec::len), Some(4));
    let repair = host.scan(Scan::Force)?;
    assert!(repair.errors.is_empty(), "{repair:?}");
    assert_eq!(projected()?, incremental);
    Ok(())
}

#[test]
#[ignore = "synthetic mixed benchmark, requires the development Realm fixture generator"]
fn compare_warm_updates_with_a_repair() -> Result<(), Box<dyn Error>> {
    let home = tempdir()?;
    let stable = tempdir()?;
    let lazer = tempdir()?;
    common::fixture(stable.path(), 30_000)?;
    fs::write(lazer.path().join("client.realm"), fixture("batch")?)?;
    let profile = Profile::open(home.path())?;
    profile.select(Calculator::Rosu)?;
    profile.add(Installation::Stable(stable.path(), None))?;
    profile.add(Installation::Lazer(lazer.path()))?;
    let run = |mode| {
        let report = profile.scan(mode)?;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(report.completed, 2);
        println!("{report:?}");
        Ok::<_, Box<dyn Error>>(report)
    };
    let initial = run(Scan::Incremental)?;
    assert_eq!(initial.new_scores, 35_000);
    let warm = run(Scan::Incremental)?;
    assert_eq!((warm.skipped_folders, warm.calculated), (2, 0));
    assert!(run(Scan::Automatic)?.skipped);
    // Existing profiles from before the per-source map revision cursor.
    rusqlite::Connection::open(profile.database())?.execute(
        "DELETE FROM metadata WHERE key LIKE 'lazer_map_generation:%'",
        [],
    )?;
    common::fixture(stable.path(), 30_003)?;
    fs::write(lazer.path().join("client.realm"), fixture("batch-added")?)?;
    let updated = run(Scan::Automatic)?;
    assert_eq!(
        (updated.new_scores, updated.unchanged, updated.calculated),
        (5, 35_000, 3)
    );
    let projection = || -> Result<Value, Box<dyn Error>> {
        let value: Value = serde_json::from_slice(&profile.snapshot()?)?;
        Ok(value["scores"].clone())
    };
    let incremental = projection()?;
    assert_eq!(incremental.as_array().map(Vec::len), Some(35_005));
    let repair = run(Scan::Force)?;
    assert_eq!(repair.new_scores, 0);
    assert!(
        incremental == projection()?,
        "repair changed the score projection"
    );
    Ok(())
}

fn fixture(scenario: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    fixture_with_hash(scenario, &"a".repeat(64))
}

fn fixture_with_hash(scenario: &str, hash: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let root = tempdir()?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/lazer");
    let runtime = source.join("dist");
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    let status = Command::new(runtime.join(node))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env("REALM_DISABLE_ANALYTICS", "1")
        .arg(source.join("fixture.cjs"))
        .arg(&runtime)
        .arg(scenario)
        .arg(hash)
        .current_dir(root.path())
        .status()?;
    assert!(status.success());
    Ok(fs::read(root.path().join("client.realm"))?)
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn changing_one_field_on_the_same_guid_refreshes_the_saved_score() -> Result<(), Box<dyn Error>> {
    let home = tempdir()?;
    let game = tempdir()?;
    let selected = game.path().join("client.realm");
    let profile = Profile::open(home.path())?;
    profile.select(Calculator::Rosu)?;
    for step in 0..=4 {
        fs::write(&selected, fixture(&format!("refresh-{step}"))?)?;
        if step == 0 {
            profile.add(Installation::Lazer(game.path()))?;
        }
        let report = profile.scan(Scan::Incremental)?;
        assert_eq!(report.completed, 1, "step {step}: {report:?}");
        assert!(!report.skipped && report.errors.is_empty());
        assert_eq!(report.new_scores, usize::from(step == 0));
        assert_eq!(report.unchanged, 0, "step {step} reused stale inputs");
        let library: Value = serde_json::from_slice(&profile.snapshot()?)?;
        assert_eq!(library["lazerScores"], 1);
        let row = &library["scores"][0];
        assert_eq!(row["id"], "lazer:12345678-1234-4000-8000-123456789012");
        assert_eq!(row["mode"], u8::from(step >= 1));
        assert_eq!(row["rawScore"], if step >= 2 { 234567 } else { 123456 });
        assert_eq!(row["accuracy"], if step >= 3 { 100.0 } else { 98.0 });
        assert_eq!(row["ss"], step >= 3);
        assert_eq!(row["legacyOnlineId"], if step >= 4 { "19" } else { "13" });
    }
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn a_sha_only_map_must_match_its_store_key_before_calculation() -> Result<(), Box<dyn Error>> {
    let home = tempdir()?;
    let game = tempdir()?;
    let objects: String = (0..100)
        .map(|i| format!("128,192,{},1,0,0:0:0:0:\n", 1000 + 500 * i))
        .collect();
    let map = format!(
        "osu file format v14\n[General]\nMode:0\n[Metadata]\nTitle:Test\nArtist:Test\nCreator:Test\nVersion:Test\n[Difficulty]\nOverallDifficulty:5\nCircleSize:4\n[TimingPoints]\n0,500,4,2,1,100,1,0\n[HitObjects]\n{objects}"
    );
    let sha = format!("{:x}", Sha256::digest(map.as_bytes()));
    let store = game.path().join("files").join(&sha[..1]).join(&sha[..2]);
    fs::create_dir_all(&store)?;
    let file = store.join(&sha);
    fs::write(
        game.path().join("client.realm"),
        fixture_with_hash("sha-only", &sha)?,
    )?;
    fs::write(&file, map.replace("Title:Test", "Title:Other"))?;
    let shared = home.path().join("folders");
    let profile = Profile::open_shared(&home.path().join("toolbox"), &shared)?;
    profile.select(Calculator::Rosu)?;
    profile.add(Installation::Lazer(game.path()))?;
    let wrong = profile.scan(Scan::Incremental)?;
    assert!(wrong.errors.is_empty(), "{wrong:?}");
    assert_eq!(wrong.calculated, 0);
    let library: Value = serde_json::from_slice(&profile.snapshot()?)?;
    assert_eq!(library["scores"][0]["mapHash"], sha);
    assert!(library["scores"][0]["pp"].is_null());
    assert!(library["scores"][0]["stars"].is_null());
    profile.select(Calculator::Lazer)?;
    profile.wait_for_calculator()?;
    let library: Value = serde_json::from_slice(&profile.worker_snapshot()?)?;
    assert!(library["scores"][0]["pp"].is_null());
    assert!(library["scores"][0]["stars"].is_null());
    profile.select(Calculator::Rosu)?;
    fs::write(&file, &map)?;
    let repaired = profile.scan(Scan::Force)?;
    assert_eq!(repaired.calculated, 1, "{repaired:?}");
    let library: Value = serde_json::from_slice(&profile.snapshot()?)?;
    assert!(library["scores"][0]["pp"].is_number());
    profile.select(Calculator::Lazer)?;
    profile.wait_for_calculator()?;
    let library: Value = serde_json::from_slice(&profile.worker_snapshot()?)?;
    assert_eq!(library["calculator"], "lazer");
    assert_eq!(
        library["scores"][0]["mapHash"],
        format!("{:x}", md5::compute(map.as_bytes()))
    );
    assert!(library["scores"][0]["pp"].is_number());
    assert!(library["scores"][0]["stars"].is_number());

    // A second window can change folders during the import. The read-only
    // snapshot must still resolve the verified hash without a nested writer.
    let other = Profile::open_shared(&home.path().join("standalone"), &shared)?;
    other.remove(0)?;
    let after: Value = serde_json::from_slice(&profile.worker_snapshot()?)?;
    assert_eq!(
        after["scores"][0]["mapHash"],
        library["scores"][0]["mapHash"]
    );
    assert!(profile.sources()?.is_empty());
    Ok(())
}

fn assert_projection(profile: &Profile) -> Result<(), Box<dyn Error>> {
    let library: Value = serde_json::from_slice(&profile.snapshot()?)?;
    assert_eq!(library["lazerScores"], 1);
    assert_eq!(library["stableScores"], 0);
    assert_eq!(library["mergedDuplicates"], 0);
    assert_eq!(
        library["scores"].as_array().ok_or("missing scores")?.len(),
        1
    );
    let row = &library["scores"][0];
    assert_eq!(row["id"], "lazer:12345678-1234-4000-8000-123456789012");
    assert_eq!(row["source"], "lazer");
    assert_eq!(row["title"], "曲");
    assert_eq!(row["player"], "Player");
    assert_eq!(row["n100"], 3);
    assert_eq!(row["n300"], 97);
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn oversized_metadata_is_rejected_for_new_and_cached_plays() -> Result<(), Box<dyn Error>> {
    let home = tempdir()?;
    let game = tempdir()?;
    let selected = game.path().join("client.realm");
    let oversized = fixture("wide-title")?;
    fs::write(&selected, &oversized)?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Lazer(game.path()))?;
    let initial = profile.scan(Scan::Incremental)?;
    assert_eq!((initial.completed, initial.errors.len()), (0, 1));
    let library: Value = serde_json::from_slice(&profile.snapshot()?)?;
    assert_eq!(library["lazerScores"], 0);

    fs::write(&selected, fixture("scores")?)?;
    let valid = profile.scan(Scan::Incremental)?;
    assert_eq!((valid.completed, valid.new_scores), (1, 1));
    fs::write(&selected, &oversized)?;
    let refresh = profile.scan(Scan::Incremental)?;
    assert_eq!((refresh.completed, refresh.errors.len()), (0, 1));
    assert_projection(&profile)?;
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn imports_reopens_and_keeps_the_last_valid_lazer_library() -> Result<(), Box<dyn Error>> {
    let home = tempdir()?;
    let game = tempdir()?;
    let selected = game.path().join("client.realm");
    let original = fixture("scores")?;
    fs::write(&selected, &original)?;
    let timestamp = selected.metadata()?.modified()?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Lazer(game.path()))?;
    let first = profile.scan(Scan::Incremental)?;
    assert!(first.errors.is_empty(), "{first:?}");
    assert!(!first.cancelled && !first.skipped);
    assert_eq!((first.completed, first.new_scores), (1, 1));
    assert_projection(&profile)?;
    let repeat = profile.scan(Scan::Incremental)?;
    assert!(repeat.errors.is_empty() && repeat.skipped && !repeat.cancelled);
    assert_eq!(
        (repeat.completed, repeat.new_scores, repeat.calculated),
        (1, 0, 0)
    );
    assert_projection(&profile)?;
    drop(profile);
    assert_eq!(fs::read(&selected)?, original);
    assert_eq!(selected.metadata()?.modified()?, timestamp);
    assert_eq!(fs::read_dir(game.path())?.count(), 1);

    let reopened = Profile::open(home.path())?;
    assert_eq!(reopened.sources()?.len(), 1);
    assert_projection(&reopened)?;
    // Simulate a replaced game file with invalid statistics but a readable Realm.
    let malformed = fixture("malformed")?;
    fs::write(&selected, &malformed)?;
    let timestamp = selected.metadata()?.modified()?;
    let failed = reopened.scan(Scan::Incremental)?;
    assert_eq!(
        (failed.completed, failed.new_scores, failed.errors.len()),
        (0, 0, 1),
        "{failed:?}"
    );
    assert!(!failed.cancelled && !failed.skipped);
    assert_projection(&reopened)?;
    drop(reopened);
    assert_projection(&Profile::open(home.path())?)?;
    assert_eq!(fs::read(&selected)?, malformed);
    assert_eq!(selected.metadata()?.modified()?, timestamp);
    assert_eq!(fs::read_dir(game.path())?.count(), 1);
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn collection_only_refresh_keeps_last_fully_verified_lazer_membership() -> Result<(), Box<dyn Error>>
{
    let home = tempdir()?;
    let game = tempdir()?;
    let db = game.path().join("client.realm");
    let bytes = fixture("collection-only")?;
    fs::write(&db, &bytes)?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Lazer(game.path()))?;
    assert_eq!(profile.refresh_collections()?.warnings, 0);
    let lists = profile.collections()?;
    assert_eq!(lists.len(), 2);
    assert_ne!(lists[0].id, lists[1].id);
    assert_eq!(serde_json::to_value(&lists[0])?["client"], "lazer");
    assert_eq!(lists[0].count, 10_001);
    assert_eq!(lists[1].count, 0);
    let members = profile.collection_members(&lists[0].id, &lists[0].revision)?;
    assert_eq!(members.len(), 10_001 * 16);
    for (position, hash) in members.as_chunks::<16>().0.iter().enumerate() {
        assert_eq!(*hash, (position as u128).to_be_bytes());
    }
    assert_eq!(profile.play_count()?, 0);
    assert_eq!(fs::read(&db)?, bytes);
    fs::write(&db, fixture("bad-member")?)?;
    assert_eq!(profile.refresh_collections()?.warnings, 1);
    assert_eq!(
        profile.collection_members(&lists[0].id, &lists[0].revision)?,
        members
    );
    fs::write(&db, fixture("empty")?)?;
    assert_eq!(profile.refresh_collections()?.warnings, 0);
    assert!(profile.collections()?.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn lazer_music_can_start_from_an_unplayed_stored_difficulty() -> Result<(), Box<dyn Error>> {
    use score_engine::SongQuery;
    let home = tempdir()?;
    let game = tempdir()?;
    let map=b"osu file format v14\n[General]\nAudioFilename: old.ogg\n[Metadata]\nArtist:Composer\nTitle:Future\n";
    let sha = format!("{:x}", Sha256::digest(map));
    let store = game.path().join("files");
    let map_dir = store.join(&sha[..1]).join(&sha[..2]);
    fs::create_dir_all(&map_dir)?;
    fs::write(map_dir.join(&sha), map)?;
    fs::create_dir_all(store.join("b/bb"))?;
    fs::write(store.join("b/bb").join("b".repeat(64)), b"OggSfixture")?;
    fs::write(
        game.path().join("client.realm"),
        fixture_with_hash("sha-only", &sha)?,
    )?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Lazer(game.path()))?;
    assert_eq!(profile.refresh_music()?.warnings, 0);
    assert_eq!(profile.play_count()?, 0);
    let page = profile.songs(&SongQuery {
        limit: 1,
        ..Default::default()
    })?;
    assert_eq!(page.total, 1);
    assert_eq!(page.tracks[0].title, "Future");
    assert_eq!(
        profile.song_bytes(&page.tracks[0].id)?.as_deref(),
        Some(&b"OggSfixture"[..])
    );
    assert_eq!(profile.collections()?.len(), 2);
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn one_scan_imports_all_three_stable_folders_and_lazer() -> Result<(), Box<dyn Error>> {
    let dir = tempdir()?;
    let shared = dir.path().join("folders");
    let profile = Profile::open_shared(&dir.path().join("toolbox"), &shared)?;
    let second = Profile::open_shared(&dir.path().join("explorer"), &shared)?;
    profile.select(Calculator::Rosu)?;
    for index in 1..=3 {
        let stable = dir.path().join(format!("Game {index}"));
        common::fixture(&stable, index)?;
        profile.add(Installation::Stable(&stable, None))?;
    }
    let lazer = dir.path().join("osu");
    fs::create_dir(&lazer)?;
    let db = lazer.join("client.realm");
    let bytes = fixture("refresh-0")?;
    fs::write(&db, &bytes)?;
    second.add(Installation::Lazer(&lazer))?;
    let report = profile.scan(Scan::Incremental)?;
    assert_eq!(report.completed, 4, "{report:?}");
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(profile.sources()?.len(), 4);
    let library: Value = serde_json::from_slice(&profile.snapshot()?)?;
    assert_eq!(library["stableScores"], 3);
    assert_eq!(library["lazerScores"], 1);
    assert_eq!(second.play_count()?, 0);
    assert_eq!(fs::read(&db)?, bytes);
    assert!(profile.scan(Scan::Incremental)?.skipped);
    Ok(())
}
