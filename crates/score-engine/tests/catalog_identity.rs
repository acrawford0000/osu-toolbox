//! Installed identities through the normal media refresh and a legacy score cache.
mod common;
use rusqlite::{Connection, OptionalExtension};
use score_engine::{Calculator, Installation, Profile, Scan, catalog::Query};
use sha2::{Digest, Sha256};
use std::{error::Error, fs, path::Path, process::Command};
use tempfile::tempdir;

type Test = Result<(), Box<dyn Error>>;

fn write_map(folder: &Path, version: &str, mode: &str) -> Result<String, Box<dyn Error>> {
    fs::create_dir_all(folder)?;
    let text = format!(
        "osu file format v14\n[General]\n{mode}\n[Metadata]\nTitle:Same title\nVersion:{version}\n"
    );
    fs::write(folder.join(format!("{version}.osu")), &text)?;
    Ok(format!("{:x}", md5::compute(text)))
}

fn set(db: &Connection, installation: &str, hash: &str) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT set_key FROM catalog_sets WHERE installation=?1 AND hash=?2",
        [installation, hash],
        |r| r.get(0),
    )
    .optional()
}

#[test]
fn only_direct_unambiguous_songs_siblings_share_an_installation_key() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let other = tmp.path().join("other");
    let songs = game.join("Songs");
    let folder = songs.join("Local");
    let shared = tmp.path().join("shared");
    let standard = write_map(&folder, "Easy", "")?;
    let taiko = write_map(&folder, "Drums", "Mode:1")?;
    let catch = write_map(&songs.join("Second"), "Fruit", "Mode:2")?;
    let mania = write_map(&songs.join("Second"), "Keys", "Mode:3")?;
    let loose = write_map(&songs, "Loose", "Mode:0")?;
    let nested = write_map(&folder.join("extra"), "Nested", "Mode:3")?;
    let custom = tmp.path().join("custom");
    fs::create_dir(&other)?;
    write_map(&custom.join("Local"), "Easy", "")?;
    let app = Profile::open_shared(&tmp.path().join("app"), &shared)?;
    app.add(Installation::Stable(&game, None))?;
    app.add(Installation::Stable(&other, Some(&custom)))?;
    let a = app.sources()?[0].id();
    let b = app.sources()?[1].id();
    app.refresh_beatmaps()?;
    let db = Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    assert_eq!(app.play_count()?, 0);
    assert_eq!(app.beatmaps(&Query::default())?.total, 6);
    for (hash, mode) in [(&standard, 0), (&taiko, 1), (&catch, 2), (&mania, 3)] {
        assert_eq!(
            db.query_row(
                "SELECT mode FROM catalog_modes WHERE hash=?1",
                [hash],
                |r| r.get::<_, u8>(0)
            )?,
            mode
        );
    }
    let first = set(&db, &a, &standard)?.ok_or("missing stable set")?;
    assert_eq!(set(&db, &a, &taiko)?.as_ref(), Some(&first));
    assert_ne!(set(&db, &a, &catch)?.as_ref(), Some(&first));
    assert_eq!(set(&db, &a, &catch)?, set(&db, &a, &mania)?);
    assert_eq!(set(&db, &a, &loose)?, None);
    assert_eq!(set(&db, &a, &nested)?, None);
    let alternate = set(&db, &b, &standard)?.ok_or("missing custom set")?;
    assert_ne!(first, alternate);

    // A second physical folder makes just this one installation ambiguous.
    write_map(&songs.join("Second"), "Easy", "")?;
    app.refresh_beatmaps()?;
    assert_eq!(set(&db, &a, &standard)?, None);
    assert_eq!(set(&db, &b, &standard)?, Some(alternate));
    assert_eq!(app.beatmaps(&Query::default())?.total, 6);
    fs::remove_file(songs.join("Second/Easy.osu"))?;
    fs::remove_file(folder.join("Drums.osu"))?;
    app.refresh_beatmaps()?;
    assert_eq!(set(&db, &a, &standard)?, Some(first));
    assert_eq!(set(&db, &a, &taiko)?, None);
    assert_eq!(
        db.query_row("SELECT count(*) FROM catalog_modes", [], |r| r
            .get::<_, u32>(0))?,
        5
    );
    Ok(())
}

#[test]
fn explicit_upgrade_backfills_modes_without_invalidating_unchanged_scores() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let shared = tmp.path().join("shared");
    let hash = write_map(&game.join("Songs/Local"), "Keys", "Mode:3")?;
    common::fixture(&game, 2)?;
    let app = Profile::open_shared(&tmp.path().join("app"), &shared)?;
    app.add(Installation::Stable(&game, None))?;
    app.select(Calculator::Rosu)?;
    assert_eq!(app.scan(Scan::Incremental)?.new_scores, 2);
    let db = Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    let local = Connection::open(app.database())?;
    let generation = || {
        local.query_row(
            "SELECT data FROM metadata WHERE key='map_index_generation'",
            [],
            |r| r.get::<_, String>(0),
        )
    };
    let before = generation()?;
    for source in [&local, &db] {
        source.execute_batch(
            "UPDATE beatmap_files SET stamp=replace(stamp,'maps-4:','maps-3:'),
            data=json_remove(data,'$.mode')",
        )?;
    }
    db.execute_batch(
        "DROP TABLE catalog_modes; DROP TABLE catalog_sets;
        UPDATE metadata SET data='old' WHERE key='catalog_commit'",
    )?;
    assert_eq!(app.beatmaps(&Query::default())?.total, 2);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='catalog_modes'",
            [],
            |r| r.get::<_, u32>(0)
        )?,
        0
    );
    app.refresh_beatmaps()?;
    assert_eq!(
        db.query_row(
            "SELECT mode FROM catalog_modes WHERE hash=?1",
            [&hash],
            |r| r.get::<_, u8>(0)
        )?,
        3
    );
    assert!(set(&db, &app.sources()?[0].id(), &hash)?.is_some());
    assert_eq!(generation()?, before);
    let report = app.scan(Scan::Incremental)?;
    assert!(report.skipped);
    assert_eq!(report.calculated, 0);
    assert_eq!(app.play_count()?, 2);
    // A restored catalog may also be missing just one projection while
    // advertising a current generation.
    db.execute_batch("DROP TABLE catalog_sets")?;
    app.refresh_beatmaps()?;
    assert!(set(&db, &app.sources()?[0].id(), &hash)?.is_some());
    assert_eq!(generation()?, before);

    // An older host can change the title projection without publishing the
    // artist and difficulty sort keys. A refresh repairs only the projection.
    db.execute_batch("DELETE FROM metadata WHERE key='catalog_order_commit'")?;
    let artist = Query {
        sort: score_engine::catalog::Sort::Artist,
        ..Default::default()
    };
    assert!(app.beatmaps(&artist).is_err());
    assert_eq!(app.beatmaps(&Query::default())?.total, 2);
    app.refresh_beatmaps()?;
    assert_eq!(app.beatmaps(&artist)?.total, 2);
    assert_eq!(generation()?, before);
    Ok(())
}

fn realm(scenario: &str, hashes: &[String]) -> Result<Vec<u8>, Box<dyn Error>> {
    let scratch = tempdir()?;
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/lazer");
    let runtime = scripts.join("dist");
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    let status = Command::new(runtime.join(node))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env("REALM_DISABLE_ANALYTICS", "1")
        .arg(scripts.join("fixture.cjs"))
        .arg(&runtime)
        .arg(scenario)
        .args(hashes)
        .current_dir(scratch.path())
        .status()?;
    assert!(status.success());
    Ok(fs::read(scratch.path().join("client.realm"))?)
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn lazer_uses_only_active_unambiguous_links_and_verified_store_files() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let shared = tmp.path().join("shared");
    let mut hashes = Vec::new();
    let mut revisions = Vec::new();
    for i in 0..7 {
        let map = format!(
            "osu file format v14\n[General]\nMode:2\n[Metadata]\nTitle:Local\nVersion:{i}\n"
        );
        let sha = format!("{:x}", Sha256::digest(&map));
        let store = game.join("files").join(&sha[..1]).join(&sha[..2]);
        fs::create_dir_all(&store)?;
        fs::write(store.join(&sha), &map)?;
        hashes.push(sha);
        revisions.push(format!("{:x}", md5::compute(map)));
    }
    let source = game.join("client.realm");
    fs::write(&source, realm("set-links", &hashes)?)?;
    let app = Profile::open_shared(&tmp.path().join("app"), &shared)?;
    app.add(Installation::Lazer(&game))?;
    let id = app.sources()?[0].id();
    assert_eq!(app.refresh_beatmaps()?.warnings, 0);
    let db = Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    let page = app.beatmaps(&Query::default())?;
    assert_eq!(page.total, 6);
    assert!(page.items.iter().all(|m| m.revision != revisions[2]));
    for (index, hash) in revisions.iter().enumerate() {
        let expected = (index < 2).then_some("01234567-89ab-4def-89ab-000000000001");
        assert_eq!(set(&db, &id, hash)?.as_deref(), expected, "map {index}");
    }
    let file = osu_lazer::store_file(&game, &hashes[1]).ok_or("missing file")?;
    fs::write(file, "osu file format v14\n[Metadata]\nTitle:Changed")?;
    assert!(app.refresh_beatmaps()?.warnings > 0);
    assert_eq!(app.beatmaps(&Query::default())?.total, 5);
    assert_eq!(set(&db, &id, &revisions[1])?, None);
    fs::write(&source, realm("set-pending", &hashes)?)?;
    assert_eq!(app.refresh_beatmaps()?.warnings, 0);
    assert_eq!(app.beatmaps(&Query::default())?.total, 0);
    assert_eq!(set(&db, &id, &revisions[0])?, None);
    let local = Connection::open(app.database())?;
    assert_eq!(
        local.query_row("SELECT count(*) FROM replay_locations", [], |r| r
            .get::<_, u32>(0))?,
        1
    );
    assert_eq!(app.play_count()?, 0);
    Ok(())
}
