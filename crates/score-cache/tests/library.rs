//! Exercise only the public read API and synthetic, temporary data.
use osu_scores::{Calculator, Client};
use rusqlite::Connection;
use score_cache::{Error, read, read_interruptible};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

type Test = Result<(), Box<dyn std::error::Error>>;

fn create(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch(
        "
        PRAGMA journal_mode=WAL;
        CREATE TABLE scores(id TEXT PRIMARY KEY,data TEXT NOT NULL,artwork TEXT);
        CREATE TABLE score_links(alias_id TEXT PRIMARY KEY, canonical_id TEXT NOT NULL);
        CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT NOT NULL);
        CREATE TABLE calculator_results(score_id TEXT NOT NULL, engine TEXT NOT NULL,
           input_key TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY(score_id,engine));",
    )?;
    Ok(db)
}

fn score(id: &str) -> Value {
    json!({
        "id":id,"mapHash":"abc","player":"Sample","date":"2026-01-02T03:04:05.000Z",
        "mode":0,"title":"Unmatched beatmap","artist":"","difficulty":"Hard","mapper":"Mapper",
        "mods":0,"n300":9,"n100":1,"n50":0,"misses":0,"combo":10,
        "rawScore":55,"fc":true,"ss":false,"pp":125.5,"fcPp":180.,"stars":4.8,"maxCombo":20,
        "source":"stable","sources":["spoofed"],"calculationVersion":"rosu-pp 4.0.1 / stable / policy-2",
        "replayHash":"secret","status":"secret","legacyOnlineId":"secret"
    })
}

fn put(db: &Connection, value: &Value) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO scores VALUES(?1,?2,'secret')",
        [
            value["id"].as_str().expect("fixture id"),
            &value.to_string(),
        ],
    )?;
    Ok(())
}

#[test]
fn closed_wal_merges_clients_once_and_never_exposes_private_fields() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    db.execute_batch(
        "CREATE INDEX scores_map_hash_lower ON scores(lower(json_extract(data,'$.mapHash')))",
    )?;
    put(&db, &score("stable:1"))?;
    for id in ["lazer:a", "lazer:b"] {
        let mut alias = score(id);
        alias["source"] = json!("lazer");
        alias["title"] = json!("夜明け");
        alias["titleRomanized"] = json!("Yoake");
        alias["artist"] = json!("Artist");
        put(&db, &alias)?;
        db.execute("INSERT INTO score_links VALUES(?1,'stable:1')", [id])?;
    }
    assert_eq!(read(&path), Err(Error::Busy));
    drop(db);
    let bytes = fs::read(&path)?;
    assert_eq!(&bytes[18..20], &[2, 2]);
    let entries = read(&path)?;
    assert_eq!(entries.len(), 1);
    let s = &entries[0];
    assert_eq!(s.sources, [Client::Stable, Client::Lazer]);
    assert_eq!(s.id, "stable:1");
    assert_eq!(s.title, "夜明け");
    assert_eq!(s.artist, "Artist");
    assert_eq!(s.pp, Some(125.5));
    assert_eq!(s.accuracy, Some(2800. / 3000. * 100.));
    let wire = serde_json::to_value(s)?;
    assert_eq!(wire["titleRomanized"], "Yoake");
    assert_eq!(wire["mode"], 0);
    assert_eq!(wire["nGeki"], 0);
    assert_eq!(wire["fcPp"], 180.);
    assert_eq!(wire["calculator"], "rosu");
    assert!(wire["artistRomanized"].is_null());
    assert!(!wire.to_string().contains("secret"));
    assert_eq!(bytes, fs::read(&path)?);
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    Ok(())
}

#[test]
fn calculator_overlay_requires_exact_input_and_revision() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    put(&db, &score("one"))?;
    put(&db, &score("two"))?;
    // MD5 of ["abc",0,0,"",false,55,10,9,1,0,0,0,0,"[42]"] from the upstream array.
    db.execute_batch(r#"INSERT INTO metadata VALUES('calculator','lazer'),('lazer-input:one','[42]');
        INSERT INTO calculator_results VALUES('one','lazer-2026-rust-ba174151-policy1',
        'b3808ab938a4b8da66b4e0ca46a6ec89',
        '{"result":{"pp":256,"fcPp":290,"stars":5,"maxCombo":25,"fc":true},"status":"Ready"}');
        INSERT INTO calculator_results SELECT 'two','stale',input_key,data FROM calculator_results;"#)?;
    drop(db);
    let result = read(&path)?;
    assert_eq!(result[0].calculator, Calculator::Lazer);
    assert_eq!(result[0].pp, Some(256.));
    assert_eq!(result[0].max_combo, Some(25));
    assert_eq!(result[1].pp, None);
    Connection::open(&path)?
        .execute_batch("UPDATE metadata SET data='[43]' WHERE key='lazer-input:one'")?;
    let stale = read(&path)?;
    assert_eq!(stale[0].pp, None);
    assert_eq!(stale[0].stars, None);
    assert!(!stale[0].fc);
    Ok(())
}

#[test]
fn no_stable_accuracy_guess_for_lazer_or_points_from_unknown_engines() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    let mut native = score("lazer:1");
    native["source"] = json!("lazer");
    native["gameplayLazer"] = json!(true);
    native["calculationVersion"] = json!("old");
    put(&db, &native)?;
    drop(db);
    let entries = read(&path)?;
    assert!(entries[0].accuracy.is_none());
    assert!(entries[0].pp.is_none());
    assert!(entries[0].max_combo.is_none());
    Ok(())
}

#[test]
fn rejects_broken_alias_graphs_without_hiding_plays() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    for id in ["a", "b", "c"] {
        put(&db, &score(id))?
    }
    drop(db);
    for rows in [
        "('a','b'),('b','c')",
        "('a','b'),('b','a')",
        "('a','a')",
        "('a','unknown')",
    ] {
        Connection::open(&path)?.execute_batch(&format!(
            "DELETE FROM score_links; INSERT INTO score_links VALUES{rows};"
        ))?;
        assert_eq!(read(&path), Err(Error::Links));
    }
    Ok(())
}

#[test]
fn malformed_rows_and_nonphysical_tables_are_refused() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    drop(create(&path)?);
    assert!(read(&path)?.is_empty());
    for (key, value) in [
        ("date", json!("bogus")),
        ("accuracy", json!(101)),
        ("mode", json!(4)),
        ("n100", json!(-1)),
        ("source", json!("other")),
        ("mapper", json!("x".repeat(1025))),
    ] {
        let mut s = score("s");
        s[key] = value;
        put(&Connection::open(&path)?, &s)?;
        assert_eq!(read(&path), Err(Error::Invalid));
    }
    for sql in [
        "UPDATE scores SET data='{'",
        "UPDATE scores SET data=printf('%070000d',1)",
        "DROP TABLE scores; CREATE VIEW scores AS SELECT 's' AS id,'{}' AS data",
        "DROP VIEW scores; CREATE TABLE scores(id TEXT,data TEXT AS (id||id))",
    ] {
        Connection::open(&path)?.execute_batch(sql)?;
        assert!(read(&path).is_err());
    }
    Ok(())
}

#[test]
fn no_creation_or_side_effects_on_missing_busy_truncated_or_oversized_input() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("private-name.sqlite");
    assert_eq!(read(&path), Err(Error::File));
    assert!(!path.exists());
    assert_eq!(read(dir.path()), Err(Error::File));
    assert_eq!(
        read_interruptible(&path, Arc::new(AtomicBool::new(true))),
        Err(Error::Cancelled)
    );
    drop(create(&path)?);
    for ext in ["-wal", "-shm", "-journal"] {
        let sidecar = dir.path().join(format!("private-name.sqlite{ext}"));
        fs::write(&sidecar, b"pending")?;
        assert_eq!(read(&path), Err(Error::Busy));
        assert_eq!(fs::read(&sidecar)?, b"pending");
        fs::remove_file(sidecar)?;
    }
    let link = dir.path().join("alias.sqlite");
    fs::hard_link(&path, &link)?;
    assert_eq!(read(&link), Err(Error::File));
    fs::remove_file(link)?;
    let file = fs::File::open(&path)?;
    file.try_lock()?;
    assert!(matches!(read(&path), Err(Error::Busy | Error::File)));
    drop(file);
    let out = fs::OpenOptions::new().write(true).open(&path)?;
    out.set_len(123)?;
    drop(out);
    assert_eq!(read(&path), Err(Error::Invalid));
    fs::write(&path, b"private-name")?;
    assert!(
        !read(&path)
            .expect_err("invalid")
            .to_string()
            .contains("private-name")
    );
    fs::OpenOptions::new()
        .write(true)
        .open(&path)?
        .set_len(512 * 1024 * 1024 + 1)?;
    assert_eq!(read(&path), Err(Error::TooLarge));
    Ok(())
}

#[test]
fn same_map_is_not_enough_to_link_different_plays() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    put(&db, &score("stable:1"))?;
    db.execute("INSERT INTO score_links VALUES('lazer:1','stable:1')", [])?;
    drop(db);
    let mut alias = score("lazer:1");
    alias["source"] = json!("lazer");
    alias["player"] = json!("An older name");
    alias["date"] = json!("2026-01-02T04:04:05.00001+01:00");
    put(&Connection::open(&path)?, &alias)?;
    assert_eq!(read(&path)?.len(), 1);
    for (key, value) in [
        ("date", json!("2026-01-02T03:04:05.001Z")),
        ("rawScore", json!(56)),
        ("combo", json!(9)),
        ("source", json!("stable")),
        ("gameplayLazer", json!(true)),
        ("mods", json!(1)),
        ("n50", json!(1)),
        (
            "modsJson",
            json!(r#"[{"acronym":"DT","settings":{"speed":1.2}}]"#),
        ),
    ] {
        let mut other = alias.clone();
        other[key] = value;
        put(&Connection::open(&path)?, &other)?;
        assert_eq!(read(&path), Err(Error::Links), "{key}");
    }
    Ok(())
}

#[test]
fn lazer_links_require_the_same_non_guest_owner() -> Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    db.execute("INSERT INTO score_links VALUES('a','b')", [])?;
    drop(db);
    for (id_a, id_b, name_a, name_b, valid) in [
        (45, 45, "User", "Prior name", true),
        (45, 46, "User", "User", false),
        (1, 1, "Guest", "Guest", false),
        (1, 1, "Name", "NAME", true),
    ] {
        let db = Connection::open(&path)?;
        for (id, player_id, name) in [("a", id_a, name_a), ("b", id_b, name_b)] {
            let mut s = score(id);
            s["source"] = json!("lazer");
            s["player"] = json!(name);
            s["playerId"] = json!(player_id);
            put(&db, &s)?;
        }
        drop(db);
        if valid {
            let plays = read(&path)?;
            assert_eq!(plays.len(), 1);
            assert_eq!(plays[0].sources, [Client::Lazer]);
            assert!(serde_json::to_value(&plays[0])?.get("playerId").is_none());
        } else {
            assert_eq!(read(&path), Err(Error::Links));
        }
    }
    Ok(())
}

#[test]
#[ignore = "release benchmark with a large synthetic database"]
fn baseline_library() -> Test {
    // Row mix from the pinned desktop-comparison.md, with synthetic records only.
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite");
    let db = create(&path)?;
    let mut template = score("stable:0");
    template["title"] = json!("A song from a synthetic library");
    template["artist"] = json!("A synthetic artist");
    template["mapHash"] = json!("123456789012345678901234567890ab");
    for (source, n) in [("stable", 52113), ("lazer", 20384)] {
        db.execute(
            "WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<?1)
             INSERT INTO scores SELECT ?2||':'||i, json_set(?3,'$.id',?2||':'||i,'$.source',?2,'$.rawScore',i),NULL FROM seq",
            rusqlite::params![n,source,template.to_string()])?;
    }
    db.execute(
        "WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<11291)
        INSERT INTO score_links SELECT 'lazer:'||i,'stable:'||i FROM seq",
        [],
    )?;
    drop(db);
    eprintln!("{} bytes", fs::metadata(&path)?.len());
    for _ in 0..3 {
        let start = std::time::Instant::now();
        let plays = read(&path)?;
        eprintln!("{} plays in {:?}", plays.len(), start.elapsed());
        assert_eq!(plays.len(), 61206);
        assert_eq!(plays.iter().filter(|s| s.sources.len() == 2).count(), 11291);
    }
    let db = Connection::open(&path)?;
    db.execute(
        "WITH RECURSIVE seq(i) AS (VALUES(52114) UNION ALL SELECT i+1 FROM seq WHERE i<79617)
        INSERT INTO scores SELECT 'stable:'||i,json_set(?1,'$.id','stable:'||i),NULL FROM seq",
        [template.to_string()],
    )?;
    drop(db);
    assert_eq!(read(&path), Err(Error::TooLarge));
    Ok(())
}

#[cfg(unix)]
#[test]
fn refuses_links_and_other_nonregular_files() -> Test {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("original");
    let link = dir.path().join("alias");
    drop(create(&db)?);
    std::os::unix::fs::symlink(db, &link)?;
    assert_eq!(read(&link), Err(Error::File));
    Ok(())
}
