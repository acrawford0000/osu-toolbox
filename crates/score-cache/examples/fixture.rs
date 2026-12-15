//! Make a synthetic, closed WAL-format Score Explorer database at a new path.
//! Run with `cargo run -p score-cache --example fixture -- <new-file.sqlite>`.

use rusqlite::Connection;
use std::{env, fs::File, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(env::args_os().nth(1).ok_or("Supply a new file path")?);
    let mut db = Connection::open_in_memory()?;
    db.execute_batch("
        CREATE TABLE scores(id TEXT PRIMARY KEY,data TEXT NOT NULL,artwork TEXT);
        CREATE INDEX scores_map_hash_lower ON scores(lower(json_extract(data,'$.mapHash')));
        CREATE TABLE score_links(alias_id TEXT PRIMARY KEY,canonical_id TEXT NOT NULL);
        CREATE TABLE metadata(key TEXT PRIMARY KEY,data TEXT NOT NULL);
        CREATE TABLE calculator_results(score_id TEXT NOT NULL,engine TEXT NOT NULL,input_key TEXT NOT NULL,data TEXT NOT NULL,PRIMARY KEY(score_id,engine));
        INSERT INTO metadata VALUES('calculator','rosu');
        INSERT INTO score_links VALUES('lazer:copy','stable:0');")?;
    let rows = [
        ("stable:0", "Skyline", 0, "stable"),
        ("lazer:copy", "Skyline", 0, "lazer"),
        ("lazer:1", "After Rain", 1, "lazer"),
        ("stable:2", "Garden", 2, "stable"),
        ("lazer:3", "夜明け", 3, "lazer"),
    ];
    for (id, title, mode, source) in rows {
        let stable = source == "stable";
        let score = serde_json::json!({
            "id": id, "mapHash":format!("{mode:032x}"), "player":"Sample Player",
            "date":format!("2026-05-0{}T16:24:01Z", mode+1), "mode":mode, "title":title,
            "titleRomanized": (mode == 3).then_some("Yoake"),
            "artist":"Sample Artist", "difficulty":"Expert", "mapper":"Sample Mapper",
            "mods":8, "n300":90, "n100":10, "n50":0, "misses":0, "nGeki":0, "nKatu":0,
            "combo":100, "maxCombo":100, "rawScore":500000, "fc":true, "ss":false,
            "accuracy":(!stable).then_some(93.333333), "stars":4.5, "pp":100+mode, "fcPp":100+mode,
            "source":source, "gameplayLazer":!stable && mode!=0,
            "calculationVersion":if stable {"rosu-pp 4.0.1 / stable / policy-2"} else {"rosu-pp 4.0.1 / lazer / policy-1"},
            "status":"Ready","hasArtwork":false
        });
        db.execute(
            "INSERT INTO scores(id,data) VALUES(?1,?2)",
            [id, &score.to_string()],
        )?;
    }
    // Reproduce the persistent read/write version bytes of a checkpointed WAL library.
    let mut data = db.serialize(rusqlite::MAIN_DB)?.to_vec();
    data[18..20].fill(2);
    std::io::Write::write_all(&mut File::create_new(&path)?, &data)?;
    assert_eq!(score_cache::read(&path)?.len(), 4);
    Ok(())
}
