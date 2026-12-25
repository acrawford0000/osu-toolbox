//! Reproducible replay card and text filter measurements on fictional inputs.
#[path = "../tests/common/mod.rs"]
mod common;
use score_engine::{Calculator, Installation, Profile, Scan};
use std::{error::Error, fs, hint::black_box, time::Instant};
use tempfile::tempdir;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn main() -> Result<()> {
    let temp = tempdir()?;
    let home = temp.path();
    let root = home.join("stable");
    common::fixture(&root, 10000)?;
    let folder = root.join("Songs/Sample");
    let text = fs::read_to_string(folder.join("synthetic.osu"))?;
    let mut hashes = Vec::new();
    for i in 0..256 {
        let data = text.replace("Test difficulty", &format!("Difficulty {i}"));
        fs::write(folder.join(format!("{i}.osu")), &data)?;
        hashes.push(format!("{:x}", md5::compute(&data)));
    }
    let profile = Profile::open_shared(&home.join("first"), &home.join("shared"))?;
    profile.add(Installation::Stable(&root, None))?;
    profile.select(Calculator::Rosu)?;
    let now = Instant::now();
    let report = profile.scan(Scan::Automatic)?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(profile.play_count()?, 10000);
    println!("initial scan {:.2} ms", now.elapsed().as_secs_f64() * 1000.);
    let peer = Profile::open_shared(&home.join("second"), &home.join("shared"))?;
    for (label, host) in [("first", &profile), ("peer", &peer)] {
        for _ in 0..4 {
            let now = Instant::now();
            for chunk in hashes.chunks(16) {
                let batch = host.beatmap_card_details(chunk)?;
                assert_eq!(batch.len(), chunk.len());
                assert!(
                    black_box(&batch)
                        .iter()
                        .all(|v| v.is_some_and(|d| d.cs == 4.0))
                );
            }
            println!("{label} 256 {:.2} ms", now.elapsed().as_secs_f64() * 1000.);
        }
    }
    for _ in 0..5 {
        let now = Instant::now();
        for chunk in hashes[..16].chunks(16) {
            let batch = peer.beatmap_card_details(chunk)?;
            assert_eq!(batch.iter().flatten().count(), 16);
        }
        println!("page 16 {:.2} ms", now.elapsed().as_secs_f64() * 1000.);
    }
    for i in 0..7 {
        let now = Instant::now();
        let page = profile.search_replays(
            &format!("fixture absent{i}"),
            None,
            None,
            None,
            Some("history"),
            0,
        )?;
        assert!(black_box(page.rows).is_empty() && page.next.is_none());
        println!("search {:.2} ms", now.elapsed().as_secs_f64() * 1000.);
    }
    let db = rusqlite::Connection::open(profile.database())?;
    let catalog = rusqlite::Connection::open(home.join("shared/beatmaps-v1.sqlite"))?;
    for conn in [db, catalog] {
        let bytes:i64=conn.query_row("SELECT (page_count-freelist_count)*page_size FROM pragma_page_count,pragma_freelist_count,pragma_page_size",[],|r|r.get(0))?;
        println!("active bytes {bytes}");
    }
    staging(home)
}

// Use a separate history so random score IDs and calculator results do not
// obscure page changes. Both layouts use the same SQLite binary and rows.
fn staging(home: &std::path::Path) -> Result<()> {
    let shared = home.join("upgrade");
    let profile = Profile::open_suite(&shared, &[])?;
    let db = rusqlite::Connection::open(profile.database())?;
    drop(profile);
    db.execute_batch("PRAGMA user_version=1; DROP TABLE beatmap_files;
      CREATE TABLE beatmap_files(path TEXT PRIMARY KEY,root TEXT NOT NULL,stamp TEXT NOT NULL,hash TEXT NOT NULL,data TEXT NOT NULL,present INTEGER NOT NULL);
      CREATE INDEX beatmaps_hash ON beatmap_files(hash,present);")?;
    let size = || {
        db.query_row("SELECT (page_count-freelist_count)*page_size FROM pragma_page_count,pragma_freelist_count,pragma_page_size",[],|r|r.get::<_,i64>(0))
    };
    let empty = size()?;
    db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<10000),
     files AS (SELECT '/fictional/local/osu/Songs' root,printf('/fictional/local/osu/Songs/%06d - Example Artist - Song Title/Example Artist - Song Title (Creator) [Difficulty].osu',i) path,
     printf('%032x',i) hash FROM n)
     INSERT INTO beatmap_files SELECT path,root,'maps-4:'||path||':1024:1700000000000000000:',hash,
     json_object('path',path,'root',root,'hash',hash,'artist','Example Artist','title','Song Title','mapper','Creator',
     'difficulty','Difficulty','mode',0,'audio',root||'/sample.mp3','background',root||'/image.jpg'),1 FROM files;")?;
    let before = size()? - empty;
    let _upgraded = Profile::open_suite(&shared, &[])?;
    let after = size()? - empty;
    let count: i64 = db.query_row("SELECT count(*) FROM beatmap_files", [], |r| r.get(0))?;
    assert_eq!(count, 10000);
    println!("staging bytes {before}");
    println!("staging bytes {after}");
    Ok(())
}
