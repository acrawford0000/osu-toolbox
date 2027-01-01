//! Native pool workflow. Everything including the game folders is disposable.
use score_engine::{
    Installation, Profile,
    tournament::{PoolSets, PoolStatus, collection_db, selected_osz},
};
use std::{
    error::Error,
    fs,
    io::{Cursor, Read},
    path::Path,
};
use tempfile::tempdir;
use zip::ZipArchive;

type Test = Result<(), Box<dyn Error>>;
const CHART: &str = "osu file format v14\n[General]\nAudioFilename: music.ogg\nMode:3\n[Metadata]\nTitle:Song\nArtist:Composer\nVersion:Keys\nBeatmapID:123\n[Events]\n0,0,\"art/day, one.jpg\",0,0\n[HitObjects]\n64,192,500,1,0,0:0:0:0:ping.wav\n";
const AUDIO: &[u8] = b"OggSfixture";

fn fixture(set: &Path) -> Test {
    fs::create_dir_all(set.join("art"))?;
    fs::write(set.join("Keys.osu"), CHART)?;
    fs::write(set.join("music.ogg"), AUDIO)?;
    fs::write(set.join("art/day, one.jpg"), b"art")?;
    fs::write(set.join("ping.wav"), b"sample")?;
    fs::write(set.join("Other.osu"), CHART.replace("ID:123", "ID:456"))?;
    fs::write(set.join("private.jpg"), b"private")?;
    fs::write(set.join("readme.txt"), b"private")?;
    Ok(())
}

#[test]
fn native_selection_excludes_other_difficulties_and_unrelated_files() -> Test {
    let file = |name: &str, data: &[u8]| score_engine::mapsets::Asset {
        name: name.into(),
        size: data.len() as u64,
        bytes: Some(data.into()),
        hash: None,
    };
    let mut assets = vec![
        file("Sibling.osu", CHART.replace("ID:123", "ID:456").as_bytes()),
        file("Private.txt", b"local notes"),
        file("other.ogg", b"OggSunused"),
        file("Keys.osu", CHART.as_bytes()),
        file("music.ogg", AUDIO),
        file("art\\day, one.jpg", b"image"),
        file("ping.wav", b"sample"),
    ];
    let revision = format!("{:x}", md5::compute(CHART));
    let bytes = selected_osz(&assets, 123, &revision)?;
    let archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut names: Vec<_> = archive.file_names().collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["Keys.osu", "art/day, one.jpg", "music.ogg", "ping.wav"]
    );
    assert!(selected_osz(&assets, 456, &revision).is_err());
    assert!(selected_osz(&assets, 123, &"0".repeat(32)).is_err());
    assets.push(file("MUSIC.OGG", AUDIO));
    assert!(selected_osz(&assets, 123, &revision).is_err());
    assets.pop();
    let sample = assets.pop().ok_or("sample")?;
    assert!(selected_osz(&assets, 123, &revision).is_err());
    assets.push(sample);
    assets[5].bytes = None;
    assets[5].size = 20 << 20;
    assert!(selected_osz(&assets, 123, &revision).is_err());
    assets.remove(5);
    assert!(selected_osz(&assets, 123, &revision).is_ok());
    assets[3].name = "../Keys.osu".into();
    assert!(selected_osz(&assets, 123, &revision).is_err());
    Ok(())
}

#[test]
fn exact_local_export_rechecks_identity_audio_and_grant_in_both_hosts() -> Test {
    let dir = tempdir()?;
    let base = dir.path();
    let game = base.join("game");
    let set = game.join("Songs/Set");
    fixture(&set)?;
    let shared = base.join("shared");
    let owner = Profile::open_shared(&base.join("main"), &shared)?;
    let profile = Profile::open_shared(&base.join("peer"), &shared)?;
    owner.add(Installation::Stable(&game, None))?;
    let grant = owner.sources()?[0].id();
    assert!(profile.tournament_maps(&grant, &[123]).is_err());
    owner.refresh_beatmaps()?;
    let rows = profile.tournament_maps(&grant, &[123, 777, 123, 456])?;
    assert_eq!(rows[0].status, PoolStatus::Ready);
    assert_eq!(rows[0].title, "Song");
    assert_eq!(rows[0].artist, "Composer");
    assert_eq!(rows[0].difficulty, "Keys");
    assert_eq!(rows[0].ruleset_id, 3);
    let hash = format!("{:x}", md5::compute(CHART));
    assert_eq!(rows[0].revision, hash);
    assert_eq!(rows[1].status, PoolStatus::Missing);
    assert_eq!(rows[2].revision, hash);
    assert!(profile.tournament_maps("wrong", &[123]).is_err());
    assert!(profile.tournament_maps(&grant, &[123; 33]).is_err());
    assert!(
        profile
            .tournament_osz(&grant, 123, &rows[3].revision)
            .is_err()
    );
    let mut pool = PoolSets::default();
    pool.add_installed(&profile, &grant, 123, &hash)?;
    let sets = pool.finish()?;
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].0, "Songs/difficulty-123.osz");
    let mut set_archive = ZipArchive::new(&sets[0].1)?;
    let mut song = Vec::new();
    set_archive.by_name("music.ogg")?.read_to_end(&mut song)?;
    assert_eq!(song, AUDIO);
    let bytes = profile.tournament_osz(&grant, 123, &hash)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut names: Vec<_> = archive.file_names().collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["Keys.osu", "art/day, one.jpg", "music.ogg", "ping.wav"]
    );
    let mut chart = Vec::new();
    archive.by_name("Keys.osu")?.read_to_end(&mut chart)?;
    assert_eq!(chart, CHART.as_bytes());
    fs::remove_file(set.join("music.ogg"))?;
    let missing = profile.tournament_maps(&grant, &[123])?;
    assert_eq!(missing[0].status, PoolStatus::MissingAudio);
    assert_eq!(missing[0].revision, hash);
    assert!(profile.tournament_osz(&grant, 123, &hash).is_err());
    fs::write(set.join("music.ogg"), b"not audio")?;
    assert_eq!(
        profile.tournament_maps(&grant, &[123])?[0].status,
        PoolStatus::MissingAudio
    );
    assert!(profile.tournament_osz(&grant, 123, &hash).is_err());
    fs::write(set.join("music.ogg"), AUDIO)?;
    fs::write(set.join("Keys.osu"), format!("{CHART}\n// local edit"))?;
    assert_eq!(
        profile.tournament_maps(&grant, &[123])?[0].status,
        PoolStatus::Missing
    );
    assert!(profile.tournament_osz(&grant, 123, &hash).is_err());
    fs::write(set.join("Keys.osu"), CHART)?;
    owner.remove_source(&grant)?;
    assert!(profile.tournament_maps(&grant, &[123]).is_err());
    assert!(profile.tournament_osz(&grant, 123, &hash).is_err());
    Ok(())
}

#[test]
fn traversal_and_unsafe_game_references_never_leave_a_local_set() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let game = root.join("game");
    let set = game.join("Songs/Set");
    fixture(&set)?;
    let app = Profile::open_shared(&root.join("app"), &root.join("shared"))?;
    app.add(Installation::Stable(&game, None))?;
    let grant = app.sources()?[0].id();
    fs::write(game.join("Songs/outside.ogg"), AUDIO)?;
    for chart in [
        CHART.replace("music.ogg", "../outside.ogg"),
        CHART.replace("ping.wav", "../outside.ogg"),
        CHART.replace("art/day, one.jpg", "CON.png"),
        CHART.replace("art/day, one.jpg", "C:\\outside.jpg"),
    ] {
        fs::write(set.join("Keys.osu"), &chart)?;
        app.refresh_beatmaps()?;
        let revision = format!("{:x}", md5::compute(&chart));
        assert!(app.tournament_osz(&grant, 123, &revision).is_err());
    }
    Ok(())
}

#[test]
fn competing_revisions_are_scoped_to_the_selected_installation() -> Test {
    let tmp = tempdir()?;
    let first = tmp.path().join("first");
    let second = tmp.path().join("second");
    fixture(&first.join("Songs/One"))?;
    fixture(&second.join("Songs/Two"))?;
    let sibling = second.join("Songs/Two/Edit.osu");
    fs::write(&sibling, CHART.replace("Keys", "Edited"))?;
    let app = Profile::open(&tmp.path().join("app"))?;
    app.add(Installation::Stable(&first, None))?;
    app.add(Installation::Stable(&second, None))?;
    app.refresh_beatmaps()?;
    let grants = app.sources()?;
    let a = &grants[0].id();
    let b = &grants[1].id();
    let ready = app.tournament_maps(a, &[123])?;
    assert_eq!(ready[0].status, PoolStatus::Ready);
    let duplicate = app.tournament_maps(b, &[123])?;
    assert_eq!(duplicate[0].status, PoolStatus::Ambiguous);
    assert!(duplicate[0].revision.is_empty());
    assert!(app.tournament_osz(b, 123, &ready[0].revision).is_err());
    fs::remove_file(sibling)?;
    assert_eq!(app.tournament_maps(b, &[123])?[0].status, PoolStatus::Ready);
    Ok(())
}

#[test]
fn old_indexes_require_an_explicit_refresh_and_backfill_online_ids() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let game = root.join("game");
    fixture(&game.join("Songs/Set"))?;
    let shared = root.join("shared");
    let app = Profile::open_shared(&root.join("app"), &shared)?;
    app.add(Installation::Stable(&game, None))?;
    app.refresh_beatmaps()?;
    let grant = app.sources()?[0].id();
    let local = rusqlite::Connection::open(app.database())?;
    let catalog = rusqlite::Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    for db in [&local, &catalog] {
        db.execute_batch("UPDATE beatmap_files SET stamp=replace(stamp,'maps-5:','maps-4:'),data=json_remove(data,'$.beatmap_id')")?;
    }
    catalog.execute_batch("DROP TABLE catalog_online")?;
    assert!(app.tournament_maps(&grant, &[123]).is_err());
    app.refresh_beatmaps()?;
    assert_eq!(
        app.tournament_maps(&grant, &[123])?[0].status,
        PoolStatus::Ready
    );
    Ok(())
}

#[test]
fn standalone_collection_roundtrips_order_and_validates_members() -> Test {
    let a = "a".repeat(32);
    let b = "b".repeat(32);
    let bytes = collection_db("Qualifiers", &[a.clone(), b.clone(), a.to_uppercase()])?;
    let parsed = osu_db::CollectionList::from_bytes(&bytes)?;
    assert_eq!(parsed.collections.len(), 1);
    assert_eq!(parsed.collections[0].name.as_deref(), Some("Qualifiers"));
    assert_eq!(parsed.collections[0].beatmap_hashes, vec![Some(a), Some(b)]);
    assert!(collection_db("Qualifiers", &["unknown".into()]).is_err());
    assert!(collection_db("Qualifiers", &[]).is_err());
    Ok(())
}

fn fixture_node() -> std::process::Command {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runtime = project.join("../../runtime/lazer/dist");
    let mut command =
        std::process::Command::new(runtime.join(if cfg!(windows) { "node.exe" } else { "node" }));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env("REALM_DISABLE_ANALYTICS", "1");
    command
}

fn lazer_fixture(root: &Path) -> Test {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let runtime = project.join("../../runtime/lazer/dist");
    let status = fixture_node()
        .arg(project.join("tests/mapsets.cjs"))
        .arg(&runtime)
        .arg("tournament")
        .current_dir(root)
        .status()?;
    assert!(status.success());
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn collection_ids_cancel_between_batches_in_disposable_catalogs() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let lazer = root.join("lazer");
    fs::create_dir(&lazer)?;
    lazer_fixture(&lazer)?;
    let stable = root.join("stable");
    let set = stable.join("Songs/Set");
    fixture(&set)?;
    let realm = lazer.join("client.realm");
    let before = fs::read(&realm)?;

    let app = Profile::open_shared(&root.join("app"), &root.join("shared"))?;
    app.add(Installation::Stable(&stable, None))?;
    let first = app.sources()?[0].id();
    app.add(Installation::Lazer(&lazer))?;
    let second = app
        .sources()?
        .iter()
        .map(|s| s.id())
        .find(|id| *id != first)
        .ok_or("missing lazer source")?;
    app.refresh_beatmaps()?;
    let ids: Vec<_> = (91..=155).collect();
    let mut catalogs = Vec::new();
    for grant in [first, second] {
        let batches = ids
            .chunks(32)
            .map(|batch| app.tournament_maps(&grant, batch))
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(batches[1][0].status, PoolStatus::Ready);
        catalogs.push(batches);
    }
    assert_ne!(catalogs[0][1][0].revision, catalogs[1][1][0].revision);
    let data = root.join("catalogs.json");
    fs::write(&data, serde_json::to_vec(&catalogs)?)?;
    let status = fixture_node()
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/collection-id-lists.mjs"))
        .arg(data)
        .current_dir(root)
        .status()?;
    assert!(status.success());
    assert_eq!(before, fs::read(realm)?);
    assert_eq!(CHART, fs::read_to_string(set.join("Keys.osu"))?);
    Ok(())
}

#[test]
#[ignore = "requires the development Realm fixture generator"]
fn lazer_pool_uses_manifest_names_and_verifies_the_store_without_writing_it() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    lazer_fixture(root)?;
    let realm = root.join("client.realm");
    let before = fs::read(&realm)?;
    let app = Profile::open_shared(&root.join("app"), &root.join("shared"))?;
    app.add(Installation::Lazer(root))?;
    let grant = app.sources()?[0].id();
    let report = app.refresh_beatmaps()?;
    let rows = app.tournament_maps(&grant, &[123])?;
    assert_eq!(rows[0].status, PoolStatus::Ready, "{report:?}");
    let bytes = app.tournament_osz(&grant, 123, &rows[0].revision)?;
    let archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut names: Vec<_> = archive.file_names().collect();
    names.sort_unstable();
    assert_eq!(names, vec!["Normal.osu", "a.wav"]);
    assert_eq!(before, fs::read(realm)?);
    Ok(())
}

#[test]
fn sibling_difficulties_share_audio_and_a_conflict_invalidates_the_entire_export() -> Test {
    use score_engine::mapsets::Asset;
    fn add(
        pool: &mut PoolSets,
        id: u32,
        audio: &[u8],
    ) -> Result<(), score_engine::tournament::PoolExportError> {
        let chart = CHART.replace("BeatmapID:123", &format!("BeatmapID:{id}\nBeatmapSetID:77"));
        let hash = format!("{:x}", md5::compute(&chart));
        let asset = |name: String, bytes: &[u8]| Asset {
            name,
            size: bytes.len() as u64,
            bytes: Some(bytes.into()),
            hash: None,
        };
        pool.add_selected(
            &[
                asset(format!("{id}.osu"), chart.as_bytes()),
                asset("music.ogg".into(), audio),
                asset("ping.wav".into(), b"sample"),
            ],
            id,
            &hash,
        )
    }
    let mut pool = PoolSets::default();
    add(&mut pool, 123, AUDIO)?;
    add(&mut pool, 456, AUDIO)?;
    let mut sets = pool.finish()?;
    assert_eq!(sets.len(), 1);
    let (name, file) = sets.pop().ok_or("missing set")?;
    assert_eq!(name, "Songs/77.osz");
    let mut archive = ZipArchive::new(file)?;
    assert_eq!(archive.len(), 4);
    for id in [123, 456] {
        let mut chart = String::new();
        archive
            .by_name(&format!("{id}.osu"))?
            .read_to_string(&mut chart)?;
        assert_eq!(
            chart,
            CHART.replace("BeatmapID:123", &format!("BeatmapID:{id}\nBeatmapSetID:77"))
        );
    }
    let mut pool = PoolSets::default();
    add(&mut pool, 123, AUDIO)?;
    assert!(matches!(
        add(&mut pool, 456, b"OggSother"),
        Err(score_engine::tournament::PoolExportError::Conflict)
    ));
    assert!(pool.finish().is_err());
    Ok(())
}
