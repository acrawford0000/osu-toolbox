//! Fictional stable library with one map and a configurable play history.
use std::{error::Error, fs, path::Path};

pub fn fixture(archive: &Path, count: u32) -> Result<(), Box<dyn Error>> {
    let folder = archive.join("Songs").join("Sample");
    fs::create_dir_all(&folder)?;
    let objects = (0..16)
        .map(|i| format!("256,192,{},1,0,0:0:0:0:", 1000 + i * 300))
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!(
        "osu file format v14\n[General]\nAudioFilename: audio.mp3\nMode:0\n[Metadata]\nTitle:Shared song\nArtist:Fixture artist\nCreator:Fixture mapper\nVersion:Test difficulty\n[Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:5\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n[Events]\n0,0,\"background.jpg\",0,0\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n{objects}\n"
    );
    let hash = format!("{:x}", md5::compute(text.as_bytes()));
    let replay = osu_db::Replay {
        mode: osu_db::Mode::Standard,
        version: 20171101,
        beatmap_hash: Some(hash.clone()),
        player_name: Some("Friend".into()),
        replay_hash: Some("fixture".into()),
        count_300: 15,
        count_100: 1,
        count_50: 0,
        count_geki: 0,
        count_katsu: 0,
        count_miss: 0,
        score: 123456,
        max_combo: 16,
        perfect_combo: true,
        mods: osu_db::ModSet::from_bits(0),
        life_graph: None,
        timestamp: chrono::DateTime::from_timestamp(1500000000, 0)
            .ok_or("timestamp outside supported range")?,
        replay_data: None,
        raw_replay_data: None,
        online_score_id: 0,
    };
    osu_db::ScoreList {
        version: 20171101,
        beatmaps: vec![osu_db::score::BeatmapScores {
            hash: Some(hash.clone()),
            scores: (0..count)
                .map(|i| {
                    let mut play = replay.clone();
                    play.timestamp += chrono::Duration::milliseconds(i64::from(i) * 1000);
                    play.score += i;
                    play
                })
                .collect(),
        }],
    }
    .save(archive.join("scores.db"))
    .map_err(|e| format!("{e:?}"))?;

    fs::write(folder.join("synthetic.osu"), text)?;
    fs::write(folder.join("background.jpg"), [0xff, 0xd8, 0xff, 0xd9])?;
    fs::write(folder.join("audio.mp3"), b"ID3")?;
    Ok(())
}
