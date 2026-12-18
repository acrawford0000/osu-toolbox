//! Deterministic evidence models for modes with few confirmed community
//! labels. A threshold describes a sustained pattern, never one hard object.
use super::{Beatmap, CurveBuffers, beat, slider};
use rosu_pp::model::hit_object::HitSoundType;

#[derive(Default)]
struct Rhythm {
    run: usize,
    streamed: usize,
    bursts: usize,
    longest: usize,
    rapid: usize,
}

impl Rhythm {
    fn step(&mut self, gap: f64, beat_len: f64) {
        if (22.0..=135.).contains(&gap) && gap <= beat_len * 0.29 {
            self.run += 1;
            self.rapid += usize::from(gap <= 70.);
        } else {
            self.finish();
        }
    }
    fn finish(&mut self) {
        let count = self.run + 1;
        self.longest = self.longest.max(count);
        if count >= 10 {
            self.streamed += count;
        } else if count >= 5 {
            self.bursts += count;
        }
        self.run = 0;
    }
    fn labels(mut self, n: usize, tags: &mut Vec<String>) {
        self.finish();
        if self.streamed >= 30 && 5 * self.streamed >= n {
            tags.push("skillset/streams".into());
        }
        if self.bursts >= 20 && 6 * self.bursts >= n {
            tags.push("streams/bursts".into());
        }
        if self.rapid >= 60 && 3 * self.rapid >= n {
            tags.push("streams/speed".into());
        }
        if self.longest >= 65 && self.streamed >= 200 && self.streamed * 2 >= n {
            tags.push("streams/stamina".into());
        }
    }
}

pub(super) fn drums(map: &Beatmap) -> Vec<String> {
    let mut timing = Rhythm::default();
    let (mut circles, mut finishers, mut mono, mut streak, mut switches) = (0, 0, 0, 0, 0);
    let mut prev = None;
    for (o, sound) in map.hit_objects.iter().zip(&map.hit_sounds) {
        if !o.is_circle() {
            // Drum rolls and swells interrupt discrete colour runs.
            prev = None;
            timing.finish();
            streak = 0;
            continue;
        }
        circles += 1;
        let rim = sound.has_flag(HitSoundType::WHISTLE | HitSoundType::CLAP);
        finishers += usize::from(sound.has_flag(HitSoundType::FINISH));
        if let Some((time, colour)) = prev {
            let dt = o.start_time - time;
            let b = beat(map, time);
            timing.step(dt, b);
            if (22.0..=175.).contains(&dt) && dt <= b * 0.55 {
                if rim == colour {
                    streak += 1;
                    if streak == 4 {
                        mono += 5;
                    } else if streak > 4 {
                        mono += 1;
                    }
                } else {
                    switches += usize::from(dt <= b * 0.29);
                    streak = 0;
                }
            } else {
                streak = 0;
            }
        }
        prev = Some((o.start_time, rim));
    }
    let mut result = Vec::new();
    if circles >= 32 {
        if finishers * 5 >= circles && finishers >= 12 {
            result.push("style/finisher-heavy".into());
        }
        if mono * 3 >= circles && mono >= 24 {
            result.push("style/mono-heavy".into());
        }
        if switches * 3 >= circles && switches >= 65 {
            result.push("skillset/tech".into());
        }
        timing.labels(circles, &mut result);
    }
    result
}

// Measure horizontal demand with catcher width and temporal spacing. Use
// actual slider exits instead of pretending every fruit is at its head.
// This is a movement model, not an attempt to score hyperdashes or bananas.
pub(super) fn fruit(map: &Beatmap) -> Option<Vec<String>> {
    let mut bufs = CurveBuffers::default();
    let width = 85.4 * (1. - 0.14 * (map.cs - 5.)).abs().clamp(0.25, 2.);
    let (mut moves, mut reversals, mut flow, mut dashes, mut long, mut sharp) = (0, 0, 0, 0, 0, 0);
    let mut dir = 0_f32;
    let mut speed = 0_f32;
    for (i, w) in map.hit_objects.windows(2).enumerate() {
        let (o, next) = (&w[0], &w[1]);
        if o.is_spinner() || next.is_spinner() {
            dir = 0.;
            continue;
        }
        let s = slider(map, i, &mut bufs)?;
        let dt = (next.start_time - o.start_time - s.duration) as f32;
        let b = beat(map, o.start_time) as f32;
        if s.duration > 1000. && s.duration > f64::from(2. * b) {
            long += 1;
        }
        if !(16.0..=600.).contains(&dt) {
            dir = 0.;
            continue;
        }
        let dx = next.pos.x - s.end.x;
        moves += 1;
        let v = (dx.abs() - width * 0.5).max(0.) / dt;
        if v >= 0.60 && (dt / b - 0.5).abs() < 0.08 {
            dashes += 1;
        }
        if dir.abs() > 0.38 * width && dx.abs() > 0.38 * width && dt <= 245. {
            if dx.signum() != dir.signum() {
                reversals += 1;
                sharp += usize::from(v > 0.65 && speed > 0.65);
            } else if (v - speed).abs() < 0.30 {
                flow += 1;
            }
        }
        dir = dx;
        speed = v;
    }
    let mut result = Vec::new();
    if moves >= 24 {
        if dashes >= 12 && dashes * 6 >= moves {
            result.push("tech/jump".into());
        }
        if reversals >= 25 && reversals * 4 >= moves {
            result.push("tech/wiggles".into());
        }
        if sharp >= 15 && sharp * 10 >= moves {
            result.push("tech/antiflow".into());
        }
        if flow >= 24 && flow * 4 >= moves && flow > reversals * 2 {
            result.push("tech/flow".into());
        }
    }
    if long >= 5 && long * 12 >= map.hit_objects.len() {
        result.push("gimmick/long sliders".into());
    }
    Some(result)
}
