//! Prefixes on the exported replay clock. The caller adds the slot offset once.
use super::{
    Analysis, Frame, Judgement, ReplayRenderer, SoundPlan, ViewerTiming,
    judgments::{self, LAZER, Part, Review},
};
use osu_replay::{Beatmap, Replay};
use std::sync::Arc;

impl ReplayRenderer {
    /// Build the sound plan, analysis and HUD from the same judgment pass.
    pub fn playback_hud(&self, replay: &Replay) -> Option<(Analysis, SoundPlan, LiveHud)> {
        let review = judgments::review_replay(&self.map, replay)?;
        let hud = LiveHud::new(&self.map, &review, &replay.frames, replay.version, false);
        let (analysis, plan) = Analysis::parts(review, None);
        Some((analysis, plan, hud))
    }

    /// Auto has no recorded score or unstable rate.
    pub fn analyze_auto_hud(&self, frames: &[Frame]) -> Option<(Analysis, LiveHud)> {
        let review = judgments::review(&self.map, frames, 0, true)?;
        let hud = LiveHud::new(&self.map, &review, frames, 0, true);
        Some((Analysis::project(review, None), hud))
    }
}

/// Cheap to share between the loader, viewer and linked windows.
#[derive(Clone, Default)]
pub struct LiveHud(Arc<History>);

#[derive(Default)]
struct History {
    health: Option<osu_replay::HealthCurve>,
    last: f64,
    results: Vec<Option<HitResult>>,
    timings: Vec<ViewerTiming>,
    events: Vec<Prefix>,
    inputs: Vec<Input>,
    first: f64,
    lazer: bool,
    has_score: bool,
    catch: bool,
    auto: bool,
    great: f32,
    ok: f32,
}

#[derive(Clone, Copy)]
pub(super) struct HitResult {
    pub(super) time: f64,
    pub(super) grade: u8,
    pub(super) tail: bool,
}

#[derive(Clone, Copy, Default)]
struct Prefix {
    time: f64,
    score: u64,
    combo: u32,
    accuracy: Option<f64>,
    ur: Option<f64>,
    mean: Option<f32>,
    position: Option<f32>,
    grade: u8,
}

#[derive(Clone, Copy, Default)]
struct Input {
    time: f64,
    counts: [u32; 4],
    down: u8,
}

fn buttons(mask: u32, lazer: bool) -> u8 {
    if lazer {
        return u8::from(mask & 5 != 0) | (u8::from(mask & 10 != 0) << 1);
    }
    // Stable sets M1/M2 alongside K1/K2. Preserve physical transfers.
    let keyboard = ((mask >> 2) & 3) as u8;
    keyboard | (((mask as u8 & 3) & !keyboard) << 2)
}

fn input_history(states: impl Iterator<Item = (f64, u8)>) -> Vec<Input> {
    let mut inputs = Vec::new();
    let mut input = Input::default();
    for (time, down) in states {
        if down == input.down {
            continue;
        }
        let rising = down & !input.down;
        for (i, count) in input.counts.iter_mut().enumerate() {
            *count += u32::from(rising & (1 << i) != 0);
        }
        input.time = time;
        input.down = down;
        inputs.push(input);
    }

    inputs
}

const HISTORY: usize = 50;

/// A successful input on the hit error meter.
#[derive(Clone, Copy, Default)]
pub struct Mark {
    /// Normalized horizontal position, from early to late.
    pub position: f32,
    /// Fade envelope including the legacy maximum opacity.
    pub opacity: f32,
    /// 1 for 50, 2 for 100, 3 for 300.
    pub grade: u8,
}

/// Display values for one slot at a single instant.
pub struct HudFrame {
    /// Padded estimate, without the approximation glyph.
    pub score: String,
    /// Whether to display the approximation glyph.
    pub estimated: bool,
    /// Current combo with multiplier sign.
    pub combo: String,
    /// Percentage with two decimal places.
    pub accuracy: String,
    /// Unstable rate without its unit.
    pub ur: String,
    /// Press totals for the visible labels.
    pub keys: [u32; 4],
    /// Held state in label order.
    pub active: [bool; 4],
    /// Physical stable or logical lazer controls.
    pub labels: &'static [&'static str],
    /// Normalized moving average position after the first timed hit.
    pub mean: Option<f32>,
    /// Fraction of meter width occupied by the 300 range.
    pub great: f32,
    /// Fraction of meter width occupied by the 100 range.
    pub ok: f32,
    marks: [Mark; HISTORY],
    len: usize,
}

impl HudFrame {
    /// Oldest first, so the newest mark paints on top.
    pub fn marks(&self) -> &[Mark] {
        &self.marks[..self.len]
    }
}

// JS toFixed rounds exact decimal ties up, while Rust rounds them to even.
// A binary float exactly halfway between hundredths is an odd eighth,
// and halfway between tenths is an odd quarter.
fn round_tie_up(value: f64, denominator: f64) -> f64 {
    if value * denominator % 2. == 1. {
        value.next_up()
    } else {
        value
    }
}

// Match performance.ts scoreInput for standard NM. The denominator includes
// unplayed objects, even if a recording stops partway through a slider.
fn lazer_curve(map: &Beatmap, review: &Review, version: u32) -> Option<Vec<u32>> {
    use judgments::MAX_EVENTS;
    if review.events.is_empty()
        || review.events.len() > MAX_EVENTS
        || map.objects.len() > MAX_EVENTS
    {
        return None;
    }
    let mut maximum = Vec::with_capacity(map.objects.len());
    for o in &map.objects {
        if maximum.len() == MAX_EVENTS {
            return None;
        }
        maximum.push(0u8);
        if o.kind == "slider" && o.end > o.time {
            let parts = (o.spans as usize).checked_mul(o.ticks.len() + 1)?;
            if parts == 0 || parts > MAX_EVENTS - maximum.len() {
                return None;
            }
            maximum.resize(maximum.len() + parts - 1, 1);
            maximum.push(2);
        }
    }
    let events = review
        .events
        .iter()
        .map(|e| {
            let (kind, bonus) = match e.part {
                Part::Object => (0, e.bonus),
                Part::Head => (0, 0),
                Part::Tick => (1, 0),
                Part::End => (2, 0),
                Part::Spin | Part::BonusSpin => return None,
            };
            Some((e.result, kind, e.combo, bonus))
        })
        .collect::<Option<Vec<_>>>()?;

    // ScoreInput exposes only the serialized bridge contract. Keep the
    // conversion off the seek path and avoid a JSON value tree per event.
    #[derive(serde::Serialize)]
    struct CurveInput<'a> {
        mode: u8,
        lazer: bool,
        version: u32,
        mods: u32,
        difficulty: u8,
        notes: usize,
        maximum: &'a [u8],
        events: &'a [(u8, u8, i8, u32)],
    }
    let bytes = serde_json::to_vec(&CurveInput {
        mode: map.mode,
        lazer: true,
        version,
        mods: 0,
        difficulty: map.legacy_stars,
        notes: map.objects.len(),
        maximum: &maximum,
        events: &events,
    })
    .ok()?;
    let input = serde_json::from_slice(&bytes).ok()?;
    osu_replay::score_curve(&input)
        .ok()
        .filter(|curve| curve.len() == review.events.len())
}

/// One NM taiko or mania event on the exported clock. Stable holds have timed
/// heads, ungraded body ticks and a single graded release.
pub(super) struct ModeEvent {
    pub time: f64,
    pub object: usize,
    pub order: usize,
    pub grade: u8,
    pub counts: bool,
    pub combo: i8,
    pub error: Option<f64>,
}

impl LiveHud {
    /// Each non-banana event is one unit of accuracy. Tiny droplets do not
    /// change combo and catch has no error window or unstable rate.
    pub(super) fn catch_events(
        first: f64,
        lazer: bool,
        frames: &[Frame],
        results: impl Iterator<Item = (f64, bool, bool)>,
    ) -> Self {
        let mut combo = 0;
        let mut successes = 0u32;
        let events = results
            .enumerate()
            .map(|(i, (time, hit, small))| {
                if !small {
                    combo = if hit { combo + 1 } else { 0 };
                }
                successes += u32::from(hit);
                Prefix {
                    time,
                    grade: if hit { 3 } else { 0 },
                    combo,
                    accuracy: Some(100. * f64::from(successes) / (i + 1) as f64),
                    ..Prefix::default()
                }
            })
            .collect();
        // A direction belongs to the interval leading into the next sample.
        let inputs = input_history(
            frames
                .iter()
                .enumerate()
                .map(|(i, &(time, x, _, buttons))| {
                    let direction =
                        frames
                            .get(i + 1)
                            .filter(|next| next.0 > time)
                            .map_or(0, |next| {
                                if next.1 < x {
                                    2
                                } else if next.1 > x {
                                    4
                                } else {
                                    0
                                }
                            });
                    (time, direction | u8::from(buttons == 1))
                }),
        );
        Self(Arc::new(History {
            first,
            lazer,
            catch: true,
            events,
            inputs,
            ..History::default()
        }))
    }

    /// Oldest to newest, right aligned in the legacy catch result meter.
    pub fn catch_grades(&self, time: f64) -> impl Iterator<Item = bool> + '_ {
        let end = if self.0.catch {
            self.0.events.partition_point(|e| e.time <= time)
        } else {
            0
        };
        self.0.events[end.saturating_sub(28)..end]
            .iter()
            .map(|e| e.grade != 0)
    }

    pub(super) fn mode_events(
        first: f64,
        taiko: bool,
        lazer: bool,
        windows: [f64; 5],
        results: &[ModeEvent],
    ) -> Self {
        let limit = windows[4];
        let position = |error: f64| (0.5 + error / (2. * limit)).clamp(0., 1.) as f32;
        let mut events = Vec::with_capacity(results.len());
        let mut prefix = Prefix::default();
        let (mut mean, mut variance, mut successes, mut moving) = (0., 0., 0., 0.);
        let (mut points, mut judged) = (0., 0.);
        let maximum = if lazer && !taiko { 305. } else { 300. };
        let good = if taiko { 150. } else { 100. };
        for e in results {
            prefix.time = e.time;
            prefix.grade = e.grade;
            match e.combo {
                1 => prefix.combo += 1,
                -1 => prefix.combo = 0,
                _ => (),
            }
            if e.counts {
                points += [0., 50., good, 300., 200., maximum][usize::from(e.grade)] / maximum;
                judged += 1.;
                prefix.accuracy = Some(points / judged * 100.);
            }
            prefix.position = e.error.filter(|_| e.grade > 0).map(|error| {
                // NM recordings have rate one. A release uses its raw offset,
                // even though the grading window can be wider than the head.
                successes += 1.;
                let delta = error - mean;
                mean += delta / successes;
                variance += delta * (error - mean);
                if successes >= 2. {
                    prefix.ur = Some(10. * (variance / successes).max(0.).sqrt());
                }
                moving = 0.9 * moving + 0.1 * error;
                prefix.mean = Some(position(moving));
                position(error)
            });
            events.push(prefix);
        }
        Self(Arc::new(History {
            first,
            lazer,
            events,
            great: (windows[1] / limit) as f32,
            ok: (windows[3] / limit) as f32,
            ..History::default()
        }))
    }

    pub(super) fn combo_at(&self, time: f64) -> u32 {
        let n = self.0.events.partition_point(|e| e.time <= time);
        self.0.events[..n].last().map_or(0, |e| e.combo)
    }

    pub(super) fn results(&self) -> &[Option<HitResult>] {
        &self.0.results
    }
    pub(super) fn timings(&self) -> &[ViewerTiming] {
        &self.0.timings
    }
    /// Tauri and native standard use the same health model. Recorded life
    /// remains a fallback for modes without a complete judgement stream.
    pub fn health(&self, time: f64) -> Option<f32> {
        if self.0.auto {
            return Some(1.);
        }
        Some(self.0.health.as_ref()?.at(time.min(self.0.last)) as f32)
    }

    fn standard_health(
        map: &Beatmap,
        review: &Review,
        legacy: bool,
    ) -> Option<osu_replay::HealthCurve> {
        use osu_replay::HealthKind as Kind;
        let mut events = Vec::with_capacity(review.events.len());
        for e in &review.events {
            let kind = match e.part {
                Part::Spin => Kind::Spin,
                Part::BonusSpin => Kind::Bonus,
                _ if e.counts => Kind::Note,
                Part::End => Kind::Tail,
                Part::Tick if e.bonus != 30 => Kind::Tick,
                Part::Tick | Part::Head => Kind::Edge,
                Part::Object => Kind::Note,
            };
            let mut flags = 0;
            if matches!(e.part, Part::Object | Part::Head | Part::End) {
                let o = map.objects.get(e.index)?;
                if e.part != Part::End && (e.index == 0 || o.combo) {
                    flags |= 1;
                }
                if (e.part == Part::End || o.kind != "slider")
                    && map.objects.get(e.index + 1).is_none_or(|n| n.combo)
                {
                    flags |= 2;
                }
            }
            events.push((e.time, kind, e.result, flags));
        }
        let input = osu_replay::HealthInput::standard(map, legacy, events)?;
        osu_replay::health_curve(&input).ok()
    }

    fn new(map: &Beatmap, review: &Review, frames: &[Frame], version: u32, auto: bool) -> Self {
        let lazer = version >= LAZER;
        let curve = if lazer && !auto {
            lazer_curve(map, review, version)
        } else {
            None
        };
        let [great, ok, limit] = review.windows;
        let position = |error: f64| (0.5 + error / (2. * limit)).clamp(0., 1.) as f32;
        let mut events = Vec::with_capacity(review.events.len());
        let mut prefix = Prefix::default();
        let (mut value, mut judged, mut mean) = (0., 0u32, 0.);
        // The existing review accepts standard NM only. legacy_stars includes drain breaks.
        let multiplier = u64::from(map.legacy_stars);
        for e in &review.events {
            prefix.time = e.time;
            prefix.grade = e.result;
            prefix.ur = e.ur;
            let previous = prefix.combo;
            match e.combo {
                -1 => prefix.combo = 0,
                1 => prefix.combo += 1,
                _ => {}
            }
            if let Some(scores) = &curve {
                prefix.score = u64::from(scores[events.len()]);
            } else if !lazer {
                prefix.score += match e.part {
                    Part::Spin => 100,
                    Part::BonusSpin => 1100,
                    _ => u64::from(e.bonus),
                };
            }
            if e.counts {
                let base = match e.result {
                    3 => 300u64,
                    2 => 100,
                    1 => 50,
                    _ => 0,
                };
                if !lazer {
                    let combo = if e.part == Part::End {
                        prefix.combo
                    } else {
                        previous
                    };
                    prefix.score +=
                        base + u64::from(combo.saturating_sub(1)) * (base / 25) * multiplier;
                }
                value += base as f64 / 300.;
                judged += 1;
                prefix.accuracy = Some(value / f64::from(judged) * 100.);
            }
            prefix.position = e.error.filter(|_| e.result > 0).map(|error| {
                mean = 0.9 * mean + 0.1 * error;
                prefix.mean = Some(position(mean));
                position(error)
            });
            events.push(prefix);
        }

        let inputs = input_history(
            frames
                .iter()
                .map(|&(time, _, _, mask)| (time, buttons(mask, lazer))),
        );
        Self(Arc::new(History {
            catch: false,
            health: if auto {
                None
            } else {
                Self::standard_health(map, review, !lazer)
            },
            last: frames.last().map_or(0., |f| f.0),
            // Standard NM only. Stable grades a slider at the tail, lazer at
            // the head. A head burst during the slider uses its own clock.
            results: map
                .objects
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let tail = !lazer && o.kind == "slider";
                    let source = if tail { &review.tails } else { &review.heads };
                    let e = source.get(i)?.as_ref()?;
                    Some(HitResult {
                        time: e.time,
                        grade: e.result,
                        tail,
                    })
                })
                .collect(),
            timings: review
                .heads
                .iter()
                .map(|h| ViewerTiming {
                    head: h.as_ref().map(|e| Judgement {
                        time: e.time,
                        hit: e.result > 0,
                    }),
                    tail: None,
                })
                .collect(),

            events,
            inputs,
            first: map.objects.first().map_or(0., |o| o.time),
            lazer,
            has_score: !auto && (!lazer || curve.is_some()),
            auto,
            great: (great / limit) as f32,
            ok: (ok / limit) as f32,
        }))
    }

    /// Event and key transition counts through this instant, including ties.
    pub fn index(&self, time: f64) -> (usize, usize, bool) {
        (
            self.0.events.partition_point(|e| e.time <= time),
            self.0.inputs.partition_point(|e| e.time <= time),
            time < self.0.first,
        )
    }

    /// Seek independently in either direction. Only the last 50 outcomes can paint.
    pub fn frame(&self, time: f64) -> HudFrame {
        let h = &self.0;
        let (end, keys, _) = self.index(time);
        let current = h.events[..end].last().copied().unwrap_or_default();
        let input = h.inputs[..keys].last().copied().unwrap_or_default();
        let mut frame = HudFrame {
            score: if h.auto || (!h.has_score && end > 0) {
                "—".into()
            } else if h.lazer {
                format!("{:06}", current.score)
            } else {
                format!("{:08}", current.score)
            },
            estimated: h.has_score && end > 0,
            combo: format!("{}×", current.combo),
            accuracy: match current.accuracy {
                Some(acc) => format!("{:.2}%", round_tie_up(acc, 8.)),
                None if current.combo > 0 || time < h.first => "100.00%".into(),
                None => "—".into(),
            },
            ur: current
                .ur
                .map_or_else(|| "—".into(), |ur| format!("{:.1}", round_tie_up(ur, 4.))),
            keys: input.counts,
            active: std::array::from_fn(|i| input.down & (1 << i) != 0),
            labels: if h.catch {
                &["Dash", "Left", "Right"]
            } else if h.lazer {
                &["Left", "Right"]
            } else {
                &["K1", "K2", "M1", "M2"]
            },
            mean: current.mean,
            great: h.great,
            ok: h.ok,
            marks: [Mark::default(); HISTORY],
            len: 0,
        };
        for mark in self.marks_through(end, time) {
            frame.marks[frame.len] = mark;
            frame.len += 1;
        }
        frame
    }

    /// Sample only fading hit-error marks when the score and key layout can
    /// be reused. Draw order and expiry match [Self::frame] across seeks.
    pub fn marks_at(&self, time: f64) -> impl Iterator<Item = Mark> + '_ {
        let end = self.0.events.partition_point(|e| e.time <= time);
        self.marks_through(end, time)
    }

    fn marks_through(&self, end: usize, time: f64) -> impl Iterator<Item = Mark> + '_ {
        self.0.events[end.saturating_sub(HISTORY)..end]
            .iter()
            .filter_map(move |e| {
                let position = e.position?;
                let age = time - e.time;
                if age > 5100. {
                    return None;
                }
                let fade = (age / 100.).min(1.) * (1. - ((age - 100.) / 5000.).max(0.));
                Some(Mark {
                    position,
                    opacity: (0.65 * fade) as f32,
                    grade: e.grade,
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(objects: &str) -> Beatmap {
        let data = format!(
            "osu file format v14\n[General]\nMode:0\n[Difficulty]\nCircleSize:5\nOverallDifficulty:5\nSliderMultiplier:1\nSliderTickRate:2\n[TimingPoints]\n0,500,4,2,1,50,1,0\n[HitObjects]\n{objects}\n"
        );
        osu_replay::beatmap(data.as_bytes()).expect("synthetic chart")
    }

    #[test]
    fn fixed_decimal_ties_match_the_release() {
        assert_eq!(format!("{:.2}", round_tie_up(78.125, 8.)), "78.13");
        assert_eq!(format!("{:.1}", round_tie_up(200.25, 4.)), "200.3");
    }

    #[test]
    fn recorded_clock_drives_marks_ur_and_backward_seeks() {
        let map = chart("128,128,1000,1,0\n300,128,1500,1,0");
        let frames = [
            (0., 0., 0., 0),
            (1031., 128., 128., 5),
            (1449., 300., 128., 10),
            (1550., 300., 128., 0),
        ];
        let review = judgments::review(&map, &frames, 20240101, false).expect("review");
        let hud = LiveHud::new(&map, &review, &frames, 20240101, false);
        let early_hp = hud.health(1020.).expect("standard health");
        assert!((0.0..=1.0).contains(&early_hp));
        assert_eq!(hud.health(1550.), hud.health(9000.));
        assert_eq!(hud.health(1020.), Some(early_hp));
        let now = hud.frame(1549.);
        assert_eq!(now.score, "00000400");
        assert!(now.estimated);
        assert_eq!(now.combo, "2×");
        assert_eq!(now.accuracy, "66.67%");
        assert_eq!(now.ur, "410.0");
        assert_eq!(now.marks().len(), 2);
        assert_eq!(now.marks()[1].grade, 2);
        assert_eq!(now.marks()[1].opacity, 0.65);
        assert!(now.marks()[1].position < 0.5);
        assert!(now.mean.is_some_and(|x| x < 0.5));
        assert!(hud.frame(6550.).marks().is_empty());
        assert_eq!(hud.frame(1448.).ur, "—");
        assert_eq!(hud.frame(1001.).accuracy, "—");
        assert_eq!(hud.frame(999.).accuracy, "100.00%");
        assert_eq!(hud.frame(999.).score, "00000000");
        assert_eq!(hud.frame(1449.).keys, [1, 1, 0, 0]);
        assert_eq!(hud.index(1449.), hud.index(1549.));
        assert_eq!(hud.marks_at(1449.).last().expect("new mark").opacity, 0.);
        assert_eq!(hud.marks_at(1549.).last().expect("peak").opacity, 0.65);
        assert_eq!(hud.marks_at(6550.).count(), 0);
        assert_eq!(hud.marks_at(1499.).last().expect("seek").opacity, 0.325);
    }

    #[test]
    fn checkpoint_scores_before_tail_grade() {
        let mut map = chart("100,128,1000,2,4,L|200:128,2,100");
        map.legacy_stars = 4;
        let frames = [
            (0., 0., 0., 0),
            (1012., 100., 128., 5),
            (1250., 150., 128., 5),
            (1500., 200., 128., 5),
            (1750., 150., 128., 5),
            (1964., 107., 128., 5),
            (2000., 100., 128., 0),
        ];
        let review = judgments::review(&map, &frames, 20240101, false).expect("slider");
        let hud = LiveHud::new(&map, &review, &frames, 20240101, false);
        let grade = hud.results()[0].expect("slider grade");
        assert!(grade.tail);
        assert_eq!(grade.time, 2000.);
        assert_eq!(grade.grade, 3);
        assert_eq!(hud.frame(1963.).score, "00000080");
        assert_eq!(hud.frame(1964.).score, "00000110");
        assert_eq!(hud.frame(1964.).combo, "5×");
        assert_eq!(hud.frame(2000.).score, "00000602");
        assert_eq!(hud.frame(2000.).accuracy, "100.00%");
    }

    #[test]
    fn lazer_score_uses_the_full_chart_even_after_a_cut_or_backward_seek() {
        let map = chart("128,128,1000,1,0\n300,128,1500,1,0");
        let frames = [
            (0., 0., 0., 0),
            (1000., 128., 128., 5),
            (1500., 300., 128., 10),
        ];
        for recording in [&frames[..2], &frames[..]] {
            let review = judgments::review(&map, recording, LAZER, false).expect("review");
            let hud = LiveHud::new(&map, &review, recording, LAZER, false);
            let last = hud.frame(1500.);
            assert_eq!(
                last.score,
                if recording.len() == 2 {
                    "457107"
                } else {
                    "1000000"
                }
            );
            let first = hud.frame(1000.);
            assert_eq!(first.score, "457107");
            assert!(first.estimated);
            assert_eq!(first.accuracy, "100.00%");
            assert_eq!(first.combo, "1×");
            assert_eq!(hud.frame(999.).score, "000000");
            assert!(!hud.frame(999.).estimated);
        }
    }

    #[test]
    fn lazer_slider_has_one_grade_and_no_legacy_edge_bonus() {
        let map = chart("100,128,1000,2,0,L|200:128,1,100");
        let frames = [
            (0., 0., 0., 0),
            (1000., 100., 128., 5),
            (1250., 150., 128., 5),
            (1500., 200., 128., 5),
        ];
        let review = judgments::review(&map, &frames, LAZER, false).expect("review");
        let hud = LiveHud::new(&map, &review, &frames, LAZER, false);
        let last = hud.frame(1464.);
        assert_eq!(last.score, "1000000");
        assert_eq!(last.combo, "3×");
        assert_eq!(last.accuracy, "100.00%");
        assert_eq!(hud.frame(1463.).combo, "2×");
    }

    #[test]
    fn unsupported_lazer_maximum_keeps_live_grades_without_a_score() {
        let mut map = chart("128,128,1000,1,0\n100,128,2000,2,0,L|200:128,1,100");
        let frames = [(0., 0., 0., 0), (1000., 128., 128., 5)];
        map.objects[1].ticks.resize(judgments::MAX_EVENTS, 0.5);
        let review = judgments::review(&map, &frames, LAZER, false).expect("review");
        let hud = LiveHud::new(&map, &review, &frames, LAZER, false);
        let first = hud.frame(1000.);
        assert_eq!(first.score, "—");
        assert!(!first.estimated);
        assert_eq!(first.accuracy, "100.00%");
        assert_eq!(first.combo, "1×");
    }

    #[test]
    fn physical_transfers_and_ties_are_distinct_only_on_stable() {
        let map = chart("128,128,1000,1,0");
        let frames = [
            (0., 0., 0., 0),
            (1000., 128., 128., 5),
            (1001., 128., 128., 1),
            (1001., 128., 128., 5),
            (1002., 128., 128., 0),
        ];
        for lazer in [false, true] {
            let version = if lazer { LAZER } else { 20240101 };
            let review = judgments::review(&map, &frames, version, false).expect("review");
            let hud = LiveHud::new(&map, &review, &frames, version, false);
            let f = hud.frame(1001.);
            assert_eq!(f.active, [true, false, false, false]);
            assert_eq!(f.keys, if lazer { [1, 0, 0, 0] } else { [2, 0, 1, 0] });
            assert_eq!(hud.frame(1002.).active, [false; 4]);
            assert!(f.estimated);
            assert_eq!(f.score, if lazer { "1000000" } else { "00000300" });
        }
    }

    #[test]
    fn spin_points_do_not_change_accuracy_or_combo_and_marks_are_bounded() {
        let map = chart("128,128,1000,1,0");
        let frames = [(0., 0., 0., 0), (1000., 128., 128., 5)];
        let mut review = judgments::review(&map, &frames, 20240101, false).expect("review");
        let hit = review.events[0];
        review.events.resize(55, hit);
        for part in [Part::Spin, Part::BonusSpin] {
            let mut rotation = hit;
            rotation.time = 1100.;
            rotation.part = part;
            rotation.error = None;
            rotation.counts = false;
            rotation.combo = 0;
            review.events.push(rotation);
        }
        let hud = LiveHud::new(&map, &review, &frames, 20240101, false);
        let before = hud.frame(1099.);
        let after = hud.frame(1100.);
        assert_eq!(before.marks().len(), 50);
        assert_eq!(after.marks().len(), 48);
        assert_eq!(before.accuracy, after.accuracy);
        assert_eq!(before.combo, after.combo);
        assert_eq!(
            after.score.parse::<u64>().expect("score")
                - before.score.parse::<u64>().expect("score"),
            1200
        );
    }
}
