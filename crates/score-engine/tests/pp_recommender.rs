//! Only generated, disposable .osu files are used here.
use score_engine::{Installation, Profile, catalog::recommendations::project};
use std::{error::Error, fs};

fn chart(id: u32, mode: u8) -> String {
    let mut chart = format!(
        "osu file format v14\n\n[General]\nMode:{mode}\nAudioFilename: audio.ogg\n\n[Metadata]\nTitle:Example\nArtist:Test\nCreator:Toolbox\nVersion:Sky\nBeatmapID:{id}\nBeatmapSetID:42\n\n[Difficulty]\nCircleSize:4\nOverallDifficulty:7\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n\n[HitObjects]\n"
    );
    for i in 0..200 {
        chart.push_str(&format!(
            "{},192,{},1,0\n",
            64 + (i % 4) * 96,
            1000 + i * 150
        ));
    }
    chart
}

#[test]
fn actual_hit_counts_and_pp_are_projected_from_native_bytes() -> Result<(), Box<dyn Error>> {
    for mode in 0..4 {
        let c = project(chart(901, mode).as_bytes()).ok_or("no projection")?;
        assert_eq!((c.id, c.set, c.mode), (901, 42, mode));
        assert_eq!(c.estimates.len(), 5);
        let normal = c.estimates[0].as_ref().ok_or("missing 98%")?;
        let perfect = c.estimates[2].as_ref().ok_or("missing perfect")?;
        assert!(perfect.pp >= normal.pp);
        assert!((perfect.accuracy - 100.).abs() < 0.01);
        if mode == 0 {
            assert!((normal.accuracy - 98.).abs() < 0.01);
            assert!(c.estimates[3].as_ref().is_some_and(|e| e.pp > normal.pp));
            assert!(c.estimates[4].as_ref().is_some_and(|e| e.pp < normal.pp));
        }
    }
    assert!(project(b"not a chart").is_none());
    assert!(project(chart(0, 0).as_bytes()).is_none());
    assert!(project(&vec![0; 9 << 20]).is_none());
    Ok(())
}

#[test]
fn exact_installed_siblings_without_any_score_history() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("stable");
    let songs = root.join("Songs/Example");
    fs::create_dir_all(&songs)?;
    for id in [901, 902] {
        let text = chart(id, 0).replace("Title:Example", "Title:Night song\nTitleUnicode:夜の歌");
        let export = serde_json::to_value(project(text.as_bytes()).ok_or("no projection")?)?;
        assert_eq!(export["title"], "夜の歌");
        assert!(export.get("titleReading").is_none());
        assert!(export.get("titleRomanized").is_none());
        fs::write(songs.join(format!("{id}.osu")), text)?;
    }
    let profile = Profile::open(&temp.path().join("profile"))?;
    profile.add(Installation::Stable(&root, None))?;
    assert!(profile.pp_candidates(0, &[], || false).is_err());
    profile.refresh_beatmaps()?;
    let list = profile.pp_candidates(0, &[], || false)?;
    assert_eq!(list.len(), 2);
    assert_ne!(list[0].revision, list[1].revision);
    assert_eq!(list[0].clients, ["stable"]);
    let row = &list[0];
    assert_eq!(row.title, "夜の歌");
    assert_eq!(row.title_reading.as_deref(), Some("yoru no uta"));
    assert_eq!(row.title_romanized.as_deref(), Some("Night song"));
    assert!(profile.pp_installed(&row.revision, row.id, 42, "stable")?);
    assert!(!profile.pp_installed(&row.revision, row.id, 42, "lazer")?);
    assert!(!profile.pp_installed(&row.revision, row.id, 43, "both")?);
    assert!(profile.pp_candidates(1, &[], || false)?.is_empty());
    assert!(profile.pp_candidates(0, &[], || true).is_err());
    assert!(
        profile
            .pp_candidates(0, &["invalid".to_owned()], || false)
            .is_err()
    );
    fs::write(songs.join("901.osu"), chart(903, 0))?;
    let current = profile.pp_candidates(0, &[list[0].revision.clone()], || false)?;
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].id, 902);
    assert_eq!(profile.play_count()?, 0);
    Ok(())
}
