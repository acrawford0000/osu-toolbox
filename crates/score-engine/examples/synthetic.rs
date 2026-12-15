//! Generate a new fictional installation for comparing the offline importers.
#[path = "../tests/common/mod.rs"]
mod common;
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let dest = PathBuf::from(
        args.next()
            .ok_or("Pass a new directory and optional play count")?,
    );
    let count = args
        .next()
        .map(|n| n.into_string().map_err(|_| "Expected an integer"))
        .transpose()?
        .map(|n| n.parse::<u32>())
        .transpose()?
        .unwrap_or(200);
    if !(1..=100_000).contains(&count) {
        return Err("Use a count from 1 to 100000".into());
    }
    fs::create_dir(&dest)?;
    common::fixture(&dest, count)
}
