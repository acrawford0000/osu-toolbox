//! Standard Auto motion, matching src/auto.ts without materializing the frame stream.
use super::{Beatmap, Frame, HitObject, Point, ReplayRenderer, judgments, mix, position, recorded};

pub(super) struct Motion {
    offsets: Vec<f64>,
    interval: f64,
    paths: PathLengths,
}

// Arc lengths are in chart space and independent of skins and viewports.
// Store each vertex on typical maps. For larger paths store cumulative
// checkpoints, then walk only the enclosing block of original segments.
#[derive(Default)]
struct PathLengths {
    starts: Vec<u32>,
    data: Vec<f64>,
    stride: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Distances<'a> {
    samples: &'a [f64],
    stride: usize,
}

impl PathLengths {
    fn new(objects: &[HitObject]) -> Self {
        const POINTS: usize = 262_144;
        let objects = &objects[..objects.len().min(100_000)];
        let segments = |o: &HitObject| {
            if o.end > o.time {
                o.path.len().saturating_sub(1)
            } else {
                0
            }
        };
        let count = objects.iter().map(segments).sum::<usize>();
        // Each nonempty path takes ceil(segments / stride) checkpoints.
        // Reserve a rounding slot per object when the full table won't fit.
        let stride = if count <= POINTS {
            1
        } else {
            count.div_ceil(POINTS - objects.len())
        };
        let mut starts = Vec::with_capacity(objects.len() + 1);
        let mut len = 0;
        for o in objects {
            starts.push(len as u32);
            len += segments(o).div_ceil(stride);
        }
        starts.push(len as u32);
        let mut data = Vec::with_capacity(len);
        for o in objects {
            if segments(o) == 0 {
                continue;
            }
            let mut total = 0.;
            for (i, p) in o.path.windows(2).enumerate() {
                total += segment_length(p);
                if stride == 1 || (i + 1).is_multiple_of(stride) || i + 2 == o.path.len() {
                    data.push(total);
                }
            }
        }
        debug_assert_eq!(data.len(), len);
        Self {
            starts,
            data,
            stride,
        }
    }

    fn get(&self, i: usize) -> Distances<'_> {
        let samples = self
            .starts
            .get(i..)
            .and_then(|s| s.first_chunk::<2>())
            .map_or(&[][..], |&[a, b]| &self.data[a as usize..b as usize]);
        Distances {
            samples,
            stride: self.stride,
        }
    }
}

fn segment_length(p: &[Point]) -> f64 {
    (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)
}

impl Distances<'_> {
    pub(super) fn length(self, o: &HitObject) -> f64 {
        self.samples
            .last()
            .copied()
            .unwrap_or_else(|| o.path.windows(2).map(segment_length).sum())
    }

    pub(super) fn at(self, o: &HitObject, fraction: f64) -> Point {
        let target = fraction * self.length(o);
        let block = self.samples.partition_point(|&d| d <= target);
        let mut from = if block == 0 {
            0.
        } else {
            self.samples[block - 1]
        };
        let first = block * self.stride;
        if let Some(&end) = self.samples.get(block) {
            if self.stride == 1 {
                return mix(
                    o.path[first],
                    o.path[first + 1],
                    (target - from) / (end - from),
                );
            }
        } else if !self.samples.is_empty() {
            return o.path.last().copied().unwrap_or((o.x, o.y));
        }
        // For a partial last block and repeated vertices, use the same
        // cumulative sums and strict upper bound as the dense table.
        let end = if self.samples.is_empty() {
            o.path.len()
        } else {
            (first + self.stride + 1).min(o.path.len())
        };
        for p in o.path[first..end].windows(2) {
            let next = from + segment_length(p);
            if next > target {
                return mix(p[0], p[1], (target - from) / (next - from));
            }
            from = next;
        }
        o.path.last().copied().unwrap_or((o.x, o.y))
    }

    fn position(self, o: &HitObject, time: f64) -> Point {
        if self.samples.is_empty() {
            return position(o, time);
        }
        let phase = ((time - o.time) / (o.end - o.time)).clamp(0., 1.) * f64::from(o.spans);
        self.at(o, 1. - (phase % 2. - 1.).abs())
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
        self.paths.get(i).position(o, time)
    }

    pub(super) fn distances(&self, i: usize) -> Distances<'_> {
        self.paths.get(i)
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
            let distances = self.auto.distances(i);
            for j in 0..=count {
                let time = o.time + length * j as f64 / count.max(1) as f64;
                let (px, py) = distances.position(o, time);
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
        assert_eq!(motion.distances(2).stride, 1);
        for step in (0..=800).rev().chain(0..=800) {
            let time = o.time + (o.end - o.time) * f64::from(step) / 800.;
            let (x, y) = motion.position(2, o, time);
            let (u, v) = position(o, time);
            assert!((x - u).hypot(y - v) < 1e-9);
            assert_eq!(motion.position(100_000, o, time), (u, v));
        }
    }

    #[test]
    fn oversized_motion_index_preserves_bends_and_partial_blocks() {
        let mut o = ReplayRenderer::demo().expect("demo").map.objects.remove(2);
        o.path = (0..=1_001)
            .map(|i| {
                let n = i / 3;
                (f64::from(n % 90), f64::from(n % 13))
            })
            .collect();
        o.spans = 3;
        let objects = vec![o; 300];
        let index = PathLengths::new(&objects);
        assert!(index.data.len() <= 262_144);
        let last = index.get(299);
        assert_eq!(last.stride, 2);
        assert_eq!(last.samples.len(), 501);
        let o = &objects[299];
        let dense = PathLengths::new(std::slice::from_ref(o));
        for step in (0..=4000).rev() {
            let time = o.time + (o.end - o.time) * f64::from(step) / 4000.;
            assert_eq!(last.position(o, time), dense.get(0).position(o, time));
        }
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
