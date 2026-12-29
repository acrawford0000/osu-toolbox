//! Reconstruct visual events once per native NM recording. This never feeds
//! score computation. The web host supplies its own detailed result stream.
use super::{Beatmap, Frame};
use crate::{Judgement, ReplayRenderer, ViewerTiming, live_hud::LiveHud};

#[derive(Default)]
pub(super) struct Track {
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
        let Some(track) = self.modes.recordings.get_mut(slot) else {
            return;
        };
        *track = Track::default();
        if frames.is_empty() || frames.len() > 500_000 || !matches!(self.map.mode, 0 | 1 | 3) {
            return;
        }
        if self.map.mode == 0 {
            if let Some(a) = hud {
                track.timings.extend_from_slice(a.timings());
            }
            return;
        }
        track
            .timings
            .resize(self.map.objects.len(), ViewerTiming::default());
        if self.map.mode == 1 {
            track.taiko(&self.map, frames)
        } else {
            track.mania(&self.map, frames, lazer)
        }
        track.grades.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    /// Select a recording after setting this view's rendering options.
    pub fn select_recording(&mut self, slot: usize) {
        self.options.recording = slot.min(3);
    }
}

impl Track {
    fn taiko(&mut self, map: &Beatmap, frames: &[Frame]) {
        let od = map.od.clamp(0., 10.);
        let great = (50. - 3. * od).floor() - 0.5;
        let ok = (if od <= 5. {
            120. - 8. * od
        } else {
            110. - 6. * od
        })
        .floor()
            - 0.5;
        let outer = (if od <= 5. {
            135. - 8. * od
        } else {
            120. - 5. * od
        })
        .floor();
        let mut previous = 0;
        let mut edges = frames
            .iter()
            .filter_map(|&(time, _, _, keys)| {
                let pressed = keys & !previous & 15;
                previous = keys;
                (pressed != 0).then_some((time, pressed))
            })
            .peekable();
        for (index, o) in map.objects.iter().enumerate() {
            if o.kind != "circle" || o.time + ok < frames[0].0 {
                continue;
            }
            while edges.peek().is_some_and(|e| e.0 < o.time - outer) {
                edges.next();
            }
            let (time, result) = if let Some((t, pressed)) = edges.next_if(|e| e.0 <= o.time + ok) {
                while edges.next_if(|e| e.0 == t).is_some() {}
                let correct = if o.sound & 10 != 0 { 10 } else { 5 };
                let error = (t - o.time).abs();
                (
                    t,
                    if pressed & correct == 0 || error > ok {
                        0
                    } else if error <= great {
                        3
                    } else {
                        2
                    },
                )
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
    }

    fn mania(&mut self, map: &Beatmap, frames: &[Frame], lazer: bool) {
        let columns = (map.cs.round_ties_even() as usize).clamp(1, 18);
        let od = map.od.clamp(0., 10.);
        let perfect = if lazer {
            (19.4 + (od - 5.) / 5. * if od <= 5. { -3. } else { -5.5 }).floor()
        } else {
            16.
        };
        let windows = [
            perfect,
            (64. - 3. * od).floor(),
            (97. - 3. * od).floor(),
            (127. - 3. * od).floor(),
            (151. - 3. * od).floor(),
        ];
        let grade = |error: f64| {
            windows
                .iter()
                .zip([5, 3, 4, 2, 1])
                .find(|(w, _)| error.abs() <= **w + 0.5)
                .map_or(0, |v| v.1)
        };
        let bound = (188. - 3. * od).floor() + 0.5;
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
            for &(time, mask, _, _) in frames {
                let down = mask as u32 & (1 << lane) != 0;
                if down != state {
                    edges.push(time);
                    state = down;
                }
            }
            let edge = |i: usize| edges.get(i).copied().unwrap_or(f64::INFINITY);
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
                let deadline = o.time + if lazer { windows[4] + 0.5 } else { windows[3] };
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
                let result = if accepted { grade(at - o.time) } else { 0 };
                self.timings[index].head = Some(Judgement {
                    time: at,
                    hit: result > 0,
                });
                let hold = o.end > o.time;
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
                let expiry = o.end
                    + if lazer {
                        1.5 * (windows[4] + 0.5)
                    } else {
                        windows[3]
                    };
                let tail_start = o.end - windows[4];
                let head_close = o.time + windows[4];
                let mut tail = expiry;
                let mut value = 0;
                let mut dropped = false;
                let mut close = if lazer {
                    next.min(o.end + windows[4] + 0.5)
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
                    if lazer
                        && (!accepted || key != first_press)
                        && o.end < next
                        && press >= next - bound
                        && grade(press - next) > 0
                    {
                        tail = press;
                        break;
                    }
                    let up = edge(key + 1);
                    key += 2;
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
                        if lazer {
                            value = grade(delta / 1.5);
                            if value > 0 && (dropped || result == 0) {
                                value = 1;
                            }
                        } else {
                            let start = if press - o.time < -windows[4] - 0.5 {
                                o.end - o.time - 1.
                            } else {
                                (press - o.time).abs()
                            };
                            value = [
                                (5, perfect * 1.2),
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
                    self.grades.push((tail, index, value));
                    if !lazer {
                        unlocked = o.time;
                    }
                }
            }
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
