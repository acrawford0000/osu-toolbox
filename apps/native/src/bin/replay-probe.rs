//! Headless native renderer measurement. Shares the desktop renderer.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let Some((mode, files)) = args.split_first() else {
        return Err("Expected --gpu-stages, --gpu-probe or --raster-probe".into());
    };
    if mode == "--gpu-stages" {
        return toolbox_slint::probe::gpu_stages(files);
    }
    if mode == "--skin-check" {
        return check_skins(files);
    }
    if mode == "--events-input" || mode == "--events-native" {
        let [map, recording, skin] = files else {
            return Err("Expected map, recording and local skin dictionary".into());
        };
        let data = osu_media::read_file(map.as_ref(), 8 << 20)?;
        let replay = osu_replay::decode(&osu_media::read_file(
            recording.as_ref(),
            osu_replay::MAX_REPLAY_BYTES,
        )?)?;
        if replay.mode != 0
            || replay.mods != 0
            || replay.hash != format!("{:x}", md5::compute(&data))
        {
            return Err("Expected exact NM pair".into());
        }
        let skin = toolbox_slint::replay_native::skin::snapshot(skin.as_ref())?;
        if mode == "--events-native" {
            let renderer =
                toolbox_slint::replay_native::ReplayRenderer::new(osu_replay::beatmap(&data)?)
                    .ok_or("Invalid map")?;
            let a = renderer
                .analyze(&replay, Some(&skin))
                .ok_or("Unsupported review")?;
            serde_json::to_writer(
                std::io::stdout().lock(),
                &serde_json::json!({"events":a.events,"sounds":a.sounds,"judged":a.judged,"misses":a.misses,"breaks":a.breaks}),
            )?;
            return Ok(());
        }
        let mut values = serde_json::to_value(replay)?;
        // Timing and sound analysis never needs a local player's identity.
        values["player"] = "Local".into();
        values["onlineId"] = serde_json::Value::Null;
        serde_json::to_writer(
            std::io::stdout().lock(),
            &serde_json::json!({"map":osu_replay::beatmap(&data)?,"replay":values,"samples":skin.sounds.keys().collect::<Vec<_>>(),"layeredSounds":skin.layered_sounds}),
        )?;
        return Ok(());
    }
    if mode != "--gpu-probe" && mode != "--raster-probe" {
        return Err("Invalid mode".into());
    }
    toolbox_slint::probe::run(mode == "--gpu-probe", files)
}

// Read only explicitly selected local assets. Do not print paths, names or IDs.
fn check_skins(files: &[std::ffi::OsString]) -> Result<(), Box<dyn std::error::Error>> {
    use toolbox_slint::replay_native::skin;
    let Some((folder, pairs)) = files.split_first() else {
        return Err("Expected lazer folder".into());
    };
    if pairs.is_empty() || !pairs.len().is_multiple_of(2) || pairs.len() > 8 {
        return Err("Expected up to four name and snapshot pairs".into());
    }
    let root = osu_media::selected_directory(folder.as_ref())?;
    let start = std::time::Instant::now();
    let entries = osu_lazer::skins(&root, || start.elapsed().as_secs() >= 30)
        .map_err(|_| "Cannot read the lazer catalog")?;
    for (slot, pair) in pairs.as_chunks::<2>().0.iter().enumerate() {
        let name = pair[0].to_str().ok_or("Invalid name")?.to_lowercase();
        if name.trim().is_empty() {
            return Err("Empty name".into());
        }
        let matching: Vec<_> = entries
            .iter()
            .filter(|s| s.name.to_lowercase().contains(&name))
            .collect();
        if matching.is_empty() || matching.len() > 12 {
            return Err("Need a more specific installed name".into());
        }
        let snapshot = skin::snapshot(pair[1].as_ref())?;
        let mut matches = 0;
        for entry in &matching {
            let installed = skin::lazer(&root, &entry.id)?;
            let sprites = snapshot
                .images
                .iter()
                .filter(|(key, a)| {
                    installed.images.get(*key).is_some_and(|b| {
                        a.width == b.width
                            && a.height == b.height
                            && a.density == b.density
                            && a.rgba == b.rgba
                    })
                })
                .count();
            let sounds = snapshot
                .sounds
                .iter()
                .filter(|(key, a)| installed.sounds.get(*key) == Some(*a))
                .count();
            let core = ["hitcircle", "hitcircleoverlay", "cursor", "sliderb"]
                .iter()
                .all(|key| {
                    installed
                        .image(key)
                        .zip(snapshot.image(key))
                        .is_some_and(|(a, b)| {
                            a.width == b.width
                                && a.height == b.height
                                && a.density == b.density
                                && a.rgba == b.rgba
                        })
                });
            let digits = (0..10)
                .filter(|n| {
                    installed
                        .image(&format!("{}-{n}", installed.hit_circle_prefix))
                        .is_some()
                })
                .count();
            if installed.hit_circle_prefix != snapshot.hit_circle_prefix
                || installed.hit_circle_overlap != snapshot.hit_circle_overlap
                || !core
                || sprites != snapshot.images.len()
                || sounds != snapshot.sounds.len()
                || !installed.rejected.is_empty()
            {
                continue;
            }
            matches += 1;
            println!(
                "Slot {slot} identical sprites {sprites} identical sound clips {sounds} core {core} digits {digits} rejected 0"
            );
        }
        println!(
            "Slot {slot} matching projections {matches}/{}",
            matching.len()
        );
        if matches == 0 {
            return Err("No matching installed skin for this reference".into());
        }
    }
    Ok(())
}
