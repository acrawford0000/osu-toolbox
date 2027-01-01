//! Synthetic, offline, multi-host audit regression tests.
use score_engine::{Installation, Profile, catalog::audit::Query};
use std::{error::Error, fs};
use tempfile::tempdir;
type Test = Result<(), Box<dyn Error>>;
const MAP: &str = "osu file format v14\n[General]\nAudioFilename: song.ogg\n[Metadata]\nArtist:Mira Vale\nTitle:Glass Harbor\nVersion:Expert\nCreator:Painter\n";
#[test]
fn audit_title_readings_match_before_paging_and_respect_hidden_metadata() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("stable");
    let songs = game.join("Songs");
    fs::create_dir_all(&songs)?;
    for (i, title) in ["夜の歌", "夜の歌", "private/夜の歌"].iter().enumerate() {
        let text = MAP
            .replace(
                "Title:Glass Harbor",
                &format!("Title:Night song\nTitleUnicode:{title}"),
            )
            .replace("Expert", &format!("Expert {i}"));
        fs::write(songs.join(format!("{i}.osu")), text)?;
    }
    let p = Profile::open_shared(&tmp.path().join("profile"), &tmp.path().join("registry"))?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    for i in 0..3 {
        fs::write(songs.join(format!("{i}.osu")), "modified")?;
    }
    let inv = p.audit_inventory()?;
    let report = p.audit_beatmaps(&inv.token, "", None, |_, _| true)?;
    let query = |search: &str| {
        report.page(&Query {
            kind: "changed".into(),
            search: search.into(),
            limit: 1,
            offset: 1,
            ..Query::default()
        })
    };
    let original = serde_json::to_value(query("夜の歌")?)?;
    assert_eq!(original["total"], 2);
    assert_eq!(
        serde_json::to_value(query("yorunouta 夜 Night")?)?,
        original
    );
    assert_eq!(original["items"][0]["titleReading"], "yoru no uta");
    assert_eq!(original["items"][0]["titleRomanized"], "Night song");
    assert_eq!(query("private")?.total, 0);
    Ok(())
}

#[test]
fn missing_copy_and_changed_copy_survive_readable_siblings() -> Test {
    let tmp = tempdir()?;
    let root = tmp.path();
    let home = root.join("registry");
    let publisher = Profile::open_shared(&root.join("one"), &home)?;
    let reader = Profile::open_shared(&root.join("two"), &home)?;
    assert!(reader.audit_inventory()?.token.is_empty());
    for name in ["private-a", "private-b"] {
        let dir = root.join(name);
        fs::create_dir_all(dir.join("Songs"))?;
        fs::write(dir.join("Songs/map.osu"), MAP)?;
        fs::write(dir.join("Songs/song.ogg"), b"fixture")?;
        publisher.add(Installation::Stable(&dir, None))?;
    }
    let songs = root.join("private-a/Songs");
    let a = songs.join("other.osu");
    fs::write(&a, MAP)?;
    publisher.refresh_beatmaps()?;
    let inv = reader.audit_inventory()?;
    assert_eq!(inv.sources, ["stable 1", "stable 2"]);
    let all = reader.audit_beatmaps(&inv.token, "", None, |_, _| true)?;
    let mut q = Query {
        limit: 7,
        ..Query::default()
    };
    let groups = serde_json::to_value(all.page(&q)?)?;
    assert_eq!(groups["items"][0]["kind"], "matching");
    assert_eq!(
        groups["items"][0]["copies"]
            .as_array()
            .ok_or("copies")?
            .len(),
        2
    );
    q.kind = "shared".into();
    assert_eq!(all.page(&q)?.total, 1);
    q.kind.clear();
    fs::remove_file(&a)?;
    fs::write(songs.join("map.osu"), MAP.replace("Expert", "Normal"))?;
    let next = reader.audit_beatmaps(&inv.token, "", None, |_, _| true)?;
    assert_eq!(next.summary(1).checked, 3);
    let result = serde_json::to_value(next.page(&q)?)?;
    assert_eq!(result["total"], 2);
    assert_eq!(result["items"][0]["kind"], "missing");
    assert_eq!(result["items"][1]["kind"], "changed");
    assert!(result.to_string().contains("readable"));
    assert!(!result.to_string().contains("private-a"));
    assert!(!result.to_string().contains("other.osu"));
    let id = result["items"][0]["id"].as_str().ok_or("id")?;
    fs::write(&a, MAP)?;
    let fixed = reader.audit_beatmaps(&inv.token, "", Some((&next, id)), |_, _| true)?;
    assert_eq!(fixed.page(&q)?.total, 1);
    assert!(
        reader
            .audit_beatmaps(&inv.token, "", None, |_, _| false)
            .is_err()
    );
    assert_eq!(next.page(&q)?.total, 2);
    let single = reader.audit_beatmaps(&inv.token, "stable 2", None, |_, _| true)?;
    assert_eq!(single.summary(2).checked, 1);
    assert_eq!(single.page(&q)?.total, 0);
    assert_eq!(reader.play_count()?, 0);
    assert_eq!(fs::read_to_string(a)?, MAP);
    publisher.refresh_beatmaps()?;
    assert!(reader.validate_audit(&next).is_err());
    publisher.remove(0)?;
    assert!(reader.validate_audit(&fixed).is_err());
    Ok(())
}
#[test]
fn missing_parent_and_hard_link_are_unchecked_until_retry() -> Test {
    let tmp = tempdir()?;
    let dir = tmp.path().join("game");
    let set = dir.join("Songs/set");
    fs::create_dir_all(&set)?;
    fs::write(set.join("map.osu"), MAP)?;
    fs::write(set.join("song.ogg"), b"fixture")?;
    let p = Profile::open_shared(&tmp.path().join("app"), &tmp.path().join("registry"))?;
    p.add(Installation::Stable(&dir, None))?;
    p.refresh_beatmaps()?;
    let token = p.audit_inventory()?.token;
    fs::rename(&set, dir.join("elsewhere"))?;
    let old = p.audit_beatmaps(&token, "", None, |_, _| true)?;
    assert_eq!(old.summary(1).unchecked, 1);
    fs::rename(dir.join("elsewhere"), &set)?;
    fs::hard_link(set.join("map.osu"), dir.join("linked"))?;
    let linked = p.audit_beatmaps(&token, "", Some((&old, "unchecked")), |_, _| true)?;
    assert_eq!(linked.summary(2).unchecked, 1);
    fs::remove_file(dir.join("linked"))?;
    let clean = p.audit_beatmaps(&token, "", Some((&linked, "unchecked")), |_, _| true)?;
    assert_eq!(clean.summary(3).unchecked, 0);
    assert_eq!(clean.summary(3).checked, 1);
    assert!(
        clean
            .page(&Query {
                limit: 51,
                ..Query::default()
            })
            .is_err()
    );
    Ok(())
}

#[test]
fn evidence_pages_and_revocation_mid_check() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let songs = game.join("Songs");
    fs::create_dir_all(&songs)?;
    for i in 0..17 {
        fs::write(songs.join(format!("copy-{i}.osu")), MAP)?;
    }
    let registry = tmp.path().join("grants");
    let p = Profile::open_shared(&tmp.path().join("first"), &registry)?;
    let peer = Profile::open_shared(&tmp.path().join("second"), &registry)?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    let inv = p.audit_inventory()?;
    let report = p.audit_beatmaps(&inv.token, "", None, |_, _| true)?;
    let mut q = Query {
        limit: 5,
        ..Query::default()
    };
    q.kind = "audio".into();
    let audio = serde_json::to_value(report.page(&q)?)?;
    assert_eq!(audio["total"], 1);
    assert_eq!(audio["items"][0]["copyTotal"], 1);
    q.kind = "matching".into();
    let first = serde_json::to_value(report.page(&q)?)?;
    let group = &first["items"][0];
    assert_eq!(group["copyTotal"], 17);
    assert_eq!(group["copies"].as_array().ok_or("copies")?.len(), 16);
    q.detail = group["id"].as_str().ok_or("id")?.into();
    q.copy_offset = 16;
    let last = serde_json::to_value(report.page(&q)?)?;
    assert_eq!(last["items"][0]["copies"][0]["id"], "16");
    assert_eq!(peer.sources()?.len(), 1);
    let mut visits = 0;
    let stopped = p.audit_beatmaps(&inv.token, "", None, |done, total| {
        if total > 0 {
            visits += 1;
        }
        if done == 1 {
            assert!(peer.remove(0).is_ok());
        }
        true
    });
    assert!(stopped.is_err());
    assert_eq!(visits, 2);
    assert!(p.validate_audit(&report).is_err());
    Ok(())
}

#[test]
fn audio_is_grouped_by_location_searchable_and_rechecked_together() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let songs = game.join("Songs");
    let set = songs.join("private-set");
    fs::create_dir_all(set.join("samples"))?;
    for i in 0..17 {
        fs::write(
            set.join(format!("{i:02}.osu")),
            MAP.replace("Expert", &format!("Level{i:02}"))
                .replace("song.ogg", r#""samples\song.ogg""#),
        )?;
    }
    fs::copy(set.join("00.osu"), set.join("copy.osu"))?;
    #[cfg(windows)]
    fs::write(
        set.join("10.osu"),
        MAP.replace("Expert", "Level10")
            .replace("song.ogg", "Samples/SONG.OGG"),
    )?;
    fs::create_dir_all(songs.join("other"))?;
    fs::write(songs.join("other/map.osu"), MAP)?;
    let p = Profile::open_shared(&tmp.path().join("app"), &tmp.path().join("registry"))?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    let token = p.audit_inventory()?.token;
    let report = p.audit_beatmaps(&token, "", None, |_, _| true)?;
    let mut q = Query {
        limit: 10,
        kind: "audio".into(),
        ..Query::default()
    };
    assert_eq!(report.page(&q)?.total, 2);
    assert_eq!(
        report
            .page(&Query {
                limit: 5,
                kind: "matching".into(),
                ..Query::default()
            })?
            .total,
        1
    );
    q.search = "song.ogg Level16".into();
    let page = serde_json::to_value(report.page(&q)?)?;
    assert_eq!(page["total"], 1);
    let row = &page["items"][0];
    assert_eq!(row["copyTotal"], 17);
    assert_eq!(row["asset"], "song.ogg");
    assert!(!page.to_string().contains("private-set"));
    assert!(!page.to_string().contains("samples"));
    q.detail = row["id"].as_str().ok_or("audio id")?.into();
    q.copy_offset = 16;
    let last = serde_json::to_value(report.page(&q)?)?;
    assert!(
        last["items"][0]["copies"][0]["affected"]
            .as_str()
            .ok_or("affected")?
            .contains("Level16")
    );
    fs::write(set.join("00.osu"), MAP)?;
    let reduced = p.audit_beatmaps(&token, "", Some((&report, &q.detail)), |_, _| true)?;
    let retained = serde_json::to_value(reduced.page(&q)?)?;
    assert_eq!(retained["items"][0]["id"], q.detail);
    assert_eq!(retained["items"][0]["copyOffset"], 16);
    fs::copy(set.join("copy.osu"), set.join("00.osu"))?;
    fs::write(set.join("samples/song.ogg"), b"synthetic")?;
    fs::write(set.join("01.osu"), MAP.replace("song.ogg", "new.ogg"))?;
    assert!(
        p.audit_beatmaps(&token, "", Some((&report, &q.detail)), |n, _| n < 3)
            .is_err()
    );
    assert_eq!(report.page(&q)?.total, 1);
    let next = p.audit_beatmaps(&token, "", Some((&report, &q.detail)), |_, total| {
        total == 18
    })?;
    assert_eq!(next.page(&q)?.total, 0);
    q.search.clear();
    assert_eq!(next.page(&q)?.total, 1);
    q.kind = "changed".into();
    assert_eq!(next.page(&q)?.total, 1);
    assert_eq!(fs::read(set.join("samples/song.ogg"))?, b"synthetic");
    Ok(())
}

#[test]
fn unsafe_and_blocked_audio_never_prove_absence() -> Test {
    let tmp = tempdir()?;
    let game = tmp.path().join("game");
    let set = game.join("Songs/set");
    fs::create_dir_all(&set)?;
    fs::write(
        set.join("unsafe.osu"),
        MAP.replace("song.ogg", "../secret.ogg"),
    )?;
    fs::write(set.join("blocked.osu"), MAP)?;
    fs::write(
        set.join("nested.osu"),
        MAP.replace("song.ogg", "missing/song.ogg"),
    )?;
    fs::write(set.join("song.ogg"), b"fixture")?;
    fs::hard_link(set.join("song.ogg"), game.join("other"))?;
    let p = Profile::open_shared(&tmp.path().join("app"), &tmp.path().join("registry"))?;
    p.add(Installation::Stable(&game, None))?;
    p.refresh_beatmaps()?;
    let token = p.audit_inventory()?.token;
    let report = p.audit_beatmaps(&token, "", None, |_, _| true)?;
    assert_eq!(report.summary(1).unchecked, 3);
    let mut q = Query {
        limit: 10,
        kind: "audio".into(),
        ..Query::default()
    };
    assert_eq!(report.page(&q)?.total, 0);
    q.kind = "unchecked".into();
    let page = serde_json::to_value(report.page(&q)?)?;
    assert_eq!(page["total"], 3);
    assert!(!page.to_string().contains("secret"));
    fs::remove_file(game.join("other"))?;
    let next = p.audit_beatmaps(&token, "", Some((&report, "unchecked")), |_, _| true)?;
    assert_eq!(next.summary(2).unchecked, 2);
    Ok(())
}
