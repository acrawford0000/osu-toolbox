//! Serialize a real importer snapshot for the cross-language worker contract test.
//! Only freshly generated data can be selected by this example.
#[path = "../tests/common/mod.rs"]
mod common;
use score_engine::{Installation, Profile, Scan, Service};
use std::{error::Error, io::Write};
fn main() -> Result<(), Box<dyn Error>> {
    let home = tempfile::tempdir()?;
    let game = tempfile::tempdir()?;
    common::fixture(game.path(), 180)?;
    let profile = Profile::open(home.path())?;
    profile.add(Installation::Stable(game.path(), None))?;
    let report = profile.scan(Scan::Incremental)?;
    if report.completed != 1 || !report.errors.is_empty() {
        return Err("Fixture scan failed".into());
    }
    profile.wait_for_calculator()?;
    profile.request(Service::Link(
        42000,
        "Friend".into(),
        vec!["Old Name".into()],
    ))?;
    std::io::stdout()
        .lock()
        .write_all(&profile.worker_snapshot()?)?;
    Ok(())
}
