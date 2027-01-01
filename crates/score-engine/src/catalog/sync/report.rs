//! Bounded path-free views over a pinned comparison.
use super::{Error, Estimate, Report};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone, Copy, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Finding {
    Match,
    Mixed,
    Duplicate,
    Conflict,
    Unknown,
    ToLazer,
    ToStable,
}
impl Finding {
    fn label(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Mixed => "mixed",
            Self::Duplicate => "duplicate",
            Self::Conflict => "conflict",
            Self::Unknown => "unknown",
            Self::ToLazer => "toLazer",
            Self::ToStable => "toStable",
        }
    }
}

#[derive(Clone, Serialize)]
pub(super) struct Side {
    pub revision: String,
    pub copies: usize,
}
#[derive(Clone, Serialize)]
pub(super) struct Difficulty {
    pub name: String,
    pub id: Option<u32>,
    pub stable: Option<Side>,
    pub lazer: Option<Side>,
    pub finding: Finding,
}
#[derive(Clone, Serialize)]
pub(super) struct Entry {
    pub key: String,
    pub title: String,
    #[serde(rename = "titleRomanized", skip_serializing_if = "Option::is_none")]
    pub title_romanized: Option<String>,
    pub artist: String,
    pub mapper: String,
    pub finding: Finding,
    pub stable: usize,
    pub lazer: usize,
    pub difficulties: Vec<Difficulty>,
}

#[derive(Serialize, Default)]
struct Leg {
    sets: usize,
    files: Option<usize>,
    bytes: Option<u64>,
    failed: usize,
}
impl Leg {
    fn add(&mut self, value: Estimate) {
        self.sets += 1;
        match value {
            Estimate::Pending => {}
            Estimate::Failed => {
                self.failed += 1;
                self.files = None;
                self.bytes = None;
            }
            Estimate::Known(n, b) => {
                self.files = self.files.and_then(|v| v.checked_add(n));
                self.bytes = self
                    .bytes
                    .and_then(|v| v.checked_add(b))
                    .filter(|&v| v <= 9_007_199_254_740_991);
                if self.bytes.is_none() {
                    self.files = None;
                }
            }
        }
    }
}

/// Full comparison totals, independent of the visible page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    run: usize,
    token: String,
    stable: String,
    lazer: String,
    time: u64,
    sets: usize,
    matched: usize,
    held: usize,
    to_lazer: Leg,
    to_stable: Leg,
    checked: bool,
}

/// A bounded report request. The host supplies and verifies the run number.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// Host generation.
    pub run: usize,
    direction: String,
    finding: String,
    search: String,
    offset: usize,
    limit: usize,
}

#[derive(Serialize)]
struct Item {
    #[serde(flatten)]
    entry: Entry,
    #[serde(rename = "titleReading", skip_serializing_if = "Option::is_none")]
    title_reading: Option<String>,
    files: Option<usize>,
    bytes: Option<u64>,
    failed: bool,
}
/// Filtered count and a page of matching sets.
#[derive(Serialize)]
pub struct Page {
    total: usize,
    items: Vec<Item>,
}

impl Report {
    /// Describe both legs. A failed check leaves that leg's totals unknown.
    #[must_use]
    pub fn summary(&self, run: usize) -> Summary {
        let leg = || Leg {
            files: self.checked.then_some(0),
            bytes: self.checked.then_some(0),
            ..Leg::default()
        };
        let mut result = Summary {
            run,
            token: self.token.clone(),
            stable: self.pair[0].clone(),
            lazer: self.pair[1].clone(),
            time: self.time,
            sets: self.rows.len(),
            matched: 0,
            held: 0,
            to_lazer: leg(),
            to_stable: leg(),
            checked: self.checked,
        };
        for (row, &value) in self.rows.iter().zip(&self.estimates) {
            match row.entry.finding {
                Finding::Match => result.matched += 1,
                Finding::ToLazer => result.to_lazer.add(value),
                Finding::ToStable => result.to_stable.add(value),
                _ => result.held += 1,
            }
        }
        result
    }

    /// Apply direction and all search words before paging.
    /// # Errors
    /// Rejects invalid bounds and oversized responses.
    pub fn page(&self, q: &Query) -> Result<Page, Error> {
        if !(1..=32).contains(&q.limit)
            || q.search.len() > 1024
            || q.search.split_whitespace().count() > 32
            || !matches!(q.direction.as_str(), "both" | "toStable" | "toLazer")
            || !matches!(
                q.finding.as_str(),
                "all"
                    | "differences"
                    | "failed"
                    | "match"
                    | "duplicate"
                    | "mixed"
                    | "conflict"
                    | "toLazer"
                    | "toStable"
                    | "unknown"
            )
        {
            return Err(Error::Unmanaged);
        }
        let query = q.search.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let mut page = Page {
            total: 0,
            items: Vec::new(),
        };
        for (row, &value) in self.rows.iter().zip(&self.estimates) {
            let f = row.entry.finding;
            if matches!(
                (q.direction.as_str(), f),
                ("toStable", Finding::ToLazer) | ("toLazer", Finding::ToStable)
            ) {
                continue;
            }
            let failed = matches!(value, Estimate::Failed);
            let include = match q.finding.as_str() {
                "all" => true,
                "differences" => f != Finding::Match,
                "failed" => failed,
                label => {
                    label == f.label()
                        || (f == Finding::Mixed
                            && row.entry.difficulties.iter().any(|d| {
                                d.finding.label() == label
                                    && matches!(label, "conflict" | "duplicate" | "unknown")
                            }))
                }
            };
            if !include || !words.iter().all(|word| row.terms.contains(word)) {
                continue;
            }
            if page.total >= q.offset && page.items.len() < q.limit {
                let (files, bytes) = match value {
                    Estimate::Known(n, b) => (Some(n), Some(b)),
                    _ => (None, None),
                };
                page.items.push(Item {
                    entry: row.entry.clone(),
                    title_reading: crate::readings::reading(&row.entry.title),
                    files,
                    bytes,
                    failed,
                });
            }
            page.total += 1;
        }
        if serde_json::to_vec(&page)
            .map_err(|_| Error::Unmanaged)?
            .len()
            > 4 * 1024 * 1024
        {
            return Err(Error::Unmanaged);
        }
        Ok(page)
    }
}
