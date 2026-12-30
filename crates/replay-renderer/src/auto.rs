//! Standard Auto motion, matching src/auto.ts without materializing the frame stream.
use super::{Beatmap, Frame, HitObject, Point, ReplayRenderer, judgments, mix, position, recorded};

pub(super) struct Motion {
    offsets: Vec<f64>,
    interval: f64,
    paths: PathLengths,
}

// Lengths are in chart space. Share one table across skins, sizes, Auto
// and seeks. Oversized charts keep the original uncached path beyond
// the budget of 2 MiB of points and 100,000 object offsets.
#[derive(Default)]
struct PathLengths {
    starts: Vec<u32>,
    data: Vec<f64>,
}

impl PathLengths {
    fn new(objects: &[HitObject]) -> Self {
        const POINTS: usize = 262_144;
        let mut table = Self::default();
        let mut count = 0;
        for o in objects.iter().take(100_000) {
            let len = if o.path.len() >= 2 && o.end > o.time {
                o.path.len()
            } else {
                0
            };
            if len > POINTS - count {
                break;
            }
            table.starts.push(count as u32);
            count += len;
        }
        table.data.reserve_exact(count);
        for o in &objects[..table.starts.len()] {
            append_distances(o, &mut table.data);
        }
        table.starts.push(count as u32);
        table
    }

    fn get(&self, i: usize) -> Option<&[f64]> {
        let pair = self.starts.get(i..)?.first_chunk::<2>()?;
        Some(&self.data[pair[0] as usize..pair[1] as usize])
    }
}

fn span(objects: &[HitObject], i: usize) -> f64 {
    let o = &objects[i];
    let end = objects
        .get(i + 1)
        .map_or(o.end, |next| o.end.min(next.time));
    (end - o.time).max(0.)
}

fn release_time(objects: &[HitObject], i: usize, end: f64) -> f64 {
    let start = objects[i].time;
    let limit = objects
        .get(i + 1)
        .map_or(f64::INFINITY, |next| start + (next.time - start) * 0.45);
    end.max((end + if end > start { 1. } else { 50. }).min(limit))
}

fn append_distances(o: &HitObject, lengths: &mut Vec<f64>) {
    if o.path.len() < 2 || o.end <= o.time {
        return;
    }
    lengths.push(0.);
    let mut total = 0.;
    for p in o.path.windows(2) {
        total += (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
        lengths.push(total);
    }
}
pub(super) fn path_distance(o: &HitObject) -> Vec<f64> {
    let mut lengths = Vec::with_capacity(o.path.len());
    append_distances(o, &mut lengths);
    lengths
}
fn sampled_position(o: &HitObject, time: f64, lengths: &[f64]) -> Point {
    if lengths.is_empty() {
        return position(o, time);
    }
    let phase = ((time - o.time) / (o.end - o.time)).clamp(0., 1.) * f64::from(o.spans);
    path_at(o, lengths, 1. - (phase % 2. - 1.).abs())
}

pub(super) fn path_at(o: &HitObject, lengths: &[f64], fraction: f64) -> Point {
    let target = fraction * lengths.last().copied().unwrap_or(0.);
    let next = lengths.partition_point(|&d| d <= target);
    if next == 0 || next >= lengths.len() {
        return o.path.last().copied().unwrap_or((o.x, o.y));
    }
    let t = (target - lengths[next - 1]) / (lengths[next] - lengths[next - 1]);
    mix(o.path[next - 1], o.path[next], t)
}

impl Motion {
    pub(super) fn new(map: &Beatmap) -> Self {
        if map.mode != 0 {
            return Self {
                offsets: Vec::new(),
                interval: 10.,
                paths: PathLengths::default(),
            };
        }
        let duration: f64 = (0..map.objects.len()).map(|i| span(&map.objects, i)).sum();
        let radius = (54.4 - 4.48 * map.cs.clamp(0., 10.)) * 1.00041;
        Self {
            offsets: judgments::stacks(map, radius),
            interval: (duration / 96_000.).max(10.),
            paths: PathLengths::new(&map.objects),
        }
    }

    pub(super) fn position(&self, i: usize, o: &HitObject, time: f64) -> Point {
        sampled_position(o, time, self.paths.get(i).unwrap_or_default())
    }

    pub(super) fn distances(&self, i: usize, o: &HitObject) -> std::borrow::Cow<'_, [f64]> {
        match self.paths.get(i) {
            Some(data) => data.into(),
            None => path_distance(o).into(),
        }
    }
}

impl ReplayRenderer {
    /// Sample the same standard Auto motion and alternating presses as the live cursor.
    pub fn auto_input(&self) -> Vec<Frame> {
        let objects = &self.map.objects;
        if self.mode() != 0 || objects.len() > 100_000 {
            return Vec::new();
        }
        let Some(first) = objects.first() else {
            return Vec::new();
        };
        let mut frames = vec![((first.time - 1.).min(0.), 256., 192., 0)];
        for (i, o) in objects.iter().enumerate() {
            let length = span(objects, i);
            let Some(&(previous, x, y, _)) = frames.last() else {
                break;
            };
            let travel = (o.time - previous).min(400.);
            if travel > 0. {
                frames.push((o.time - travel, x, y, 0));
            }
            let offset = self.auto.offsets.get(i).copied().unwrap_or_default();
            let count = (length / self.auto.interval).ceil() as usize;
            if count > 96_001 || frames.len() > 600_000 {
                return Vec::new();
            }
            let distances = self.auto.distances(i, o);
            for j in 0..=count {
                let time = o.time + length * j as f64 / count.max(1) as f64;
                let (px, py) = sampled_position(o, time, &distances);
                let px = (px - offset) as f32;
                let py = (py - offset) as f32;
                if j == 0 && travel > 50. {
                    frames.push((
                        o.time - travel * 0.5,
                        x + (px - x) * 0.75,
                        y + (py - y) * 0.75,
                        0,
                    ));
                }
                frames.push((time, px, py, if i % 2 == 0 { 5 } else { 10 }));
            }
            if let Some(&(t, x, y, _)) = frames.last() {
                frames.push((release_time(objects, i, t), x, y, 0));
            }
        }
        frames
    }

    pub(super) fn is_held(&self, time: f64, frames: &[Frame]) -> bool {
        if !frames.is_empty() {
            let next = frames.partition_point(|f| f.0 <= time);
            return frames[..next].last().is_some_and(|f| f.3 & 15 != 0);
        }
        let objects = &self.map.objects;
        let next = objects.partition_point(|o| o.time <= time);
        next.checked_sub(1)
            .is_some_and(|i| time < release_time(objects, i, objects[i].time + span(objects, i)))
    }

    pub(super) fn cursor_at(&self, time: f64, frames: &[Frame]) -> Option<Point> {
        if !frames.is_empty() {
            return recorded(frames, time);
        }
        if time > self.duration_ms() + 800. {
            return None;
        }
        let objects = &self.map.objects;
        let point = |i: usize, elapsed: f64| {
            let o = &objects[i];
            let (x, y) = self.auto.position(i, o, o.time + elapsed);
            let offset = self.auto.offsets.get(i).copied().unwrap_or_default();
            (x - offset, y - offset)
        };
        // A later head cuts off sustained movement, even when the old body is still visible.
        let next = objects.partition_point(|o| o.time <= time);
        let (from, release) = if let Some(i) = next.checked_sub(1) {
            let start = objects[i].time;
            let length = span(objects, i);
            if time < start + length {
                // Interpolate the two enclosing generated samples, including across turns.
                let count = (length / self.auto.interval).ceil();
                let sample = ((time - start) * count / length).floor();
                let a = length * sample / count;
                let b = length * (sample + 1.) / count;
                return Some(mix(point(i, a), point(i, b), (time - start - a) / (b - a)));
            }
            let end = start + length;
            (point(i, length), release_time(objects, i, end))
        } else {
            let initial = (objects.first()?.time - 1.).min(0.);
            if time < initial {
                return None;
            }
            ((256., 192.), initial)
        };
        let Some(target) = objects.get(next) else {
            return Some(from);
        };
        let travel = (target.time - release).min(400.);
        if time <= target.time - travel {
            return Some(from);
        }
        let t = 1. - (target.time - time) / travel;
        // Longer jumps pass through a keyframe 75% of the way at half time.
        let progress = if travel > 50. {
            (1.5 * t).min(0.5 + 0.5 * t)
        } else {
            t
        };
        Some(mix(from, point(next, 0.), progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_lengths_match_scalar_walk_through_turns_and_seeks() {
        let mut map = ReplayRenderer::demo().expect("demo").map;
        let slider = &mut map.objects[2];
        slider.path = vec![
            (0., 0.),
            (0., 0.),
            (9., 12.),
            (9., 12.),
            (-2., 15.),
            (1., 1.),
        ];
        slider.spans = 4;
        let motion = Motion::new(&map);
        let o = &map.objects[2];
        assert!(matches!(
            motion.distances(2, o),
            std::borrow::Cow::Borrowed(_)
        ));
        for step in (0..=800).rev().chain(0..=800) {
            let time = o.time + (o.end - o.time) * f64::from(step) / 800.;
            let (x, y) = motion.position(2, o, time);
            let (u, v) = position(o, time);
            assert!((x - u).hypot(y - v) < 1e-9);
            assert_eq!(motion.position(100_000, o, time), (u, v));
        }
        map.objects[2].path.resize(262_145, (0., 0.));
        let paths = PathLengths::new(&map.objects);
        assert!(paths.get(2).is_none());
        assert!(paths.get(1).is_some());
    }

    #[test]
    fn auto_samples_match_release_across_overlaps_jumps_and_spins() {
        let chart = b"osu file format v14
[General]
Mode:0
[Difficulty]
CircleSize:5
OverallDifficulty:5
SliderMultiplier:1
SliderTickRate:1
[TimingPoints]
0,500,4,2,1,50,1,0
[HitObjects]
100,100,1000,1,0
300,100,1200,1,0
100,200,2000,2,0,L|300:200,1,200
300,300,2250,2,0,L|400:300,1,100
256,192,3500,8,0,3670
";
        let map = osu_replay::beatmap(chart).expect("synthetic standard chart");
        let renderer = ReplayRenderer::new(map).expect("standard renderer");
        let frames = renderer.auto_input();
        assert!(frames.windows(2).all(|p| p[0].0 <= p[1].0));
        let held = |t| frames.iter().rev().find(|f| f.0 <= t).map(|f| f.3);
        assert_eq!(held(1000.), Some(5));
        assert_eq!(held(1050.), Some(0));
        assert_eq!(held(1200.), Some(10));
        assert_eq!(held(2250.), Some(10));
        assert_eq!(held(2245.), Some(5));
        // src/model.ts sample(autoReplay(...), time), deliberately seeking backwards too.
        for (time, x, y) in [
            (0., 256., 192.),
            (800., 139., 123.),
            (1050., 100., 100.),
            (1125., 250., 100.),
            (2375., 325., 300.),
            (2245., 149., 200.),
            (2250., 300., 300.),
            (3505., 323.636528, 204.643458),
            (3585., 187.191883, 192.),
            (4470., 326., 192.),
        ] {
            assert_eq!(
                renderer.is_held(time, &[]),
                held(time).is_some_and(|keys| keys != 0)
            );
            let (u, v) = renderer.scene(time, &[], 640, 480).3.expect("Auto sample");
            assert!((u - x).hypot(v - y) < 0.001, "at {time}: {u}, {v}");
            let (a, b) = recorded(&frames, time).expect("sampled recording");
            assert!((a - x).hypot(b - y) < 0.001, "recorded at {time}: {a}, {b}");
        }
        assert_eq!(renderer.cursor_at(4471., &[]), None);
        assert_eq!(
            renderer.cursor_at(2250., &[(2250., 12., 34., 1)]),
            Some((12., 34.))
        );
    }
}
