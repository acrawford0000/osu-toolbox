//! Independent chart fixtures for geometry and timing.

#![cfg(feature = "playback")]

use osu_replay::{Error, beatmap, beatmap_with_cancel};
use std::cell::Cell;

const CHART: &str = "osu file format v14
[General]
Mode: 0
StackLeniency: 0.5
[Metadata]
Title: Part One: Finale
Artist: Test
Version: Advanced
Creator: Mapper
Source: Episode 1: Opening
[Difficulty]
CircleSize:4
HPDrainRate:6.5
OverallDifficulty:7
SliderMultiplier:1
SliderTickRate:2
[TimingPoints]
0,500,4,2,1,50,1,0
500,-50,4,3,1,65,0,1
2200,400,3,2,1,50,1,8
[HitObjects]
80,92,0,1,8
100,200,1000,6,4,L|400:200,2,200
256,192,2300,8,2,3200
100,200,3300,2,0,B|200:100|300:200,1,200
";

#[test]
fn geometry_includes_ordered_ticks_full_spans_and_inherited_timing()
-> Result<(), Box<dyn std::error::Error>> {
    let chart = beatmap(CHART.as_bytes())?;
    assert_eq!(chart.title, "Part One: Finale");
    assert_eq!(chart.source, "Episode 1: Opening");
    assert_eq!(chart.hp, Some(6.5));
    assert_eq!(
        (chart.cs, chart.od, chart.ar, chart.stack_leniency),
        (4.0, 7.0, 7.0, 0.5)
    );
    assert_eq!(chart.objects.len(), 4);
    let head = &chart.objects[0];
    assert!(head.combo);
    assert_eq!(
        (head.kind.as_str(), head.end, head.sound),
        ("circle", 0.0, 8)
    );
    let slider = &chart.objects[1];
    assert_eq!(slider.path, [(100.0, 200.0), (300.0, 200.0)]);
    assert_eq!(slider.spans, 2);
    assert_eq!(slider.end, 2000.0);
    assert_eq!(slider.ticks, [0.5]);
    assert!(slider.combo);
    assert_eq!((slider.kind.as_str(), slider.sound), ("slider", 4));
    let spinner = &chart.objects[2];
    assert_eq!((spinner.kind.as_str(), spinner.end), ("spinner", 3200.0));
    let curved = &chart.objects[3];
    assert!(curved.path.len() > 5);
    assert!(curved.path.iter().any(|p| p.1 < 155.0));
    assert_eq!(curved.end, 4100.0);
    assert_eq!(curved.ticks, [0.25, 0.5, 0.75]);
    let json = serde_json::to_value(&chart)?;
    assert_eq!(json["stackLeniency"], 0.5);
    assert_eq!(json["sliderMultiplier"], 1.0);
    assert_eq!(json["timing"][1]["beatLength"], 500.0);
    assert_eq!(json["timing"][1]["velocity"], 2.0);
    assert_eq!(json["timing"][2]["velocity"], 1.0);
    assert_eq!(json["timing"][1]["tempoStart"], 0.0);
    assert_eq!(json["timing"][1]["bank"], 3);
    assert_eq!(json["timing"][1]["volume"], 65);
    assert_eq!(json["timing"][1]["kiai"], true);
    assert_eq!(json["timing"][2]["tempoStart"], 2200.0);
    assert_eq!(json["timing"][2]["meter"], 3);
    assert_eq!(json["timing"][2]["omitFirstBarLine"], true);
    assert!(
        json["objects"]
            .as_array()
            .is_some_and(|objects| objects.iter().all(|object| object.get("samples").is_none()))
    );
    Ok(())
}

#[test]
fn mapset_id_is_optional_and_filenames_stay_out_of_playback()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = |id: &str| {
        CHART
            .replace("[General]", "[General]\nAudioFilename:PrivateSong.mp3")
            .replace("[Metadata]", &format!("[Metadata]\nBeatmapSetID:{id}"))
    };
    let chart = serde_json::to_value(beatmap(fixture("123 // set").as_bytes())?)?;
    assert_eq!(chart["beatmapSetId"], 123);
    assert!(!chart.to_string().contains("PrivateSong.mp3"));
    for id in ["-1", "0", "n/a", "999999999999999999999", ""] {
        let parsed = serde_json::to_value(beatmap(fixture(id).as_bytes())?)?;
        assert!(parsed.get("beatmapSetId").is_none(), "{id}");
    }
    Ok(())
}

#[test]
fn sample_overrides_preserve_banks_gain_and_chronological_slider_edges()
-> Result<(), Box<dyn std::error::Error>> {
    let data = "osu file format v14
[TimingPoints]
0,500,4,2,1,50,1,0
[HitObjects]
64,92,1000,1,3,3:2:0:85:
128,128,2000,2,4,L|256:128,2,128,3|4|8,0:0|1:2|3:0,1:2:0:0:
256,128,5000,1,2,3:0:0:140:
320,128,6000,1,0,0:0:1:40:mapper-only.wav
";
    let chart = serde_json::to_value(beatmap(data.as_bytes())?)?;
    let objects = &chart["objects"];
    assert_eq!(objects[0]["sound"], 3);
    assert_eq!(
        objects[0]["samples"],
        serde_json::json!({
            "bank": 3, "additionBank": 2, "volume": 85
        })
    );
    assert_eq!(
        objects[1]["samples"],
        serde_json::json!({
            "bank": 1, "additionBank": 2,
            "edges": [{"node": 0, "sound": 3}, {"node": 2, "sound": 8, "bank": 3}]
        })
    );
    assert_eq!(
        objects[2]["samples"],
        serde_json::json!({ "bank": 3, "volume": 100 })
    );
    assert_eq!(objects[3]["samples"], serde_json::json!({ "volume": 40 }));
    Ok(())
}

#[test]
fn historical_offsets_apply_to_audio_only_and_pre_v8_ticks_ignore_sv() -> Result<(), Error> {
    let chart = beatmap(CHART.replace("v14", "v4").as_bytes())?;
    assert_eq!(chart.offset, 24.0);
    assert_eq!(chart.objects[1].time, 1000.0);
    assert_eq!(chart.objects[1].ticks, [0.25, 0.5, 0.75]);
    Ok(())
}

#[test]
fn taiko_catch_and_mania_keep_native_objects_and_chord_order() -> Result<(), Error> {
    for mode in 1..=3 {
        let data = CHART.replace("Mode: 0", &format!("Mode: {mode}"));
        let chart = beatmap(data.as_bytes())?;
        assert_eq!(chart.mode, mode);
        assert_eq!(chart.objects[1].end, 2000.0);
        assert_eq!(chart.timing[1].velocity, 2.0);
    }
    let data = "osu file format v14\n[General]\nMode:3\n[TimingPoints]\n0,500\n900,-2000,4,2,0,80,0,0\n[HitObjects]\n384,192,500,128,2,600500:0:0:0:0:\n128,192,500,1,0";
    let chart = beatmap(data.as_bytes())?;
    assert!(chart.hp.is_none());
    assert!(chart.source.is_empty());
    assert_eq!(chart.timing[1].velocity, 0.05);
    assert_eq!(chart.objects[0].kind, "hold");
    assert_eq!(chart.objects[0].end, 600500.0);
    assert_eq!((chart.objects[0].x, chart.objects[1].x), (384.0, 128.0));
    Ok(())
}

#[test]
fn malformed_objects_cannot_silently_disappear_or_expand_unboundedly() {
    for bad in [
        "1,1,1,1",
        "0,0,NaN,1,0",
        "0,0,1,2,0,L|1:1,-2147483648,15",
        "0,0,1,2,0,L|1:1,513,15",
        "0,0,1,2,0,B|,3,1",
        "0,0,1,2,0,L|44444:200,2,20",
        "0,0,1,3,0,L|1:1,1,1",
    ] {
        assert!(
            beatmap(format!("{CHART}{bad}").as_bytes()).is_err(),
            "{bad}"
        );
    }
    let path = "|100:200".repeat(256);
    let map = format!("{CHART}1,1,1,2,0,B{path},1,15");
    assert_eq!(beatmap(map.as_bytes()), Err(Error::Limit));
    assert!(beatmap(CHART.replace("Mode: 0", "Mode: 9").as_bytes()).is_err());
    assert_eq!(
        beatmap(b"osu file format v14\n[HitObjects]"),
        Err(Error::Beatmap)
    );
    assert_eq!(beatmap(&vec![0; (8 << 20) + 1]), Err(Error::Limit));
}

#[test]
fn line_budget_applies_before_trimming_or_skipping_comments() {
    let spaces = " ".repeat(64 << 10);
    for source in [
        format!("//{spaces}\n{CHART}"),
        format!("{spaces}{CHART}"),
        format!("{CHART}{spaces}1,1,1,1,0"),
    ] {
        assert_eq!(beatmap(source.as_bytes()), Err(Error::Limit));
    }
}

#[test]
fn cancellation_stops_before_rendering_every_object() {
    let checks = Cell::new(0);
    let result = beatmap_with_cancel(CHART.as_bytes(), || {
        checks.set(checks.get() + 1);
        checks.get() == 4
    });
    assert_eq!(result, Err(Error::Cancelled));
}

#[test]
fn lazer_unicode_and_fractional_geometry_survive_native_decoding() -> Result<(), Error> {
    let map = beatmap(
        "\u{feff}// synthetic
osu file format v128 // lazer
[Metadata]
Title:Title
TitleUnicode:曲
Artist:Maker: Name
ArtistUnicode:
[HitObjects]
163.25,128.5,1500.5,1,0
100.5,128.25,2100.5,2,0,L|150.75:128.25|200.5:128.25,1,100
"
        .as_bytes(),
    )?;
    assert_eq!(
        (map.title.as_str(), map.artist.as_str()),
        ("曲", "Maker: Name")
    );
    let circle = &map.objects[0];
    assert_eq!((circle.x, circle.y, circle.time), (163.25, 128.5, 1500.5));
    assert_eq!(
        map.objects[1].path,
        [(100.5, 128.25), (150.75, 128.25), (200.5, 128.25)]
    );
    Ok(())
}

#[test]
fn legacy_stars_use_breaks_whole_seconds_and_original_start_times() -> Result<(), Error> {
    let map = CHART.replace("3300,2", "10999,2");
    assert_eq!(beatmap(map.as_bytes())?.legacy_stars, 3);
    let short = map.replace("[TimingPoints]", "[Events]\n2,1000,9020\n[TimingPoints]");
    assert_eq!(beatmap(short.as_bytes())?.breaks, [(1000., 9020.)]);
    assert_eq!(beatmap(short.as_bytes())?.legacy_stars, 4);
    let drums = short
        .replace("Mode: 0", "Mode: 1")
        .replace("CircleSize:4", "CircleSize:10");
    assert_eq!(beatmap(drums.as_bytes())?.legacy_stars, 4);
    Ok(())
}

#[test]
fn slider_duration_uses_legacy_inherited_timing_precision() -> Result<(), Box<dyn std::error::Error>>
{
    let chart = beatmap(CHART.replace("-50,", "-66.6666667,").as_bytes())?;
    let expected = 1000.0 + 20.0 * f64::from(66.666_664_f32);
    assert!((chart.objects[1].end - expected).abs() < 1e-8);
    Ok(())
}
