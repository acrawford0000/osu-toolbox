//! Rank references to local recordings. Only page-sized batches reach file verification.
use super::{Error, Filter, ReplayAttempt, ReplayComparison, ReplayModFilter, sql};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::{cmp::Ordering, sync::Arc};

/// Recorded play fields available to all replay pickers.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ReplaySort {
    /// UTC play timestamp, independent of export time.
    #[default]
    Date,
    /// Verified performance from the selected calculator.
    Pp,
    /// Miss count in the recording or imported score.
    Misses,
    /// Accuracy percentage.
    Accuracy,
    /// Achieved highest combo.
    Combo,
    /// Raw score in the recording's scoring system.
    Score,
    /// Modded star rating from the selected calculator.
    Stars,
}

/// Newest plays first by default. Unknown values always sort last.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplayOrder {
    /// Primary comparison field.
    pub by: ReplaySort,
    /// Reverse the usual high-to-low numerical order.
    pub ascending: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Item {
    History(i64),
    Export(usize),
}

pub(super) struct Candidate {
    pub item: Item,
    value: Option<f64>,
    pub date: Option<DateTime<Utc>>,
}

impl Candidate {
    fn new(item: Item, date: &str, value: Option<f64>) -> Self {
        Self {
            item,
            value: value.filter(|n| n.is_finite()),
            date: DateTime::parse_from_rfc3339(date).ok().map(|d| d.to_utc()),
        }
    }

    pub fn export(index: usize, attempt: &ReplayAttempt, by: ReplaySort) -> Self {
        let value = match by {
            ReplaySort::Date => None,
            ReplaySort::Pp => attempt.pp,
            ReplaySort::Stars => attempt.stars,
            ReplaySort::Accuracy => attempt.accuracy,
            ReplaySort::Combo => Some(attempt.combo.into()),
            ReplaySort::Score => Some(attempt.raw_score.into()),
            ReplaySort::Misses => Some(attempt.misses.into()),
        };
        Self::new(Item::Export(index), &attempt.date, value)
    }

    pub fn history(
        row: &rusqlite::Row<'_>,
        by: ReplaySort,
        lazer: bool,
        comparisons: &[ReplayComparison],
        mods: Option<&ReplayModFilter>,
        rating: bool,
    ) -> Result<Option<Self>, Error> {
        let unfiltered = comparisons.is_empty() && mods.is_none();
        let item = Item::History(row.get(0).map_err(sql)?);
        let date = row
            .get_ref(1)
            .map_err(sql)?
            .as_str_or_null()
            .map_err(|_| Error::Unmanaged)?
            .unwrap_or_default();
        let value = if !rating && unfiltered {
            row.get(2).map_err(sql)?
        } else if unfiltered
            && lazer
            && matches!(
                row.get_ref("input_key").map_err(sql)?,
                rusqlite::types::ValueRef::Null
            )
        {
            // Keep the fast path for uncalculated scores when only sorting.
            None
        } else {
            let data = row
                .get_ref(2)
                .map_err(sql)?
                .as_str()
                .map_err(|_| Error::Unmanaged)?;
            let mut score: crate::library::Score =
                serde_json::from_str(data).map_err(|_| Error::Unmanaged)?;
            if let Some(mods) = mods {
                let legacy;
                let display = if score.mods_display.trim().is_empty() {
                    legacy = super::super::legacy_mod_text(score.mods);
                    &legacy
                } else {
                    &score.mods_display
                };
                if !mods.matches(display, score.mode) {
                    return Ok(None);
                }
            }
            if rating {
                crate::calculators::project_joined_play(&mut score, row, lazer);
            }
            if !comparisons.is_empty() {
                let stats = if comparisons.iter().any(|term| !term.needs_rating()) {
                    score.played_difficulty()
                } else {
                    None
                };
                if !comparisons
                    .iter()
                    .all(|term| term.matches(score.stars, stats))
                {
                    return Ok(None);
                }
            }
            match by {
                ReplaySort::Date => None,
                ReplaySort::Pp => score.pp,
                ReplaySort::Stars => score.stars,
                ReplaySort::Accuracy => score.accuracy,
                ReplaySort::Combo => Some(score.combo.into()),
                ReplaySort::Score => Some(score.raw_score.into()),
                ReplaySort::Misses => Some(score.misses.into()),
            }
        };
        Ok(Some(Self::new(item, date, value)))
    }
}

impl ReplaySort {
    /// Only join calculator tables when the chosen field requires that projection.
    pub(super) fn projection(self, lazer: bool) -> (&'static str, &'static str) {
        match self {
            Self::Date => ("NULL", ""),
            Self::Pp | Self::Stars if lazer => (
                "s.data,r.input_key,r.data AS result_data,m.data AS native_input",
                "LEFT JOIN calculator_results r ON r.score_id=s.id AND r.engine=?5
                 LEFT JOIN metadata m ON m.key='lazer-input:' || r.score_id",
            ),
            Self::Pp | Self::Stars => ("s.data", ""),
            Self::Accuracy => ("json_extract(s.data,'$.accuracy')", ""),
            Self::Combo => ("json_extract(s.data,'$.combo')", ""),
            Self::Score => ("json_extract(s.data,'$.rawScore')", ""),
            Self::Misses => ("json_extract(s.data,'$.misses')", ""),
        }
    }
}

fn present_first<T>(a: Option<T>, b: Option<T>, cmp: impl FnOnce(T, T) -> Ordering) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => cmp(x, y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

impl ReplayOrder {
    pub(super) fn rank(self, mut candidates: Vec<Candidate>) -> Arc<[Item]> {
        candidates.sort_unstable_by(|a, b| {
            present_first(a.value, b.value, |x, y| {
                if self.ascending {
                    x.total_cmp(&y)
                } else {
                    y.total_cmp(&x)
                }
            })
            .then_with(|| {
                present_first(a.date, b.date, |x, y| {
                    if self.by == ReplaySort::Date && self.ascending {
                        x.cmp(&y)
                    } else {
                        y.cmp(&x)
                    }
                })
            })
            .then_with(|| a.item.cmp(&b.item))
        });
        candidates.into_iter().map(|row| row.item).collect()
    }
}

// One bounded ranking per open profile. Never retain scores, recordings or artwork.
// Page reads still probe the live files and project current values.
pub(crate) struct RankCache {
    pub(super) key: RankKey,
    pub(super) items: Arc<[Item]>,
}

#[derive(PartialEq)]
pub(super) struct RankKey {
    comparisons: Vec<ReplayComparison>,
    mods: Option<ReplayModFilter>,
    revision: String,
    order: ReplayOrder,
    terms: Vec<String>,
    player: Option<String>,
    mode: Option<u8>,
    kind: Option<String>,
    hash: Option<String>,
    origin: Option<String>,
}

impl RankKey {
    pub fn new(
        revision: &str,
        order: ReplayOrder,
        filter: &Filter<'_>,
        origin: Option<&str>,
    ) -> Self {
        Self {
            revision: revision.to_owned(),
            order,
            terms: filter.query.clone(),
            comparisons: filter.comparisons.to_vec(),
            mods: filter.mods.cloned(),
            player: filter.player.as_ref().map(|player| player.label.clone()),
            mode: filter.mode,
            kind: filter.kind.map(str::to_owned),
            hash: filter.hash.map(str::to_owned),
            origin: origin.map(str::to_owned),
        }
    }
}
