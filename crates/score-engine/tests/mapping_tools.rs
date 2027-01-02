//! Disposable storage, upstream parity and all-or-nothing mapping edits.
#![allow(clippy::unwrap_used)]
use rusqlite::Connection;
use score_engine::mapping::{Failure, Request, Response, execute};
use std::path::Path;
use tempfile::tempdir;

const EXAMPLE: &str = include_str!("../src/glass-harbor.osu");
fn run(dir: &Path, request: Request) -> Response {
    execute(dir, request, || false).unwrap()
}
fn preview(dir: &Path, offset: i32) -> (Vec<f64>, String) {
    let Response::Preview { times, token, .. } = run(
        dir,
        Request::Preview {
            id: 1,
            expected: 2,
            offset,
        },
    ) else {
        panic!("preview")
    };
    (times, token)
}
fn apply(token: &str) -> Request {
    Request::Apply {
        id: 1,
        expected: 2,
        offset: 12,
        token: token.into(),
    }
}
fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("mapping-copies-v1.sqlite")).unwrap()
}
fn bytes(dir: &Path, v: u32) -> Vec<u8> {
    db(dir)
        .query_row(
            "SELECT content FROM versions WHERE id=1 AND version=?1",
            [v],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn reference_and_immutable_backups() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let Response::Snapshot {
        copy, shown, times, ..
    } = run(dir, Request::Example)
    else {
        panic!("example")
    };
    assert_eq!(copy.title, "Glass Harbor [Hard]");
    assert_eq!(shown, 2);
    // Mapping Tools v2.0.9 core, see docs/mapping-tools-comparison.md.
    assert_eq!(
        times,
        [42000.0, 42250.0, 42500.0, 42750.0, 43250.0, 43500.0]
    );
    assert_eq!(
        preview(dir, -4).0,
        [41996.0, 42246.0, 42496.0, 42746.0, 43246.0, 43496.0]
    );
    assert_eq!(
        preview(dir, 250).0,
        [42250.0, 42500.0, 42750.0, 43000.0, 43500.0, 43750.0]
    );
    let (after, token) = preview(dir, 12);
    assert_eq!(
        after,
        [42012.0, 42262.0, 42512.0, 42762.0, 43262.0, 43512.0]
    );
    let Response::Snapshot { shown, times, .. } = run(dir, apply(&token)) else {
        panic!("apply")
    };
    assert_eq!((shown, times), (3, after));
    assert_eq!(bytes(dir, 2), EXAMPLE.as_bytes());
    assert!(matches!(
        execute(dir, apply(&token), || false),
        Err(Failure::Stale)
    ));
    run(
        dir,
        Request::Restore {
            id: 1,
            expected: 3,
            version: 2,
        },
    );
    assert_eq!(bytes(dir, 4), bytes(dir, 2));
    // Every operation reopens the store. The pre-undo version remains available.
    run(
        dir,
        Request::Restore {
            id: 1,
            expected: 4,
            version: 3,
        },
    );
    assert_eq!(bytes(dir, 5), bytes(dir, 3));
    assert_ne!(bytes(dir, 5), bytes(dir, 2));
    assert!(!dir.join("score-explorer-v1").exists());
}
#[test]
fn rollback_and_stale_checks() {
    let root = tempdir().unwrap();
    let dir = root.path();
    run(dir, Request::Example);
    let (_, token) = preview(dir, 12);
    assert!(matches!(
        execute(dir, apply(&preview(dir, -4).1), || false),
        Err(Failure::Stale)
    ));
    let conn = db(dir);
    conn.execute_batch(
        "CREATE TRIGGER interrupt BEFORE UPDATE ON copies BEGIN SELECT RAISE(ABORT,'test'); END;",
    )
    .unwrap();
    assert!(execute(dir, apply(&token), || false).is_err());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM versions", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        2
    );
    conn.execute_batch("DROP TRIGGER interrupt").unwrap();
    run(dir, apply(&token));
    conn.execute(
        "UPDATE versions SET content=zeroblob(40) WHERE version=2",
        [],
    )
    .unwrap();
    assert!(matches!(
        execute(
            dir,
            Request::Restore {
                id: 1,
                expected: 3,
                version: 2
            },
            || false
        ),
        Err(Failure::Damaged)
    ));
    assert!(matches!(
        run(
            dir,
            Request::Read {
                id: 1,
                version: None
            }
        ),
        Response::Snapshot { shown: 3, .. }
    ));
    conn.execute(
        "UPDATE versions SET label='Shift +1 ms' WHERE version=1",
        [],
    )
    .unwrap();
    let Response::Snapshot { history, .. } = run(
        dir,
        Request::Read {
            id: 1,
            version: None,
        },
    ) else {
        panic!("head")
    };
    assert_eq!(history.last().unwrap().label, "Damaged backup");
    assert!(matches!(
        execute(
            dir,
            Request::Read {
                id: 1,
                version: Some(1)
            },
            || false
        ),
        Err(Failure::Damaged)
    ));
    conn.execute("DELETE FROM versions WHERE version=3", [])
        .unwrap();
    assert!(matches!(run(dir,Request::List),Response::Copies(list) if list.len()==1));
    run(dir, Request::Remove { id: 1, expected: 3 });
}

#[test]
fn import_cancel_and_identity() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let file = format!(
        "\u{feff}{}",
        EXAMPLE.lines().collect::<Vec<_>>().join("\r\n")
    );
    let open = || Request::Open {
        name: "Saved.osu".into(),
        text: file.clone(),
    };
    assert!(execute(dir, open(), || true).is_err());
    for name in ["../x.osu", "C:\\dir\\x.osu", "not.osz", ""] {
        assert!(
            execute(
                dir,
                Request::Open {
                    name: name.into(),
                    text: file.clone()
                },
                || false
            )
            .is_err()
        );
    }
    run(dir, open());
    assert_eq!(bytes(dir, 1), file.as_bytes());
    assert!(execute(dir, Request::Remove { id: 1, expected: 2 }, || false).is_err());
    run(dir, Request::Remove { id: 1, expected: 1 });
    run(dir, open());
    run(dir, open());
    let Response::Copies(copies) = run(dir, Request::List) else {
        panic!("list")
    };
    assert_eq!(copies.iter().map(|c| c.id).collect::<Vec<_>>(), [3, 2]);
    assert!(execute(dir, Request::Remove { id: 1, expected: 1 }, || false).is_err());
}

#[test]
fn mixed_lazer_import_preview_apply_and_restore() {
    let root = tempdir().unwrap();
    let dir = root.path();
    // Synthetic file with the reported shape. No user map or media is bundled.
    let chart = |delta: i32| {
        use std::fmt::Write;
        let mut text = String::from(
            "\u{feff}osu file format v128\r\n[General]\r\nMode: 0\r\n[Metadata]\r\nTitle:Mixed\r\nTitleUnicode:夜の歌\r\nVersion:Test\r\n[Difficulty]\r\nSliderMultiplier:1\r\n[TimingPoints]\r\n0,500,4,2,0,70,1,0\r\n[HitObjects]\r\n",
        );
        for i in 0..441 {
            let fields = if i < 171 {
                "6,0,L|100:0,1,100"
            } else {
                "1,0,0:0:0:0:"
            };
            write!(text, "0,0,{},{}\r\n", 205 + i * 600 + delta, fields).unwrap();
        }
        text
    };
    let name = "Synthetic [Mixed].osu".to_owned();
    let text = chart(0);
    assert!(matches!(
        run(
            dir,
            Request::Validate {
                name: name.clone(),
                text: text.clone()
            }
        ),
        Response::Valid
    ));
    let Response::Snapshot {
        copy,
        song,
        times,
        kinds,
        ends,
        ..
    } = run(dir, Request::Open { name, text })
    else {
        panic!("open")
    };
    assert_eq!(times.len(), 441);
    assert_eq!(copy.title, "夜の歌 [Test]");
    assert_eq!(
        serde_json::to_value(song).unwrap()["titleReading"],
        "yoru no uta"
    );
    assert_eq!(kinds.iter().filter(|&&k| k == "slider").count(), 171);
    assert_eq!(kinds.iter().filter(|&&k| k == "circle").count(), 270);
    assert_eq!((times[0], ends[0]), (205., 705.));
    let Response::Preview {
        times, ends, token, ..
    } = run(
        dir,
        Request::Preview {
            id: 1,
            expected: 1,
            offset: 12,
        },
    )
    else {
        panic!("preview")
    };
    assert_eq!((times[0], ends[0]), (217., 717.));
    run(
        dir,
        Request::Apply {
            id: 1,
            expected: 1,
            offset: 12,
            token,
        },
    );
    assert_eq!(bytes(dir, 2), chart(12).as_bytes());
    run(
        dir,
        Request::Restore {
            id: 1,
            expected: 2,
            version: 1,
        },
    );
    let Response::Snapshot {
        shown,
        kinds: restored,
        ..
    } = run(
        dir,
        Request::Read {
            id: 1,
            version: None,
        },
    )
    else {
        panic!("reopen")
    };
    assert_eq!(shown, 3);
    assert_eq!(restored, kinds);
    assert_eq!(bytes(dir, 3), chart(0).as_bytes());
}
