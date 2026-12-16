//! Maximum ScoreV1 for HD + HR + DT + FL. Formula reference: ppy/osu,
//! b11d0d87824f33984587438074f3791ce06b159b, LegacyRulesetExtensions and
//! the three LegacyScoreSimulator classes (MIT, ppy Pty Ltd).
//! Only the combo contribution receives the mod multiplier.
use super::{Map, Object, Rating, point_at};
use rosu_map::section::hit_objects::{SliderEventType, SliderEventsIter};

struct Score {
    combo: i64,
    base: i64,
    scaled: i64,
    difficulty: i64,
}

impl Score {
    fn hit(&mut self) {
        self.base += 300;
        self.scaled += (self.combo - 1).max(0) * 12 * self.difficulty;
        self.combo += 1;
    }

    fn taiko(&mut self, m: &Map, o: &Object) {
        let duration = o.end - o.time;
        let strong = o.sound & 4 != 0;
        let swell = o.kind & 8 != 0;
        let time = if swell { o.end } else { o.time };
        let kiai = point_at(m, time).is_some_and(|p| p.effects & 1 != 0);
        let boost = |raw: i64| if kiai { raw * 6 / 5 } else { raw };
        if o.kind & 2 != 0 {
            let frequency = if m.tick_rate == 3. { 3. } else { 4. };
            let count = (duration.trunc() * frequency / m.beat_at(o.time) + 0.5).ceil() as i64;
            let tick = boost(300);
            self.base += count * if strong { 2 * (tick + tick / 5) } else { tick };
            return;
        }
        let value = boost(300 + 16 * (self.difficulty + 1) * (self.combo.min(100) / 10));
        let factor = if strong || swell { 2 } else { 1 };
        self.base += 300 * factor;
        self.scaled += (value - 300) * factor;
        if swell {
            let required = (duration / 1000. * 7.5).trunc() as f32;
            let count = ((required * 1.65).trunc().max(1.) * 1.5).trunc() as i64;
            self.base += (count + 1) * 300;
        } else {
            self.combo += 1;
        }
    }

    fn spinner(&mut self, duration: f64) {
        let seconds = duration / 1000.;
        let spins = (seconds * 15.9) as i64;
        let threshold = (seconds * 3.) as i64 + 3;
        let bonus = (spins - threshold).max(0) / 2;
        // Bonus ticks replace ordinary ticks only if they fall on the same parity.
        let normal = spins / 2 - if threshold % 2 == 0 { bonus } else { 0 };
        self.base += bonus * 1100 + normal * 100;
        self.hit();
    }
}

fn difficulty(m: &Map) -> i64 {
    let (Some(first), Some(last)) = (m.objects.first(), m.objects.last()) else {
        return 0;
    };
    let breaks = m
        .breaks
        .iter()
        .map(|(s, e)| e.round_ties_even() - s.round_ties_even())
        .sum::<f64>();
    let seconds =
        ((last.time.round_ties_even() - first.time.round_ties_even() - breaks) / 1000.).trunc();
    let density = if seconds == 0. {
        16.
    } else {
        (8. * m.objects.len() as f64 / seconds).clamp(0., 16.)
    };
    ((m.hp + m.od + m.cs + density) * 5. / 38.).round_ties_even() as i64
}

fn subdivisions(gap: f64) -> i64 {
    let mut n = 1;
    while gap > 100. * n as f64 {
        n *= 2;
    }
    n
}

pub(super) fn maximum(m: &Map, rating: &Rating) -> Option<i64> {
    // The object, span, time and nested event bounds in preflight keep each
    // term and the entire accumulated score within a signed 64-bit integer.
    let mut score = Score {
        combo: 0,
        base: 0,
        scaled: 0,
        difficulty: difficulty(m),
    };
    let mut ticks = Vec::new();
    for o in &m.objects {
        if m.mode == 1 {
            score.taiko(m, o);
            continue;
        }
        if o.kind & 8 != 0 {
            let duration = o.end - o.time;
            if m.mode == 0 {
                score.spinner(duration);
            } else if duration > 0. {
                score.base += 1100 * (subdivisions(duration) + 1);
            }
            continue;
        }
        if o.kind & 2 == 0 {
            score.hit();
            continue;
        }
        let span = (o.end - o.time) / f64::from(o.repeats);
        if span <= 0. {
            return None;
        }
        let speed = o.length / span;
        let distance = if rating.version < 8 {
            100. * m.slider_multiplier
        } else {
            speed * m.beat_at(o.time)
        };
        let events = SliderEventsIter::new(
            o.time,
            span,
            speed,
            distance / m.tick_rate,
            o.length,
            i32::try_from(o.repeats).ok()?,
            &mut ticks,
        );
        let mut previous = o.time;
        for event in events {
            if m.mode == 2 {
                let gap = event.time.trunc() - previous.trunc();
                score.base += 10 * (subdivisions(gap) - 1);
                previous = event.time;
            }
            match event.kind {
                SliderEventType::LastTick => {}
                SliderEventType::Tick => {
                    score.combo += 1;
                    score.base += if m.mode == 2 { 100 } else { 10 };
                }
                SliderEventType::Head | SliderEventType::Tail | SliderEventType::Repeat => {
                    if m.mode == 2 {
                        score.hit();
                    } else {
                        score.combo += 1;
                        score.base += 30;
                    }
                }
            }
        }
        if m.mode == 0 {
            score.hit();
            score.combo -= 1;
        }
    }
    if score.combo != i64::from(rating.combo) {
        return None;
    }
    const MODS: f64 = 1.06 * 1.06 * 1.12 * 1.12;
    Some(score.base + (score.scaled as f64 * MODS).round_ties_even() as i64)
}
