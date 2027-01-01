//! Client-independent records for displaying a saved play.
//!
//! Rules and fields follow osu-score-explorer d4c00c2, src-tauri/src/library.rs
//! (GPL-3.0). Hit arithmetic widens every input before adding or weighting it.

#[cfg(feature = "calculator")]
mod calculation;
#[cfg(feature = "native")]
pub mod native;
#[cfg(feature = "readings")]
mod readings;
#[cfg(feature = "calculator")]
pub use calculation::{CalculationInput, LAZER_OVERLAY, LAZER_ROSU, STABLE_ROSU};
#[cfg(feature = "readings")]
pub use readings::title_reading;

/// The four official ruleset IDs in saved libraries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(try_from = "u8", into = "u8")
)]
#[repr(u8)]
pub enum Ruleset {
    /// osu!standard.
    Osu = 0,
    /// osu!taiko.
    Taiko = 1,
    /// osu!catch.
    Catch = 2,
    /// osu!mania.
    Mania = 3,
}

impl TryFrom<u8> for Ruleset {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Osu),
            1 => Ok(Self::Taiko),
            2 => Ok(Self::Catch),
            3 => Ok(Self::Mania),
            _ => Err("unsupported ruleset"),
        }
    }
}

impl From<Ruleset> for u8 {
    fn from(value: Ruleset) -> Self {
        value as Self
    }
}

/// Client that recorded or imported a play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "lowercase")
)]
pub enum Client {
    /// osu!stable.
    Stable,
    /// osu!lazer, including imported legacy plays.
    Lazer,
}

impl Client {
    /// Display name of the game that recorded or imported a play.
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "osu!stable",
            Self::Lazer => "osu!lazer",
        }
    }
}

/// Selected performance calculator, independent of the client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "lowercase")
)]
pub enum Calculator {
    /// Original results stored on the score.
    #[default]
    Rosu,
    /// Versioned lazer result overlay.
    Lazer,
}

/// Judgements stored for a play, interpreted according to its ruleset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Hits {
    /// Great hits or caught fruits.
    pub n300: u32,
    /// 100s or caught droplets.
    pub n100: u32,
    /// 50s or caught tiny droplets.
    pub n50: u32,
    /// Perfect judgements in mania.
    #[cfg_attr(feature = "serde", serde(default))]
    pub n_geki: u32,
    /// Good judgements in mania or missed tiny droplets in catch.
    #[cfg_attr(feature = "serde", serde(default))]
    pub n_katu: u32,
    /// Missed objects.
    pub misses: u32,
}

impl Hits {
    /// Compute the stable percentage, returning `None` without any relevant judgements.
    /// Lazer's additional judgements cannot be reconstructed from these fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use osu_scores::{Hits, Ruleset};
    /// let hits = Hits { n300: 9, n100: 1, ..Hits::default() };
    /// assert_eq!(hits.stable_accuracy(Ruleset::Taiko), Some(95.0));
    /// ```
    #[must_use]
    pub fn stable_accuracy(self, mode: Ruleset) -> Option<f64> {
        // Even six u32::MAX counts weighted by 300 are exact integers in f64.
        let [great, ok, meh, perfect, good, miss] = [
            self.n300,
            self.n100,
            self.n50,
            self.n_geki,
            self.n_katu,
            self.misses,
        ]
        .map(f64::from);
        let (earned, possible) = match mode {
            Ruleset::Osu => (
                300. * great + 100. * ok + 50. * meh,
                300. * (great + ok + meh + miss),
            ),
            Ruleset::Taiko => (2. * great + ok, 2. * (great + ok + miss)),
            Ruleset::Catch => (great + ok + meh, great + ok + meh + good + miss),
            Ruleset::Mania => (
                300. * (great + perfect) + 200. * good + 100. * ok + 50. * meh,
                300. * (great + perfect + good + ok + meh + miss),
            ),
        };
        (possible > 0.).then(|| earned / possible * 100.)
    }
}

/// Displayable score data. Excludes paths, credentials, replay and calculator inputs.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "camelCase")
)]
#[non_exhaustive]
pub struct Score {
    /// Unique canonical play ID in the selected library.
    pub id: String,
    /// Exact map revision. An empty hash must never link separate attempts.
    pub map_hash: String,
    /// Settings distinguish plays with the same displayed mods but different rates.
    #[cfg_attr(feature = "serde", serde(default))]
    pub mods_json: String,
    /// Recorded player name.
    pub player: String,
    /// RFC 3339 timestamp with offset.
    pub date: String,
    /// Ruleset of the play.
    pub mode: Ruleset,
    /// Beatmap title.
    pub title: String,
    /// Alternative romanized title.
    pub title_romanized: Option<String>,
    /// Performing artist.
    pub artist: String,
    /// Alternative romanized artist.
    pub artist_romanized: Option<String>,
    /// Difficulty name.
    pub difficulty: String,
    /// Beatmap creator.
    pub mapper: String,
    /// Legacy mod flags.
    pub mods: u32,
    /// Display text from the client, empty for legacy flags.
    #[cfg_attr(feature = "serde", serde(default))]
    pub mods_display: String,
    /// Counts of each judgement.
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub hits: Hits,
    /// Highest combo achieved.
    pub combo: u32,
    /// Maximum possible combo, when known.
    pub max_combo: Option<u32>,
    /// Stored score before any presentation formatting.
    pub raw_score: u32,
    /// Percentage from 0 to 100, when known.
    pub accuracy: Option<f64>,
    /// Whether the play achieved a full combo.
    pub fc: bool,
    /// Whether the play achieved perfect accuracy.
    pub ss: bool,
    /// Beatmap star rating, when known.
    pub stars: Option<f64>,
    /// Performance points, when known.
    pub pp: Option<f64>,
    /// Estimated full-combo performance points.
    pub fc_pp: Option<f64>,
    /// Source of the canonical record.
    pub source: Client,
    /// Distinct clients represented by this canonical play.
    #[cfg_attr(feature = "serde", serde(skip_deserializing))]
    pub sources: Vec<Client>,
    /// True only for plays using native lazer scoring.
    #[cfg_attr(feature = "serde", serde(default))]
    pub gameplay_lazer: bool,
    /// Calculator used for the displayed points.
    #[cfg_attr(feature = "serde", serde(skip_deserializing))]
    pub calculator: Calculator,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_modes_match_legacy_judgements() {
        let samples = [
            (Ruleset::Osu, [9, 1, 0, 0, 0, 0], 2800. / 3000. * 100.),
            (Ruleset::Taiko, [9, 1, 0, 0, 0, 0], 95.),
            (Ruleset::Catch, [8, 1, 0, 0, 1, 0], 90.),
            (Ruleset::Mania, [1, 0, 0, 8, 1, 0], 2900. / 3000. * 100.),
        ];
        for (mode, [n300, n100, n50, n_geki, n_katu, misses], percent) in samples {
            let hits = Hits {
                n300,
                n100,
                n50,
                n_geki,
                n_katu,
                misses,
            };
            assert_eq!(hits.stable_accuracy(mode), Some(percent));
            assert_eq!(Hits::default().stable_accuracy(mode), None);
            let max = Hits {
                n300: u32::MAX,
                misses: u32::MAX,
                ..Hits::default()
            };
            assert_eq!(max.stable_accuracy(mode), Some(50.));
            assert_eq!(Ruleset::try_from(u8::from(mode)), Ok(mode));
        }
        assert!(Ruleset::try_from(4).is_err());
    }
}
