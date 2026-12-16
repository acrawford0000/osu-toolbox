//! Time the desktop import path on a generated lazer fixture in a disposable profile.
//! See runtime/lazer/fixtures-dotnet/README.md. Only aggregate timings leave the process.
use score_engine::{Installation, Profile, Scan, SongQuery};
use std::{
    env,
    error::Error,
    path, thread,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn Error>> {
    let root = path::absolute(
        env::args_os()
            .nth(1)
            .ok_or("supply a synthetic lazer directory")?,
    )?;
    let tmp = tempfile::tempdir()?;
    let profile = Profile::open_shared(&tmp.path().join("host"), &tmp.path().join("folders"))?;
    profile.add(Installation::Lazer(&root))?;
    for label in ["first", "unchanged"] {
        let start = Instant::now();
        let scan = thread::scope(|scope| {
            let task = scope.spawn(|| profile.scan(Scan::Incremental));
            let mut last = String::new();
            while !task.is_finished() {
                if let Ok(progress) = profile.progress()
                    && let Ok(value) = serde_json::to_value(progress)
                    && let Some(stage) = value["stage"].as_str()
                    && !stage.is_empty()
                    && stage != last
                {
                    println!("{label} {:>8} ms  {stage}", start.elapsed().as_millis());
                    stage.clone_into(&mut last);
                }
                thread::sleep(Duration::from_millis(10));
            }
            task.join()
        })
        .map_err(|_| "scan thread failed")??;
        if scan.completed != 1 || !scan.errors.is_empty() {
            return Err("fixture import failed".into());
        }
        let snapshot_start = Instant::now();
        let size = profile.worker_snapshot()?.len();
        let snapshot = snapshot_start.elapsed().as_millis();
        let ready = start.elapsed().as_millis();
        profile.wait_for_calculator()?;
        let done = start.elapsed().as_millis();
        let songs = profile.songs(&SongQuery {
            limit: 1,
            ..Default::default()
        })?;
        if songs.total == 0
            || (label == "first" && scan.calculated == 0)
            || (label == "unchanged" && (!scan.skipped || scan.calculated != 0))
        {
            return Err("expected indexed songs, calculated plays and an incremental cache hit. Generate a --store fixture.".into());
        }
        println!(
            "{label} import={}ms snapshot={snapshot}ms worker_ready={ready}ms calculator_done={done}ms plays={} calculated={} songs={} lists={} snapshot_bytes={size}",
            scan.elapsed_ms,
            profile.play_count()?,
            scan.calculated,
            songs.total,
            profile.collections()?.len()
        );
    }
    Ok(())
}
