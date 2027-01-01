//! Effective difficulty for display and search. Never write these values back to the base map.
use crate::library::{MapStats, Score};
use serde::Serialize;

/// Difficulty of a specific play after map settings and fixed clock scaling.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct PlayedDifficulty {
    /// Approach rate, which may exceed 10 after clock scaling.
    pub ar: f64,
    /// Overall difficulty for the played ruleset.
    pub od: f64,
    /// Circle size or native key count.
    pub cs: f64,
    /// HP drain.
    pub hp: f64,
}

impl Score {
    pub(crate) fn played_difficulty(&self) -> Option<PlayedDifficulty> {
        self.map_stats?
            .played(self.mode, self.mods, &self.mods_json)
    }
}

// Match the decimal f32 sent in the score snapshot. Simply widening 9.1_f32
// would make it greater than the query boundary 9.1 in recording searches.
pub(crate) fn snapshot_number(value: f32) -> f64 {
    if value.fract() == 0. {
        return f64::from(value);
    }
    value.to_string().parse().unwrap_or(f64::from(value))
}

impl MapStats {
    /// Apply one play's settings without rounding. A lazer list overrides legacy bits,
    /// even when empty. Variable rates and invalid settings have no single value.
    #[must_use]
    pub fn played(self, mode: u8, bits: u32, json: &str) -> Option<PlayedDifficulty> {
        let list = (!json.is_empty())
            .then(|| serde_json::from_str::<serde_json::Value>(json))
            .transpose()
            .ok()?;
        let rate = osu_replay::fixed_rate(bits, list.as_ref()).ok()??;
        let find = |name: &str| {
            list.as_ref()?
                .as_array()?
                .iter()
                .find(|item| item.get("acronym").and_then(|a| a.as_str()) == Some(name))
        };
        let has = |name: &str, bit| {
            if list.is_some() {
                find(name).is_some()
            } else {
                bits & bit != 0
            }
        };
        let adjust = find("DA").and_then(|item| item.get("settings"));
        let value = |name: &str, base: f32, hr: f64| {
            let base = snapshot_number(base);
            if let Some(v) = adjust
                .and_then(|settings| settings.get(name))
                .and_then(|v| v.as_f64())
            {
                v
            } else if has("HR", 16) {
                (base * hr).min(10.)
            } else if has("EZ", 2) {
                base / 2.
            } else {
                base
            }
        };
        let cs = if mode == 3 {
            snapshot_number(self.cs)
        } else {
            value("circle_size", self.cs, 1.3)
        };
        let approach = value("approach_rate", self.ar, 1.4);
        let ms = (1200. + (5. - approach) * if approach > 5. { 150. } else { 120. }) / rate;
        let ar = if rate == 1. {
            approach
        } else {
            5. + (1200. - ms) / if ms < 1200. { 150. } else { 120. }
        };
        let overall = value("overall_difficulty", self.od, 1.4);
        let od = match mode {
            0 | 1 if rate == 1. => overall,
            0 => (80. - (80. - 6. * overall) / rate) / 6.,
            1 => (50. - (50. - 3. * overall) / rate) / 3.,
            3 => adjust
                .and_then(|settings| settings.get("overall_difficulty"))
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| snapshot_number(self.od)),
            _ => overall,
        };

        Some(PlayedDifficulty {
            ar,
            od,
            cs,
            hp: value("drain_rate", self.hp, 1.4),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_boundaries_and_recorded_mod_settings_match_score_search() {
        let base = MapStats {
            ar: 9.1,
            od: 8.3,
            cs: 4.2,
            hp: 6.1,
        };
        let nm = base.played(0, 64, "[]").unwrap();
        assert_eq!([nm.ar, nm.od, nm.cs, nm.hp], [9.1, 8.3, 4.2, 6.1]);
        let nc = base.played(0, 512, "").unwrap();
        assert!((nc.ar - 10.4).abs() < 1e-9);
        let da = base.played(0, 0, r#"[{"acronym":"DT","settings":{"speed_change":1.25}},{"acronym":"DA","settings":{"approach_rate":10}}]"#).unwrap();
        assert!((da.ar - 10.6).abs() < 1e-9);
        for json in [
            r#"[{"acronym":"WU"}]"#,
            r#"[{"acronym":"NC"},{"acronym":"DT"}]"#,
            "bad",
        ] {
            assert!(base.played(0, 64, json).is_none());
        }
    }
}
