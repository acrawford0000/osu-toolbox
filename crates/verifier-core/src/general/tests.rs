use super::*;
use crate::{Issue, parse};

fn asset(name: &str, bytes: &[u8]) -> Asset {
    Asset {
        name: name.into(),
        size: bytes.len() as u64,
        bytes: Some(bytes.into()),
        hash: None,
    }
}

fn difficulty(index: usize, version: &str, events: &str, objects: &str) -> Map {
    let file = format!("Test - Song (Host) [{version}].osu");
    parse(
        index,
        &file,
        &format!(
            "osu file format v14\n[General]\nAudioFilename: song.mp3\n[Metadata]\nTitle:Song\nArtist:Test\nCreator:Host\nVersion:{version}\nTags:Japanese rock\n[Difficulty]\nSliderMultiplier:1\nSliderTickRate:1\n[Events]\n{events}\n[TimingPoints]\n0,500,4,1,1,100,1,0\n[HitObjects]\n{objects}\n"
        ),
    )
}

fn inspect(maps: &[Map], files: &[Asset]) -> Output {
    let mut out = Output::default();
    run(maps, files, &mut out, &|| false);
    out
}

fn issues<'a>(out: &'a Output, id: &str) -> Vec<&'a Issue> {
    out.issues
        .iter()
        .filter(|issue| issue.check == id)
        .collect()
}

fn wav(frames: &[[i16; 2]], stereo: bool) -> Vec<u8> {
    let channels = if stereo { 2u16 } else { 1 };
    let len = frames.len() as u32 * u32::from(channels) * 2;
    let mut data = b"RIFF".to_vec();
    data.extend((36 + len).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16_u32.to_le_bytes());
    data.extend(1_u16.to_le_bytes());
    data.extend(channels.to_le_bytes());
    data.extend(8000_u32.to_le_bytes());
    data.extend((16000 * u32::from(channels)).to_le_bytes());
    data.extend((channels * 2).to_le_bytes());
    data.extend(16_u16.to_le_bytes());
    data.extend(b"data");
    data.extend(len.to_le_bytes());
    for frame in frames {
        for value in &frame[..usize::from(channels)] {
            data.extend(value.to_le_bytes());
        }
    }
    data
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut header = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR".to_vec();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
    header
}

#[test]
fn empty_difficulty_and_missing_bytes_have_distinct_states() {
    let map = difficulty(0, "Hard", "", "");
    let files = [
        asset("Empty.osu", b" \r\n"),
        asset("Empty.wav", b""),
        Asset {
            name: "missing.png".into(),
            ..Asset::default()
        },
    ];
    let out = inspect(&[map], &files);
    assert_eq!(issues(&out, "CheckEmptyDifficultyFile").len(), 1);
    assert_eq!(issues(&out, "CheckZeroBytes").len(), 1);
    assert!(out.states[&("CheckZeroBytes", None)].is_some());
    assert!(issues(&out, "CheckUpdateValidity").is_empty());
}

#[test]
fn missing_input_cannot_prove_unused_assets() {
    let mut out = Output {
        partial: true,
        ..Output::default()
    };
    run(
        &[difficulty(0, "Hard", "", "")],
        &[asset("maybe-used.png", b"")],
        &mut out,
        &|| false,
    );
    assert!(issues(&out, "CheckUnusedFiles").is_empty());
    assert!(out.states[&("CheckUnusedFiles", None)].is_some());
}

#[test]
fn title_fields_and_tag_order_are_compared_independently() {
    let mut first = difficulty(0, "Hard", "", "");
    let mut other = difficulty(1, "Guest's Insane", "", "");
    other.fields.insert("Tags".into(), "rock Japanese".into());
    first.fields.insert("TitleUnicode".into(), "歌".into());
    other.fields.insert("TitleUnicode".into(), "歌".into());
    other.fields.insert("Title".into(), "Song 2".into());
    let out = inspect(&[first, other], &[]);
    let diff = issues(&out, "CheckInconsistentMetadata");
    assert_eq!(diff.len(), 1);
    assert!(diff[0].message.contains("Title"));
    assert!(issues(&out, "CheckUnicode").is_empty());
    assert_eq!(issues(&out, "CheckGuestTags").len(), 1);
    assert!(issues(&out, "CheckGenreLanguage").is_empty());
}

#[test]
fn marker_aliases_and_tag_only_permissions_respect_word_boundaries() {
    let mut map = difficulty(0, "Easy", "", "");
    map.fields
        .insert("Artist".into(), "NOMAD ft. SoundWarper".into());
    map.fields
        .insert("Title".into(), "Song (TV Version)".into());
    map.fields
        .insert("Tags".into(), "rock Japanese NOMA Megarex".into());
    let out = inspect(&[map], &[]);
    let levels = issues(&out, "CheckContentUsagePermissions")
        .iter()
        .map(|i| i.level)
        .collect::<Vec<_>>();
    assert_eq!(levels, vec![Level::Minor, Level::Minor, Level::Warning]);
    assert_eq!(issues(&out, "CheckMarkerFormat").len(), 1);
    assert!(
        issues(&out, "CheckTitleMarkers")
            .iter()
            .any(|i| i.level == Level::Problem)
    );
}

#[test]
fn shared_storyboard_animation_and_per_map_images_are_resolved_once() {
    let first = difficulty(0, "Easy", "0,0,\"big.jpg\",0,0", "");
    let other = difficulty(1, "Hard", "0,0,\"BIG.JPG\",0,0", "");
    let storyboard=b"[Events]\nAnimation,Overlay,Centre,\"fx\\a,b.png\",320,240,2,80\n L,0,3\n  F,0,0,500,0,1\n";
    let files = [
        asset("big.jpg", &png(2561, 1440)),
        asset("Test - Song (Host).osb", storyboard),
        asset("fx/a,b0.png", &png(4250, 4000)),
        asset("fx/a,b1.png", &png(4251, 4000)),
        asset("other.png", &png(5, 5)),
    ];
    let out = inspect(&[first, other], &files);
    assert_eq!(issues(&out, "CheckBgResolution").len(), 1);
    assert!(issues(&out, "CheckBgPresence").is_empty());
    assert_eq!(issues(&out, "CheckSpriteResolution").len(), 1);
    assert!(out.references_complete);
    assert_eq!(out.references["big.jpg"].maps, BTreeSet::from([0, 1]));
    assert!(out.references["fx/a,b0.png"].shared);
    assert!(out.references["fx/a,b1.png"].maps.is_empty());
    assert!(!out.references.contains_key("other.png"));
    assert_eq!(out.media["big.jpg"], "Background · 2561 × 1440");
    assert_eq!(issues(&out, "CheckImageFileFormat").len(), 1);
    assert_eq!(issues(&out, "CheckOverlayLayer").len(), 1);
    let unused = issues(&out, "CheckUnusedFiles");
    assert_eq!(unused.len(), 1);
    assert!(unused[0].message.contains("other.png"));
}

#[test]
fn invalid_sizes_and_parent_references_do_not_trigger_reads() {
    let events = "Animation,Background,Centre,\"x.png\",0,0,4294967295,0\nSprite,Foreground,Centre,\"../external.png\",0,0";
    let out = inspect(&[difficulty(0, "Hard", events, "")], &[]);
    assert!(out.states[&("CheckUnusedFiles", None)].is_some());
    assert!(out.states[&("CheckSpriteResolution", None)].is_some());
    assert!(
        issues(&out, "CheckSpriteResolution")
            .iter()
            .any(|i| i.level == Level::Problem)
    );
}

#[test]
fn waveform_boundaries_distinguish_delayed_quiet_and_intentional_blank_samples() {
    let map = difficulty(0, "Easy", "", "32,32,1200,1,0,0:0:0:0:");
    for (frames, delay, silent, short) in [
        (vec![[6000, 0]; 200], false, false, false),
        (vec![[0, 0]; 199], false, true, true),
        (vec![[500, 0]; 200], false, false, false),
        (vec![], false, false, false),
        (
            [vec![[0, 0]; 40], vec![[8000, 0]; 160]].concat(),
            true,
            false,
            false,
        ),
    ] {
        let out = inspect(
            std::slice::from_ref(&map),
            &[asset("normal-hitnormal.wav", &wav(&frames, false))],
        );
        let delays = issues(&out, "CheckHitSoundDelay");
        assert_eq!(delays.len(), usize::from(delay), "{:?}", out.issues);
        if delay {
            assert_eq!(delays[0].level, Level::Problem);
            assert_eq!(delays[0].time, None);
        }
        assert_eq!(
            issues(&out, "CheckSilentHitSounds").len(),
            usize::from(silent)
        );
        assert_eq!(
            issues(&out, "CheckHitSoundLength").len(),
            usize::from(short)
        );
        assert!(issues(&out, "CheckHitSoundImbalance").is_empty());
    }
}

#[test]
fn only_gradual_attack_warnings_cite_the_active_note() {
    let map = difficulty(0, "Hard", "", "32,32,250,1,0,0:0:0:0:");
    for (ms, level, expected) in [(2, Level::Minor, None), (6, Level::Warning, Some(250.))] {
        let mut frames = vec![[200, 0]; ms * 8];
        frames.extend([[16_000, 0]; 240]);
        let out = inspect(
            std::slice::from_ref(&map),
            &[asset("normal-hitnormal.wav", &wav(&frames, false))],
        );
        let delays = issues(&out, "CheckHitSoundDelay");
        assert_eq!(delays.len(), 1);
        assert_eq!((delays[0].level, delays[0].time), (level, expected));
    }
}

#[test]
fn stereo_swap_and_sample_overrides_follow_active_timing_points() {
    let mut map = difficulty(0, "Hard", "", "32,32,1000,1,4,0:2:3:0:");
    map.timing[0].sample = 3;
    for (frame, side) in [([0, 17000], "left"), ([17000, 0], "right")] {
        let out = inspect(
            std::slice::from_ref(&map),
            &[asset("soft-hitfinish3.wav", &wav(&[frame; 200], true))],
        );
        let imbalance = issues(&out, "CheckHitSoundImbalance");
        assert_eq!(imbalance.len(), 1);
        assert!(imbalance[0].message.contains(side));
        assert_eq!(issues(&out, "CheckCommonFinish").len(), 1);
        assert!(issues(&out, "CheckUnusedFiles").is_empty());
    }
}

#[test]
fn mislabeled_track_uses_actual_encoding_and_eighty_percent_cutoff() {
    let files = [asset("song.mp3", &wav(&[[500, 0]; 8000], false))];
    for (time, warnings) in [(800, 1), (801, 0)] {
        let map = difficulty(0, "Easy", "", &format!("32,32,{time},1,0,0:0:0:0:"));
        let out = inspect(&[map], &files);
        assert_eq!(issues(&out, "CheckAudioFormat")[0].level, Level::Problem);
        assert_eq!(out.media["song.mp3"], "WAV · 0:01 · 128 kbps · 8 kHz mono");
        assert!(issues(&out, "CheckBitrate").is_empty(), "{:?}", out.issues);
        assert_eq!(issues(&out, "CheckAudioUsage").len(), warnings);
    }
}

#[test]
fn corrupt_audio_and_incomplete_audio_have_different_outcomes() {
    let map = difficulty(0, "Hard", "", "");
    let mut file = asset("song.mp3", b"corrupt audio");
    let out = inspect(std::slice::from_ref(&map), std::slice::from_ref(&file));
    assert_eq!(issues(&out, "CheckAudioFormat")[0].level, Level::Error);
    // The reference throws here. Keep the failure visible without aborting
    // unrelated checks or inventing a numerical bitrate.
    assert_eq!(issues(&out, "CheckBitrate")[0].level, Level::Error);
    assert!(!out.media.contains_key("song.mp3"));
    file.size = 1000;
    let out = inspect(&[map], &[file]);
    assert!(issues(&out, "CheckAudioFormat").is_empty());
    assert!(out.states[&("CheckAudioFormat", None)].is_some());
}

#[test]
fn mislabeled_bitmap_keeps_measured_dimensions_and_format_warning() {
    // Unlike TagLib in the reference, imagesize can read BMP headers.
    let mut bytes = vec![0u8; 3126];
    bytes[..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&3126u32.to_le_bytes());
    bytes[10] = 54;
    bytes[14] = 40;
    bytes[18] = 32;
    bytes[22] = 32;
    bytes[26] = 1;
    bytes[28] = 24;
    let out = inspect(
        &[difficulty(0, "Hard", "0,0,\"bg.jpg\",0,0", "")],
        &[asset("bg.jpg", &bytes)],
    );
    assert_eq!(out.media["bg.jpg"], "Background · 32 × 32");
    assert_eq!(issues(&out, "CheckBgResolution")[0].level, Level::Warning);
    assert!(
        issues(&out, "CheckImageFileFormat")[0]
            .message
            .contains("BMP")
    );
}

#[test]
fn a_truncated_difficulty_is_unavailable_instead_of_empty() {
    let mut truncated = asset("Unloaded.osu", b"");
    truncated.size = 40;
    let out = inspect(&[difficulty(0, "Normal", "", "")], &[truncated]);
    assert!(issues(&out, "CheckEmptyDifficultyFile").is_empty());
    assert!(out.states[&("CheckEmptyDifficultyFile", None)].is_some());
    assert!(out.states[&("CheckUnusedFiles", None)].is_some());
}

#[test]
fn confirmed_empty_files_cannot_hide_unused_resources() {
    let out = inspect(
        &[difficulty(0, "Normal", "", "")],
        &[
            asset("Empty.osu", b""),
            asset("EmptyText.osu", b" \r\n"),
            asset("notes.txt", b""),
            asset("unused.bmp", b"BM"),
        ],
    );
    assert_eq!(issues(&out, "CheckEmptyDifficultyFile").len(), 2);
    assert_eq!(issues(&out, "CheckZeroBytes").len(), 1);
    assert_eq!(issues(&out, "CheckUnusedFiles").len(), 2);
    assert_eq!(issues(&out, "CheckMultipleAudio").len(), 1);
}

fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut result = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    result.extend(kind);
    result.extend(payload);
    result
}

fn track(kind: &[u8; 4], width: u16, height: u16) -> Vec<u8> {
    track_with_media(kind, width, height, &[])
}

fn track_with_media(kind: &[u8; 4], width: u16, height: u16, media: &[u8]) -> Vec<u8> {
    let mut header = [0u8; 84];
    header[76..78].copy_from_slice(&width.to_be_bytes());
    header[80..82].copy_from_slice(&height.to_be_bytes());
    let mut handler = [0u8; 12];
    handler[8..].copy_from_slice(kind);
    atom(
        b"trak",
        &[
            atom(b"tkhd", &header),
            atom(b"mdia", &[atom(b"hdlr", &handler), media.to_vec()].concat()),
        ]
        .concat(),
    )
}

#[test]
fn audio_track_in_video_is_detected_even_without_sample_payload() {
    let maps = [
        difficulty(0, "Hard", "Video,-200,\"test.mp4\"", ""),
        difficulty(1, "Easy", "1,0,\"test.mp4\"", ""),
    ];
    for (width, sound, count) in [(1280, false, 0), (1281, true, 1)] {
        let mut tracks = track(b"vide", width, 720);
        if sound {
            tracks.extend(track(b"soun", 0, 0));
        }
        let bytes = [atom(b"ftyp", b"isom"), atom(b"moov", &tracks)].concat();
        let out = inspect(&maps, &[asset("test.mp4", &bytes)]);
        assert_eq!(issues(&out, "CheckAudioInVideo").len(), count);
        assert_eq!(issues(&out, "CheckVideoResolution").len(), count);
        assert!(out.media["test.mp4"].contains(&format!("{width} × 720")));
        assert_eq!(issues(&out, "CheckVideoOffset").len(), 2);
        assert!(issues(&out, "CheckMultipleVideo").is_empty());
    }
}

#[test]
fn skin_assets_follow_game_mode_and_countdown() {
    let mut map = difficulty(0, "Hard", "", "");
    map.mode = 3;
    map.fields.insert("Countdown".into(), "1".into());
    let out = inspect(
        &[map],
        &[
            asset("sliderendmiss.png", &png(16, 16)),
            asset("fountain-shoot.wav", b"abc"),
            asset("count.wav", b"abc"),
            asset("applause.wav", b"abc"),
            asset("scoreboard.png", &png(16, 16)),
            asset("mania-hit300-3.png", &png(16, 16)),
        ],
    );
    let list = issues(&out, "CheckUnusedFiles");
    assert_eq!(list.len(), 3, "{list:?}");
    assert!(
        list.iter()
            .any(|i| i.level == Level::Problem && i.message.contains("sliderendmiss"))
    );
    assert!(
        list.iter()
            .any(|i| i.level == Level::Info && i.message.contains("fountain-shoot"))
    );
    assert!(
        list.iter()
            .any(|i| i.level == Level::Problem && i.message.contains("scoreboard"))
    );
}

#[test]
fn extensionless_sprite_resolves_only_one_manifest_entry() {
    let map = difficulty(0, "Hard", "Sprite,Foreground,Centre,\"sb\\spark\",0,0", "");
    let files = [
        asset("SB/spark.png", &png(10, 10)),
        asset("sb/spark.jpg", &png(2, 2)),
    ];
    let out = inspect(std::slice::from_ref(&map), &files[..1]);
    assert!(issues(&out, "CheckUnusedFiles").is_empty());
    assert!(issues(&out, "CheckSpriteResolution").is_empty());
    let ambiguous = inspect(&[map], &files);
    assert!(ambiguous.states[&("CheckUnusedFiles", None)].is_some());
}

#[test]
fn slider_edges_use_timing_bank_and_body_uses_object_bank() {
    let mut map = difficulty(
        0,
        "Hard",
        "",
        "32,32,1200,2,0,L|232:32,1,200,0|0,0:0|0:0,1:0:0:0:",
    );
    map.timing[0].sample = 2;
    let blank = wav(&[], false);
    let files = [
        "soft-hitnormal.wav",
        "normal-sliderslide.wav",
        "normal-slidertick.wav",
        "normal-hitnormal.wav",
    ]
    .map(|name| asset(name, &blank));
    let out = inspect(&[map], &files);
    let unused = issues(&out, "CheckUnusedFiles");
    assert_eq!(unused.len(), 1, "{unused:?}");
    assert!(unused[0].message.contains("normal-hitnormal.wav"));
}

#[test]
fn metadata_restrictions_preserve_exceptions_and_combined_case() {
    let mut map = difficulty(0, "8K (7+1) Guest's Normal", "", "");
    map.mode = 3;
    map.fields
        .insert("Tags".into(), "guest electronic English".into());
    map.fields.insert("Artist".into(), "Lusumi".into());
    map.fields
        .insert("Title".into(), "song (sped up & cut ver.)".into());
    let out = inspect(&[map], &[]);
    assert!(issues(&out, "CheckTitleMarkers").is_empty());
    assert!(issues(&out, "CheckGuestTags").is_empty());
    assert!(
        issues(&out, "CheckContentUsagePermissions")[0]
            .message
            .contains("execution_program")
    );
}

#[test]
fn missing_embedded_and_shared_assets_have_different_diagnostics() {
    let map = difficulty(
        0,
        "Easy",
        "Sprite,Overlay,Centre,\"x.png\",0,0\nVideo,0,\"intro.mp4\"",
        "",
    );
    let osb = asset(
        "Test - Song (Host).osb",
        b"[Events]\nSprite,Foreground,Centre,\"y.png\",0,0\n",
    );
    let out = inspect(&[map], &[osb]);
    let sprites = issues(&out, "CheckSpriteResolution");
    assert_eq!(sprites.len(), 2);
    assert!(
        sprites
            .iter()
            .any(|i| i.level == Level::Error && i.message.contains("x.png"))
    );
    assert!(
        sprites
            .iter()
            .any(|i| i.level == Level::Warning && i.message.contains("y.png"))
    );
    assert_eq!(issues(&out, "CheckVideoResolution")[0].level, Level::Error);
    assert!(
        issues(&out, "CheckOverlayLayer")[0]
            .message
            .contains("[Easy].osu")
    );
    assert_eq!(
        issues(&out, "CheckOverlayLayer")[0].file.as_deref(),
        Some("Test - Song (Host) [Easy].osu")
    );
    assert_eq!(
        issues(&out, "CheckMultipleAudio")[0].file.as_deref(),
        Some("Test - Song (Host) [Easy].osu")
    );
}

#[test]
fn mp3_packets_validate_codec_and_variable_bitrate_without_decoding_full_song() {
    // Synthetic MPEG-1 Layer III, 44.1 kHz, two channels, silent frames.
    // Equal numbers of 96 and 192 kbps frames yield ~144 kbps.
    for (pair, invalid) in [
        ([(7u8, 96usize), (11, 192)], false),
        ([(7, 96), (7, 96)], true),
    ] {
        let mut data = Vec::new();
        for (index, kbps) in pair.into_iter().cycle().take(40) {
            let end = data.len() + 144_000 * kbps / 44_100;
            data.extend([0xff, 0xfb, index << 4, 0]);
            data.resize(end, 0);
        }
        let map = difficulty(0, "Hard", "", "32,32,900,1,0,0:0:0:0:");
        let out = inspect(&[map], &[asset("song.mp3", &data)]);
        assert!(
            issues(&out, "CheckAudioFormat").is_empty(),
            "{:?}",
            out.issues
        );
        assert!(out.states[&("CheckAudioFormat", None)].is_none());
        assert!(issues(&out, "CheckAudioUsage").is_empty());
        assert_eq!(issues(&out, "CheckBitrate").len(), usize::from(invalid));
    }
}

#[test]
fn inspection_uses_logical_paths_and_reports_partial_evidence_for_collisions() {
    let first = difficulty(
        0,
        "Same",
        "0,0,\"art/bg.png\",0,0\nSample,0,0,\"voice.wav\",100",
        "256,192,0,1,0,0:0:0:0:click.wav",
    );
    let other = difficulty(1, "Same", "Video,0,\"scene.mp4\"\n0,0,\"bg.png\",0,0", "");
    let files = [
        asset("song.mp3", b""),
        asset("art/bg.png", b""),
        asset("bg.png", b""),
        asset("BG.PNG", b""),
        asset("click.ogg", b""),
        asset("voice.wav", b""),
        asset("scene.mp4", b""),
    ];
    let out = inspect(&[first, other], &files);
    assert!(!out.references_complete);
    assert_eq!(out.references["song.mp3"].maps, BTreeSet::from([0, 1]));
    assert_eq!(out.references["scene.mp4"].maps, BTreeSet::from([1]));
    for name in ["art/bg.png", "click.ogg", "voice.wav"] {
        assert_eq!(out.references[name].maps, BTreeSet::from([0]));
    }
    assert!(!out.references.contains_key("bg.png"));
    assert!(!out.references.contains_key("BG.PNG"));
}

#[test]
fn inspection_bounds_anti_phase_spectrum_and_can_be_omitted_without_losing_records() {
    let samples: Vec<_> = (0..70_000)
        .map(|n| {
            let v = (12000. * (f64::from(n) * std::f64::consts::TAU / 8.).sin()) as i16;
            [v, -v]
        })
        .collect();
    let files = [
        asset("map.osu", b"osu file format v14\n[General]\nAudioFilename: Song.wav\n[Metadata]\nTitle:Test\nArtist:Test\nCreator:Test\nVersion:Test\n[TimingPoints]\n0,500,4,1,1,100,1,0\n[HitObjects]\n256,192,500,1,0,0:0:0:0:\n"),
        asset("song.wav", &wav(&samples, true)),
    ];
    let mut report = crate::verify(&files, vec![], &BTreeMap::new(), || false).unwrap();
    let file = &report.files[1];
    let Some(Spectrum::Measured {
        rate,
        frames,
        window,
        peak: Some(peak),
        bands,
    }) = &file.spectrum
    else {
        panic!("missing spectrum: {:?}", file.spectrum);
    };
    assert_eq!((*rate, *frames, *window), (8000, 65_536, 2048));
    assert!((*peak - 1000.).abs() < 0.1);
    assert!(bands[2][2] > 99.9);
    assert_eq!(bands.len(), 4);
    assert!((bands[3][1] - 4000.).abs() < 0.01);
    let full = serde_json::to_value(&report).unwrap();
    assert_eq!(full["files"][1]["references"]["maps"][0], 0);
    assert_eq!(full["files"][1]["spectrum"]["status"], "measured");
    report.omit_inspection();
    let small = serde_json::to_value(&report).unwrap();
    assert!(small.get("references_complete").is_none());
    assert!(small["files"][1].get("spectrum").is_none());
    assert!(small["files"][1].get("references").is_none());
    assert_eq!(small["maps"], full["maps"]);
    assert_eq!(small["issues"], full["issues"]);
    assert_eq!(small["states"], full["states"]);
}

#[test]
fn inspection_distinguishes_a_silent_window_from_too_little_audio() {
    for frames in [1024, 2048] {
        let song = asset("song.mp3", &wav(&vec![[0; 2]; frames], false));
        let out = inspect(&[difficulty(0, "Hard", "", "")], &[song]);
        let spectrum = &out.spectra["song.mp3"];
        match spectrum {
            Spectrum::TooShort => assert_eq!(frames, 1024),
            Spectrum::Measured { peak, bands, .. } => {
                assert_eq!(frames, 2048);
                assert!(peak.is_none());
                assert!(bands.iter().all(|band| band[2].abs() < f64::EPSILON));
            }
            _ => panic!("unexpected spectrum {spectrum:?}"),
        }
    }
}

#[test]
fn video_evidence_reads_track_headers_and_tolerates_invalid_optional_tables() {
    let mut short = [0u8; 24];
    short[12..16].copy_from_slice(&8000_u32.to_be_bytes());
    short[16..20].copy_from_slice(&12_000_u32.to_be_bytes());
    let mut long = [0u8; 36];
    long[0] = 1;
    long[20..24].copy_from_slice(&48000_u32.to_be_bytes());
    long[24..32].copy_from_slice(&96_000_u64.to_be_bytes());
    let media = |header: &[u8], sample: &[u8]| {
        let mut description = vec![0, 0, 0, 0, 0, 0, 0, 1];
        description.extend_from_slice(sample);
        [
            atom(b"mdhd", header),
            atom(b"minf", &atom(b"stbl", &atom(b"stsd", &description))),
        ]
        .concat()
    };
    let mut tracks = track_with_media(b"vide", 1280, 720, &media(&short, &atom(b"avc1", &[0; 78])));
    tracks.extend(track_with_media(
        b"soun",
        0,
        0,
        &media(&long, &atom(b"mp4a", &[0; 28])),
    ));
    short[16..20].fill(255);
    tracks.extend(track_with_media(
        b"vide",
        540,
        960,
        &media(&short, b"broken"),
    ));
    long[20..24].fill(0);
    tracks.extend(track_with_media(
        b"soun",
        0,
        0,
        &media(&long, &atom(b"bad\n", &[0; 28])),
    ));
    let bytes = [atom(b"ftyp", b"isom"), atom(b"moov", &tracks)].concat();
    let out = inspect(
        &[difficulty(0, "Hard", "Video,0,\"test.mp4\"", "")],
        &[asset("test.mp4", &bytes)],
    );
    assert_eq!(out.media["test.mp4"], "MP4 · 540 × 960 · audio track");
    assert_eq!(issues(&out, "CheckAudioInVideo").len(), 1);
    assert_eq!(issues(&out, "CheckVideoResolution").len(), 1);
    let video = serde_json::to_value(&out.videos["test.mp4"]).unwrap();
    assert_eq!(video["video_tracks"], 2);
    assert_eq!(video["audio_tracks"], 2);
    let rows = &video["tracks"];
    assert_eq!(rows[0]["sample_entry"], "avc1");
    assert_eq!(rows[0]["duration_ms"], 1500);
    assert_eq!(rows[1]["sample_entry"], "mp4a");
    assert_eq!(rows[1]["duration_ms"], 2000);
    for row in [&rows[2], &rows[3]] {
        assert!(row["duration_ms"].is_null());
        assert!(row["sample_entry"].is_null());
    }
}

#[test]
fn video_evidence_caps_display_without_hiding_late_audio_or_large_tracks() {
    let mut tracks = track(b"vide", 640, 360).repeat(8);
    tracks.extend(track(b"vide", 1920, 1080));
    tracks.extend(track(b"soun", 0, 0));
    let bytes = [atom(b"ftyp", b"isom"), atom(b"moov", &tracks)].concat();
    let out = inspect(
        &[difficulty(0, "Hard", "Video,0,\"test.mp4\"", "")],
        &[asset("test.mp4", &bytes)],
    );
    assert_eq!(issues(&out, "CheckAudioInVideo").len(), 1);
    assert_eq!(issues(&out, "CheckVideoResolution").len(), 1);
    let video = serde_json::to_value(&out.videos["test.mp4"]).unwrap();
    assert_eq!(video["tracks"].as_array().unwrap().len(), 8);
    assert_eq!(video["video_tracks"], 9);
    assert_eq!(video["audio_tracks"], 1);
}

#[test]
fn video_evidence_does_not_mix_headers_across_media_boxes() {
    let mut header = [0u8; 24];
    header[12..16].copy_from_slice(&1000_u32.to_be_bytes());
    header[16..20].copy_from_slice(&8500_u32.to_be_bytes());
    let track = track(b"vide", 1280, 720);
    let split = atom(
        b"trak",
        &[&track[8..], &atom(b"mdia", &atom(b"mdhd", &header))].concat(),
    );
    let bytes = [atom(b"ftyp", b"isom"), atom(b"moov", &split)].concat();
    let out = inspect(
        &[difficulty(0, "Hard", "Video,0,\"test.mp4\"", "")],
        &[asset("test.mp4", &bytes)],
    );
    assert_eq!(out.media["test.mp4"], "MP4 · 1280 × 720 · no audio track");
    let video = serde_json::to_value(&out.videos["test.mp4"]).unwrap();
    assert!(video["tracks"][0]["duration_ms"].is_null());
}
