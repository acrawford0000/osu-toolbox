//! Local projections of score-queries/src/{model,retry}.ts. Keep ranking and
//! aggregation off the UI thread for imported libraries.
use super::{History, Play};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct Reports {
    pub view: i32,
    pub yearly: bool,
    pub metric: i32,
    pub unique: bool,
    pub ss: bool,
    pub pins: HashSet<String>,
    pub period: String,
}

#[derive(Default)]
pub(super) struct Period {
    pub label: String,
    pub day: i32,
    pub average: String,
    pub value: f32,
    pub known: i32,
    pub missing: i32,
    pub plays: i32,
    pub fc: i32,
    pub mean_accuracy: String,
    pub known_accuracy: i32,
    pub best_pp: String,
    pub known_pp: i32,
    pub older: i32,
    pub newer: i32,
    pub floor: f32,
    pub step: f32,
}

fn average(sum: f64, count: i32, unit: &str) -> String {
    if count == 0 {
        return "—".into();
    }
    format!("{:.2}{unit}", sum / f64::from(count))
}

impl Reports {
    pub fn progression(&self, matches: &[&Arc<Play>]) -> Vec<Period> {
        use chrono::{Datelike, Months, NaiveDate};
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for p in matches {
            let Some(date) = p
                .date
                .get(..10)
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            else {
                continue;
            };
            let month = if self.yearly { 1 } else { date.month() };
            if let Some(start) = NaiveDate::from_ymd_opt(date.year(), month, 1) {
                groups.entry(start).or_default().push(p.as_ref());
            }
        }
        // Keep the period table continuous. Months without plays are omitted
        // from coverage and skipped by the chart's neighbour links.
        if let (Some(&first), Some(&last)) = (groups.keys().next(), groups.keys().next_back()) {
            let stride = Months::new(if self.yearly { 12 } else { 1 });
            let mut cursor = first;
            while cursor < last {
                groups.entry(cursor).or_default();
                let Some(next) = cursor.checked_add_months(stride) else {
                    break;
                };
                cursor = next;
            }
        }
        let mut periods = Vec::with_capacity(groups.len());
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        let mut newer = -1;
        for (start, rows) in groups.into_iter().rev() {
            let mut period = Period {
                label: start
                    .format(if self.yearly { "%Y" } else { "%Y-%m" })
                    .to_string(),
                day: start.num_days_from_ce(),
                plays: rows.len() as i32,
                older: -1,
                newer,
                ..Period::default()
            };
            let mut sum_accuracy = 0.;
            let mut best_pp = None::<f64>;
            for p in &rows {
                period.fc += i32::from(p.fc);
                if let Some(value) = p.accuracy {
                    period.known_accuracy += 1;
                    sum_accuracy += value;
                }
                if let Some(value) = p.pp {
                    period.known_pp += 1;
                    best_pp = Some(best_pp.unwrap_or(value).max(value));
                }
            }
            period.mean_accuracy = average(sum_accuracy, period.known_accuracy, "%");
            period.best_pp = best_pp.map_or_else(|| "—".into(), |v| format!("{v:.2} pp"));

            // Missing estimates count once per map and mods in unique mode,
            // even when every attempt on that difficulty lacks the metric.
            let mut measured = self.attempts(rows);
            let eligible = measured.len() as i32;
            measured.retain(|p| self.value(p).is_some());
            period.known = measured.len() as i32;
            period.missing = eligible - period.known;
            let sum = measured.iter().filter_map(|p| self.value(p)).sum::<f64>();
            period.average = average(sum, period.known, [" pp", "%", " ★"][self.metric as usize]);
            if period.known > 0 {
                period.value = (sum / f64::from(period.known)) as f32;
                min = min.min(period.value);
                max = max.max(period.value);
                newer = periods.len() as i32;
            }
            periods.push(period);
        }
        if newer < 0 {
            return periods;
        }
        // A five-interval axis with readable ticks, including a flat series.
        let raw = ((max - min) / 4.).max(0.01);
        let power = 10_f32.powf(raw.log10().floor());
        let step = (raw / power).ceil() * power;
        let floor = if max - min < 0.01 {
            (min - 2. * step).max(0.)
        } else {
            (min / step).floor() * step
        };
        let mut older = -1;
        for (index, period) in periods.iter_mut().enumerate().rev() {
            period.older = older;
            period.floor = floor;
            period.step = step;
            if period.known > 0 {
                older = index as i32;
            }
        }
        periods
    }

    fn value(&self, p: &Play) -> Option<f64> {
        match self.metric {
            1 => p.accuracy,
            2 => p.stars,
            _ => p.pp,
        }
    }

    fn attempts<'a>(&self, rows: Vec<&'a Play>) -> Vec<&'a Play> {
        if self.unique {
            let mut best = HashMap::new();
            for p in rows {
                let previous = best.entry(p.key()).or_insert(p);
                if self.value(p) > self.value(previous) {
                    *previous = p;
                }
            }
            return best.into_values().collect();
        }
        rows
    }

    pub fn drill(&self, rows: &mut Vec<&Arc<Play>>) {
        let measured = self.attempts(
            rows.iter()
                .filter(|p| p.date.starts_with(&self.period))
                .copied()
                .map(Arc::as_ref)
                .collect(),
        );
        let ids: HashSet<_> = measured
            .iter()
            .filter(|p| self.value(p).is_some())
            .map(|p| p.id.as_str())
            .collect();
        rows.retain(|p| ids.contains(p.id.as_str()));
    }

    pub fn retries<'a>(&self, history: &'a History, rows: &mut Vec<&'a Arc<Play>>, now: i64) {
        let mut pinned = HashSet::new();
        let mut exact = HashMap::<_, Vec<_>>::new();
        for p in history {
            if self.pins.contains(&p.id) {
                pinned.insert(p.map_key());
            }
            if p.map_hash.is_empty() && !p.id.starts_with("sample-") {
                continue;
            }
            if let Ok(date) = chrono::DateTime::parse_from_rfc3339(&p.date)
                && date.timestamp_millis() <= now
            {
                exact
                    .entry(p.key())
                    .or_default()
                    .push((date.timestamp_millis(), p));
            }
        }
        // Filters can hide completions. Test against the full history before
        // picking the strongest visible baseline for each map and player.
        let visible: HashSet<_> = rows.iter().map(|p| p.id.as_str()).collect();
        let mut best = HashMap::new();
        for mut group in exact.into_values() {
            let map = group[0].1.map_key();
            if pinned.contains(&map) || (self.ss && group.iter().any(|(_, p)| p.ss)) {
                continue;
            }
            group.sort_by(|(a, x), (b, y)| {
                b.cmp(a)
                    .then_with(|| x.pp.partial_cmp(&y.pp).unwrap_or(std::cmp::Ordering::Equal))
            });
            let mut struggles = 0;
            for &(date, p) in &group {
                if now - date > 30 * 86_400_000 || p.close() {
                    break;
                }
                if p.accuracy.is_some_and(|a| a < 90.) || p.misses > 6 {
                    struggles += 1;
                }
            }
            if struggles >= 2 {
                continue;
            }
            let repeat = group
                .iter()
                .filter(|(_, p)| p.eligible(self.ss))
                .count()
                .min(4);
            let mut high = None;
            for (date, p) in group {
                let improved = !self.ss && high > p.pp;
                high = if high > p.pp { high } else { p.pp };
                if improved || !p.eligible(self.ss) || !visible.contains(p.id.as_str()) {
                    continue;
                }
                let fresh = (1. - (now - date) as f64 / 31_536_000_000.).max(0.);
                let gain = if self.ss {
                    0.
                } else {
                    p.gain().unwrap_or_default().min(40.) / 100.
                };
                let combo = p
                    .max_combo
                    .filter(|&m| m > 0)
                    .map_or(0., |m| (f64::from(p.combo) / f64::from(m)).min(1.));
                let rank = repeat as f64
                    + (3. - f64::from(p.misses)) * 0.75
                    + fresh
                    + gain
                    + (p.accuracy.unwrap_or(90.) - 90.) / 10.
                    + combo * 0.5;
                let entry = best.entry(map).or_insert((rank, p));
                if rank > entry.0 || (rank == entry.0 && p.id < entry.1.id) {
                    *entry = (rank, p);
                }
            }
        }
        let mut ranked: Vec<_> = best.into_values().collect();
        ranked.sort_by(|(a, x), (b, y)| {
            b.total_cmp(a)
                .then_with(|| y.date.cmp(&x.date))
                .then_with(|| x.id.cmp(&y.id))
        });
        *rows = ranked.into_iter().map(|(_, p)| p).collect();
    }
}

impl Play {
    fn close(&self) -> bool {
        self.accuracy.is_some_and(|a| a >= 90.)
            && self.misses <= 3
            && (self.misses > 0
                || self
                    .max_combo
                    .is_some_and(|m| m > 0 && f64::from(self.combo) >= 0.85 * f64::from(m)))
    }

    pub(super) fn gain(&self) -> Option<f64> {
        Some(self.fc_pp? - self.pp?)
    }

    fn eligible(&self, ss: bool) -> bool {
        if !self.stars.is_some_and(|s| s > 0.)
            || !(self.preview
                || self.id.starts_with("sample-")
                || matches!(self.status.as_str(), "Ready" | "cached"))
        {
            return false;
        }
        if ss {
            let errors = self.misses > 0
                || match self.mode {
                    1 => self.n100 > 0,
                    2 => self.n_katu > 0,
                    _ => self.n100 > 0 || self.n50 > 0 || (self.mode == 3 && self.n_katu > 0),
                };
            errors && !self.ss && self.accuracy.is_some_and(|a| (99.0..100.0).contains(&a))
        } else {
            !self.fc && self.close() && self.gain().is_some_and(|v| v > 0.)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Attempts, difference};
    use super::*;

    fn fixture(id: &str, day: u8) -> serde_json::Result<Play> {
        let mut scores: Vec<Play> = serde_json::from_str(include_str!("sample.json"))?;
        let mut p = scores.remove(0);
        p.id = id.into();
        p.map_hash = "ABC".into();
        p.status = "Ready".into();
        p.date = format!("2026-06-{day:02}T00:00:00.000Z");
        p.player_id = Some(42);
        Ok(p)
    }

    #[test]
    fn progression_counts_missing_and_drills_into_best_per_mods() -> serde_json::Result<()> {
        let mut low = fixture("low", 1)?;
        low.pp = Some(100.);
        let mut missing = fixture("missing", 3)?;
        missing.mods = 0;
        missing.pp = None;
        let mut other = fixture("other", 1)?;
        other.date = "2026-05-01T00:00:00.000Z".into();
        let history = [
            low.indexed(),
            fixture("best", 2)?.indexed(),
            missing.indexed(),
            other.indexed(),
        ];
        let mut reports = Reports::default();
        let mut rows: Vec<_> = history.iter().collect();
        let months = reports.progression(&rows);
        assert_eq!(months.len(), 2);
        assert_eq!(months[0].label, "2026-06");
        assert_eq!(months[0].average, "209.20 pp");
        assert_eq!(
            (months[0].known, months[0].missing, months[0].plays),
            (2, 1, 3)
        );
        assert_eq!(months[0].best_pp, "318.40 pp");
        assert_eq!(months[0].older, 1);
        assert_eq!(months[1].newer, 0);
        assert_eq!(months[0].day - months[1].day, 31);
        reports.yearly = true;
        reports.metric = 1;
        assert_eq!(reports.progression(&rows).len(), 1);
        reports.unique = true;
        reports.metric = 0;
        reports.period = "2026-06".into();
        reports.drill(&mut rows);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "best");
        Ok(())
    }

    #[test]
    fn progression_skips_unknown_values_but_keeps_coverage_and_calendar_gaps()
    -> serde_json::Result<()> {
        let mut old = fixture("old", 1)?;
        old.date = "2026-03-01T00:00:00.000Z".into();
        old.pp = Some(0.);
        let mut missing = fixture("missing", 2)?;
        missing.date = "2026-05-01T00:00:00.000Z".into();
        missing.pp = None;
        missing.fc = true;
        let mut invalid = fixture("invalid", 1)?;
        invalid.date.clear();
        let history = [
            old.indexed(),
            missing.indexed(),
            fixture("recent", 4)?.indexed(),
            invalid.indexed(),
        ];
        let months = Reports::default().progression(&history.iter().collect::<Vec<_>>());

        assert_eq!(months.len(), 4);
        assert_eq!(months[0].older, 3);
        assert_eq!(months[1].average, "—");
        assert_eq!(
            (months[1].missing, months[1].known_accuracy, months[1].fc),
            (1, 1, 1)
        );
        assert_eq!(months[2].label, "2026-04");
        assert_eq!((months[2].plays, months[2].missing), (0, 0));
        assert_eq!(months[3].average, "0.00 pp");
        assert_eq!(months[3].newer, 0);
        Ok(())
    }

    #[test]
    fn retries_respect_hidden_improvements_pins_and_account_boundaries() -> serde_json::Result<()> {
        let mut later = fixture("later", 3)?;
        later.pp = Some(390.);
        later.ss = true;
        later.fc = true;
        later.player = "Renamed".into();
        let mut separate = fixture("separate", 2)?;
        separate.player_id = Some(43);
        let history = vec![
            fixture("early", 1)?.indexed(),
            later.indexed(),
            separate.indexed(),
        ];
        let mut reports = Reports::default();
        for ss in [false, true] {
            reports.ss = ss;
            let mut visible = vec![&history[0], &history[2]];
            reports.retries(&history, &mut visible, 1_800_000_000_000);
            assert_eq!(visible.len(), 1);
            assert_eq!(visible[0].id, "separate");
        }
        reports.pins.insert("separate".into());
        let mut visible = vec![&history[2]];
        reports.retries(&history, &mut visible, 1_800_000_000_000);
        assert!(visible.is_empty());
        Ok(())
    }

    #[test]
    fn retry_goals_require_calculations_and_mode_specific_judgments() -> serde_json::Result<()> {
        let mut p = fixture("base", 1)?;
        assert!(p.eligible(false));
        p.fc_pp = None;
        assert!(!p.eligible(false));
        p.mode = 2;
        p.misses = 0;
        p.n100 = 10;
        assert!(!p.eligible(true));
        p.n_katu = 1;
        assert!(p.eligible(true));
        p.status = "Missing".into();
        assert!(!p.eligible(true));
        Ok(())
    }

    #[test]
    fn comparison_pages_include_only_matching_revision_mode_and_player() -> serde_json::Result<()> {
        let mut history = Vec::new();
        for day in 1..=10 {
            history.push(fixture(&day.to_string(), day)?.indexed());
        }
        let mut mods = fixture("different-mods", 11)?;
        mods.mods = 0;
        mods.pp = None;
        history.push(mods.indexed());
        let mut mode = fixture("mode", 12)?;
        mode.mode = 1;
        history.push(mode.indexed());
        let mut revision = fixture("revision", 13)?;
        revision.map_hash = "other".into();
        history.push(revision.indexed());
        let mut request = Attempts {
            id: "1".into(),
            any_mods: false,
            page: 1,
            imported: true,
        };
        let (count, rows) = request.find(&history);
        assert_eq!(count, 9);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].id, "2");
        request.any_mods = true;
        request.page = 0;
        let (count, rows) = request.find(&history);
        assert_eq!(count, 10);
        assert_eq!(rows[1].id, "different-mods");
        assert!(difference(&rows[0], &rows[1]).starts_with('—'));
        Ok(())
    }
}
