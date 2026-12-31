//! The catalog is a shared media index; score history stays private.
use osu_db::{CollectionList, collection::Collection};
use score_engine::{Installation, Profile, SongQuery, catalog::Query};
use std::{error::Error, fs, path::Path};
use tempfile::tempdir;
type Test = Result<(), Box<dyn Error>>;

fn song(root: &Path, difficulty: &str) -> Result<String, Box<dyn Error>> {
    let songs = root.join("Songs");
    fs::create_dir_all(&songs)?;
    let text = format!(
        "osu file format v14\n[General]\nAudioFilename: song.ogg\n[Metadata]\nArtist:Été\nTitle:Map\nVersion:{difficulty}\nCreator:Painter\n"
    );
    fs::write(songs.join(format!("{difficulty}.osu")), text.as_bytes())?;
    fs::write(songs.join("song.ogg"), b"OggSmusic")?;
    Ok(format!("{:x}", md5::compute(text)))
}

#[test]
fn beatmap_details_requires_live_exact_bytes_even_after_a_cache_hit() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let stable = root.join("stable");
    let songs = stable.join("Songs");
    fs::create_dir_all(&songs)?;
    let path = songs.join("Example.osu");
    let map = b"osu file format v14\n\n[Metadata]\nTitle:Example\nVersion:Easy\n\n[Difficulty]\nCircleSize:3\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n\n[HitObjects]\n64,192,500,1,0\n320,192,875,1,0\n192,192,1250,1,0\n";
    fs::write(&path, map)?;
    let revision = format!("{:x}", md5::compute(map));
    let shared = root.join("folders");
    let first = Profile::open_shared(&root.join("first"), &shared)?;
    let peer = Profile::open_shared(&root.join("second"), &shared)?;
    first.add(Installation::Stable(&stable, None))?;
    assert_eq!(first.refresh_beatmaps()?.warnings, 0);

    let details = first.beatmap_details(&revision)?.ok_or("missing details")?;
    assert_eq!(details.cs, 3.0);
    assert_eq!(details.bpm_min, Some(120.0));
    assert_eq!(peer.beatmap_details(&revision)?, Some(details));
    assert!(details.ss_pp.is_some_and(|pp| pp > 0.0));
    assert!(peer.beatmap_details("invalid revision").is_err());

    fs::write(&path, [&map[..], b"\n// Different revision\n"].concat())?;
    assert!(peer.beatmap_details(&revision)?.is_none());
    assert_eq!(peer.play_count()?, 0);
    Ok(())
}

#[test]
fn mapset_filter_uses_exact_published_siblings_before_counting_and_paging() -> Test {
    let tmp = tempdir()?;
    let stable = tmp.path().join("stable");
    let songs = stable.join("Songs");
    let easy = song(&stable, "Easy")?;
    let hard = song(&stable, "Hard")?;
    let unrelated = song(&stable, "Other")?;
    fs::create_dir(songs.join("Set"))?;
    for name in ["Easy.osu", "Hard.osu"] {
        fs::rename(songs.join(name), songs.join("Set").join(name))?;
    }
    let profile = Profile::open(&tmp.path().join("app"))?;
    profile.add(Installation::Stable(&stable, None))?;
    profile.refresh_beatmaps()?;
    let mut query = Query {
        mapset: Some(easy.to_ascii_uppercase()),
        limit: 1,
        ..Query::default()
    };
    let first = profile.beatmaps(&query)?;
    assert_eq!((first.total, first.items.len()), (2, 1));
    query.offset = 1;
    let second = profile.beatmaps(&query)?;
    assert_eq!(second.total, 2);
    assert_ne!(first.items[0].revision, second.items[0].revision);
    assert_ne!(first.items[0].revision, unrelated);
    assert_ne!(second.items[0].revision, unrelated);

    query.offset = 0;
    query.search = "Hard".into();
    assert_eq!(profile.beatmaps(&query)?.items[0].revision, hard);
    query.revision = easy;
    assert!(profile.beatmaps(&query).is_err());
    query.revision.clear();
    query.mapset = Some("invalid".into());
    assert!(profile.beatmaps(&query).is_err());
    Ok(())
}

#[test]
fn mapset_membership_must_come_from_the_selected_installation_or_client() -> Test {
    let tmp = tempdir()?;
    let together = tmp.path().join("together");
    let separate = tmp.path().join("separate");
    for (root, split) in [(&together, false), (&separate, true)] {
        for difficulty in ["Easy", "Hard"] {
            song(root, difficulty)?;
            let songs = root.join("Songs");
            let folder = songs.join(if split { difficulty } else { "Both" });
            fs::create_dir_all(&folder)?;
            let name = format!("{difficulty}.osu");
            fs::rename(songs.join(&name), folder.join(&name))?;
        }
    }
    let shared = tmp.path().join("shared");
    let profile = Profile::open_shared(&tmp.path().join("app"), &shared)?;
    profile.add(Installation::Stable(&together, None))?;
    profile.add(Installation::Stable(&separate, None))?;
    profile.refresh_beatmaps()?;
    let sources = profile.sources()?;
    let easy = format!(
        "{:x}",
        md5::compute(fs::read(together.join("Songs/Both/Easy.osu"))?)
    );
    let mut query = Query {
        mapset: Some(easy.clone()),
        ..Query::default()
    };
    assert_eq!(profile.beatmaps(&query)?.total, 2);
    query.installation = sources[0].id();
    assert_eq!(profile.beatmaps(&query)?.total, 2);
    query.installation = sources[1].id();
    let isolated = profile.beatmaps(&query)?;
    assert_eq!(isolated.total, 1);
    assert_eq!(isolated.items[0].revision, easy);

    // Model the grouping as a lazer set in the published projection. Both
    // revisions remain installed for stable in different folders.
    let db = rusqlite::Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    db.execute(
        "UPDATE catalog_sets SET installation='lazer-fixture' WHERE installation=?1",
        [sources[0].id()],
    )?;
    db.execute(
        "UPDATE catalog_members SET installation='lazer-fixture' WHERE installation=?1",
        [sources[0].id()],
    )?;
    query.installation.clear();
    query.kind = Some("stable".into());
    let stable = profile.beatmaps(&query)?;
    assert_eq!(stable.total, 1);
    assert_eq!(stable.items[0].revision, easy);
    query.kind = Some("lazer".into());
    assert_eq!(profile.beatmaps(&query)?.total, 2);
    Ok(())
}

#[test]
fn shared_pages_and_audio_work_without_importing_another_hosts_scores() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let a = root.join("stable");
    let b = root.join("other");
    let id = song(&a, "Easy")?;
    song(&b, "Easy")?;
    song(&b, "Hard")?;
    CollectionList {
        version: 20250107,
        collections: vec![Collection {
            name: Some("Songs".into()),
            beatmap_hashes: vec![Some(id.clone())],
        }],
    }
    .to_file(a.join("collection.db"))?;
    let shared = root.join("folders");
    let first = Profile::open_shared(&root.join("first"), &shared)?;
    let peer = Profile::open_shared(&root.join("second"), &shared)?;
    first.add(Installation::Stable(&a, None))?;
    first.add(Installation::Stable(&b, None))?;
    assert_eq!(first.refresh_beatmaps()?.warnings, 0);
    let default = Query::default();
    let page = peer.beatmaps(&default)?;
    assert_eq!((page.total, page.items.len()), (2, 2));
    let item = peer
        .beatmaps(&Query {
            search: "painter ÉTÉ easy".into(),
            revision: id.to_ascii_uppercase(),
            ..Query::default()
        })?
        .items
        .remove(0);
    assert_eq!(item.installations.len(), 2);
    assert_eq!(item.mode, Some(0));
    let mut scoped = Query {
        search: "Painter".into(),
        mode: Some(0),
        kind: Some("stable".into()),
        collection: peer.collections()?[0].id.clone(),
        ..Query::default()
    };
    assert_eq!(peer.beatmaps(&scoped)?.total, 1);
    scoped.collection_revision = Some(peer.collections()?[0].revision.clone());
    assert_eq!(peer.beatmaps(&scoped)?.total, 1);
    scoped.collection_revision = Some("0".repeat(32));
    assert!(peer.beatmaps(&scoped).is_err());
    scoped.collection_revision = None;
    scoped.mode = Some(3);
    assert_eq!(peer.beatmaps(&scoped)?.total, 0);
    scoped.mode = Some(0);
    scoped.kind = Some("lazer".into());
    assert_eq!(peer.beatmaps(&scoped)?.total, 0);
    scoped.kind = Some("*".into());
    assert!(peer.beatmaps(&scoped).is_err());
    scoped.kind = None;
    scoped.mode = Some(4);
    assert!(peer.beatmaps(&scoped).is_err());
    assert_eq!(
        peer.beatmaps(&Query {
            installation: first.sources()?[0].id(),
            search: "Été".into(),
            revision: id.clone(),
            collection: peer.collections()?[0].id.clone(),
            ..Query::default()
        })?
        .total,
        1
    );
    assert!(item.has_audio);
    assert_eq!(
        peer.beatmaps(&Query {
            installation: first.sources()?[0].id(),
            ..Query::default()
        })?
        .total,
        1
    );
    assert_eq!(
        peer.beatmaps(&Query {
            collection: peer.collections()?[0].id.clone(),
            ..Query::default()
        })?
        .items[0]
            .revision,
        id
    );
    assert_eq!(
        peer.beatmaps(&Query {
            limit: 1,
            offset: 1,
            ..Query::default()
        })?
        .items[0]
            .revision,
        page.items[1].revision
    );
    assert_eq!(peer.play_count()?, 0);
    assert!(
        peer.songs(&SongQuery {
            limit: 10,
            ..Default::default()
        })?
        .total
            > 0
    );
    assert_eq!(
        peer.song_bytes(&id)?.as_deref(),
        Some(b"OggSmusic".as_slice())
    );
    let bytes = fs::read(b.join("Songs/Easy.osu"))?;
    fs::remove_file(a.join("Songs/Easy.osu"))?;
    assert_eq!(peer.beatmap_bytes(&id)?, Some(bytes));
    fs::write(b.join("Songs/Easy.osu"), b"changed")?;
    assert!(peer.beatmap_bytes(&id)?.is_none());
    let db = rusqlite::Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('scores','plays')",
            [],
            |r| r.get::<_, u32>(0)
        )?,
        0
    );
    db.execute_batch("BEGIN IMMEDIATE; DELETE FROM catalog_revisions;")?;
    assert_eq!(peer.beatmaps(&default)?.total, 2);
    db.execute_batch("ROLLBACK;")?;
    first.remove(1)?;
    assert!(peer.beatmaps(&default).is_err());
    assert!(peer.song_bytes(&id)?.is_none());
    first.refresh_beatmaps()?;
    assert_eq!(peer.beatmaps(&default)?.total, 0);
    Ok(())
}

#[test]
fn standalone_catalog_is_local_and_search_is_bounded() -> Test {
    let tmp = tempdir()?;
    let home = tmp.path().join("solo");
    let a = tmp.path().join("game");
    let id = song(&a, "Hard")?;
    let app = Profile::open(&home)?;
    app.add(Installation::Stable(&a, None))?;
    assert!(app.beatmaps(&Query::default()).is_err());
    app.refresh_beatmaps()?;
    assert_eq!(app.beatmaps(&Query::default())?.items[0].revision, id);
    for q in [
        Query {
            limit: 101,
            ..Query::default()
        },
        Query {
            installation: "missing".into(),
            ..Query::default()
        },
        Query {
            search: "x ".repeat(33),
            ..Query::default()
        },
        Query {
            revision: "../foo".into(),
            ..Query::default()
        },
    ] {
        assert!(app.beatmaps(&q).is_err());
    }
    Ok(())
}

#[test]
fn offline_and_malformed_collection_sources_do_not_block_available_music() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let active = root.join("active");
    let away = root.join("away");
    let first_hash = song(&active, "Easy")?;
    song(&away, "Other")?;
    let shared = root.join("folders");
    let host = Profile::open_shared(&root.join("host"), &shared)?;
    let peer = Profile::open_shared(&root.join("peer"), &shared)?;
    host.add(Installation::Stable(&active, None))?;
    host.add(Installation::Stable(&away, None))?;
    fs::write(active.join("collection.db"), b"truncated")?;
    fs::rename(&away, root.join("disconnected"))?;
    assert_eq!(host.refresh_music()?.warnings, 2);
    let page = peer.beatmaps(&Query::default())?;
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].revision, first_hash);
    CollectionList {
        version: 20250107,
        collections: vec![Collection {
            name: Some("Keep".into()),
            beatmap_hashes: vec![Some(first_hash.clone())],
        }],
    }
    .to_file(active.join("collection.db"))?;
    assert_eq!(host.refresh_collections()?.warnings, 1);
    let saved = peer.collections()?.remove(0);
    assert_eq!(serde_json::to_value(&saved)?["client"], "stable");
    fs::write(active.join("collection.db"), b"truncated")?;
    fs::rename(root.join("disconnected"), &away)?;
    assert_eq!(peer.refresh_music()?.warnings, 1);
    assert_eq!(host.collections()?[0].revision, saved.revision);
    assert_eq!(host.beatmaps(&Query::default())?.total, 2);
    assert_eq!(
        host.collection_members(&saved.id, &saved.revision)?.len(),
        16
    );
    Ok(())
}

#[test]
fn catalog_search_and_file_lookup_stay_in_sync_with_private_recovery() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let shared = root.join("folders");
    let host = Profile::open_shared(&root.join("host"), &shared)?;
    let peer = Profile::open_shared(&root.join("peer"), &shared)?;
    let install = root.join("stable");
    let secret = root.join("recovered");
    song(&install, "Old")?;
    let hidden = song(&secret, "Private")?;
    host.add(Installation::Stable(&install, None))?;
    let db = rusqlite::Connection::open(host.database())?;
    db.execute(
        "INSERT INTO metadata VALUES('download_songs',?1)",
        [secret.join("Songs").to_str().ok_or("invalid path")?],
    )?;
    host.refresh_music()?;
    assert_eq!(peer.beatmaps(&Query::default())?.total, 1);
    assert!(peer.beatmap_bytes(&hidden)?.is_none());
    let new = song(&install, "New")?;
    peer.refresh_music()?;
    assert_eq!(host.beatmaps(&Query::default())?.total, 2);
    assert!(host.beatmap_bytes(&new)?.is_some());
    assert!(host.song_bytes(&new)?.is_some());
    assert!(host.song_bytes(&hidden)?.is_some());
    Ok(())
}

#[test]
fn card_details_share_cache_and_invalidate_only_changed_revisions() -> Test {
    let tmp = tempdir()?;
    let shared = tmp.path().join("shared");
    let stable = tmp.path().join("stable");
    let first = Profile::open_shared(&tmp.path().join("one"), &shared)?;
    let second = Profile::open_shared(&tmp.path().join("two"), &shared)?;
    let a = song(&stable, "A")?;
    let b = song(&stable, "B")?;
    first.add(Installation::Stable(&stable, None))?;
    first.refresh_beatmaps()?;
    assert!(first.beatmap_card_details(&vec![a.clone(); 17]).is_err());
    assert!(
        first
            .beatmap_card_details(&[a.clone(), "../invalid".into()])
            .is_err()
    );
    let one = first.beatmap_details(&a)?.ok_or("missing map")?;
    let db = rusqlite::Connection::open(shared.join("beatmaps-v1.sqlite"))?;
    let count = || {
        db.query_row("SELECT count(*) FROM catalog_details", [], |r| {
            r.get::<_, i64>(0)
        })
    };
    assert_eq!(count()?, 1);
    let items = second.beatmap_card_details(&[a.clone(), b.clone(), a.clone(), "f".repeat(32)])?;
    assert_eq!(items.len(), 4);
    assert_eq!(items[0], Some(one));
    assert_eq!(items[2], items[0]);
    assert!(items[1].is_some() && items[3].is_none());
    assert_eq!(count()?, 2);
    db.execute_batch("CREATE TABLE writes(hash TEXT); CREATE TRIGGER track AFTER INSERT ON catalog_details BEGIN INSERT INTO writes VALUES(new.hash);END;
    CREATE TABLE map_writes(hash TEXT); CREATE TRIGGER changes AFTER UPDATE ON beatmap_files BEGIN INSERT INTO map_writes VALUES(new.hash);END;")?;
    let path = stable.join("Songs/A.osu");
    let text =
        "osu file format v14\n[Metadata]\nTitle:Changed\nVersion:A\n[Difficulty]\nCircleSize:6\n";
    fs::write(&path, text)?;
    assert_eq!(
        second.beatmap_card_details(std::slice::from_ref(&a))?,
        vec![None]
    );
    first.refresh_beatmaps()?;
    assert_eq!(count()?, 1);
    let changed = format!("{:x}", md5::compute(text));
    let page = second.beatmap_card_details(&[b.clone(), a, changed.clone()])?;
    assert_eq!(page[0], items[1]);
    assert_eq!(page[1], None);
    assert_eq!(page[2].ok_or("changed map")?.cs, 6.0);
    assert_eq!(count()?, 2);
    for table in ["writes", "map_writes"] {
        let hashes: String = db.query_row(
            &format!("SELECT group_concat(hash) FROM {table}"),
            [],
            |r| r.get(0),
        )?;
        assert_eq!(hashes, changed);
    }
    db.execute_batch("DROP TABLE catalog_details; CREATE TABLE catalog_details(broken TEXT)")?;
    song(&stable, "C")?;
    first.refresh_beatmaps()?;
    assert!(second.beatmap_details(&b)?.is_some());
    Ok(())
}
