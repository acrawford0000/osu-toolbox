//! Only bytes selected in the file dialog are available to this reader.
use super::analysis::{Jump, Play};
use osu_replay::{Beatmap, Replay};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// Session-only handoff. A replay and its beatmap have distinct identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Recording {
    pub path: PathBuf,
    pub key: String,
}

impl Recording {
    pub(super) fn inspected(path: &Path, data: &[u8]) -> Self {
        Self {
            path: path.to_owned(),
            key: format!("{:x}", Sha256::digest(data)),
        }
    }
}

fn read(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

pub(super) fn load(paths: &[PathBuf], cancel: &AtomicBool) -> (Vec<Play>, usize) {
    let stopped = || cancel.load(Ordering::Relaxed);
    let mut maps = HashMap::new();
    let is = |p: &Path, ext: &str| p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext));
    for path in paths.iter().filter(|p| is(p, "osu")) {
        if stopped() {
            break;
        }
        if let Some(bytes) = read(path, 8 << 20) {
            maps.insert(format!("{:x}", md5::compute(bytes)), path);
        }
    }
    let mut plays = Vec::new();
    let mut failed = 0;
    // Keep retained evidence bounded even for long recordings with dense inputs.
    let mut remaining_jumps = 1_000_000usize;
    for path in paths.iter().filter(|p| is(p, "osr")) {
        if stopped() {
            break;
        }
        let pair = || {
            let data = read(path, osu_replay::MAX_REPLAY_BYTES)?;
            let replay = osu_replay::decode_with_cancel(&data, stopped).ok()?;
            if replay.frames.len() > 300_000 {
                return None;
            }
            let bytes = read(maps.get(&replay.hash)?, 8 << 20)?;
            if format!("{:x}", md5::compute(&bytes)) != replay.hash {
                return None;
            }
            let map = osu_replay::beatmap_with_cancel(&bytes, stopped).ok()?;
            if map.mode != replay.mode || map.objects.len() > 30_000 {
                return None;
            }
            let mut play = project(&replay, &map, &bytes, cancel)?;
            // Use the exact buffer decoded above, even if the file changes during analysis.
            play.recording = Some(Recording::inspected(path, &data));
            Some(play)
        };
        if let Some(play) = pair() {
            if play.jumps.len() > remaining_jumps {
                failed += 1;
                continue;
            }
            remaining_jumps -= play.jumps.len();
            plays.push(play);
        } else if !stopped() {
            failed += 1;
        }
    }
    (plays, failed)
}

fn project(r: &Replay, m: &Beatmap, bytes: &[u8], cancel: &AtomicBool) -> Option<Play> {
    let lazer = r.version >= 30_000_000;
    let settings = r.lazer.as_ref().and_then(|v| v.get("mods"));
    let allowed = [
        (1, "NF"),
        (2, "EZ"),
        (8, "HD"),
        (16, "HR"),
        (32, "SD"),
        (64, "DT"),
        (256, "HT"),
        (512, "NC"),
        (1024, "FL"),
        (4096, "SO"),
        (16384, "PF"),
        (536870912, "V2"),
    ];
    if r.mods & !allowed.iter().fold(0u32, |a, (bit, _)| a | bit) != 0
        || r.lazer.as_ref().is_some_and(|v| v["passed"] == false)
    {
        return None;
    }
    let names: Vec<_> = if let Some(list) = settings {
        list.as_array()?
            .iter()
            .map(|v| v["acronym"].as_str())
            .collect::<Option<_>>()?
    } else {
        allowed
            .iter()
            .filter_map(|(bit, name)| (r.mods & bit != 0).then_some(*name))
            .collect()
    };
    if names
        .iter()
        .any(|s| !matches!(*s, "NM" | "CL" | "DC") && !allowed.iter().any(|(_, name)| name == s))
    {
        return None;
    }
    let rate = osu_replay::fixed_rate(r.mods, settings).ok()??;
    if !(0.5..=2.).contains(&rate) {
        return None;
    }
    let mut mods = if names.is_empty() {
        "NM".into()
    } else {
        names.join("")
    };
    if rate != 1. {
        mods.push_str(&format!(" {rate}×"));
    }
    let settings = settings.map_or_else(String::new, ToString::to_string);
    let stars = score_engine::play_rating(bytes, r.mode, r.mods, &settings, lazer)
        .map(|rating| rating.stars);
    let h = &r.hits;
    let total = h.n300
        + h.n100
        + h.misses
        + if r.mode == 1 { 0 } else { h.n50 }
        + if r.mode >= 2 { h.n_katu } else { 0 }
        + if r.mode == 3 { h.n_geki } else { 0 };
    let pp = if !lazer && r.mode == 0 && total as usize == m.objects.len() {
        let progress=serde_json::from_value(serde_json::json!({"mode":r.mode,"mods":r.mods,"rate":rate,"lazer":false,
        "samples":[{"passed":total,"combo":r.combo,"grades":[h.misses,h.n50,h.n100,h.n300,h.n_katu,h.n_geki],"ticks":0,"ends":0,"smallTicks":0}]})).ok();
        progress.and_then(|p| {
            osu_replay::live_performance(bytes, &p, || cancel.load(Ordering::Relaxed))
                .ok()?
                .pop()
        })
    } else {
        None
    };
    let mut tags = Vec::new();
    let mut jumps = Vec::new();
    if m.mode == 0 {
        let hard = names.contains(&"HR");
        let easy = names.contains(&"EZ");
        let scale = |n: f64, k: f64| {
            (n * if hard {
                k
            } else if easy {
                0.5
            } else {
                1.
            })
            .clamp(0., 10.)
        };
        let cs = scale(m.cs, 1.3);
        let ar = scale(m.ar, 1.4);
        let radius = (54.4 - 4.48 * cs) * 1.00041;
        let objects = &m.objects;
        let mut far = 0;
        let mut rapid = 0;
        for w in objects.windows(2) {
            let dt = (w[1].time - w[0].time) / rate;
            if (115.0..=480.).contains(&dt)
                && (w[0].x - w[1].x).hypot(w[0].y - w[1].y) >= 4. * radius
            {
                far += 1;
            }
            if dt > 0. && dt < 115. {
                rapid += 1;
            }
        }
        for (i, yes) in [
            far >= 6,
            cs >= 5.,
            ar <= 8. || names.contains(&"HD"),
            objects.len() >= 800,
            rapid >= 40,
            objects.iter().filter(|o| o.kind == "slider").count() * 2 > objects.len(),
        ]
        .into_iter()
        .enumerate()
        {
            if yes {
                tags.push(i);
            }
        }
        jumps = measure(m, r, radius, hard, ar);
    }
    Some(Play {
        recording: None,
        player: r
            .recorded_player_id()
            .map_or_else(|| r.player.clone(), |id| format!("{} #{id}", r.player)),
        title: format!("{} [{}]", m.title, m.version)
            .chars()
            .take(100)
            .collect(),
        hash: r.hash.clone(),
        day: r.date.clone(),
        mode: r.mode,
        lazer,
        mods,
        stars,
        accuracy: r.accuracy,
        misses: r.misses,
        total,
        pp,
        tags,
        community: false,
        jumps,
    })
}

fn stacks(map: &Beatmap, ar: f64) -> Vec<i32> {
    let o = &map.objects;
    let mut depth = vec![0; o.len()];
    let within = (1200. + (5. - ar) * if ar > 5. { 150. } else { 120. }).trunc()
        * map.stack_leniency.clamp(0., 1.);
    let near = |i: usize, x: f64, y: f64| (o[i].x - x).hypot(o[i].y - y) < 3.;
    for i in (1..o.len()).rev() {
        if depth[i] != 0 || o[i].kind == "spinner" {
            continue;
        }
        let slider = o[i].kind == "slider";
        let mut top = i;
        for j in (i.saturating_sub(128)..i).rev() {
            let b = &o[j];
            if b.kind == "spinner" {
                continue;
            }
            if o[top].time.trunc() - (if slider { b.time } else { b.end }).trunc() > within {
                break;
            }
            let (x, y) = if b.kind == "slider" && b.spans % 2 == 1 {
                b.path.last().copied().unwrap_or((b.x, b.y))
            } else {
                (b.x, b.y)
            };
            if b.kind == "slider" && !slider && near(top, x, y) {
                let delta = depth[top] - depth[j] + 1;
                for (k, d) in depth.iter_mut().enumerate().take(i + 1).skip(j + 1) {
                    if near(k, x, y) {
                        *d -= delta;
                    }
                }
                break;
            }
            if if slider {
                near(top, x, y)
            } else {
                near(top, b.x, b.y)
            } {
                depth[j] = depth[top] + 1;
                top = j;
            }
        }
    }
    depth
}

fn measure(map: &Beatmap, r: &Replay, radius: f64, hard: bool, ar: f64) -> Vec<Jump> {
    let depth = stacks(map, ar);
    let mut presses = Vec::new();
    let mut last = 0;
    for &(time, x, y, bits) in &r.frames {
        let state = u32::from(bits & 5 != 0) + 2 * u32::from(bits & 10 != 0);
        let down = state & !last;
        for _ in 0..down.count_ones() {
            presses.push((time, f64::from(x), f64::from(y)));
        }
        last = state;
    }
    let window = (50. * r.rate).min(65.);
    let mut jumps = Vec::new();
    let mut previous: Option<(f64, f64, f64)> = None;
    let mut pos = 0;
    for (i, o) in map.objects.iter().enumerate() {
        let from = previous.take();
        if o.kind != "circle"
            || (i > 0 && o.time - map.objects[i - 1].end <= 2. * window)
            || map
                .objects
                .get(i + 1)
                .is_some_and(|next| next.time - o.time <= 2. * window)
        {
            continue;
        }
        while presses.get(pos).is_some_and(|p| p.0 < o.time - window) {
            pos += 1;
        }
        let Some(&(at, px, py)) = presses.get(pos) else {
            break;
        };
        if at > o.time + window || presses.get(pos + 1).is_some_and(|p| p.0 <= o.time + window) {
            continue;
        }
        let shift = f64::from(depth[i]) * radius * 0.1;
        let x = o.x - shift;
        let y = (if hard { 384. - o.y } else { o.y }) - shift;
        let ex = (px - x) / radius;
        let ey = (py - y) / radius;
        if ex.hypot(ey) <= 1. {
            previous = Some((o.time, x, y));
        }
        let Some((time, x0, y0)) = from else { continue };
        let (dx, dy) = (x - x0, y - y0);
        let d = dx.hypot(dy);
        if ex.hypot(ey) <= 1.5
            && (115.0..=480.).contains(&((o.time - time) / r.rate))
            && d >= 4. * radius
        {
            jumps.push(Jump {
                at,
                error: (ex * dx + ey * dy) / d,
                side: (ex * dy - ey * dx).abs() / d,
                timing: (at - o.time) / r.rate,
            });
        }
    }
    jumps
}
