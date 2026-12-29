//! Reconstruct visual events once per native NM recording. This never feeds
//! score computation. The web host supplies its own detailed result stream.
use super::{Beatmap, Frame};
use crate::live_hud::ModeEvent;
use crate::{Judgement, ReplayRenderer, ViewerTiming, live_hud::LiveHud};

#[derive(Default)]
pub(super) struct Track {
    pub(super) mode_hud: Option<LiveHud>,
    pub(super) contacts: Vec<bool>,
    pub(super) lazer: bool,
    pub(super) standard: Option<LiveHud>,
    pub(super) timings: Vec<ViewerTiming>,
    pub(super) grades: Vec<(f64, usize, u8)>,
}

impl ReplayRenderer {
    /// Install the input for a native comparison slot (0..4). Empty input
    /// clears the slot, including when a player is changed back to Auto.
    pub fn set_recorded_input(
        &mut self,
        slot: usize,
        frames: &[Frame],
        lazer: bool,
        hud: Option<&LiveHud>,
    ) {
        self.set_timed_input(slot, frames, lazer, hud, &[], false);
    }

    /// As for [Self::set_recorded_input], with the decoder's optional per-frame
    /// estimates in microseconds. Keep the exported clock for playback and UR.
    pub fn set_replay_input(
        &mut self,
        slot: usize,
        replay: &osu_replay::Replay,
        hud: Option<&LiveHud>,
    ) {
        let offsets = if replay.mode == 2 {
            &replay.catch_offsets
        } else {
            &replay.input_offsets
        };
        // Modern mods without a legacy bit still change judgement rules.
        let modern_mods = replay
            .lazer
            .as_ref()
            .and_then(|data| data["mods"].as_array())
            .is_some_and(|mods| !mods.is_empty());
        if self.map.mode != replay.mode || replay.mods != 0 || replay.rate != 1. || modern_mods {
            self.set_recorded_input(slot, &[], false, None);
            return;
        }
        self.set_timed_input(
            slot,
            &replay.frames,
            replay.version >= crate::judgments::LAZER,
            hud,
            offsets.as_deref().unwrap_or_default(),
            crate::judgments::fractional_windows(replay),
        );
    }

    pub(super) fn set_timed_input(
        &mut self,
        slot: usize,
        frames: &[Frame],
        lazer: bool,
        hud: Option<&LiveHud>,
        offsets: &[i16],
        fractional: bool,
    ) {
        let Some(track) = self.modes.recordings.get_mut(slot) else {
            return;
        };
        *track = Track::default();
        if frames.is_empty() || frames.len() > 500_000 || self.map.mode > 3 {
            return;
        }
        let offsets = if lazer && offsets.len() == frames.len() {
            offsets
        } else {
            &[]
        };
        track.lazer = lazer;
        if self.map.mode == 2 {
            track.catch_input(&self.map, &self.modes.drops, frames, offsets);
            return;
        }
        if self.map.mode == 0 {
            track.standard = hud.cloned();
            return;
        }
        track
            .timings
            .resize(self.map.objects.len(), ViewerTiming::default());
        if self.map.mode == 1 {
            track.taiko(&self.map, frames, lazer, offsets, fractional)
        } else {
            track.mania(&self.map, frames, lazer, offsets, fractional)
        }
        track.grades.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    /// Share the recorded non-standard judgements with the visible counters.
    pub fn mode_hud(&self, slot: usize) -> Option<LiveHud> {
        self.modes.recordings.get(slot)?.mode_hud.clone()
    }

    /// Select a recording after setting this view's rendering options.
    pub fn select_recording(&mut self, slot: usize) {
        self.options.recording = slot.min(3);
    }
}

fn offset_at(offsets: &[i16], index: usize) -> f64 {
    offsets
        .get(index)
        .filter(|v| v.unsigned_abs() < 500)
        .map_or(0., |&us| f64::from(us) / 1000.)
}

impl Track {
    fn taiko(
        &mut self,
        map: &Beatmap,
        frames: &[Frame],
        lazer: bool,
        offsets: &[i16],
        fractional: bool,
    ) {
        let od = map.od.clamp(0., 10.);
        let window = |v: f64| if fractional { v } else { v.floor() - 0.5 };
        let great = window(50. - 3. * od);
        let ok = window(if od <= 5. {
            120. - 8. * od
        } else {
            110. - 6. * od
        });
        let miss = if od <= 5. {
            135. - 8. * od
        } else {
            120. - 5. * od
        };
        let outer = if lazer { window(miss) } else { miss.floor() };
        let mut previous = 0;
        let mut edges = frames
            .iter()
            .enumerate()
            .filter_map(|(i, &(time, _, _, keys))| {
                let pressed = keys & !previous & 15;
                previous = keys;
                (pressed != 0).then_some((time, pressed, i))
            })
            .collect::<Vec<_>>();
        let mut edges = edges.as_mut_slice();
        let mut budget = frames.len() * 8;
        for (index, o) in map.objects.iter().enumerate() {
            if o.kind != "circle" || o.time + ok < frames[0].0 {
                continue;
            }
            while edges
                .first()
                .is_some_and(|e| e.0 < o.time - outer || e.1 == 0)
            {
                edges = &mut edges[1..];
            }
            let (time, result) =
                if let Some(&(t, pressed, index)) = edges.first().filter(|e| e.0 <= o.time + ok) {
                    let correct = if o.sound & 10 != 0 { 10 } else { 5 };
                    let hand = pressed & correct;
                    let error = (t - o.time + offset_at(offsets, index)).abs();
                    let grade = if hand == 0 || error > ok {
                        0
                    } else if error <= great {
                        3
                    } else {
                        2
                    };
                    // A strong hit consumes the matching partner, never an
                    // unrelated simultaneous button. Stable checks the next
                    // press only. Modern hits survive until the first release.
                    if grade > 0 && o.sound & 4 != 0 && hand != correct {
                        let mut cursor = index + 1;
                        for (n, (at, buttons, next)) in edges[1..].iter_mut().enumerate() {
                            if *at - t > 30. || (!lazer && (*at - t >= 30. || n != 0)) {
                                break;
                            }
                            let work = if lazer { *next + 1 - cursor } else { 1 };
                            if work > budget {
                                *self = Self::default();
                                return;
                            }
                            budget -= work;
                            if lazer && frames[cursor..=*next].iter().any(|f| f.3 & hand == 0) {
                                break;
                            }
                            cursor = *next + 1;
                            let partner = hand ^ correct;
                            if *buttons & partner != 0 {
                                *buttons &= !partner;
                                break;
                            }
                        }
                    }
                    while edges.first().is_some_and(|e| e.0 == t) {
                        edges = &mut edges[1..];
                    }
                    (t, grade)
                } else {
                    (o.time + ok, 0)
                };
            if frames.last().is_some_and(|f| time <= f.0) {
                self.timings[index].head = Some(Judgement {
                    time,
                    hit: result > 0,
                });
                self.grades.push((time, index, result));
            }
        }
        if self.grades.len() <= crate::judgments::MAX_EVENTS {
            self.grades.sort_by(|a, b| a.0.total_cmp(&b.0));
            let events = self
                .grades
                .iter()
                .map(|&(time, index, grade)| ModeEvent {
                    time,
                    object: index,
                    order: usize::MAX,
                    grade,
                    counts: true,
                    combo: if grade == 0 { -1 } else { 1 },
                    error: (grade > 0).then_some(time - map.objects[index].time),
                })
                .collect::<Vec<_>>();
            self.mode_hud = Some(LiveHud::mode_events(
                map.objects.first().map_or(0., |o| o.time),
                true,
                lazer,
                [0., great, 0., ok, ok],
                &events,
            ));
        }
    }

    fn mania(
        &mut self,
        map: &Beatmap,
        frames: &[Frame],
        lazer: bool,
        offsets: &[i16],
        fractional: bool,
    ) {
        let mut events = Vec::new();
        let mut body_work = 0usize;
        const LIMIT: usize = crate::judgments::MAX_EVENTS;
        let mut bounded = true;
        let mut push = |e| {
            if events.len() < LIMIT {
                events.push(e);
            } else {
                bounded = false;
            }
        };
        let columns = (map.cs.round_ties_even() as usize).clamp(1, 18);
        let od = map.od.clamp(0., 10.);
        let perfect = if lazer {
            19.4 + (od - 5.) / 5. * if od <= 5. { -3. } else { 13.9 - 19.4 }
        } else {
            16.
        };
        let window = |v: f64| if fractional { v } else { v.floor() + 0.5 };
        let limits = [
            perfect,
            64. - 3. * od,
            97. - 3. * od,
            127. - 3. * od,
            151. - 3. * od,
        ]
        .map(window);
        let windows = limits.map(f64::floor);
        let grade = |error: f64| {
            limits
                .iter()
                .zip([5, 3, 4, 2, 1])
                .find(|(w, _)| error.abs() <= **w)
                .map_or(0, |v| v.1)
        };
        let bound = window(188. - 3. * od);
        let Some(last) = frames.last().map(|f| f.0) else {
            return;
        };
        let update = |at: f64| {
            frames
                .get(frames.partition_point(|f| f.0 < at))
                .map_or(f64::INFINITY, |f| f.0)
        };
        let mut notes = vec![Vec::new(); columns];
        for (index, o) in map.objects.iter().enumerate() {
            notes[((o.x * columns as f64 / 512.) as usize).min(columns - 1)].push(index);
        }
        // Scan one column at a time to bound temporary memory to one edge per frame.
        let mut edges = Vec::new();
        for (lane, indices) in notes.iter().enumerate() {
            edges.clear();
            let mut state = false;
            for (frame, &(_, mask, _, _)) in frames.iter().enumerate() {
                let down = mask as u32 & (1 << lane) != 0;
                if down != state {
                    edges.push(frame);
                    state = down;
                }
            }
            let edge = |i: usize| edges.get(i).map_or(f64::INFINITY, |&f| frames[f].0);
            let offset = |i: usize| edges.get(i).map_or(0., |&n| offset_at(offsets, n));
            let order = |i: usize| {
                if lazer {
                    edges.get(i).map_or(usize::MAX, |f| {
                        f * 2 * columns + (1 - i % 2) * columns + lane
                    })
                } else {
                    usize::MAX
                }
            };
            let mut key = 0;
            let mut unlocked = f64::NEG_INFINITY;
            for (n, &index) in indices.iter().enumerate() {
                let o = &map.objects[index];
                let next = indices
                    .get(n + 1)
                    .map_or(f64::INFINITY, |&j| map.objects[j].time);
                let earliest = unlocked.max(o.time - bound);
                while edge(key) < earliest {
                    key += 2;
                }
                let down = edge(key);
                let deadline = o.time + if lazer { limits[4] } else { windows[3] };
                if deadline < frames[0].0 {
                    continue;
                }
                let accepted = if lazer {
                    down <= deadline && down < next
                } else {
                    down < deadline
                };
                let at = if accepted {
                    down
                } else if lazer {
                    deadline.min(down)
                } else {
                    update(deadline)
                };
                if at > last {
                    continue;
                }
                let result = if accepted {
                    grade(at - o.time + offset(key))
                } else {
                    0
                };
                self.timings[index].head = Some(Judgement {
                    time: at,
                    hit: result > 0,
                });
                let hold = o.end > o.time;
                push(ModeEvent {
                    time: at,
                    object: index,
                    order: if accepted { order(key) } else { usize::MAX },
                    grade: result,
                    counts: !hold || lazer,
                    combo: if result == 0 {
                        -1
                    } else {
                        i8::from(!hold || lazer)
                    },
                    error: accepted.then_some(at - o.time),
                });
                if !hold || lazer {
                    self.grades.push((at, index, result));
                }
                if !hold {
                    if accepted {
                        key += 2;
                        if !lazer {
                            unlocked = o.time;
                        }
                    }
                    continue;
                }
                let expiry = o.end + if lazer { 1.5 * limits[4] } else { windows[3] };
                let tail_start = o.end - windows[4];
                let head_close = o.time + windows[4];
                let mut tail = expiry;
                let mut value = 0;
                let mut dropped = false;
                let mut release_error = None;
                let mut release_order = usize::MAX;
                let mut close = if lazer {
                    next.min(o.end + limits[4])
                } else {
                    expiry
                };
                if !lazer
                    && down > head_close
                    && head_close >= tail_start
                    && update(head_close) < down
                {
                    tail = update(head_close);
                    close = f64::NEG_INFINITY;
                }
                let first_press = key;
                while edge(key) < close {
                    let press = edge(key);
                    // A lazer regrip in the next note's window belongs to
                    // that head. Preserve its edge when it also ends a hold.
                    let shared = lazer
                        && (!accepted || key != first_press)
                        && o.end < next
                        && press >= next - bound;
                    if shared && grade(press - next + offset(key)) > 0 {
                        tail = press;
                        break;
                    }
                    let up_edge = key + 1;
                    let up = edge(up_edge);
                    // Stable awards an ungraded tick on the first recorded
                    // update at each 100 ms threshold. Regrips restart it.
                    if !lazer && body_work < 4_000_000 {
                        let mut tick = press + 100.;
                        for &(time, ..) in &frames[frames.partition_point(|f| f.0 <= press)..] {
                            if time >= up || time > o.end {
                                break;
                            }
                            body_work += 1;
                            if body_work >= 4_000_000 {
                                break;
                            }
                            if time >= tick {
                                push(ModeEvent {
                                    time,
                                    object: index,
                                    order: usize::MAX,
                                    grade: 3,
                                    counts: false,
                                    combo: 1,
                                    error: None,
                                });
                                tick += 100.;
                            }
                        }
                    }
                    if !shared {
                        key += 2;
                    }
                    // An uninterrupted stable hold closes on an actual recorded
                    // update through the 50 window, even if no up edge exists.
                    let release = if up >= expiry && !lazer {
                        tail = update(o.end + windows[4]);
                        tail
                    } else {
                        up
                    };
                    let delta = release - o.end;
                    if delta < -if lazer { 1.5 * bound } else { windows[4] } {
                        if !dropped && (result > 0 || lazer) {
                            push(ModeEvent {
                                time: release,
                                object: index,
                                order: order(up_edge),
                                grade: 0,
                                counts: false,
                                combo: -1,
                                error: None,
                            });
                        }
                        if shared {
                            break;
                        }
                        dropped = true;
                        if !lazer
                            && release <= head_close
                            && head_close + 1. >= tail_start
                            && update(tail_start) < edge(key)
                        {
                            tail = update(tail_start);
                            break;
                        }
                        continue;
                    }
                    if release <= last && (!lazer || release < expiry) {
                        tail = release;
                        if up < expiry {
                            release_error = Some(delta);
                            release_order = order(up_edge);
                        }
                        if lazer {
                            value = grade((delta + offset(up_edge)) / 1.5);
                            if value > 0 && (dropped || result == 0) {
                                value = 1;
                            }
                        } else {
                            let start = if up < expiry && press - o.time < -windows[4] - 0.5 {
                                o.end - o.time - 1.
                            } else {
                                (press - o.time).abs()
                            };
                            value = [
                                (5, windows[0] * 1.2),
                                (3, windows[1] * 1.1),
                                (4, windows[2]),
                                (2, windows[3]),
                            ]
                            .into_iter()
                            .find(|(_, limit)| start <= *limit && start + delta.abs() <= 2. * limit)
                            .map_or(1, |v| v.0);
                            if dropped && matches!(value, 3 | 5) {
                                value = 4;
                            }
                        }
                    }
                    break;
                }
                if tail <= last {
                    self.timings[index].tail = Some(Judgement {
                        time: tail,
                        hit: value > 0,
                    });
                    push(ModeEvent {
                        time: tail,
                        object: index,
                        order: release_order,
                        grade: value,
                        counts: true,
                        combo: if value > 0 { 1 } else { -1 },
                        error: release_error,
                    });
                    self.grades.push((tail, index, value));
                    if !lazer {
                        unlocked = o.time;
                    }
                }
            }
        }
        if bounded && body_work < 4_000_000 {
            events.sort_by(|a, b| {
                a.time
                    .total_cmp(&b.time)
                    .then(a.order.cmp(&b.order))
                    .then(a.object.cmp(&b.object))
            });
            // Use the same order for simultaneous notes in separate lanes.
            self.grades.clear();
            self.grades.extend(
                events
                    .iter()
                    .filter(|e| e.counts)
                    .map(|e| (e.time, e.object, e.grade)),
            );
            self.mode_hud = Some(LiveHud::mode_events(
                map.objects.first().map_or(0., |o| o.time),
                false,
                lazer,
                limits,
                &events,
            ));
        }
    }
}

impl super::Scene<'_> {
    pub(super) fn drum_reactions(&mut self, target: f32, y: f32, height: f32) -> Option<()> {
        let events = &self.reactions.grades;
        let end = events.partition_point(|e| e.0 <= self.time);
        let first = events
            .partition_point(|e| e.0 <= self.time - 800.)
            .max(end.saturating_sub(128));
        for &(at, index, result) in &events[first..end] {
            if result > 0 && !self.options.flying_notes {
                continue;
            }
            let age = (self.time - at) as f32;
            let (lift, scale, opacity) = if result == 0 {
                if age >= 100. {
                    continue;
                }
                (0., 1., 1. - age / 100.)
            } else {
                let phase = age / 300.;
                let lift = if phase <= 1. {
                    1. - (1. - phase).powi(2)
                } else {
                    1. - 3. * ((phase - 1.) / 2.).powi(2)
                };
                (
                    lift,
                    0.8 + 0.2 * (1. - phase / 2.).max(0.).powi(2),
                    1. - age / 800.,
                )
            };
            let sound = self.map.objects[index].sound;
            self.drum_note(
                super::drum::Note {
                    x: target,
                    tail: target,
                    r: height * 0.2375 * scale / if sound & 4 != 0 { 0.65 } else { 1. },
                    sound,
                    alpha: (255. * opacity).round() as u8,
                    ..Default::default()
                },
                y - height * lift,
                false,
            )?;
        }
        Some(())
    }
}
