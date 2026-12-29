//! Precompute the overview and four-second input strips on the replay worker.
use crate::{TimelineState, Toolbox, replay_native::Analysis};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use std::sync::Arc;

type Raster = SharedPixelBuffer<Rgba8Pixel>;
const WIDTH: usize = 1200;
const HEIGHT: usize = 44;
const BINS: usize = WIDTH / 4;
const STRIP: usize = 512;
const MAX_STRIPS: usize = 1024;
const WHITE: Rgba8Pixel = Rgba8Pixel::new(255, 255, 255, 255);

#[derive(Clone, Default, Debug)]
pub struct TimelineData {
    density: Option<Raster>,
    markers: Option<Raster>,
    inputs: Option<Raster>,
    misses: Arc<[f32]>,
    breaks: Arc<[f32]>,
    steps: Arc<[f32]>,
    issues: Arc<[f32]>,
}

impl TimelineData {
    pub fn with_steps(
        mut self,
        frames: &[(f64, f32, f32, u32)],
        offset: i32,
        duration: f32,
    ) -> Self {
        self.steps = frames
            .iter()
            .map(|f| (f.0 - f64::from(offset)) as f32)
            .filter(|t| (0.0..=duration).contains(t))
            .collect();
        let mut issues: Vec<_> = self
            .misses
            .iter()
            .chain(self.breaks.iter())
            .copied()
            .collect();
        issues.sort_unstable_by(f32::total_cmp);
        issues.dedup();
        self.issues = issues.into();
        self
    }
    /// Prefer exact map object times over judgment estimates when the map is available.
    pub fn with_object_times(mut self, times: impl Iterator<Item = f64>, duration: f32) -> Self {
        let mut bins = [0usize; BINS];
        let end = f64::from(duration);
        if end.is_finite() && end > 0. {
            for t in times.filter(|t| t.is_finite() && *t >= 0. && *t <= end) {
                bins[((t / end * BINS as f64) as usize).min(BINS - 1)] += 1;
            }
        }
        let peak = bins.iter().copied().max().unwrap_or(0);
        self.density = (peak > 0).then(|| {
            let mut plot = Raster::new(WIDTH as u32, HEIGHT as u32);
            let pixels = plot.make_mut_slice();
            for (i, n) in bins.into_iter().enumerate() {
                let h = (20. * (n as f64 / peak as f64).sqrt()).round().max(1.) as usize;
                for y in HEIGHT / 2 - h..HEIGHT / 2 + h {
                    let x = y * WIDTH + i * 4 + 1;
                    pixels[x..x + 2].fill(WHITE);
                }
            }
            plot
        });
        self
    }
}

// Each strip stores K1/K2 and the combined Left/Right channels for lazer. Overlap lets
// Slint scroll across strip boundaries with a single source rectangle.
fn inputs(frames: &[(f64, f32, f32, u32)], end: f64, offset: f64) -> Option<Raster> {
    if frames.len() < 2 {
        return None;
    }
    let strips = ((end / 4000.) as usize).saturating_add(1);
    if strips > MAX_STRIPS {
        return None;
    }
    let mut atlas = Raster::new((2 * STRIP) as u32, (4 * strips) as u32);
    let pixels = atlas.make_mut_slice();
    let sample = |t: f64| {
        ((t - offset + 2000.) * STRIP as f64 / 4000.).clamp(0., ((strips + 1) * STRIP) as f64)
    };
    let mut last = 0.;
    for pair in frames.windows(2) {
        let (time, _, _, mask) = pair[0];
        let next = pair[1].0;
        if !time.is_finite() || !next.is_finite() || next <= time {
            continue;
        }
        let start = sample(time).max(last);
        let stop = sample(next);
        if stop <= start {
            continue;
        }
        last = stop;
        if mask & 15 == 0 {
            continue;
        }
        for point in start as usize..stop.ceil() as usize {
            let row = point / STRIP;
            for (lane, bits) in [4, 8, 5, 10].into_iter().enumerate() {
                if mask & bits == 0 {
                    continue;
                }
                for slot in row.saturating_sub(1)..=row.min(strips - 1) {
                    let x = point - slot * STRIP;
                    pixels[(slot * 4 + lane) * 2 * STRIP + x] = WHITE;
                }
            }
        }
    }
    Some(atlas)
}

/// Times are milliseconds. Playback samples the recording at chart time + offset.
pub fn build(
    frames: &[(f64, f32, f32, u32)],
    analysis: Option<&Analysis>,
    duration: f32,
    offset: i32,
) -> TimelineData {
    if duration <= 0. || !duration.is_finite() {
        return TimelineData::default();
    }
    let end = f64::from(duration);
    let offset = f64::from(offset);
    let mut data = TimelineData {
        inputs: inputs(frames, end, offset),
        ..Default::default()
    };
    let Some(a) = analysis else {
        return data;
    };
    let project = |events: &[f64]| -> Arc<[f32]> {
        // Analysis supplies sorted, bounded event lists. Keep reachable targets only.
        events
            .iter()
            .map(|t| t - offset)
            .filter(|t| (0.0..=end).contains(t))
            .map(|t| t as f32)
            .collect()
    };
    data.misses = project(&a.misses);
    data.breaks = project(&a.breaks);
    if !data.breaks.is_empty() || !data.misses.is_empty() {
        let mut marks = Raster::new(WIDTH as u32, HEIGHT as u32);
        let pixels = marks.make_mut_slice();
        for (events, rows, color) in [
            (&data.misses, 0..20, Rgba8Pixel::new(255, 96, 112, 255)),
            (&data.breaks, 24..44, Rgba8Pixel::new(250, 183, 65, 255)),
        ] {
            for &time in events.iter() {
                let x = ((time / duration * WIDTH as f32) as usize)
                    .saturating_sub(2)
                    .min(WIDTH - 4);
                for y in rows.clone() {
                    let start = y * WIDTH + x;
                    pixels[start..start + 4].fill(color);
                }
            }
        }
        data.markers = Some(marks);
    }
    data.with_object_times(
        a.events.iter().filter(|e| e.3).map(|e| e.0 - offset),
        duration,
    )
}

fn adjacent(events: &[f32], position: f32, next: bool) -> f32 {
    let event = if next {
        events
            .get(events.partition_point(|&t| t <= position))
            .or(events.first())
    } else {
        events[..events.partition_point(|&t| t < position)]
            .last()
            .or(events.last())
    };
    event.copied().unwrap_or(position)
}

/// Install the worker snapshot once per recording, including on clear.
pub fn publish(ui: &Toolbox, data: &TimelineData) {
    let state = ui.global::<TimelineState>();
    let image = |r: &Option<Raster>| r.clone().map(Image::from_rgba8).unwrap_or_default();
    state.set_density(image(&data.density));
    state.set_markers(image(&data.markers));
    state.set_inputs(image(&data.inputs));
    let misses = data.misses.clone();
    let breaks = data.breaks.clone();
    let issues = data.issues.clone();
    let steps = data.steps.clone();
    state.set_recorded(!steps.is_empty());
    // Use the most recent estimated event, or the first one before playback
    // reaches it. Binary search keeps inspection independent of replay length.
    let events = issues.clone();
    let missed = misses.clone();
    state.on_inspect(move |time, _revision, field| {
        let index = events.partition_point(|&t| t <= time).saturating_sub(1);
        let Some(&at) = events.get(index) else {
            return -1.;
        };
        match field {
            0 => at,
            1 => {
                if missed.binary_search_by(|t| t.total_cmp(&at)).is_ok() {
                    1.
                } else {
                    0.
                }
            }
            2 => (index + 1) as f32,
            _ => events.len() as f32,
        }
    });
    state.set_revision(state.get_revision().wrapping_add(1));
    state.on_issue(move |time, next| adjacent(&issues, time, next));
    state.on_frame_step(move |time, next| {
        if next {
            steps.get(steps.partition_point(|&t| t <= time))
        } else {
            steps[..steps.partition_point(|&t| t < time)].last()
        }
        .copied()
        .unwrap_or(time)
    });
    state.set_misses(misses.len() as i32);
    state.set_breaks(breaks.len() as i32);
    state.on_adjacent(move |time, miss, next| {
        adjacent(if miss { &misses } else { &breaks }, time, next)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_steps_follow_slot_offset_and_union_issues() {
        let data = TimelineData {
            misses: Arc::from([12., 35.]),
            breaks: Arc::from([10., 12.]),
            ..Default::default()
        }
        .with_steps(
            &[(0., 0., 0., 0), (14., 0., 0., 1), (40., 0., 0., 0)],
            4,
            30.,
        );
        assert_eq!(&*data.steps, &[10.]);
        assert_eq!(&*data.issues, &[10., 12., 35.]);
    }

    #[test]
    fn adjacent_skips_current_time_and_wraps() {
        let times = [80., 80., 140., 500.];
        assert_eq!(adjacent(&times, 80., true), 140.);
        assert_eq!(adjacent(&times, 80., false), 500.);
        assert_eq!(adjacent(&times, 500., true), 80.);
        assert_eq!(adjacent(&times, 141., false), 140.);
        assert_eq!(adjacent(&[], 123., true), 123.);
    }

    #[test]
    fn overlapping_strips_preserve_key_masks_and_offset() {
        let frames = [(2100., 0., 0., 5), (2200., 0., 0., 2), (2300., 0., 0., 0)];
        let atlas = inputs(&frames, 8000., 100.).expect("input atlas");
        let on = |row: usize, x: usize| atlas.as_slice()[row * STRIP * 2 + x] == WHITE;
        assert!(on(0, STRIP) && on(4, 0));
        assert!(!on(0, STRIP - 1));
        assert!(!on(5, 16)); // Mouse-only press is not stable K2.
        assert!(on(7, 16)); // Lazer combines M2 and K2.
        assert!(!on(7, 26));
        assert!(inputs(&frames, 4096000., 0.).is_none());
    }

    #[test]
    fn chart_and_recording_clocks_are_distinct() {
        let analysis = Analysis {
            events: vec![],
            breaks: vec![300.],
            misses: vec![0., 100., 1100., 1101.],
            sounds: vec![],
            judged: (0, 0),
        };
        let data = build(&[], Some(&analysis), 1000., 100)
            .with_object_times([0., 1000.].into_iter(), 1000.);
        assert_eq!(&*data.misses, &[0., 1000.]);
        assert_eq!(&*data.breaks, &[200.]);
        let pixels = data.density.as_ref().expect("density").as_slice();
        assert_eq!(pixels[2 * WIDTH + 1], WHITE);
        assert_eq!(pixels[3 * WIDTH - 2], WHITE);
        assert_ne!(pixels[2 * WIDTH + 5], WHITE);
    }
}
