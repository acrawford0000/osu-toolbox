//! Public Beatmap Explorer workflow against synthetic, score-free installations.
use osu_db::{CollectionList, collection::Collection};
use score_engine::{
    Installation, Profile,
    catalog::{AtlasFilter, Query},
};
use std::{error::Error, fmt::Write, fs, path::Path};
use tempfile::tempdir;

type Test<T = ()> = Result<T, Box<dyn Error>>;
const ELIGIBLE: u32 = 1 << 31;

fn difficulty(path: &Path, title: &str, version: &str, mode: u8) -> Test<String> {
    fs::create_dir_all(path.parent().ok_or("missing set folder")?)?;
    let mut text = format!(
        "osu file format v14\n[General]\nMode:{mode}\nAudioFilename: music.ogg\n\
         [Metadata]\nTitle:{title}\nArtist:Summer\nArtistUnicode:Été\nCreator:Ink\n\
         Version:{version}\nBeatmapID:42\nBeatmapSetID:17\n\
         [Events]\n0,0,\"cover.png\",0,0\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n"
    );
    for i in 0..81 {
        writeln!(text, "36,180,{},1,0,0:0:0:0:", 1000 + i * 125)?;
    }
    fs::write(path, &text)?;
    Ok(format!("{:x}", md5::compute(text)))
}

fn collection(root: &Path, hashes: &[&str]) -> Test {
    CollectionList {
        version: 20250107,
        collections: vec![Collection {
            name: Some("Practice".into()),
            beatmap_hashes: hashes.iter().map(|hash| Some((*hash).to_owned())).collect(),
        }],
    }
    .to_file(root.join("collection.db"))?;
    Ok(())
}

#[test]
fn title_alias_masks_preserve_the_atlas_order_and_original_title() -> Test {
    let tmp = tempdir()?;
    let stable = tmp.path().join("stable");
    let set = stable.join("Songs/Set");
    let hash = difficulty(&set.join("a.osu"), "千本桜", "Normal", 0)?;
    difficulty(&set.join("b.osu"), "Another", "Hard", 0)?;
    let p = Profile::open(tmp.path())?;
    p.add(Installation::Stable(&stable, None))?;
    p.refresh_beatmaps()?;
    let (token, points) = atlas(&p)?;
    let masks = p.beatmap_matches(
        &token,
        &AtlasFilter {
            search: "千本 SENBONZAKURA Ink".into(),
            ..Default::default()
        },
    )?;
    assert_eq!(points.len(), 2);
    for (row, bits) in points.iter().zip(masks.as_chunks::<4>().0) {
        assert_eq!(
            u32::from_le_bytes(*bits),
            ELIGIBLE | if row.hash == hash { 7 } else { 4 }
        );
    }
    let rows = p.beatmap_rows(&token, &[hash])?;
    assert_eq!(rows[0].title, "千本桜");
    assert_eq!(rows[0].title_reading.as_deref(), Some("senbonzakura"));
    Ok(())
}

#[derive(serde::Deserialize)]
struct Header {
    token: String,
    tags: Vec<Vec<String>>,
}

struct Point {
    hash: String,
    mode: u8,
    origin: u8,
    tags: Vec<String>,
}

// Decode the public wire format independently of the native encoder.
fn atlas(profile: &Profile) -> Test<(String, Vec<Point>)> {
    let bytes = profile.beatmap_atlas()?;
    let (size, payload) = bytes.split_first_chunk::<4>().ok_or("missing header")?;
    let (json, data) = payload
        .split_at_checked(u32::from_le_bytes(*size) as usize)
        .ok_or("truncated header")?;
    let header: Header = serde_json::from_slice(json)?;
    assert!(!header.token.is_empty());
    let (records, trailing) = data.as_chunks::<20>();
    assert!(trailing.is_empty());
    let mut points = Vec::with_capacity(records.len());
    for record in records {
        let index = u16::from_le_bytes([record[18], record[19]]);
        points.push(Point {
            hash: format!("{:x}", md5::Digest(record[..16].try_into()?)),
            mode: record[16],
            origin: record[17],
            tags: header.tags[usize::from(index)].clone(),
        });
    }
    Ok((header.token, points))
}

fn stale(profile: &Profile, token: &str, hash: &str) {
    assert!(
        profile
            .beatmap_matches(token, &AtlasFilter::default())
            .is_err()
    );
    assert!(profile.beatmap_rows(token, &[hash.to_owned()]).is_err());
    assert!(profile.difficulty_set(token, hash, "", 0).is_err());
}

#[test]
fn base_comparisons_use_completed_batches_and_exclude_unknowns_without_scores() -> Test {
    const UNKNOWN: u32 = 1 << 30;
    let tmp = tempdir()?;
    let stable = tmp.path().join("stable");
    let set = stable.join("Songs/Set");
    for i in 0..18 {
        let path = set.join(format!("{i}.osu"));
        difficulty(&path, &format!("Glow {i:02}"), "Normal", 0)?;
        let map = fs::read_to_string(&path)?.replace(
            "[Events]",
            "[Difficulty]\nApproachRate:9.1\nOverallDifficulty:8\nCircleSize:4\nHPDrainRate:6\n[Events]",
        );
        fs::write(path, map)?;
    }
    let p = Profile::open(tmp.path())?;
    p.add(Installation::Stable(&stable, None))?;
    p.refresh_beatmaps()?;
    let (token, points) = atlas(&p)?;
    assert_eq!(points.len(), 18);
    let masks = |query: &AtlasFilter| -> Test<Vec<u32>> {
        Ok(p.beatmap_matches(&token, query)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| u32::from_le_bytes(*bytes))
            .collect())
    };
    let mut query: AtlasFilter = serde_json::from_value(serde_json::json!({
        "search":"glow",
        "comparisons":[
            {"field":"stars","operator":"!=","value":0},
            {"field":"ar","operator":"=","value":9.1},
            {"field":"od","operator":">=","value":8},
            {"field":"cs","operator":"<=","value":4},
            {"field":"hp","operator":"<","value":7}
        ]
    }))?;
    assert_eq!(masks(&query)?, vec![UNKNOWN | 1; 18]);
    let mut picker = Query {
        search: query.search.clone(),
        comparisons: query.comparisons.clone(),
        installation: p.sources()?[0].id(),
        kind: Some("stable".into()),
        mode: Some(0),
        limit: 3,
        offset: 14,
        ..Default::default()
    };
    let empty = p.beatmaps(&picker)?;
    assert_eq!((empty.total, empty.unknown, empty.items.len()), (0, 18, 0));
    assert!(p.index_beatmap_details(|done, _| done == 16)?);
    let partial = masks(&query)?;
    let page = p.beatmaps(&picker)?;
    assert_eq!((page.total, page.unknown, page.items.len()), (16, 2, 2));
    let ordered: Vec<_> = points
        .iter()
        .zip(&partial)
        .filter(|(_, mask)| **mask & ELIGIBLE != 0)
        .map(|(point, _)| &point.hash)
        .collect();
    assert_eq!(
        page.items
            .iter()
            .map(|item| &item.revision)
            .collect::<Vec<_>>(),
        ordered[14..]
    );
    picker.descending = true;
    picker.sort = score_engine::catalog::Sort::Artist;
    picker.offset = 0;
    picker.limit = 1;
    let mut by_hash = ordered;
    by_hash.sort();
    assert_eq!(&p.beatmaps(&picker)?.items[0].revision, by_hash[15]);
    assert_eq!(
        partial
            .iter()
            .filter(|&&mask| mask == (ELIGIBLE | 1))
            .count(),
        16
    );
    // An already indexed revision remains searchable offline. A never-indexed
    // one cannot pass even the != condition when its bytes are unavailable.
    for value in [ELIGIBLE, UNKNOWN] {
        let index = partial
            .iter()
            .position(|&mask| mask == (value | 1))
            .ok_or("mask")?;
        fs::remove_file(set.join(format!("{index}.osu")))?;
    }
    assert!(!p.index_beatmap_details(|_, _| false)?);
    let resumed = p.beatmaps(&picker)?;
    assert_eq!((resumed.total, resumed.unknown), (17, 1));
    picker.mode = Some(1);
    assert_eq!(p.beatmaps(&picker)?.unknown, 0);
    picker.mode = None;
    assert_eq!(
        masks(&query)?
            .iter()
            .filter(|&&mask| mask == (ELIGIBLE | 1))
            .count(),
        17
    );
    query.search.clear();
    query.comparisons = serde_json::from_str(r#"[{"field":"ar","operator":">","value":9.1}]"#)?;
    picker.comparisons = query.comparisons.clone();
    let excluded = p.beatmaps(&picker)?;
    assert_eq!((excluded.total, excluded.unknown), (0, 1));
    picker.comparisons = vec![query.comparisons[0]; 65];
    assert!(p.beatmaps(&picker).is_err());
    assert!(masks(&query)?.iter().all(|mask| mask & ELIGIBLE == 0));
    query.search = "glow ".repeat(31);
    assert!(p.beatmap_matches(&token, &query).is_err());
    assert_eq!(p.play_count()?, 0);
    Ok(())
}

#[test]
fn point_order_and_word_masks_match_catalog_rows_and_exact_membership() -> Test {
    let tmp = tempdir()?;
    let a = tmp.path().join("first");
    let b = tmp.path().join("second");
    let shared = difficulty(&a.join("Songs/Set/drums.osu"), "Glow", "Hard", 1)?;
    let easy = difficulty(&a.join("Songs/Set/easy.osu"), "Glow", "Easy", 0)?;
    let rain = difficulty(&b.join("Songs/Set/rain.osu"), "Alpha", "Rain", 2)?;
    let keys = difficulty(&b.join("Songs/Other/keys.osu"), "Zen", "Keys", 3)?;
    fs::copy(a.join("Songs/Set/drums.osu"), b.join("Songs/Set/drums.osu"))?;
    collection(&a, &[&easy, &shared, &shared])?;
    let p = Profile::open(tmp.path())?;
    p.add(Installation::Stable(&a, None))?;
    p.add(Installation::Stable(&b, None))?;
    assert!(p.beatmap_atlas()?.is_empty());
    p.refresh_beatmaps()?;
    let (token, points) = atlas(&p)?;
    let page = p.beatmaps(&Query::default())?;
    assert_eq!((page.total, points.len()), (4, 4));
    let saved = p.create_collection_from_hashes(
        "Practice",
        &[keys.clone(), rain.clone(), keys.clone(), "ff".repeat(16)],
    )?;
    let id = saved.version.id;
    p.save_collection_copy(&id, 1, "Cleared", &[])?;
    for (version, total) in [(1, 2), (2, 0)] {
        let collection = format!("copy:{id}:{version}");
        let masks = p.beatmap_matches(
            &token,
            &AtlasFilter {
                collection: collection.clone(),
                ..Default::default()
            },
        )?;
        let eligible: Vec<_> = masks
            .as_chunks::<4>()
            .0
            .iter()
            .map(|mask| u32::from_le_bytes(*mask) & ELIGIBLE != 0)
            .collect();
        assert_eq!(eligible, [version == 1, false, false, version == 1]);
        let auto = p.beatmaps(&Query {
            collection,
            collection_revision: Some(version.to_string()),
            limit: 1,
            offset: 1,
            ..Default::default()
        })?;
        assert_eq!(auto.total, total);
        if version == 1 {
            assert_eq!(auto.items[0].revision, keys);
        } else {
            assert!(auto.items.is_empty());
        }
    }
    assert_eq!(points[0].hash, rain);
    assert_eq!(points[3].hash, keys);
    assert!(points[1].hash < points[2].hash);
    // Low bits, starting at bit 0, correspond to Été, Glow, Ink, Hard, Summer and Rain.
    let expected = [
        (&easy, 0, 0b010111),
        (&shared, 1, 0b011111),
        (&rain, 2, 0b110101),
        (&keys, 3, 0b010101),
    ];
    let second = p.sources()?[1].id();
    let list = p.collections()?.remove(0).id;
    for (installation, collection) in [("", ""), (&second, ""), ("", &list), (&second, &list)] {
        let filter = AtlasFilter {
            installation: installation.into(),
            collection: collection.into(),
            search: "  ÉTÉ  gloW Ink Hard SUMMER rain ".into(),
            ..AtlasFilter::default()
        };
        let masks = p.beatmap_matches(&token, &filter)?;
        let (words, trailing) = masks.as_chunks::<4>();
        assert!(trailing.is_empty());
        assert_eq!(words.len(), points.len());
        for ((point, item), bits) in points.iter().zip(&page.items).zip(words) {
            assert_eq!(point.hash, item.revision);
            assert_eq!(point.origin, 0);
            assert!(point.tags.is_empty());
            let (_, mode, mask) = expected
                .iter()
                .find(|(id, _, _)| **id == point.hash)
                .ok_or("unexpected point")?;
            assert_eq!(point.mode, *mode);
            let eligible = (installation.is_empty() || point.hash != easy)
                && (collection.is_empty() || point.hash == easy || point.hash == shared);
            assert_eq!(
                u32::from_le_bytes(*bits),
                if eligible { ELIGIBLE | mask } else { 0 }
            );
        }
    }
    let rows = p.beatmap_rows(&token, &[keys.clone(), shared.clone(), rain.clone()])?;
    assert_eq!(rows[1].installations.len(), 2);
    assert_eq!(
        rows.into_iter().map(|r| r.revision).collect::<Vec<_>>(),
        [keys, shared, rain]
    );
    let longest = AtlasFilter {
        search: "Ink ".repeat(31),
        ..Default::default()
    };
    assert_eq!(p.beatmap_matches(&token, &longest)?, [0xff; 4 * 4]);
    assert_eq!(p.play_count()?, 0);
    Ok(())
}

#[test]
fn legacy_snapshot_preserves_unknown_modes_and_unverified_siblings_until_refresh() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    let folders = tmp.path().join("folders");
    let set = game.join("Songs/Set");
    let selected = difficulty(&set.join("keys.osu"), "Snow", "Keys", 3)?;
    difficulty(&set.join("rain.osu"), "Snow", "Rain", 2)?;
    let p = Profile::open_shared(&tmp.path().join("host"), &folders)?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;

    let db = rusqlite::Connection::open(folders.join("beatmaps-v1.sqlite"))?;
    db.execute_batch(
        "DROP TABLE catalog_modes; DROP TABLE catalog_sets;
         UPDATE metadata SET data='legacy' WHERE key='catalog_commit';",
    )?;
    let (old, points) = atlas(&p)?;
    assert_eq!(points.len(), 2);
    assert!(points.iter().all(|point| point.mode == 255));
    let single = p.difficulty_set(&old, &selected, "", 0)?;
    assert_eq!((single.total, single.items.len()), (1, 1));
    assert_eq!(single.items[0].revision, selected);
    assert!(!db.table_exists(None, "catalog_modes")?);
    assert!(!db.table_exists(None, "catalog_sets")?);

    p.refresh_beatmaps()?;
    stale(&p, &old, &selected);
    let (fresh, points) = atlas(&p)?;
    assert_eq!(
        points
            .iter()
            .find(|point| point.hash == selected)
            .map(|p| p.mode),
        Some(3)
    );
    assert_eq!(p.difficulty_set(&fresh, &selected, "", 0)?.total, 2);
    Ok(())
}

#[test]
fn set_membership_and_media_use_the_exact_revision_and_current_grants() -> Test {
    let tmp = tempdir()?;
    let folders = tmp.path().join("folders");
    let host = Profile::open_shared(&tmp.path().join("host"), &folders)?;
    let peer = Profile::open_shared(&tmp.path().join("peer"), &folders)?;
    let a = tmp.path().join("first");
    let b = tmp.path().join("second");
    let first = a.join("Songs/Frozen");
    let second = b.join("Songs/Copy");
    let shared = difficulty(&first.join("hard.osu"), "Glow", "Hard", 0)?;
    let sibling = difficulty(&second.join("easy.osu"), "Glow", "Easy", 3)?;
    fs::copy(first.join("hard.osu"), second.join("hard.osu"))?;
    // Same online ID, title, difficulty and creator. Only the bytes differ.
    let mut edited = fs::read(first.join("hard.osu"))?;
    edited.extend_from_slice(b"// edited locally\n");
    fs::write(first.join("edit.osu"), &edited)?;
    let edit = format!("{:x}", md5::compute(edited));
    difficulty(&a.join("Songs/Unrelated/other.osu"), "Glow", "Other", 2)?;
    let cover = b"\x89PNG\r\n\x1a\nfixture";
    fs::write(second.join("cover.png"), cover)?;
    fs::write(second.join("music.ogg"), b"OggSfixture")?;
    host.add(Installation::Stable(&a, None))?;
    host.add(Installation::Stable(&b, None))?;
    host.refresh_beatmaps()?;
    let (token, points) = atlas(&peer)?;
    assert_eq!(points.len(), 4);
    let ids = host.sources()?;
    for (id, other) in [(ids[0].id(), &edit), (ids[1].id(), &sibling)] {
        let set = peer.difficulty_set(&token, &shared, &id, 0)?;
        assert_eq!(set.installation, id);
        assert_eq!((set.total, set.items.len()), (2, 2));
        assert_eq!(set.items[0].revision, shared);
        assert_eq!(&set.items[1].revision, other);
    }
    assert_eq!(
        peer.beatmap_cover(&shared)?.as_deref(),
        Some(cover.as_slice())
    );
    assert_eq!(
        peer.song_bytes(&shared)?.as_deref(),
        Some(b"OggSfixture".as_slice())
    );
    assert!(peer.beatmap_cover(&edit)?.is_none());
    assert!(peer.song_bytes(&edit)?.is_none());
    assert_eq!(peer.play_count()?, 0);

    fs::copy(first.join("hard.osu"), a.join("Songs/Unrelated/double.osu"))?;
    host.refresh_beatmaps()?;
    stale(&peer, &token, &shared);
    let (fresh, points) = atlas(&peer)?;
    assert_eq!(points.len(), 4);
    let ambiguous = peer.difficulty_set(&fresh, &shared, &ids[0].id(), 0)?;
    assert_eq!(ambiguous.total, 1);
    assert_eq!(ambiguous.items[0].revision, shared);
    host.remove(1)?;
    stale(&peer, &fresh, &shared);
    assert!(peer.beatmap_atlas()?.is_empty());
    assert!(peer.beatmap_cover(&shared)?.is_none());
    assert!(peer.song_bytes(&shared)?.is_none());
    Ok(())
}

#[test]
fn tag_and_collection_changes_expire_snapshots_without_a_map_rescan() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    let songs = game.join("Songs");
    let drum = difficulty(&songs.join("drum.osu"), "Morning", "Mono", 1)?;
    collection(&game, &[&drum])?;
    let p = Profile::open(tmp.path())?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    let (initial, _) = atlas(&p)?;
    let new = difficulty(&songs.join("later.osu"), "Later", "Other", 2)?;
    collection(&game, &[&new])?;
    p.refresh_collections()?;
    stale(&p, &initial, &drum);
    let (updated, current) = atlas(&p)?;
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].origin, 0);
    assert!(!p.analyze_beatmaps(|_, total| {
        assert_eq!(total, 1);
        false
    })?);
    stale(&p, &updated, &drum);
    let (analyzed, tagged) = atlas(&p)?;
    assert_eq!(tagged.len(), 1);
    assert_eq!(tagged[0].hash, drum);
    assert_eq!(tagged[0].origin, 2);
    assert!(tagged[0].tags.iter().any(|name| name == "style/mono-heavy"));
    assert!(!p.analyze_beatmaps(|_, _| false)?);
    assert_eq!(atlas(&p)?.0, analyzed);
    assert!(
        p.beatmap_rows(&analyzed, std::slice::from_ref(&new))
            .is_err()
    );
    p.refresh_beatmaps()?;
    stale(&p, &analyzed, &drum);
    let (token, all) = atlas(&p)?;
    assert_eq!(all.len(), 2);
    assert_eq!(p.beatmap_rows(&token, &[new])?[0].title, "Later");
    assert_eq!(p.play_count()?, 0);
    Ok(())
}

#[test]
fn empty_publication_is_distinct_and_large_sets_have_bounded_pages() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    let set = game.join("Songs/Set");
    fs::create_dir_all(&set)?;
    let p = Profile::open(tmp.path())?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    let (empty, points) = atlas(&p)?;
    assert!(points.is_empty());
    assert!(
        p.beatmap_matches(&empty, &AtlasFilter::default())?
            .is_empty()
    );
    let mut hashes = Vec::new();
    for n in 0..101 {
        hashes.push(difficulty(
            &set.join(format!("{n}.osu")),
            "Many",
            &n.to_string(),
            0,
        )?);
    }
    p.refresh_beatmaps()?;
    let (token, points) = atlas(&p)?;
    assert_eq!(points.len(), 101);
    hashes.sort_unstable();
    let selected = &hashes[100];
    let first = p.difficulty_set(&token, selected, "", 0)?;
    let last = p.difficulty_set(&token, selected, "", 100)?;
    assert_eq!(
        (first.total, first.items.len(), last.total, last.items.len()),
        (101, 100, 101, 1)
    );
    assert_eq!(&first.items[0].revision, selected);
    assert_eq!(last.items[0].revision, hashes[99]);
    assert_eq!(p.beatmap_rows(&token, &hashes[..100])?.len(), 100);
    assert!(p.beatmap_rows(&token, &hashes).is_err());
    assert!(p.beatmap_rows(&token, &["not a hash".into()]).is_err());
    assert!(p.beatmap_cover("../music.ogg").is_err());
    assert!(p.difficulty_set(&token, "bad", "", 0).is_err());
    assert!(p.difficulty_set(&token, selected, "", usize::MAX).is_err());
    for filter in [
        AtlasFilter {
            search: "word ".repeat(32),
            ..Default::default()
        },
        AtlasFilter {
            search: "x".repeat(1025),
            ..Default::default()
        },
        AtlasFilter {
            installation: "x".repeat(129),
            ..Default::default()
        },
        AtlasFilter {
            collection: "f".repeat(33),
            ..Default::default()
        },
    ] {
        assert!(p.beatmap_matches(&token, &filter).is_err());
    }
    Ok(())
}
