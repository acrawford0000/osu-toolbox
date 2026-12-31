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
fn preview(dir: &Path, offset: i32) -> (Vec<i32>, String) {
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
    assert_eq!(times, [42000, 42250, 42500, 42750, 43250, 43500]);
    assert_eq!(
        preview(dir, -4).0,
        [41996, 42246, 42496, 42746, 43246, 43496]
    );
    assert_eq!(
        preview(dir, 250).0,
        [42250, 42500, 42750, 43000, 43500, 43750]
    );
    let (after, token) = preview(dir, 12);
    assert_eq!(after, [42012, 42262, 42512, 42762, 43262, 43512]);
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
