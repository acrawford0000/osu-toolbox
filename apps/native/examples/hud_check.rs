//! Compare the native counters to bounded, in-memory Canvas checkpoints.
//! Never print a replay, metadata, individual scores or a file path.
use replay_renderer::ReplayRenderer;
use serde::Deserialize;
use std::io::{self, Read};

#[derive(Deserialize)]
struct Expected {
    time: u32,
    combo: u32,
    accuracy: String,
    #[serde(default)]
    catch: Option<Plate>,
}

#[derive(Deserialize)]
struct Plate {
    counts: [u32; 3],
    active: [bool; 3],
    grades: Vec<bool>,
}

fn read_block(input: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let len = u32::from_le_bytes(size) as usize;
    if len > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = io::stdin().lock();
    let replay = osu_replay::decode(&read_block(&mut input, osu_replay::MAX_REPLAY_BYTES)?)?;
    let chart = read_block(&mut input, osu_media::MAX_MAP_BYTES)?;
    if !format!("{:x}", md5::compute(&chart)).eq_ignore_ascii_case(&replay.hash) {
        return Err("Wrong chart revision".into());
    }
    let map = osu_replay::beatmap(&chart)?;
    if map.mode != replay.mode
        || !matches!(map.mode, 1..=3)
        || replay.mods != 0
        || replay.rate != 1.
    {
        return Err("Expected a matching NM mode fixture".into());
    }
    let checks: Vec<Expected> = serde_json::from_slice(&read_block(&mut input, 4 << 20)?)?;
    if checks.is_empty() || checks.len() > 8192 {
        return Err("Invalid checkpoint count".into());
    }
    let mut renderer = ReplayRenderer::new(map).ok_or("Invalid chart")?;
    renderer.set_replay_input(0, &replay, None);
    let live = renderer.mode_hud(0).ok_or("Missing mode HUD")?;
    let mut errors = [0usize; 4];
    let mut first = None;
    for (i, check) in checks.iter().enumerate() {
        let time = f64::from(check.time);
        let frame = live.frame(time);
        errors[0] += usize::from(frame.accuracy != check.accuracy);
        errors[1] += usize::from(frame.combo != format!("{}×", check.combo));
        if let Some(plate) = &check.catch {
            errors[2] +=
                usize::from(frame.keys[..3] != plate.counts || frame.active[..3] != plate.active);
            errors[3] += usize::from(!live.catch_grades(time).eq(plate.grades.iter().copied()));
        }
        if first.is_none() && errors != [0; 4] {
            first = Some(i);
        }
    }
    if let Some(index) = first {
        eprintln!(
            "First mismatch at sample {index}. Mismatches by accuracy, combo, input, catch meter {errors:?}"
        );
        return Err("HUD mismatch".into());
    }
    println!("{} matched", checks.len());
    Ok(())
}
