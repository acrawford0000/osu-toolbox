use super::{Error, Report, Status, audio, display};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

/// Last completed run and explicit coverage.
#[derive(Serialize)]
pub struct Summary {
    /// Host job generation.
    pub run: usize,
    /// Check scope, empty for all folders.
    pub scope: String,
    /// Map occurrences with a conclusive outcome.
    pub checked: usize,
    /// Occurrences with inconclusive map or audio checks.
    pub unchecked: usize,
    /// Time of the last completed operation in milliseconds.
    pub time: u64,
    /// Configured installations without usable coverage.
    pub unavailable: Vec<String>,
}

/// Filters operate on findings before paging.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Query {
    /// Report generation held by the host.
    pub run: usize,
    /// Zero-based start.
    pub offset: usize,
    /// Maximum findings.
    pub limit: usize,
    /// Finding receiving the requested copy page.
    pub detail: String,
    /// Starting offset within the selected evidence.
    pub copy_offset: usize,
    /// Display words or revision.
    pub search: String,
    /// Finding category.
    pub kind: String,
    /// Source alias.
    pub source: String,
    /// Ordering by finding or title.
    pub sort: String,
}
/// Bounded results for one revision of the report.
#[derive(Serialize)]
pub struct Page {
    /// Filtered entries before paging.
    pub total: usize,
    items: Vec<Finding>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Finding {
    copy_total: usize,
    copy_offset: usize,
    id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title_reading: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title_romanized: Option<String>,
    artist: String,
    difficulty: String,
    revision: String,
    kind: &'static str,
    source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    asset: Option<String>,
    copies: Vec<Copy>,
}
#[derive(Serialize)]
struct Copy {
    id: String,
    source: String,
    status: Status,
    reason: &'static str,
    checked: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    affected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    song: Option<AffectedSong>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AffectedSong {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title_reading: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title_romanized: Option<String>,
}
pub(super) struct Row {
    idx: usize,
    kind: &'static str,
    related: Arc<Vec<usize>>,
    cross: bool,
}

impl Report {
    /// Return only safe summary fields.
    #[must_use]
    pub fn summary(&self, run: usize) -> Summary {
        let unchecked = self.observations.iter().filter(|o| o.unchecked()).count();
        Summary {
            run,
            scope: self.scope.clone(),
            checked: self.items.len() - unchecked,
            unchecked,
            time: self.time,
            unavailable: self.unavailable.clone(),
        }
    }
    pub(super) fn group(&mut self) {
        let mut assets = HashMap::new();
        let mut revisions: HashMap<&str, Vec<usize>> = HashMap::new();
        for (idx, item) in self.items.iter().enumerate() {
            let audio = self.observations[idx].audio;
            if audio != audio::Check::Clear {
                assets
                    .entry((item.asset, audio == audio::Check::Missing))
                    .or_insert_with(Vec::new)
                    .push(idx);
            }
            revisions.entry(&item.revision).or_default().push(idx)
        }
        for ((_, missing), mut members) in assets {
            // The matching-copies finding still carries every occurrence.
            // Audio evidence needs each distinct verified difficulty just once.
            if members.len() > 1 {
                let mut seen = std::collections::HashSet::new();
                members.retain(|&i| seen.insert(self.observations[i].digest));
            }
            self.findings.push(Row {
                idx: members[0],
                kind: if missing { "audio" } else { "unchecked" },
                related: Arc::new(members),
                cross: false,
            });
        }
        for indices in revisions.into_values() {
            let indices = Arc::new(indices);
            let mut matching = HashMap::new();
            for &idx in indices.iter() {
                let o = &self.observations[idx];
                if let Some(digest) = o.digest {
                    matching.entry(digest).or_insert_with(Vec::new).push(idx);
                    continue;
                }
                let kind = match o.status {
                    Status::Changed => "changed",
                    Status::Missing => "missing",
                    _ => "unchecked",
                };
                let related = Arc::clone(&indices);
                self.findings.push(Row {
                    idx,
                    kind,
                    related,
                    cross: false,
                });
            }
            for group in matching.into_values().filter(|v| v.len() > 1) {
                let mut by_source = HashMap::new();
                for &idx in &group {
                    by_source
                        .entry(self.items[idx].source)
                        .or_insert_with(Vec::new)
                        .push(idx)
                }
                if by_source.len() > 1 {
                    self.findings.push(Row {
                        idx: group[0],
                        kind: "matching",
                        related: Arc::new(group),
                        cross: true,
                    });
                }
                for members in by_source.into_values().filter(|v| v.len() > 1) {
                    self.findings.push(Row {
                        idx: members[0],
                        kind: "matching",
                        related: Arc::new(members),
                        cross: false,
                    });
                }
            }
        }
        self.findings.sort_unstable_by_key(|row| {
            (
                match row.kind {
                    "missing" => 0,
                    "audio" => 1,
                    "changed" => 2,
                    "matching" => 3,
                    _ => 4,
                },
                row.idx,
                row.cross,
            )
        });
    }
    fn alias(&self, i: usize) -> &str {
        &self.inventory.sources[self.items[i].source]
    }
    fn is_audio(&self, row: &Row) -> bool {
        row.kind != "matching" && self.observations[row.idx].audio != audio::Check::Clear
    }
    fn asset_label(&self, row: &Row) -> Option<String> {
        let i = row.idx;
        if !self.is_audio(row) {
            return None;
        }
        let item = &self.items[i];
        let name = item.audio.as_ref().and_then(|p| p.file_name())?.to_str()?;
        Some(if self.folders[item.source].kind == "lazer" {
            format!("Store object {}…", &name[..12])
        } else {
            display(name)
        })
    }
    fn finding(&self, row: &Row, q: &Query) -> Finding {
        let idx = row.idx;
        let item = &self.items[idx];
        let is_audio = self.is_audio(row);
        let id = if row.kind == "audio" {
            format!("audio-{}", item.asset)
        } else if is_audio {
            format!("audio-unchecked-{}", item.asset)
        } else if row.kind == "matching" {
            format!("group-{idx}-{}", row.cross)
        } else {
            idx.to_string()
        };
        let first = if row.cross && !q.source.is_empty() {
            row.related
                .iter()
                .copied()
                .find(|&i| self.alias(i) == q.source)
                .unwrap_or(idx)
        } else {
            idx
        };
        let copy_total = row.related.len();
        let copy_offset = if id == q.detail {
            q.copy_offset.min((copy_total - 1) / 16 * 16)
        } else {
            0
        };
        let copies = std::iter::once(first)
            .chain(row.related.iter().copied().filter(|&n| n != first))
            .skip(copy_offset)
            .take(16)
            .map(|n| {
                let o = &self.observations[n];
                Copy {
                    id: n.to_string(),
                    source: self.alias(n).into(),
                    status: if row.kind == "audio" {
                        Status::Audio
                    } else if is_audio {
                        Status::Unchecked
                    } else {
                        o.status
                    },
                    reason: if is_audio {
                        if row.kind == "audio" {
                            "The referenced audio was absent from its accessible folder."
                        } else {
                            "The indexed audio reference could not be resolved or accessed safely."
                        }
                    } else {
                        o.reason
                    },
                    affected: is_audio.then(|| {
                        let map = &self.items[n];
                        format!("{} · {} · {}", map.title, map.difficulty, map.revision)
                    }),
                    song: if is_audio {
                        let map = &self.items[n];
                        let reading = crate::readings::reading(&map.title);
                        (reading.is_some() || map.title_romanized.is_some()).then(|| AffectedSong {
                            title: map.title.clone(),
                            title_reading: reading,
                            title_romanized: map.title_romanized.clone(),
                        })
                    } else {
                        None
                    },
                    checked: o.checked,
                }
            })
            .collect();
        Finding {
            asset: is_audio.then(|| {
                self.asset_label(row)
                    .unwrap_or_else(|| "Unresolved audio".into())
            }),
            copy_total,
            copy_offset,
            id,
            title: item.title.clone(),
            title_reading: crate::readings::reading(&item.title),
            title_romanized: item.title_romanized.clone(),
            artist: item.artist.clone(),
            difficulty: item.difficulty.clone(),
            revision: item.revision.clone(),
            kind: row.kind,
            source: self.alias(first).into(),
            copies,
        }
    }
    /// Filter diagnostic results in native memory, without sending file references.
    /// # Errors
    /// Rejects unbounded or malformed requests.
    pub fn page(&self, q: &Query) -> Result<Page, Error> {
        if !(1..=50).contains(&q.limit)
            || q.detail.len() > 64
            || !q.copy_offset.is_multiple_of(16)
            || q.search.len() > 1024
            || q.search.split_whitespace().count() > 32
            || q.source.len() > 64
            || !matches!(
                q.kind.as_str(),
                "" | "missing" | "audio" | "changed" | "matching" | "unchecked" | "shared"
            )
            || !matches!(q.sort.as_str(), "" | "title" | "descending")
        {
            return Err(Error::Unmanaged);
        }
        let search = q.search.to_lowercase();
        let mut rows: Vec<_> = self
            .findings
            .iter()
            .filter(|row| {
                if row.cross != (q.kind == "shared")
                    || (!row.cross && !q.kind.is_empty() && q.kind != row.kind)
                {
                    return false;
                }
                if !q.source.is_empty()
                    && self.alias(row.idx) != q.source
                    && !(row.cross && row.related.iter().any(|&n| self.alias(n) == q.source))
                {
                    return false;
                }
                if search.is_empty() {
                    return true;
                }
                let is_audio = self.is_audio(row);
                let asset = self.asset_label(row).unwrap_or_default().to_lowercase();
                let indices = if is_audio {
                    row.related.as_slice()
                } else {
                    std::slice::from_ref(&row.idx)
                };
                indices.iter().any(|&idx| {
                    let i = &self.items[idx];
                    let text = format!(
                        "{} {} {} {} {}",
                        i.title,
                        i.artist,
                        i.difficulty,
                        i.revision,
                        i.title_romanized.as_deref().unwrap_or_default()
                    )
                    .to_lowercase();
                    // Keep the match scoped to one affected difficulty, even for
                    // grouped audio. A reading is only needed if a term misses.
                    let mut alias = None;
                    search.split_whitespace().all(|word| {
                        text.contains(word)
                            || asset.contains(word)
                            || alias
                                .get_or_insert_with(|| crate::readings::compact(&i.title))
                                .as_ref()
                                .is_some_and(|name| name.contains(word))
                    })
                })
            })
            .collect();
        if !q.sort.is_empty() {
            rows.sort_by_key(|r| &self.items[r.idx].title);
            if q.sort == "descending" {
                rows.reverse()
            }
        }
        Ok(Page {
            total: rows.len(),
            items: rows
                .into_iter()
                .skip(q.offset)
                .take(q.limit)
                .map(|r| self.finding(r, q))
                .collect(),
        })
    }
}
