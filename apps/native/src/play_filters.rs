//! Common play filters for Score Explorer and the installed replay browsers.
use serde::{Deserialize, Serialize};
use slint::{Model, ModelRc, SharedString};
pub(crate) const INVALID: &str = "Check numeric limits, mod pairs and dates (YYYY-MM-DD).";

#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Filters {
    // UI field pairs in order: stars, PP, accuracy.
    pub(crate) bounds: [Option<f64>; 6],
    pub(crate) misses: Option<u32>,
    pub(crate) non300: Option<u32>,
    pub(crate) from: String,
    pub(crate) through: String,
    pub(crate) mods: String,
    pub(crate) matching: i32,
}

fn parse<T: std::str::FromStr>(s: &str) -> Result<Option<T>, &'static str> {
    (!s.trim().is_empty())
        .then(|| s.trim().parse().map_err(|_| INVALID))
        .transpose()
}

impl Filters {
    pub(crate) fn valid(&self) -> bool {
        let date = |s: &str| {
            s.is_empty()
                || (s.len() == 10
                    && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                        .is_ok_and(|d| d.to_string() == s))
        };
        date(&self.from)
            && date(&self.through)
            && (self.through.is_empty() || self.from <= self.through)
            && self
                .bounds
                .iter()
                .flatten()
                .all(|v| v.is_finite() && *v >= 0.)
            && self.bounds[4..].iter().flatten().all(|v| *v <= 100.)
            && self
                .bounds
                .as_chunks::<2>()
                .0
                .iter()
                .all(|r| r[0].zip(r[1]).is_none_or(|(a, b)| a <= b))
            && self.misses != Some(0)
            && self.non300 != Some(0)
            && (0..=2).contains(&self.matching)
            && self.mods.len() <= 64
            && self.mods.len().is_multiple_of(2)
            && self
                .mods
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    }

    pub(crate) fn fields(&self) -> ModelRc<SharedString> {
        let mut fields: Vec<SharedString> = self
            .bounds
            .iter()
            .map(|v| v.map_or_else(SharedString::default, |v| v.to_string().into()))
            .collect();
        for v in [self.misses, self.non300] {
            fields.push(v.map_or_else(SharedString::default, |v| v.to_string().into()));
        }
        fields.extend([
            SharedString::from(self.from.as_str()),
            self.through.as_str().into(),
            self.mods.as_str().into(),
        ]);
        ModelRc::new(slint::VecModel::from(fields))
    }

    pub(crate) fn read(fields: ModelRc<SharedString>, matching: i32) -> Result<Self, &'static str> {
        let get = |i| fields.row_data(i).ok_or(INVALID);
        let mut bounds = [None; 6];
        for (i, bound) in bounds.iter_mut().enumerate() {
            *bound = parse(get(i)?.as_str())?;
        }
        let filters = Self {
            bounds,
            misses: parse(get(6)?.as_str())?,
            non300: parse(get(7)?.as_str())?,
            from: get(8)?.trim().into(),
            through: get(9)?.trim().into(),
            mods: get(10)?
                .split_whitespace()
                .collect::<String>()
                .to_ascii_uppercase(),
            matching,
        };
        let pairs = filters.mods.as_bytes().as_chunks::<2>().0;
        if pairs
            .iter()
            .enumerate()
            .any(|(i, p)| pairs[..i].contains(p) || (p == b"NM" && pairs.len() > 1))
        {
            return Err("Use each mod once, or NM by itself.");
        }
        filters.valid().then_some(filters).ok_or(INVALID)
    }

    pub(crate) fn accepts(&self, p: Facts<'_>) -> bool {
        for (i, value) in [p.stars, p.pp, p.accuracy].into_iter().enumerate() {
            if self.bounds[i * 2]
                .is_some_and(|min| (i != 0 || min > 0.) && value.is_none_or(|v| v < min))
                || self.bounds[i * 2 + 1].is_some_and(|max| value.is_none_or(|v| v > max))
            {
                return false;
            }
        }
        if self.misses.is_some_and(|m| !(1..=m).contains(&p.misses)) {
            return false;
        }
        if let Some(max) = self.non300 {
            let extra = match p.mode {
                2 => p.n_katu,
                1 => p.n100,
                _ => p.n100.saturating_add(p.n50).saturating_add(if p.mode == 3 {
                    p.n_katu
                } else {
                    0
                }),
            };
            if p.ss || !(1..=max).contains(&extra.saturating_add(p.misses)) {
                return false;
            }
        }
        if !self.from.is_empty() || !self.through.is_empty() {
            let Some(day) = p.date.get(..10).filter(|d| d.as_bytes()[4] == b'-') else {
                return false;
            };
            if day < self.from.as_str() || (!self.through.is_empty() && day > self.through.as_str())
            {
                return false;
            }
        }
        if self.mods.is_empty() {
            return true;
        }
        if p.mods == "Unknown" || p.mods.is_empty() {
            return false;
        }
        let actual = p.mods.to_ascii_uppercase();
        if self.mods == "NM" {
            return (actual == "NM") != (self.matching == 2);
        }
        let mut wanted = self.mods.as_bytes().as_chunks::<2>().0.iter();
        let has = |m: &[u8; 2]| actual.as_bytes().as_chunks::<2>().0.contains(m);
        match self.matching {
            2 => !wanted.any(has),
            1 => wanted.all(has),
            _ => actual.len() == self.mods.len() && wanted.all(has),
        }
    }
}
pub(crate) struct Facts<'a> {
    pub stars: Option<f64>,
    pub pp: Option<f64>,
    pub accuracy: Option<f64>,
    pub mode: usize,
    pub misses: u32,
    pub n100: u32,
    pub n50: u32,
    pub n_katu: u32,
    pub ss: bool,
    pub date: &'a str,
    pub mods: &'a str,
}
pub(crate) fn legacy_mods(mods: u32) -> String {
    if mods == 0 {
        return "NM".into();
    }
    let mut bits = mods;
    if bits & 512 != 0 {
        bits &= !64;
    }
    if bits & 16384 != 0 {
        bits &= !32;
    }
    [
        "NF", "EZ", "TD", "HD", "HR", "SD", "DT", "RX", "HT", "NC", "FL", "AT", "SO", "AP", "PF",
        "4K", "5K", "6K", "7K", "8K", "FI", "RD", "CN", "TP", "9K", "CO", "1K", "3K", "2K", "V2",
        "MR", "??",
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(i, name)| (bits & (1 << i) != 0).then_some(name))
    .collect()
}
pub(crate) fn rating(stars: Option<f64>, pp: Option<f64>) -> String {
    let stars = stars
        .filter(|s| s.is_finite())
        .map_or_else(|| "—".into(), |s| format!("{s:.2}"));
    let pp = pp
        .filter(|p| p.is_finite())
        .map_or_else(|| "—".into(), |p| format!("{p:.0}"));
    format!("{stars}★ · {pp} pp")
}
pub(crate) fn validate(fields: ModelRc<SharedString>, matching: i32) -> SharedString {
    Filters::read(fields, matching)
        .err()
        .unwrap_or_default()
        .into()
}

// Keep the original row numbers. Both the score query and saved searches resolve
// the selected player against the unfiltered roster, including row zero.
pub(crate) fn matching_players(
    players: ModelRc<slint::SharedString>,
    query: slint::SharedString,
) -> ModelRc<i32> {
    let query = query.trim();
    if query.is_empty() {
        return ModelRc::new(players.row_count());
    }
    if query.len() > 512 {
        return ModelRc::default();
    }
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let indices: Vec<_> = players
        .iter()
        .enumerate()
        .filter_map(|(index, player)| {
            let name = player.to_lowercase();
            words
                .iter()
                .all(|word| name.contains(*word))
                .then_some(index as i32)
        })
        .collect();
    ModelRc::new(slint::VecModel::from(indices))
}

#[derive(Default)]
pub(crate) struct ReplaySearch {
    pub comparison: Option<String>,
    pub collection: Option<(String, String)>,
    pub origin: i32,
    pub include_maps: bool,
    pub reverse: bool,
    pub player: String,
    pub client: i32,
    pub filters: Filters,
    pub result: i32,
    pub mode: i32,
    pub order: i32,
}

impl ReplaySearch {
    pub fn accepts(&self, f: Facts<'_>) -> bool {
        (match self.result {
            1 => f.misses == 1,
            2 => f.ss,
            3 => f.misses > 0,
            4 => f.pp.is_none(),
            _ => true,
        }) && self.filters.accepts(f)
    }
    pub fn matches(&self, p: &score_engine::ReplayAttempt) -> bool {
        self.accepts(Facts {
            stars: p.stars,
            pp: p.pp,
            accuracy: p.accuracy,
            mode: p.mode.into(),
            misses: p.misses,
            n100: p.n100,
            n50: p.n50,
            n_katu: p.n_katu,
            ss: p.accuracy == Some(100.),
            date: &p.date,
            mods: &p.mods_display,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_mod_pairs_and_unknown_ratings() {
        for mods in ["HDHD", "NMHR", "D"] {
            let mut fields = vec![SharedString::default(); 11];
            fields[10] = mods.into();
            assert!(Filters::read(ModelRc::from(fields.as_slice()), 0).is_err());
        }
        assert_eq!(legacy_mods(512 | 64), "NC");
        assert_eq!(legacy_mods(32 | 16384), "PF");
        assert_eq!(rating(Some(0.), None), "0.00★ · — pp");
    }
}
