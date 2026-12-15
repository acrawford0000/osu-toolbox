//! Cache-only inputs and versioned calculator rules. No cached paths cross this boundary.
use crate::Error;
use osu_scores::{Calculator, Client, Ruleset, Score};
use rusqlite::Row;
use serde::Deserialize;

pub(super) const ENGINE: &str = "lazer-2026-rust-ba174151-policy1";
const STABLE_ROSU: &str = "rosu-pp 4.0.1 / stable / policy-2";
const LAZER_ROSU: &str = "rosu-pp 4.0.1 / lazer / policy-1";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    #[serde(flatten)]
    pub score: Score,
    map_hash: String,
    player_id: Option<u64>,
    #[serde(default)]
    mods_json: String,
    #[serde(default)]
    calculation_version: String,
    #[serde(skip)]
    date_ms: i64,
}

#[derive(Deserialize)]
struct Cached {
    result: Option<Calculation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Calculation {
    stars: f64,
    pp: f64,
    fc_pp: f64,
    max_combo: u32,
    fc: bool,
}

impl Record {
    pub fn decode(row: &Row<'_>, engine: Calculator, overlay: bool) -> Result<Self, Error> {
        let data = row.get_ref(1)?.as_str().map_err(|_| Error::Invalid)?;
        let mut record: Self = serde_json::from_str(data).map_err(|_| Error::Invalid)?;
        let s = &mut record.score;
        if s.id != row.get_ref(0)?.as_str().map_err(|_| Error::Invalid)?
            || s.id.is_empty()
            || s.id.len() > 256
            || !s
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b":-_.".contains(&b))
            || record.map_hash.len() > 128
            || s.date.len() > 64
            || (s.source == Client::Stable && s.gameplay_lazer)
            || s.accuracy.is_some_and(|v| !(0.0..=100.0).contains(&v))
        {
            return Err(Error::Invalid);
        }
        for value in [
            &s.player,
            &s.title,
            &s.artist,
            &s.mapper,
            &s.difficulty,
            &s.mods_display,
            s.title_romanized.as_deref().unwrap_or_default(),
            s.artist_romanized.as_deref().unwrap_or_default(),
        ] {
            if value.len() > 1024 || value.chars().any(char::is_control) {
                return Err(Error::Invalid);
            }
        }
        record.date_ms = chrono::DateTime::parse_from_rfc3339(&s.date)
            .map_err(|_| Error::Invalid)?
            .timestamp_millis();
        s.sources = vec![s.source];
        s.calculator = engine;
        if s.source == Client::Stable && s.accuracy.is_none() {
            s.accuracy = s.hits.stable_accuracy(s.mode);
            s.ss = s.accuracy == Some(100.);
        }

        // Never show points from an older engine or fall back to another calculator.
        if engine == Calculator::Lazer
            || !matches!(
                record.calculation_version.as_str(),
                STABLE_ROSU | LAZER_ROSU
            )
        {
            s.stars = None;
            s.pp = None;
            s.fc_pp = None;
            s.max_combo = None;
        }
        if engine == Calculator::Lazer {
            s.fc = false;
            if overlay
                && let Some(key) = row
                    .get_ref(2)?
                    .as_str_or_null()
                    .map_err(|_| Error::Invalid)?
            {
                let extra = row
                    .get_ref(4)?
                    .as_str_or_null()
                    .map_err(|_| Error::Invalid)?;
                if key == record.input_key(extra)? {
                    let data = row.get_ref(3)?.as_str().map_err(|_| Error::Invalid)?;
                    let cached: Cached = serde_json::from_str(data).map_err(|_| Error::Invalid)?;
                    if let Some(result) = cached.result {
                        let s = &mut record.score;
                        s.fc = result.fc;
                        s.stars = Some(result.stars);
                        s.max_combo = Some(result.max_combo);
                        s.pp = Some(result.pp);
                        s.fc_pp = Some(result.fc_pp);
                    }
                }
            }
        }
        let s = &record.score;
        if [s.stars, s.pp, s.fc_pp]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite() || v < 0.)
        {
            return Err(Error::Invalid);
        }
        // The exact mod settings still participate in lazer-to-lazer link checks.
        record.calculation_version = String::new();
        Ok(record)
    }

    fn input_key(&self, extra: Option<&str>) -> Result<String, Error> {
        // The exact JSON array and MD5 fingerprint are part of the on-disk format.
        // This matches calculators.rs::input, not an authenticity check.
        let s = &self.score;
        let h = &s.hits;
        let bytes = serde_json::to_vec(&(
            &self.map_hash,
            s.mode,
            s.mods,
            &self.mods_json,
            s.gameplay_lazer,
            s.raw_score,
            s.combo,
            h.n300,
            h.n100,
            h.n50,
            h.n_geki,
            h.n_katu,
            h.misses,
            extra,
        ))
        .map_err(|_| Error::Invalid)?;
        Ok(format!("{:x}", md5::compute(bytes)))
    }

    // Match the play signature used to create links in lazer.rs. Player names
    // may differ across installs. Never infer a link from equal names.
    fn same_play(&self, alias: &Self) -> bool {
        let (s, a) = (&self.score, &alias.score);
        if a.source != Client::Lazer
            || a.gameplay_lazer != s.gameplay_lazer
            || self.map_hash.is_empty()
            || self.map_hash != alias.map_hash
            || self.date_ms != alias.date_ms
            || s.mode != a.mode
            || s.raw_score != a.raw_score
            || s.combo != a.combo
            || s.mods != a.mods
        {
            return false;
        }
        if s.source == Client::Lazer {
            // Guest/legacy imports reuse ID 1. A matching display name is only
            // meaningful when neither play has a real account ID.
            let owner = |r: &Self| r.player_id.filter(|id| *id > 1);
            let same_owner = match (owner(self), owner(alias)) {
                (Some(left), Some(right)) => left == right,
                (None, None) => {
                    let name = s.player.to_lowercase();
                    !matches!(name.trim(), "" | "guest" | "unknown player")
                        && name == a.player.to_lowercase()
                }
                _ => false,
            };
            return same_owner && self.mods_json == alias.mods_json && s.hits == a.hits;
        }
        if !alias.mods_json.is_empty() {
            let Ok(mods) = serde_json::from_str::<Vec<serde_json::Value>>(&alias.mods_json) else {
                return false;
            };
            if mods.iter().any(|m| {
                m["acronym"] != "CL" && m["settings"].as_object().is_some_and(|v| !v.is_empty())
            }) {
                return false;
            }
        }
        let (x, y) = (s.hits, a.hits);
        x.n300 == y.n300
            && x.n100 == y.n100
            && x.misses == y.misses
            && match s.mode {
                Ruleset::Taiko => true,
                Ruleset::Osu => x.n50 == y.n50,
                Ruleset::Catch => x.n50 == y.n50 && x.n_katu == y.n_katu,
                Ruleset::Mania => x == y,
            }
    }

    pub fn merge(&mut self, alias: &mut Self) -> Result<(), Error> {
        if !self.same_play(alias) {
            return Err(Error::Links);
        }
        let s = &mut self.score;
        let a = &mut alias.score;
        if !s.sources.contains(&a.source) {
            s.sources.push(a.source)
        }
        a.sources.clear();
        if (s.title.is_empty()
            || s.title == "Unmatched beatmap"
            || a.title_romanized.as_ref() == Some(&s.title))
            && !a.title.is_empty()
            && a.title != "Unmatched beatmap"
        {
            s.title = std::mem::take(&mut a.title);
        }
        if (s.artist.is_empty() || a.artist_romanized.as_ref() == Some(&s.artist))
            && !a.artist.is_empty()
        {
            s.artist = std::mem::take(&mut a.artist);
        }
        if s.title_romanized.is_none() {
            s.title_romanized = a.title_romanized.take()
        }
        if s.artist_romanized.is_none() {
            s.artist_romanized = a.artist_romanized.take()
        }
        Ok(())
    }
}
