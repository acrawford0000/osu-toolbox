//! Numeric axes and full-resolution cursor navigation, independent of Slint rendering.
use super::{Metric, Series, Value, value};

#[derive(Clone, Copy)]
pub(super) struct Axis {
    min: f64,
    step: f64,
    divisions: u32,
    inverted: bool,
}
impl Axis {
    pub(super) fn new(metric: Metric, low: f64, high: f64) -> Self {
        let meta = metric.metadata();
        let unit = 10_f64.powi(-i32::from(meta.decimals));
        let ideal = ((high - low) / 6.0)
            .max(unit)
            .max(high.abs() * f64::EPSILON * 2.0);
        let power = 10_f64.powf(ideal.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .map(|n| n * power)
            .find(|&v| v >= ideal)
            .unwrap_or(ideal);
        let min = (low / step).floor() * step;
        let divisions = (((high - min) / step).ceil() as u32).clamp(1, 8);
        Self {
            min,
            step,
            divisions,
            inverted: meta.inverted,
        }
    }
    pub(super) fn y(self, v: Value) -> f32 {
        let fraction =
            ((value(v) - self.min) / (self.step * f64::from(self.divisions))).clamp(0.0, 1.0);
        if self.inverted {
            fraction as f32
        } else {
            (1.0 - fraction) as f32
        }
    }
    pub(super) fn ticks(self) -> impl Iterator<Item = f64> {
        (0..=self.divisions).map(move |i| {
            self.min + self.step * f64::from(if self.inverted { i } else { self.divisions - i })
        })
    }
}

pub(super) fn amount(v: Value, suffix: &str) -> String {
    let raw = match v {
        Value::Integer(n) | Value::Score(n) => n.to_string(),
        Value::Decimal(n) => format!("{n:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned(),
    };
    let (digits, frac) = raw.split_at(raw.find('.').unwrap_or(raw.len()));
    let mut out = String::with_capacity(raw.len() + 8);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out.push_str(frac);
    out.push_str(suffix);
    out
}

pub(super) fn next(
    lines: &[Series],
    current: Option<i64>,
    forward: bool,
    from: i64,
    to: i64,
) -> i64 {
    let at = current
        .map(|x| x.clamp(from, to))
        .unwrap_or(if forward { from - 1 } else { to + 1 });
    let candidates = lines.iter().filter_map(|line| {
        let points = line.points();
        let index = points.partition_point(|p| {
            if forward {
                p.timestamp <= at
            } else {
                p.timestamp < at
            }
        });
        points
            .get(if forward {
                index
            } else {
                index.checked_sub(1)?
            })
            .map(|p| p.timestamp)
    });
    if forward {
        candidates.min().unwrap_or(to).min(to)
    } else {
        candidates.max().unwrap_or(from).max(from)
    }
}

// Slint supplies an f32 fraction. Restore a midpoint that was rounded to the
// same coordinate, so the header and every series use one integer UTC instant.
// Exact observation times take priority over inferred midpoints.
pub(super) fn pointer_time(lines: &[Series], at: i64, x: f32, start: i64, span: i64) -> i64 {
    let mut candidate = None;
    for line in lines {
        let points = line.points();
        let i = points.partition_point(|p| p.timestamp < at);
        if points.get(i).is_some_and(|p| p.timestamp == at) {
            return at;
        }
        if i == 0 || i == points.len() {
            continue;
        }
        let left = points[i - 1].timestamp;
        let right = points[i].timestamp;
        let mid = left + (right - left) / 2;
        if (right - left) % 2 == 0
            && ((mid - start) as f64 / span as f64) as f32 == x
            && candidate.is_none_or(|t| at.abs_diff(mid) < at.abs_diff(t))
        {
            candidate = Some(mid);
        }
    }
    candidate.unwrap_or(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chart_data::Snapshot;
    fn line(times: &[i64]) -> Series {
        let rows = times
            .iter()
            .map(|&timestamp| Snapshot {
                timestamp,
                pp_rank: Some(42),
                ..Snapshot::default()
            })
            .collect::<Vec<_>>();
        Series::new(&rows, Metric::PpRank)
    }
    #[test]
    fn rank_one_above_larger_ranks_and_ss_increases_up() {
        for (metric, inverted) in [(Metric::PpRank, true), (Metric::CountRankSs, false)] {
            let axis = Axis::new(metric, 1.0, 9320.0);
            assert_eq!(
                axis.y(Value::Integer(1)) < axis.y(Value::Integer(9320)),
                inverted
            );
            let ticks = axis.ticks().collect::<Vec<_>>();
            assert_eq!(ticks[0] < ticks[1], inverted);
            for (i, v) in ticks.iter().enumerate() {
                assert!(
                    (axis.y(Value::Decimal(*v)) - i as f32 / (ticks.len() - 1) as f32).abs()
                        < 0.00001
                );
            }
        }
        assert_eq!(amount(Value::Integer(12345), ""), "12,345");
        assert_eq!(
            amount(Value::Score(u64::MAX), ""),
            "18,446,744,073,709,551,615"
        );
    }
    #[test]
    fn exact_steps_skip_duplicates_and_clamp_to_zoom() {
        let lines = [
            line(&[11, 11, 12, 200]),
            line(&[9, 16, 45]),
            Series::default(),
        ];
        assert_eq!(next(&lines, None, true, 10, 40), 11);
        assert_eq!(next(&lines, Some(11), true, 10, 40), 12);
        assert_eq!(next(&lines, Some(12), false, 10, 40), 11);
        assert_eq!(next(&lines, None, false, 10, 40), 16);
        assert_eq!(next(&lines, Some(16), true, 10, 40), 40);
        assert_eq!(next(&lines, Some(11), false, 10, 40), 10);
    }
    #[test]
    fn hover_tie_is_earlier_even_after_f32_round_trip() {
        let series = line(&[200_000_000, 400_000_000]);
        let x = 0.3_f32;
        let at = (f64::from(x) * 1e9).round() as i64;
        assert!(at > 300_000_000);
        let t = pointer_time(std::slice::from_ref(&series), at, x, 0, 1_000_000_000);
        assert_eq!(t, 300_000_000);
        assert_eq!(series.nearest(t).map(|v| v.timestamp), Some(200_000_000));
        assert_eq!(
            series.nearest(t + 1).map(|v| v.timestamp),
            Some(400_000_000)
        );
    }
    #[test]
    fn sample_rank_hover_uses_independent_actual_utc_times() {
        use super::super::{
            date, history,
            sample::{DAY, MODES, SPAN, START},
        };
        let lines: Vec<_> = MODES
            .iter()
            .enumerate()
            .map(|(i, &mode)| Series::new(&history(i, mode), Metric::PpRank))
            .collect();
        let x = 85.5_f32 / 122.0;
        let at = START + (f64::from(x) * SPAN as f64).round() as i64;
        let t = pointer_time(&lines, at, x, START, SPAN);
        assert_eq!(t, START + 85 * DAY + DAY / 2);
        let stamps = lines
            .iter()
            .map(|line| date(line.nearest(t).expect("rank observation").timestamp, true))
            .collect::<Vec<_>>();
        assert_eq!(
            stamps,
            [
                "Nov 25, 2024 · 10:31",
                "Nov 23, 2024 · 12:00",
                "Nov 26, 2024 · 09:15"
            ]
        );
        assert_eq!(
            date(lines[1].nearest(t + 1).expect("later rank").timestamp, true),
            "Nov 27, 2024 · 12:00"
        );
    }
}
