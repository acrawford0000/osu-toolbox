//! An adopted score history has the original host's file index but no published catalog yet.
mod common;
use score_engine::{Installation, Profile, Scan};
use std::fs;

#[test]
fn adopted_plays_need_no_rescan_and_reopen_with_the_same_tags()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let game = temp.path().join("stable");
    let homes = [temp.path().join("standalone")];
    let shared = temp.path().join("suite");
    common::fixture(&game, 4)?;
    {
        let app = Profile::open(&homes[0])?;
        app.add(Installation::Stable(&game, None))?;
        assert_eq!(app.scan(Scan::Incremental)?.new_scores, 4);
        app.wait_for_calculator()?;
    }
    let choices = Profile::history_status(&shared, &homes)?.choices;
    Profile::adopt(&shared, &homes, &choices[0].token)?;
    let launcher = Profile::open_suite(&shared, &homes)?;
    assert!(!shared.join("beatmaps-v1.sqlite").exists());
    let original = launcher.worker_snapshot()?;
    let before = launcher.cached_pattern_tags()?;
    assert_eq!((before.total, before.missing), (1, 1));
    let first = launcher.pattern_tags(|_, _| false)?;
    assert_eq!((first.total, first.abstained, first.reused), (1, 1, 0));
    assert_eq!(launcher.worker_snapshot()?, original);
    drop(launcher);
    fs::remove_file(game.join("Songs/Sample/synthetic.osu"))?;
    let standalone = Profile::open_suite(&shared, &homes)?;
    let repeated = standalone.cached_pattern_tags()?;
    assert_eq!(
        (repeated.total, repeated.abstained, repeated.reused),
        (1, 1, 1)
    );
    assert_eq!(standalone.worker_snapshot()?, original);
    Ok(())
}
