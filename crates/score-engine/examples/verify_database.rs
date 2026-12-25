//! Exercise the incremental scanner against an isolated fictional library.
#[path = "../tests/common/mod.rs"]
mod common;
use score_engine::{Calculator, Installation, Profile, Scan};
use serde_json::Value;
use std::{error::Error, fs};
use tempfile::tempdir;

fn scores(profile: &Profile, expected: u32) -> Result<Value, Box<dyn Error>> {
    let mut snapshot: Value = serde_json::from_slice(&profile.snapshot()?)?;
    let rows = snapshot["scores"]
        .as_array_mut()
        .ok_or("Missing snapshot")?;
    rows.sort_unstable_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    if rows.len() != expected as usize
        || rows.iter().any(|r| r["id"].as_str().is_none())
        || rows.windows(2).any(|pair| pair[0]["id"] == pair[1]["id"])
    {
        return Err("Invalid or duplicate score IDs".into());
    }
    Ok(snapshot["scores"].take())
}

fn main() -> Result<(), Box<dyn Error>> {
    let count = std::env::args()
        .nth(1)
        .ok_or("Missing count")?
        .parse::<u32>()?;
    if !(1..=99_997).contains(&count) {
        return Err("Choose 1–99997 scores".into());
    }
    let game = tempdir()?;
    let home = tempdir()?;
    let db = game.path().join("scores.db");
    common::fixture(game.path(), count)?;
    let original = fs::read(&db)?;
    let profile = Profile::open(home.path())?;
    profile.select(Calculator::Rosu)?;
    profile.add(Installation::Stable(game.path(), None))?;
    let first = profile.scan(Scan::Automatic)?;
    let warm = profile.scan(Scan::Incremental)?;
    if !first.errors.is_empty()
        || !warm.errors.is_empty()
        || !warm.skipped
        || profile.play_count()? != i64::from(count)
        || fs::read(&db)? != original
    {
        return Err("Initial or warm scan mismatch".into());
    }
    common::fixture(game.path(), count + 3)?;
    let backup = fs::read(&db)?;
    let delta = profile.scan(Scan::Automatic)?;
    if !delta.errors.is_empty()
        || delta.unchanged != count as usize
        || delta.new_scores != 3
        || delta.calculated != 3
        || profile.play_count()? != i64::from(count + 3)
    {
        return Err("Unexpected delta scan".into());
    }
    let expected = scores(&profile, count + 3)?;
    let force = profile.scan(Scan::Force)?;
    if !force.errors.is_empty()
        || scores(&profile, count + 3)? != expected
        || fs::read(&db)? != backup
    {
        return Err("Forced scan differs or source changed".into());
    }
    drop(profile);
    let reopened = Profile::open(home.path())?;
    if scores(&reopened, count + 3)? != expected {
        return Err("Reopen mismatch".into());
    }
    fs::write(&db, b"invalid")?;
    if reopened.scan(Scan::Force)?.errors.is_empty() || scores(&reopened, count + 3)? != expected {
        return Err("Bad input displaced valid scores".into());
    }
    fs::write(&db, &backup)?;
    if !reopened.scan(Scan::Force)?.errors.is_empty() || scores(&reopened, count + 3)? != expected {
        return Err("Restore failed".into());
    }
    println!(
        "Synthetic stable · {count} + 3 · unique IDs · cold/warm/delta/force {}/{}/{}/{} ms · snapshot, reopen, recovery OK",
        first.elapsed_ms, warm.elapsed_ms, delta.elapsed_ms, force.elapsed_ms
    );
    Ok(())
}
