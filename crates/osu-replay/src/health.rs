//! Chart-clock health simulation. No replay summaries or recorded life samples.
//! Rules are based on ppy/osu HealthProcessor, DrainingHealthProcessor,
//! LegacyDrainingHealthProcessor and the four ruleset overrides. The older
//! client uses the legacy approximation where the original rules are unknown.
use crate::Error;
use serde::{Deserialize, Serialize};

const MAX: usize = 250_000;
const LIMIT: f64 = 21_600_000.0;

/// Parts of a hit object used when calibrating and applying health changes.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Ordinary scored hit.
    Note,
    /// Mania hold.
    Hold,
    /// Legacy slider, including repeat and tick counts.
    Slider,
    /// Internal slider tick.
    Tick,
    /// Slider head or repeat.
    Edge,
    /// Slider end.
    Tail,
    /// Required spinner rotation.
    Spin,
    /// Bonus spinner rotation.
    Bonus,
    /// Catch droplet.
    Droplet,
    /// Catch tiny droplet.
    Tiny,
    /// Catch banana.
    Banana,
    /// Taiko spinner.
    Swell,
}

/// Compact map calibration and actual judgement inputs. Times are chart ms.
/// Chart tuples contain start, end, kind, internal ticks and edges.
/// Event tuples contain time, kind, grade and new/last combo bits.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthInput {
    mode: u8,
    legacy: bool,
    hp: f64,
    retries: u8,
    start: f64,
    end: f64,
    breaks: Vec<(f64, f64)>,
    chart: Vec<(f64, f64, Kind, u32, u32)>,
    events: Vec<(f64, Kind, u8, u8)>,
}

/// Gauge nodes hold post-judgement health and passive loss per chart ms.
/// Equal-time nodes are applied in sequence and exposed as one final state.
#[derive(Serialize, Debug)]
pub struct HealthCurve {
    initial: f64,
    points: Vec<(f64, f64, f64)>,
}

fn range(hp: f64, a: f64, b: f64, c: f64) -> f64 {
    b + (hp - 5.) * if hp < 5. { b - a } else { c - b } / 5.
}

impl HealthCurve {
    /// Sample on the chart clock, including all judgements at this instant.
    /// Hosts clamp to the last recorded frame before calling this method.
    #[must_use]
    pub fn at(&self, time: f64) -> f64 {
        let end = self.points.partition_point(|p| p.0 <= time);
        self.points[..end]
            .last()
            .map_or(self.initial, |&(t, hp, rate)| {
                (hp - (time - t) * rate).max(0.)
            })
    }
}

impl HealthInput {
    /// Calibrate standard NM on the complete map, independently of replay length.
    /// Returns None when expansion of modern slider parts would exceed the
    /// same bounded input as the WebView health command.
    pub fn standard(
        map: &crate::Beatmap,
        legacy: bool,
        events: Vec<(f64, Kind, u8, u8)>,
    ) -> Option<Self> {
        if map.mode != 0
            || events.len() > MAX
            || map.objects.len() > MAX
            || map.breaks.len() > 20_000
        {
            return None;
        }
        let mut chart = Vec::with_capacity(map.objects.len());
        for o in &map.objects {
            if chart.len() == MAX {
                return None;
            }
            if o.kind == "slider" && o.end > o.time && o.spans > 0 {
                let ticks = u32::try_from(o.ticks.len()).ok()?.checked_mul(o.spans)?;
                if legacy {
                    chart.push((o.time, o.end, Kind::Slider, ticks, o.spans.checked_add(1)?));
                } else {
                    if ticks.checked_add(o.spans)? as usize >= MAX - chart.len() {
                        return None;
                    }
                    chart.push((o.time, o.time, Kind::Note, 0, 0));
                    let length = (o.end - o.time) / f64::from(o.spans);
                    for j in 0..o.spans {
                        for &tick in &o.ticks {
                            let progress = if j % 2 == 0 { tick } else { 1. - tick };
                            let t = o.time + length * (f64::from(j) + progress);
                            chart.push((t, t, Kind::Tick, 0, 0));
                        }
                        let t = o.time + length * f64::from(j + 1);
                        chart.push((t, t, Kind::Edge, 0, 0));
                    }
                }
            } else {
                let start = if !legacy && o.kind == "spinner" {
                    o.end
                } else {
                    o.time
                };
                chart.push((start, o.end, Kind::Note, 0, 0));
            }
        }
        if !legacy {
            chart.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        Some(Self {
            mode: 0,
            legacy,
            hp: map.hp.unwrap_or(5.),
            retries: 0,
            start: map.objects.first()?.time,
            end: map.objects.last()?.end,
            breaks: map.breaks.clone(),
            chart,
            events,
        })
    }

    fn validate(&self) -> Result<(), Error> {
        let bounded = |t: f64| (-LIMIT..=LIMIT).contains(&t);
        if self.mode > 3
            || !(0.0..=11.).contains(&self.hp)
            || self.retries > 10
            || !bounded(self.start)
            || !bounded(self.end)
            || self.start > self.end
            || (self.chart.is_empty() && self.mode != 1)
            || self.chart.len() > MAX
            || self.events.len() > MAX
            || self.breaks.len() > 20_000
        {
            return Err(Error::Invalid);
        }
        let mut prev = -LIMIT;
        for &(start, end, _, ticks, edges) in &self.chart {
            if !bounded(start)
                || !bounded(end)
                || start < prev
                || end < start
                || ticks > 250_000
                || edges > 250_000
            {
                return Err(Error::Invalid);
            }
            prev = start;
        }
        prev = -LIMIT;
        for &(time, _, grade, flags) in &self.events {
            if !bounded(time) || time < prev || grade > 5 || flags > 3 {
                return Err(Error::Invalid);
            }
            prev = time;
        }
        prev = -LIMIT;
        for &(start, end) in &self.breaks {
            if !bounded(start) || !bounded(end) || start < prev || end < start {
                return Err(Error::Invalid);
            }
            prev = start;
        }
        Ok(())
    }

    fn change(&self, k: Kind, g: u8) -> f64 {
        use Kind::*;
        let hp = self.hp;
        match self.mode {
            3 => match g {
                0 => {
                    -(hp + 1.)
                        * if k == Hold && !self.legacy {
                            0.00375
                        } else {
                            0.0075
                        }
                }
                1 => -(hp + 1.) * 0.0016,
                2 => 0.,
                4 => 0.004 - hp * 0.0004,
                3 => 0.005 - hp * 0.0005,
                _ => 0.0055 - hp * 0.0005,
            },
            2 => match (k, g) {
                (Tiny | Banana, 0) => 0.,
                (_, 0) => range(hp, -0.03, -0.125, -0.2),
                (Tiny, _) => 0.0015,
                (Droplet, _) => 0.015,
                (Banana, _) => 0.0025,
                _ => 0.03,
            },
            1 => match (k, g) {
                (Swell, 0) => -0.65 * range(hp, 0.0018, 0.0075, 0.012),
                (Swell, _) => 0.,
                (_, 0) => -range(hp, 0.0018, 0.0075, 0.012),
                (_, 2) => 1.1,
                _ => 3.,
            },
            _ => match (k, g) {
                // SliderTailHit has IgnoreMiss as its minimum judgement.
                (Tail, 0) => 0.,
                (Edge | Tick, 0) => range(hp, -0.02, -0.075, -0.14),
                (_, 0) => range(hp, -0.03, -0.125, -0.2),
                (Edge | Tail, _) => 0.02,
                (Tick, _) => 0.015,
                (Spin, _) => 0.0085,
                (Bonus, _) => 0.01,
                (_, 1) => 0.002,
                (_, 2) => 0.011,
                _ => 0.03,
            },
        }
    }

    // Gaps spanning a break do not contribute to the calibration run.
    fn calibrate(&self) -> Result<(f64, f64), Error> {
        use Kind::*;
        if self.mode == 1 {
            let n = self.chart.len().max(1) as f64;
            return Ok((0., 1. / (3. * n * range(self.hp, 0.5, 0.75, 0.98))));
        }
        let mut last = self.start;
        let mut pause = 0;
        let mut steps = Vec::with_capacity(self.chart.len());
        for &(start, end, k, ticks, edges) in &self.chart {
            while pause < self.breaks.len() && self.breaks[pause].1 <= start {
                last = start;
                pause += 1;
            }
            let nested = match k {
                Hold => self.change(Hold, 5) * if self.legacy { 1. } else { 2. },
                Slider => f64::from(ticks) * 0.015 + f64::from(edges) * 0.02,
                _ => 0.,
            };
            let gain = if k == Hold {
                0.
            } else {
                self.change(k, if self.mode == 3 { 5 } else { 3 })
            };
            steps.push((start - last, end - start, nested, gain));
            last = end;
        }
        if self.mode == 0 && !self.legacy {
            let target = range(self.hp, 0.99, 0.9, 0.4).clamp(0., 1.);
            let mut rate = 1.;
            if steps.len() < 2 {
                return Ok((0., 1.));
            }
            for i in 1..=31 {
                let (mut hp, mut low) = (1_f64, 1_f64);
                for &(gap, duration, nested, gain) in &steps {
                    hp -= (gap + duration) * rate;
                    low = low.min(hp);
                    if low < 0. {
                        break;
                    }
                    hp = (hp + nested + gain).min(1.);
                }
                if (low - target).abs() <= 0.01 {
                    break;
                }
                rate += 2_f64.powi(-i) * (low - target).signum();
            }
            return Ok((rate, 1.));
        }
        let floor = range(self.hp, 0.975, 0.8, 0.3);
        let finish = range(self.hp, 0.99, 0.9, 0.4);
        let recovery = range(self.hp, 0.04, 0.02, 0.).max(0.);
        let (mut rate, mut scale) = (0.00025, 1.);
        // Bound work even for malformed, overlapping or unplayably sparse charts.
        let mut budget = 40_000_000;
        'retry: for _ in 0..512 {
            let (mut hp, mut uncapped) = (1_f64, 1_f64);
            for &(gap, duration, nested, gain) in &steps {
                if budget == 0 {
                    return Err(Error::Limit);
                }
                budget -= 1;
                hp = (hp - rate * gap).max(0.);
                uncapped = (uncapped - rate * gap).max(0.);
                if hp <= floor {
                    rate *= 0.96;
                    continue 'retry;
                }
                let loss = duration * rate;
                let over = (loss - hp).max(0.);
                hp = ((hp - loss).max(0.) + nested * scale).min(1.);
                uncapped = (uncapped - loss).max(0.) + nested * scale;
                if over > 0. && hp - over <= floor {
                    rate *= 0.96;
                    continue 'retry;
                }
                hp = (hp + gain * scale).min(1.);
                uncapped += gain * scale;
            }
            if hp < finish {
                rate *= 0.94;
                scale *= 1.01;
            } else if (uncapped - 1.) / (steps.len() as f64) < recovery {
                rate *= 0.96;
                scale *= 1.01;
            } else {
                return Ok((if self.mode == 3 { 0. } else { rate }, scale));
            }
        }
        Err(Error::Limit)
    }
}

/// Calculate a seekable health timeline independently of recorded HP and score.
///
/// # Errors
/// Rejects unsupported modes, invalid clocks, unordered or oversized input.
pub fn health_curve(input: &HealthInput) -> Result<HealthCurve, Error> {
    input.validate()?;
    let (rate, scale) = input.calibrate()?;
    let initial = if input.mode == 1 && !input.chart.is_empty() {
        0.
    } else {
        1.
    };
    let mut points: Vec<(f64, f64, f64)> = Vec::with_capacity(input.events.len() + 2);
    // Expand breaks to adjacent playable objects and merge touching intervals.
    let mut transitions = vec![(input.start, rate)];
    if rate > 0. {
        let mut ends: Vec<_> = input.chart.iter().map(|row| row.1).collect();
        ends.sort_unstable_by(f64::total_cmp);
        for &(a, b) in &input.breaks {
            let i = ends.partition_point(|&t| t <= a);
            let j = input.chart.partition_point(|obj| obj.0 < b);
            let left = if i == 0 {
                input.start
            } else {
                ends[i - 1].max(input.start)
            };
            let right = input
                .chart
                .get(j)
                .map_or(input.end, |row| row.0.min(input.end));
            if left >= right {
                continue;
            }
            if transitions.len() > 1 && transitions.last().is_some_and(|t| t.0 >= left) {
                if let Some(t) = transitions.last_mut() {
                    t.0 = t.0.max(right);
                }
            } else {
                transitions.extend([(left, 0.), (right, rate)]);
            }
        }
    }
    transitions.push((input.end, 0.));
    let (mut event, mut edge) = (0, 0);
    let (mut hp, mut slope, mut prev) = (initial, 0., -LIMIT);
    let mut combo_bonus: f64 = 0.07;
    let mut retries = input.retries;
    while event < input.events.len() || edge < transitions.len() {
        let boundary = transitions
            .get(edge)
            .is_some_and(|(t, _)| input.events.get(event).is_none_or(|e| *t <= e.0));
        let time = if boundary {
            transitions[edge].0
        } else {
            input.events[event].0
        };
        hp = (hp - (time - prev) * slope).max(0.);
        if boundary {
            slope = transitions[edge].1;
            edge += 1;
        } else {
            let (_, kind, grade, flags) = input.events[event];
            let mut delta = input.change(kind, grade);
            if delta > 0. {
                delta *= scale;
            }
            if input.mode == 0 && !input.legacy {
                if flags & 1 != 0 {
                    combo_bonus = 0.07;
                }
                if grade <= 1 && !matches!(kind, Kind::Tick | Kind::Edge | Kind::Tail) {
                    combo_bonus = 0.03;
                } else if grade <= 2 {
                    combo_bonus = combo_bonus.min(0.05);
                }
                if grade > 0 && flags & 2 != 0 {
                    delta += combo_bonus;
                }
            }
            hp = (hp + delta).clamp(0., 1.);
            if hp <= 0.
                && retries > 0
                && input.mode != 1
                && !matches!(kind, Kind::Tiny | Kind::Banana | Kind::Spin | Kind::Bonus)
            {
                hp = 1.;
                retries -= 1;
            }
            event += 1;
        }
        if points.last().is_some_and(|p| p.0 == time) {
            points.pop();
        }
        points.push((time, hp, slope));
        prev = time;
    }
    Ok(HealthCurve { initial, points })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::{Droplet, Hold, Note, Swell, Tiny};
    fn sample(mode: u8) -> HealthInput {
        HealthInput {
            mode,
            legacy: false,
            hp: 5.,
            retries: 0,
            start: 0.,
            end: 5000.,
            breaks: vec![],
            chart: [0., 1000., 4000., 5000.]
                .map(|t| (t, t, Note, 0, 0))
                .to_vec(),
            events: vec![],
        }
    }
    #[test]
    fn active_time_excludes_breaks_and_stops_at_map_end() -> Result<(), Error> {
        let mut input = sample(0);
        input.breaks.push((1500., 3500.));
        let curve = health_curve(&input)?;
        let p = curve.points;
        assert_eq!(p.len(), 4);
        assert!(p[0].2 > 0.);
        assert_eq!(p[1], (1000., p[2].1, 0.));
        assert!(p[2].2 > 0.);
        assert!(p[3].1 < p[2].1);
        assert_eq!(p[3].2, 0.);
        Ok(())
    }
    #[test]
    fn mania_misses_are_split_and_retries_are_finite() -> Result<(), Error> {
        let mut input = sample(3);
        input.events = vec![(1000., Hold, 0, 0); 2];
        let p = health_curve(&input)?.points;
        assert_eq!(p.len(), 3);
        assert!((p[2].1 - 0.955).abs() < 1e-9);
        input.legacy = true;
        assert!((health_curve(&input)?.points[2].1 - 0.91).abs() < 1e-9);
        input.retries = 1;
        input.events = vec![(1000., Note, 0, 0); 23];
        assert_eq!(health_curve(&input)?.points[1].1, 1.);
        input.events.extend(vec![(2000., Note, 0, 0); 23]);
        assert_eq!(health_curve(&input)?.points[2].1, 0.);
        Ok(())
    }
    #[test]
    fn taiko_builds_from_zero_and_uses_independent_swell_penalty() -> Result<(), Error> {
        let mut input = sample(1);
        input.events = vec![(1000., Note, 3, 0), (2000., Swell, 0, 0)];
        let curve = health_curve(&input)?;
        assert_eq!(curve.initial, 0.);
        assert!((curve.points[2].1 - 1. / 3. + 0.65 * 0.0075).abs() < 1e-9);
        input.chart.clear();
        input.events.clear();
        assert_eq!(health_curve(&input)?.initial, 1.);
        Ok(())
    }
    #[test]
    fn modern_tail_miss_has_no_tick_penalty() -> Result<(), Error> {
        let mut input = sample(0);
        input.events = vec![(0., Kind::Tail, 0, 0)];
        assert_eq!(health_curve(&input)?.points[0].1, 1.);
        input.events[0].1 = Kind::Tick;
        assert_eq!(health_curve(&input)?.points[0].1, 0.925);
        Ok(())
    }
    #[test]
    fn catch_tiny_misses_and_malformed_timelines() -> Result<(), Error> {
        let mut input = sample(2);
        input.events = vec![(0., Tiny, 0, 0), (0., Droplet, 0, 0)];
        assert_eq!(health_curve(&input)?.points[0].1, 0.875);
        input.events.reverse();
        input.events[0].0 = 1000.;
        assert!(health_curve(&input).is_err());
        input.events.clear();
        input.chart[0].1 = f64::NAN;
        assert!(health_curve(&input).is_err());
        input.chart = vec![(0., 0., Note, 0, 0); MAX + 1];
        assert!(health_curve(&input).is_err());
        Ok(())
    }
}
