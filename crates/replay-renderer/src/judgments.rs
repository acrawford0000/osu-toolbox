//! Standard NM review on one attempt's exported clock (v0.10.0 review.ts).
//! Compute once off the render thread. The transport owns comparison offsets.
use super::Frame;
use osu_replay::{Beatmap, HitObject, Replay};
use serde_json::Value;

pub(super) const LAZER: u32 = 30_000_000;
pub(super) const MAX_EVENTS: usize = 250_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    Object,
    Head,
    Tick,
    End,
    Spin,
    BonusSpin,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Outcome {
    pub(crate) index: usize,
    pub(crate) time: f64,
    /// 0 miss, 1 meh, 2 ok, 3 great.
    pub(crate) result: u8,
    pub(crate) error: Option<f64>,
    /// -1 break, 0 unchanged, 1 increment.
    pub(crate) combo: i8,
    pub(crate) counts: bool,
    pub(crate) bonus: u32,
    pub(crate) ur: Option<f64>,
    pub(crate) part: Part,
    before_head: bool,
}

impl Outcome {
    fn new(index: usize, time: f64, result: u8) -> Self {
        Self {
            index,
            time,
            result,
            error: None,
            combo: if result == 0 { -1 } else { 1 },
            counts: true,
            bonus: 0,
            ur: None,
            part: Part::Object,
            before_head: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sound {
    pub(crate) time: f64,
    pub(crate) bank: u8,
    pub(crate) addition_bank: u8,
    pub(crate) volume: u8,
    pub(crate) sound: u8,
    pub(crate) tick: bool,
}

impl Sound {
    /// Preferred and fallback stems for each layer, in voice order.
    pub(crate) fn layers(
        self,
        layered: bool,
    ) -> impl Iterator<Item = (&'static str, &'static str)> {
        const STEMS: [[&str; 5]; 3] = [
            [
                "normal-hitnormal",
                "normal-hitwhistle",
                "normal-hitfinish",
                "normal-hitclap",
                "normal-slidertick",
            ],
            [
                "soft-hitnormal",
                "soft-hitwhistle",
                "soft-hitfinish",
                "soft-hitclap",
                "soft-slidertick",
            ],
            [
                "drum-hitnormal",
                "drum-hitwhistle",
                "drum-hitfinish",
                "drum-hitclap",
                "drum-slidertick",
            ],
        ];
        let mask = if self.tick {
            16
        } else if layered || self.sound & 14 == 0 {
            self.sound | 1
        } else {
            self.sound
        };
        (0..5).filter_map(move |i| {
            if mask & (1 << i) == 0 || (i == 4 && !self.tick) {
                return None;
            }
            let bank = if i == 0 || self.tick {
                self.bank
            } else {
                self.addition_bank
            };
            Some((STEMS[usize::from(bank.clamp(1, 3) - 1)][i], STEMS[0][i]))
        })
    }
}

#[derive(Debug)]
pub(crate) struct Review {
    pub(super) windows: [f64; 3],
    pub(crate) heads: Vec<Option<Outcome>>,
    pub(crate) tails: Vec<Option<Outcome>>,
    pub(crate) events: Vec<Outcome>,
    pub(crate) sounds: Vec<Sound>,
    /// Chart times for the inspector, independent of the input/expiry clock.
    pub(crate) misses: Vec<f64>,
    pub(crate) breaks: Vec<f64>,
}

struct Attempt<'a> {
    frames: &'a [Frame],
    version: u32,
    offsets: &'a [i16],
    fractional: bool,
    auto: bool,
}

/// Supply generated Auto frames with version zero. Empty recordings are unavailable.
pub(crate) fn review(map: &Beatmap, frames: &[Frame], version: u32, auto: bool) -> Option<Review> {
    Attempt {
        frames,
        version,
        offsets: &[],
        fractional: version == LAZER,
        auto,
    }
    .run(map)
}

/// Reject modded and converted attempts instead of projecting NM results onto them.
pub(crate) fn review_replay(map: &Beatmap, r: &Replay) -> Option<Review> {
    let mods = r.lazer.as_ref().and_then(|v| v["mods"].as_array());
    if r.mode != 0 || mods.map_or(r.mods != 0, |list| !list.is_empty()) {
        return None;
    }
    let fractional = fractional_windows(r);
    Attempt {
        frames: &r.frames,
        version: r.version,
        offsets: r.input_offsets.as_deref().unwrap_or_default(),
        fractional,
        auto: false,
    }
    .run(map)
}

/// All modes share the same historical lazer grading window cutoff.
pub(super) fn fractional_windows(r: &Replay) -> bool {
    let build = r.lazer.as_ref().and_then(|v| v["client_version"].as_str());
    r.version >= LAZER
        && build.map_or(r.version == LAZER, |s| {
            let mut fields = s.split('.');
            let (Some(year), Some(date), Some(patch), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return false;
            };
            let (patch, channel) = patch.split_once('-').unwrap_or((patch, ""));
            year.len() == 4
                && (3..=4).contains(&date.len())
                && !patch.is_empty()
                && [year, date, patch]
                    .iter()
                    .all(|field| field.bytes().all(|b| b.is_ascii_digit()))
                && (year < "2025"
                    || (year == "2025"
                        && date
                            .parse::<u32>()
                            .is_ok_and(|d| d < if channel == "tachyon" { 702 } else { 710 })))
        })
}

pub(super) fn stacks(map: &Beatmap, radius: f64) -> Vec<f64> {
    let ar = map.ar.clamp(0., 10.);
    let within = (1200. + (5. - ar) * if ar > 5. { 150. } else { 120. }).trunc()
        * map.stack_leniency.clamp(0., 1.);
    let objects = &map.objects;
    let mut depth = vec![0i32; objects.len()];
    let near = |o: &HitObject, (x, y): (f64, f64)| (o.x - x).powi(2) + (o.y - y).powi(2) < 9.;
    for i in (1..objects.len()).rev() {
        if depth[i] != 0 || objects[i].kind == "spinner" {
            continue;
        }
        let slider = objects[i].kind == "slider";
        let mut top = i;
        for j in (i.saturating_sub(128)..i).rev() {
            let (a, b) = (&objects[top], &objects[j]);
            if b.kind == "spinner" {
                continue;
            }
            if a.time.trunc() - (if slider { b.time } else { b.end }).trunc() > within {
                break;
            }
            let head = (b.x, b.y);
            let tail = if b.kind == "slider" && b.spans % 2 == 1 {
                b.path.last().copied().unwrap_or(head)
            } else {
                head
            };
            if !slider && b.kind == "slider" && near(a, tail) {
                let delta = depth[top] - depth[j] + 1;
                for k in j + 1..=i {
                    if near(&objects[k], tail) {
                        depth[k] -= delta;
                    }
                }
                break;
            }
            if near(a, if slider { tail } else { head }) {
                depth[j] = depth[top] + 1;
                top = j;
            }
        }
    }
    depth
        .into_iter()
        .map(|n| f64::from(n) * radius * 0.1)
        .collect()
}

#[derive(Clone, Copy)]
struct Press {
    frame: usize,
    action: u32,
}

impl Attempt<'_> {
    fn stable(&self) -> bool {
        self.version < LAZER
    }

    fn windows(&self, od: f64) -> [f64; 3] {
        let window = |n: f64| if self.fractional { n } else { n.floor() - 0.5 };
        [
            window(80. - 6. * od),
            window(140. - 8. * od),
            window(200. - 10. * od),
        ]
    }

    fn run(&self, map: &Beatmap) -> Option<Review> {
        let frames = self.frames;
        let start = frames.first()?.0;
        let end = frames.last()?.0;
        let n = map.objects.len();
        if map.mode != 0
            || n > MAX_EVENTS
            || frames.len() > 4_000_000
            || frames
                .iter()
                .any(|f| !f.0.is_finite() || !f.1.is_finite() || !f.2.is_finite())
            || frames.windows(2).any(|w| w[0].0 > w[1].0)
        {
            return None;
        }
        let od = map.od.clamp(0., 10.);
        let mut out = Review {
            windows: self.windows(od),
            heads: vec![None; n],
            tails: vec![None; n],
            events: Vec::with_capacity(n),
            sounds: Vec::with_capacity(n),
            misses: Vec::new(),
            breaks: Vec::new(),
        };
        let mut presses = vec![None; n];
        let mut work = 4_000_000usize;
        let stable = self.stable();
        let radius = (54.4 - 4.48 * map.cs.clamp(0., 10.)) * 1.00041;
        let offsets = stacks(map, radius);
        let [great, ok, late] = out.windows;
        let expired = |o: &HitObject, t: f64| {
            t > o.time + if stable { late.ceil() } else { late }
                || (stable && o.kind == "slider" && t > o.end)
        };
        let mut previous = 0;
        let mut first = 0;
        for (frame, &(time, x, y, keys)) in frames.iter().enumerate() {
            // Switching between keyboard and mouse on the same side is not a new press.
            let state = u32::from(keys & 5 != 0) | (u32::from(keys & 10 != 0) << 1);
            let edges = state & !previous;
            previous = state;
            for (bit, action) in [(1, 5), (2, 10)] {
                if edges & bit == 0 {
                    continue;
                }
                while let Some(o) = map.objects.get(first) {
                    if stable && o.end > o.time && time < o.end {
                        break;
                    }
                    if o.kind != "spinner"
                        && out.heads[first].is_none()
                        && !expired(o, time)
                        && o.time >= start - late
                    {
                        break;
                    }
                    first += 1;
                }
                let mut block: Option<&HitObject> = None;
                for (i, o) in map.objects.iter().enumerate().skip(first) {
                    work = work.checked_sub(1)?;
                    if o.time - time > 400. {
                        break;
                    }
                    if o.kind == "spinner" || out.heads[i].is_some() || expired(o, time) {
                        if stable && o.end > o.time && time < o.end {
                            block = Some(o);
                        }
                        continue;
                    }
                    if block.is_some_and(|b| {
                        if stable {
                            b.end + 3. < o.time
                        } else {
                            time < b.time
                        }
                    }) {
                        break;
                    }
                    let delta = time - o.time;
                    if (o.x - offsets[i] - f64::from(x)).hypot(o.y - offsets[i] - f64::from(y))
                        > radius
                        || (stable && delta.abs() >= 400.)
                    {
                        block = Some(o);
                        continue;
                    }
                    let correction = self
                        .offsets
                        .get(frame)
                        .filter(|v| !stable && v.unsigned_abs() < 500)
                        .map_or(0., |v| f64::from(*v) / 1000.);
                    let error = (delta + correction).abs();
                    let grade = if error <= great {
                        3
                    } else if error <= ok {
                        2
                    } else if error <= late {
                        1
                    } else {
                        0
                    };
                    if !stable {
                        work = work.checked_sub(i - first)?;
                        for j in first..i {
                            let prior = &map.objects[j];
                            if out.heads[j].is_none()
                                && prior.kind != "spinner"
                                && prior.time < o.time
                            {
                                out.heads[j] = Some(Outcome::new(j, time, 0));
                            }
                        }
                    }
                    let mut hit = Outcome::new(i, time, grade);
                    if grade != 0 {
                        hit.error = Some(delta);
                        presses[i] = Some(Press { frame, action });
                    }
                    out.heads[i] = Some(hit);
                    break;
                }
            }
        }
        let mut free = 0;
        for (i, o) in map.objects.iter().enumerate() {
            if o.time > end {
                break;
            }
            if o.time < start - late {
                continue;
            }
            if out.events.len() >= MAX_EVENTS {
                return None;
            }
            let slider = o.kind == "slider";
            let unpressed = stable && slider && out.heads[i].is_none();
            let mut head = if o.kind == "spinner" {
                if o.end > end {
                    continue;
                }
                self.spinner(i, o, od, &mut work, &mut out.events)?
            } else if let Some(hit) = out.heads[i] {
                hit
            } else {
                let mut expiry = o.time + late;
                if unpressed {
                    expiry = expiry.min(o.end);
                    let deadline = o.time + late.ceil();
                    let post = if self.version < 20190506 {
                        deadline + 1.
                    } else {
                        frames
                            .get(frames.partition_point(|f| f.0 <= deadline))
                            .map_or(f64::INFINITY, |f| f.0)
                    };
                    if post <= o.end {
                        expiry = post;
                    }
                    if end < o.end && end < post {
                        continue;
                    }
                }
                if expiry > end {
                    continue;
                }
                Outcome::new(i, expiry, 0)
            };
            let body = slider && o.end > o.time;
            if body {
                head.counts = !stable;
                head.part = Part::Head;
                head.bonus = if head.result != 0 { 30 } else { 0 };
            }
            out.heads[i] = Some(head);
            out.events.push(head);
            // HitObject's sample settings are private. Read only the existing
            // serialized projection, one object at a time, never the whole map.
            let samples = serde_json::to_value(o)
                .ok()?
                .get_mut("samples")
                .map(Value::take)
                .unwrap_or_default();
            let mut nodes = Nodes::new(map, o, &samples);
            let first_node = nodes.edge(0);
            if head.result != 0 {
                out.sounds.push(nodes.sound(
                    head.time,
                    if slider { o.time } else { o.end },
                    Some(first_node),
                ));
            } else if !(stable && body) {
                out.misses
                    .push(if o.kind == "spinner" { o.end } else { o.time });
            }
            if body {
                let mut tracker = Tracker::new(self, o, head, presses[i], radius, offsets[i]);
                if stable {
                    tracker.next = tracker.next.max(free);
                    tracker.limit = if self.version < 20190506 {
                        frames.partition_point(|f| f.0 <= o.end.floor())
                    } else {
                        frames.partition_point(|f| f.0 <= o.end.floor() - 1.) + 1
                    };
                    free = free.max(tracker.limit);
                }
                work = work.checked_sub(
                    frames
                        .partition_point(|f| f.0 <= o.end.max(head.time))
                        .saturating_sub(tracker.next),
                )?;
                tracker.judge(&mut out, &mut nodes, end, unpressed, &mut work)?;
            }
        }
        out.events.sort_by(|a, b| {
            a.time
                .total_cmp(&b.time)
                .then(b.before_head.cmp(&a.before_head))
        });
        out.sounds.sort_by(|a, b| a.time.total_cmp(&b.time));
        out.misses.sort_by(f64::total_cmp);
        out.breaks.sort_by(f64::total_cmp);
        if !self.auto {
            let (mut count, mut mean, mut variance) = (0., 0., 0.);
            for e in &mut out.events {
                if let Some(error) = e.error {
                    count += 1.;
                    let delta = error - mean;
                    mean += delta / count;
                    variance += delta * (error - mean);
                }
                if count >= 2. {
                    e.ur = Some(10. * (variance / count).max(0.).sqrt());
                }
            }
        }
        Some(out)
    }

    fn spinner(
        &self,
        i: usize,
        o: &HitObject,
        od: f64,
        work: &mut usize,
        events: &mut Vec<Outcome>,
    ) -> Option<Outcome> {
        use std::f64::consts::{PI, TAU};
        let duration = o.end - o.time;
        let rpm = if od < 5. {
            90. + od * 12.
        } else {
            150. + (od - 5.) * 15.
        };
        let target_steps = (duration / 1000. * (rpm / 30.)).floor() as i32;
        let first = self
            .frames
            .partition_point(|f| f.0 <= o.time)
            .saturating_sub(1);
        let mut last: Option<f64> = None;
        let (mut angle, mut partial, mut peak) = (0., 0., 0f64);
        let (mut half, mut steps) = (0f32, 0i32);
        let frame = 1000. / 60.;
        let (mut period, mut velocity, mut target, mut stationary) = (frame, 0f64, 0f64, 0);
        let accel = 0.00008 + (5000. - duration).max(0.) / 2_000_000.;
        for (j, &(t, x, y, keys)) in self.frames.iter().enumerate().skip(first) {
            if t >= o.end {
                break;
            }
            *work = work.checked_sub(1)?;
            let a = (f64::from(y) - 192.).atan2(f64::from(x) - 256.);
            let wrap = |d: f64| d.sin().atan2(d.cos());
            if self.stable() {
                if t <= o.time {
                    continue;
                }
                let a = f64::from(a as f32);
                let dt = t - if j == 0 { o.time } else { self.frames[j - 1].0 };
                if dt > 0. {
                    let limit = accel * dt;
                    velocity =
                        (velocity + (target - velocity).clamp(-limit, limit)).clamp(-0.05, 0.05);
                    let before = half.floor();
                    half += (f64::from((velocity * dt) as f32).abs() / PI) as f32;
                    if half.floor() > before {
                        steps += 1;
                        let extra = steps - target_steps - 3;
                        let bonus = extra > 0 && extra % 2 == 0;
                        if bonus || steps % 2 == 0 {
                            if events.len() + 2 > MAX_EVENTS {
                                return None;
                            }
                            let mut e = Outcome::new(i, t, 3);
                            e.combo = 0;
                            e.counts = false;
                            e.part = if bonus { Part::BonusSpin } else { Part::Spin };
                            events.push(e);
                        }
                    }
                    let blend = 0.999f64.powf(dt);
                    period = blend * period + (1. - blend) * dt;
                    let delta = last.map_or(0., |prev| wrap(a - prev));
                    if delta == 0. {
                        stationary += 1;
                        target = if stationary == 1 { target / 3. } else { 0. };
                    } else {
                        stationary = 0;
                        target = if keys & 15 != 0 && delta.abs() < PI {
                            delta / if period > frame * 1.04 { dt } else { frame }
                        } else {
                            0.
                        };
                    }
                }
                last = Some(a);
            } else if keys & 15 == 0 {
                last = None;
            } else {
                if let Some(prev) = last
                    && t >= o.time
                {
                    partial += wrap(a - prev);
                    peak = peak.max(partial.abs());
                    if partial.abs() >= TAU {
                        angle += TAU;
                        partial -= partial.signum() * TAU;
                        peak = partial.abs();
                    }
                }
                last = Some(a);
            }
        }
        let required = (duration * rpm / 60000. + 0.0001).floor();
        let turns = (angle + peak) / TAU;
        let fraction = if required == 0. { 1. } else { turns / required };
        let result = if self.stable() {
            if target_steps == 0 || steps > target_steps {
                3
            } else if steps >= target_steps - 1 {
                2
            } else if steps >= target_steps / 4 {
                1
            } else {
                0
            }
        } else if fraction >= 1. {
            3
        } else if fraction > 0.9 {
            2
        } else if fraction > 0.75 {
            1
        } else {
            0
        };
        let mut e = Outcome::new(i, o.end, result);
        if !self.stable() {
            let max_rpm = if od < 5. {
                250. + 26. * od
            } else {
                380. + 10. * (od - 5.)
            };
            let cap = (duration * max_rpm / 60000. + 0.0001).floor();
            let regular = required + 2.;
            e.bonus = (turns.floor().min(regular) * 10.
                + (turns.floor().min(cap) - regular).max(0.) * 50.) as u32;
        }
        Some(e)
    }
}

struct Nodes<'a> {
    map: &'a Beatmap,
    object: &'a HitObject,
    samples: &'a Value,
    edges: std::iter::Peekable<std::slice::Iter<'a, Value>>,
}
impl<'a> Nodes<'a> {
    fn new(map: &'a Beatmap, object: &'a HitObject, samples: &'a Value) -> Self {
        let edges = samples["edges"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .peekable();
        Self {
            map,
            object,
            samples,
            edges,
        }
    }
    fn edge(&mut self, node: u32) -> &'a Value {
        self.edges
            .next_if(|e| e["node"].as_u64() == Some(u64::from(node)))
            .unwrap_or(self.samples)
    }
    // Slider ticks use the object's bank at start + 6 ms. Edges inherit
    // timing at node + 5 ms even when a head press is early or late.
    fn sound(&self, time: f64, chart: f64, edge: Option<&Value>) -> Sound {
        let tick = edge.is_none();
        let settings = edge.unwrap_or(self.samples);
        let sample_time = if tick {
            self.object.time + 6.
        } else {
            chart + 5.
        };
        let timing = self.map.timing.get(
            self.map
                .timing
                .partition_point(|p| p.time <= sample_time)
                .saturating_sub(1),
        );
        let value = |key: &str| settings[key].as_u64().and_then(|v| u8::try_from(v).ok());
        let bank = value("bank").unwrap_or_else(|| timing.map_or(1, |p| p.bank));
        Sound {
            time,
            bank,
            addition_bank: value("additionBank").unwrap_or(bank),
            volume: value("volume").unwrap_or_else(|| timing.map_or(100, |p| p.volume)),
            sound: if tick {
                0
            } else {
                value("sound").unwrap_or(self.object.sound)
            },
            tick,
        }
    }
}

struct Tracker<'a> {
    frames: &'a [Frame],
    o: &'a HitObject,
    head: Outcome,
    radius: f64,
    offset: f64,
    distances: Vec<f64>,
    stable: bool,
    next: usize,
    limit: usize,
    action: u32,
    tracking: bool,
    entered: f64,
    last_check: f64,
}

impl<'a> Tracker<'a> {
    fn new(
        r: &Attempt<'a>,
        o: &'a HitObject,
        head: Outcome,
        press: Option<Press>,
        radius: f64,
        offset: f64,
    ) -> Self {
        let mut distances = Vec::with_capacity(o.path.len().max(1));
        distances.push(0.);
        let mut length = 0.;
        for pair in o.path.windows(2) {
            length += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            distances.push(length);
        }
        // The opposite action, if already held before the head, must
        // first be released before it can take over the hold.
        let action = press
            .filter(|p| p.frame > 0 && r.frames[p.frame - 1].3 & (15 ^ p.action) != 0)
            .map_or(0, |p| p.action);
        Self {
            frames: r.frames,
            o,
            head,
            radius,
            offset,
            distances,
            stable: r.stable(),
            next: r
                .frames
                .partition_point(|f| f.0 <= o.time.min(head.time).ceil() - 1.),
            limit: r.frames.len(),
            action,
            tracking: false,
            entered: f64::INFINITY,
            last_check: o.time,
        }
    }

    fn ball(&self, time: f64) -> (f64, f64) {
        let o = self.o;
        let last = self.distances.len() - 1;
        let length = self.distances[last];
        if length == 0. {
            return (o.x, o.y);
        }
        let spans = f64::from(o.spans);
        let duration = o.end - o.time;
        let span_time = duration / spans;
        let span = (((time - o.time) / span_time).ceil() - 1.).clamp(0., spans - 1.);
        let reverse = self.stable && span % 2. == 1.;
        let vertex = |i: usize| if reverse { last - i } else { i };
        let stamp = |i: usize| {
            let d = self.distances[vertex(i)];
            if !self.stable {
                return d;
            }
            let p = d / length;
            (o.time + (span + if reverse { 1. - p } else { p }) * span_time).floor()
        };
        let progress = ((time - o.time) / duration).clamp(0., 1.) * spans;
        let target = if self.stable {
            time
        } else {
            (1. - (progress % 2. - 1.).abs()) * length
        };
        let (mut lo, mut hi) = (0, last);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if stamp(mid) < target || (!self.stable && stamp(mid) == target) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (a, b) = (stamp(lo), stamp(hi));
        let t = if b == a {
            if self.stable { 1. } else { 0. }
        } else {
            ((target - a) / (b - a)).clamp(0., 1.)
        };
        let ((x, y), (u, v)) = (o.path[vertex(lo)], o.path[vertex(hi)]);
        (x + (u - x) * t, y + (v - y) * t)
    }

    fn update(&mut self, time: f64, x: f64, y: f64, keys: u32) {
        if time >= self.head.time && keys & (15 ^ self.action) == 0 {
            self.action = 0;
        }
        if self.stable && time < self.o.time {
            return;
        }
        let mask = if time >= self.head.time && self.action != 0 {
            self.action
        } else {
            15
        };
        if keys & mask == 0 {
            self.tracking = false;
            return;
        }
        let (px, py) = self.ball(time);
        let just_hit = !self.stable && self.head.result != 0 && time == self.head.time;
        let radius = self.radius * if self.tracking || just_hit { 2.4 } else { 1. };
        let inside = (px - self.offset - x).hypot(py - self.offset - y) <= radius;
        if inside && !self.tracking {
            self.entered = time;
        }
        self.tracking = inside;
    }

    fn step(&mut self) {
        let (time, x, y, keys) = self.frames[self.next];
        self.next += 1;
        self.update(time, f64::from(x), f64::from(y), keys);
    }

    fn advance(&mut self, time: f64) {
        while self.frames.get(self.next).is_some_and(|f| f.0 <= time) {
            self.step();
        }
        if self.next == 0 || self.next >= self.frames.len() {
            return;
        }
        let (t, x, y, k) = self.frames[self.next - 1];
        if time <= t {
            return;
        }
        let (u, a, b, _) = self.frames[self.next];
        let p = (time - t) / (u - t);
        let mix = |v: f32, w: f32| f64::from(v) + (f64::from(w) - f64::from(v)) * p;
        self.update(time, mix(x, a), mix(y, b), k);
    }

    fn contact(&mut self, time: f64, tail: bool, due: f64) -> Contact {
        if self.stable {
            let boundary = if tail && self.o.end.fract() == 0. && self.o.end - self.o.time > 72. {
                due - 1.
            } else {
                due
            };
            let q = self
                .next
                .max(self.frames.partition_point(|f| f.0 <= boundary - 1.));
            if q >= self.limit || q >= self.frames.len() {
                return if tail {
                    Contact::Miss
                } else {
                    Contact::Skipped
                };
            }
            while self.next <= q {
                self.step();
            }
            return if self.tracking && self.entered <= due {
                Contact::Hit(due)
            } else {
                Contact::Miss
            };
        }
        self.last_check =
            self.last_check
                .max(self.head.time)
                .max(if tail { time - 36. } else { time });
        self.advance(self.last_check);
        if tail {
            while !self.tracking && self.frames.get(self.next).is_some_and(|f| f.0 <= time) {
                self.last_check = self.frames[self.next].0;
                self.step();
            }
            if !self.tracking && time > self.last_check {
                self.last_check = time;
                self.advance(time);
            }
        }
        if self.tracking {
            Contact::Hit(self.last_check)
        } else {
            Contact::Miss
        }
    }

    fn judge(
        &mut self,
        out: &mut Review,
        nodes: &mut Nodes<'_>,
        end: f64,
        unpressed: bool,
        work: &mut usize,
    ) -> Option<()> {
        let o = self.o;
        let head = self.head;
        let i = head.index;
        let parts = (o.spans as usize).checked_mul(o.ticks.len() + 1)?;
        if parts == 0
            || parts > MAX_EVENTS - out.events.len()
            || (self.stable && parts == MAX_EVENTS - out.events.len())
        {
            return None;
        }
        *work = work.checked_sub(parts)?;
        let duration = (o.end - o.time) / f64::from(o.spans);
        let mut collected = usize::from(head.result != 0);
        let mut lost = false;
        if !self.stable {
            self.advance(o.time);
        }
        for span in 0..o.spans {
            let edge = nodes.edge(span + 1);
            let reverse = span % 2 == 1;
            for j in 0..=o.ticks.len() {
                let turn = j == o.ticks.len();
                let tail = turn && span + 1 == o.spans;
                let progress = if turn {
                    1.
                } else if reverse {
                    1. - o.ticks[o.ticks.len() - 1 - j]
                } else {
                    o.ticks[j]
                };
                let t = if tail {
                    o.end
                } else {
                    o.time + duration * (f64::from(span) + progress)
                };
                let checkpoint = if self.stable && tail {
                    (o.end - 36f64.min((o.end - o.time) / 2.)).floor()
                } else {
                    t
                };
                if checkpoint > end && (!tail || self.stable || t - 36. > end) {
                    return Some(());
                }
                let contact = match self.contact(t, tail, checkpoint.floor()) {
                    Contact::Skipped => continue,
                    Contact::Hit(time) => Some(time),
                    Contact::Miss => None,
                };
                if checkpoint > end && contact.is_none_or(|time| time > end) {
                    return Some(());
                }
                let tracked = contact.is_some();
                if self.stable && tail {
                    if tracked {
                        let mut early = Outcome::new(i, checkpoint, 3);
                        early.part = Part::Tick;
                        early.counts = false;
                        early.bonus = 30;
                        early.before_head = unpressed && checkpoint == head.time;
                        out.events.push(early);
                    }
                    if t > end {
                        return Some(());
                    }
                }
                if tracked {
                    collected += 1;
                }
                if !tracked && !tail && head.result != 0 && t >= head.time && !lost {
                    lost = true;
                    out.breaks.push(t);
                }
                let judged = if self.stable {
                    t.floor()
                } else if tail {
                    contact.unwrap_or(head.time.max(t))
                } else {
                    head.time.max(t)
                };
                let mut part = Outcome::new(i, judged, if tracked { 3 } else { 0 });
                part.before_head = unpressed && !tail && judged == head.time;
                part.part = if tail { Part::End } else { Part::Tick };
                part.counts = false;
                if tracked {
                    part.bonus = if turn { 30 } else { 10 };
                }
                if tail {
                    if !tracked || self.stable {
                        part.combo = 0;
                        part.bonus = 0;
                    }
                    if self.stable {
                        part.counts = true;
                        part.result = if collected == parts + 1 {
                            3
                        } else if collected == 0 {
                            0
                        } else if collected * 2 > parts {
                            2
                        } else {
                            1
                        };
                        if head.result == 0 {
                            if collected == 0 {
                                out.misses.push(o.time);
                            } else {
                                out.breaks.push(o.time);
                            }
                        }
                    }
                    out.tails[i] = Some(part);
                }
                out.events.push(part);
                if t <= end && (tracked || (tail && self.stable && collected > 0)) {
                    out.sounds.push(nodes.sound(t, t, turn.then_some(edge)));
                }
            }
        }
        Some(())
    }
}

enum Contact {
    Skipped,
    Miss,
    Hit(f64),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(objects: &str) -> Beatmap {
        let data = format!(
            "osu file format v14\n[General]\nMode:0\n[Difficulty]\nCircleSize:5\nOverallDifficulty:5\nSliderMultiplier:1\nSliderTickRate:2\n[TimingPoints]\n0,500,4,2,1,50,1,0\n1010,500,4,3,1,75,1,0\n[HitObjects]\n{objects}\n"
        );
        osu_replay::beatmap(data.as_bytes()).expect("synthetic chart")
    }

    #[test]
    fn b_plays_on_its_own_input_clock_using_chart_samples() {
        let map = chart("128,128,1000,1,0\n300,128,1500,1,3,3:2:0:85:");
        let a = review(
            &map,
            &[
                (0., 0., 0., 0),
                (1000., 128., 128., 5),
                (1500., 300., 128., 10),
            ],
            0,
            true,
        )
        .expect("auto");
        let b = review(
            &map,
            &[
                (0., 0., 0., 0),
                (1031., 128., 128., 5),
                (1449., 300., 128., 10),
                (1550., 300., 128., 0),
            ],
            20240101,
            false,
        )
        .expect("B");
        assert_eq!(a.sounds[0].time, 1000.);
        assert_eq!(a.events[1].ur, None);
        assert_eq!(b.sounds[0].time, 1031.);
        assert_eq!((b.sounds[0].bank, b.sounds[0].volume), (2, 50));
        assert_eq!(b.sounds[1].time, 1449.);
        assert_eq!(b.sounds[1].volume, 85);
        assert_eq!(
            b.sounds[1].layers(false).collect::<Vec<_>>(),
            [
                ("drum-hitnormal", "normal-hitnormal"),
                ("soft-hitwhistle", "normal-hitwhistle")
            ]
        );
        assert_eq!(b.events[1].error, Some(-51.));
        assert_eq!(b.events[1].result, 2);
        assert_eq!(b.events[1].ur, Some(410.));
    }

    #[test]
    fn transfers_do_not_retrigger_and_truncation_does_not_prove_misses() {
        let map = chart("128,128,1000,1,0\n128,128,1100,1,0");
        let frames = [
            (0., 0., 0., 0),
            (1000., 128., 128., 5),
            (1100., 128., 128., 1),
            (1300., 128., 128., 0),
        ];
        let cut = review(&map, &frames[..3], 0, true).expect("cut");
        assert!(cut.heads[1].is_none());
        let full = review(&map, &frames, 0, true).expect("full");
        assert_eq!(full.misses, [1100.]);
        assert_eq!(full.events[1].time, 1249.5);
        assert_eq!(full.sounds.len(), 1);
        assert!(review(&map, &[], 0, true).is_none());
        assert!(
            review(
                &map,
                &frames.iter().rev().copied().collect::<Vec<_>>(),
                0,
                false
            )
            .is_none()
        );
    }

    #[test]
    fn two_actions_can_reach_two_heads_in_one_frame() {
        let map = chart("128,128,1000,1,0\n128,128,1000,1,0");
        let out =
            review(&map, &[(0., 0., 0., 0), (1000., 128., 128., 15)], 0, true).expect("stack");
        assert_eq!(out.sounds.len(), 2);
    }

    #[test]
    fn stable_slider_separates_checkpoint_from_tail_and_reverses_ticks() {
        let map = chart("100,128,1000,2,4,L|200:128,2,100,3|4|8,0:0|1:2|3:0,1:2:0:0:");
        let frames = [
            (0., 0., 0., 0),
            (1012., 100., 128., 5),
            (1250., 150., 128., 5),
            (1500., 200., 128., 5),
            (1750., 150., 128., 5),
            (1964., 107., 128., 5),
            (2000., 100., 128., 0),
        ];
        let out = review(&map, &frames, 20240101, false).expect("slider");
        assert_eq!(
            out.sounds.iter().map(|s| s.time).collect::<Vec<_>>(),
            [1012., 1250., 1500., 1750., 2000.]
        );
        assert_eq!(
            out.sounds[1].layers(true).next(),
            Some(("normal-slidertick", "normal-slidertick"))
        );
        assert_eq!(
            out.sounds[4].layers(false).next(),
            Some(("drum-hitclap", "normal-hitclap"))
        );
        assert_eq!(out.events[4].time, 1964.);
        assert_eq!(out.events[4].bonus, 30);
        assert_eq!(out.tails[0].expect("grade").result, 3);
        assert_eq!(out.events.iter().filter(|e| e.counts).count(), 1);
        let mut released = frames;
        for f in &mut released[2..] {
            f.3 = 0;
        }
        let dropped = review(&map, &released, 20240101, false).expect("released");
        assert_eq!(dropped.breaks, [1250.]);
        assert_eq!(dropped.tails[0].expect("partial").result, 1);
        assert_eq!(dropped.sounds.len(), 2);
        let partial = review(&map, &frames[..6], 20240101, false).expect("partial");
        assert!(partial.tails[0].is_none());
        assert_eq!(partial.sounds.len(), 4);
    }

    #[test]
    fn modern_tail_can_settle_before_audio_and_recover_after_release() {
        let map = chart("100,128,1000,2,0,L|200:128,1,100");
        let frames = [
            (0., 0., 0., 0),
            (1000., 100., 128., 5),
            (1250., 150., 128., 5),
            (1450., 190., 128., 0),
            (1480., 196., 128., 5),
            (1500., 200., 128., 0),
        ];
        let cut = review(&map, &frames[..5], LAZER + 1, false).expect("cut");
        assert_eq!(cut.tails[0].expect("contact").time, 1480.);
        assert_eq!(cut.sounds.len(), 2);
        let full = review(&map, &frames, LAZER + 1, false).expect("full");
        assert_eq!(full.sounds[2].time, 1500.);
        assert!(full.events[0].counts);
        assert!(!full.events[2].counts);
    }

    #[test]
    fn stationary_spinner_has_no_hit_sound() {
        let map = chart("256,192,1000,8,0,3000");
        let out = review(
            &map,
            &[
                (0., 0., 0., 0),
                (1200., 100., 100., 5),
                (3000., 100., 100., 0),
            ],
            0,
            true,
        )
        .expect("spin");
        assert_eq!(out.misses, [3000.]);
        assert!(out.sounds.is_empty());
    }
}
