//! Aggregate timings on a disposable copy of a folder registry. No score history
//! or user-identifying values are logged. Never run against a production profile.
use score_engine::{Profile, catalog::AtlasFilter};
use std::{env, error::Error, path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let input = PathBuf::from(
        env::args_os()
            .nth(1)
            .ok_or("Supply a scratch benchmark directory")?,
    );
    if !input.join("scratch-atlas").is_file() {
        return Err("Missing scratch-atlas marker".into());
    }
    let host = tempfile::tempdir()?;
    let p = Profile::open_shared(host.path(), &input.join("folders"))?;
    if env::args().nth(2).as_deref() == Some("refresh") {
        let started = Instant::now();
        let result = p.refresh_beatmaps()?;
        println!(
            "Refresh {:?}, {} warnings",
            started.elapsed(),
            result.warnings
        );
    }
    for _ in 0..3 {
        let start = Instant::now();
        let data = p.beatmap_atlas()?;
        let elapsed = start.elapsed();
        let header = u32::from_le_bytes(
            data.get(..4)
                .ok_or("Refresh this profile first")?
                .try_into()?,
        ) as usize;
        let meta: serde_json::Value = serde_json::from_slice(&data[4..4 + header])?;
        let token = meta["token"].as_str().ok_or("Missing token")?;
        let points = &data[4 + header..];
        let unknown = points
            .as_chunks::<20>()
            .0
            .iter()
            .filter(|p| p[16] > 3)
            .count();
        let tagged = points
            .as_chunks::<20>()
            .0
            .iter()
            .filter(|p| p[17] != 0)
            .count();
        let start = Instant::now();
        let matches = p.beatmap_matches(
            token,
            &AtlasFilter {
                search: "hard".into(),
                ..AtlasFilter::default()
            },
        )?;
        let search = start.elapsed();
        assert_eq!(matches.len(), points.len() / 5);
        let id = points
            .get(..16)
            .ok_or("No installed difficulties")?
            .iter()
            .fold(String::new(), |mut s, byte| {
                use std::fmt::Write;
                write!(s, "{byte:02x}").expect("string");
                s
            });
        let start = Instant::now();
        let _set = p.difficulty_set(token, &id, "", 0)?;
        println!(
            "{} revisions, {tagged} tagged, {unknown} unknown mode, {} bytes, atlas {elapsed:?}, search {search:?}, set {:?}",
            points.len() / 20,
            data.len(),
            start.elapsed()
        );
    }
    Ok(())
}
