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

pub(super) struct Period {
    pub label: String,
    pub summary: String,
    pub fraction: f32,
}

impl Reports {
    pub fn progression(&self, matches: &[&Arc<Play>]) -> Vec<Period> {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for p in matches {
            let label = &p.date[..if self.yearly { 4 } else { 7 }];
            groups.entry(label).or_default().push(p.as_ref());
        }
        let mut peak = 0.0_f64;
        let mut periods = Vec::with_capacity(groups.len());
        for (label, rows) in groups.into_iter().rev() {
            let fc = rows.iter().filter(|p| p.fc).count();
            let count = rows.len();
            let rows = self.measured(rows);
            let known = rows.len();
            let mean = rows.iter().filter_map(|p| self.value(p)).sum::<f64>() / known.max(1) as f64;
            peak = peak.max(mean);
            let unit = [" pp", "%", " ★"][self.metric as usize];
            let average = if known == 0 {
                "—".into()
            } else {
                format!("{mean:.2}{unit}")
            };
            periods.push(Period {
                label: label.into(),
                summary: format!(
                    "{average}   ·   {known} measured   ·   {count} plays   ·   {fc} FC"
                ),
                fraction: mean as f32,
            });
        }
        for period in &mut periods {
            period.fraction /= peak.max(f64::EPSILON) as f32;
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

    fn measured<'a>(&self, mut rows: Vec<&'a Play>) -> Vec<&'a Play> {
        rows.retain(|p| self.value(p).is_some());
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
        let measured = self.measured(
            rows.iter()
                .filter(|p| p.date.starts_with(&self.period))
                .copied()
                .map(Arc::as_ref)
                .collect(),
        );
        let ids: HashSet<_> = measured.iter().map(|p| p.id.as_str()).collect();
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
            || !(self.id.starts_with("sample-")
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
        assert!(
            months[0]
                .summary
                .starts_with("209.20 pp   ·   2 measured   ·   3 plays")
        );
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
