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
