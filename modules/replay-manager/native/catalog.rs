use super::lists::Lists;
use std::{collections::BTreeSet, path::PathBuf};

const PAGE: usize = 12;
const SIZES: [usize; 3] = [PAGE, 24, 48];

#[derive(Default)]
pub(super) struct Recording {
    pub copies: Vec<Occurrence>,
    pub chosen: Option<usize>,
    pub key: String,
    pub revision: String,
    pub title: String,
    pub artist: String,
    pub difficulty: String,
    pub mods: String,
    pub name: String,
    pub available: Option<bool>,
    pub file: String,
    pub player: String,
    pub stats: String,
    pub detail: String,
    pub search: String,
    pub ticks: u64,
    pub mode: i32,
    pub stars: Option<f64>,
    pub pp: Option<f64>,
    pub misses: u32,
    pub n100: u32,
    pub n50: u32,
    pub n_katu: u32,
    pub combo: u32,
    pub accuracy: Option<f64>,
}

#[derive(Default)]
pub(super) struct Catalog {
    pub advanced: crate::play_filters::ReplaySearch,
    pub lists: Lists,
    pub sources: Sources,
    pub installations: Vec<String>,
    pub rows: Vec<Recording>,
    pub matches: Vec<usize>,
    pub selected: BTreeSet<usize>,
    pub offset: usize,
    pub(super) size_index: usize,
}

#[derive(Default)]
pub(super) struct Resume {
    pub selected: BTreeSet<String>,
    pub offset: usize,
    size_index: usize,
    pub inspected: Option<String>,
    pub installation: Option<String>,
    choices: std::collections::BTreeMap<String, Option<Location>>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Location {
    File(PathBuf),
    Registered(String),
}

pub(super) struct Occurrence {
    pub location: Location,
    pub file: String,
    pub installation: String,
    pub client: &'static str,
    pub origin: &'static str,
}

impl Occurrence {
    pub fn manual(path: PathBuf, lazer: bool) -> Self {
        Self {
            file: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            location: Location::File(path),
            installation: String::new(),
            client: if lazer { "lazer" } else { "stable" },
            origin: "manual",
        }
    }

    pub fn label(&self) -> String {
        match &self.location {
            Location::File(path) => format!("{} · {}", self.client, path.display()),
            Location::Registered(_) => {
                format!("{} · {} · {}", self.installation, self.origin, self.file)
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Sources {
    pub installation: Option<String>,
    pub client: Option<&'static str>,
    pub origin: Option<&'static str>,
}

impl Sources {
    fn matches(&self, row: &Recording, query: &str) -> bool {
        let common = query
            .split_whitespace()
            .all(|term| row.search.contains(term));
        if common && self.client.is_none() && self.origin.is_none() && self.installation.is_none() {
            return true;
        }
        row.copies.iter().any(|copy| {
            self.client.is_none_or(|v| v == copy.client)
                && self.origin.is_none_or(|v| v == copy.origin)
                && self
                    .installation
                    .as_ref()
                    .is_none_or(|v| v == &copy.installation)
                && (common || {
                    let file = copy.file.to_lowercase();
                    query
                        .split_whitespace()
                        .all(|term| row.search.contains(term) || file.contains(term))
                })
        })
    }
}

impl Recording {
    pub fn chosen_copy(&self) -> Option<&Occurrence> {
        self.copies.get(self.chosen?)
    }

    pub fn group(rows: Vec<Self>, resume: &Resume) -> Vec<Self> {
        let mut ids = std::collections::BTreeMap::<String, usize>::new();
        let mut groups = Vec::<Self>::new();
        for mut row in rows {
            if let Some(&i) = ids.get(&row.key) {
                let first = &mut groups[i];
                for copy in row.copies {
                    if !first.copies.iter().any(|p| p.location == copy.location) {
                        first.copies.push(copy);
                    }
                }
            } else {
                ids.insert(row.key.clone(), groups.len());
                row.chosen = None;
                groups.push(row);
            }
        }
        for row in &mut groups {
            row.chosen = match resume.choices.get(&row.key) {
                Some(Some(path)) => row.copies.iter().position(|p| &p.location == path),
                Some(None) => None,
                None => (row.copies.len() == 1).then_some(0),
            };
        }
        groups
    }
}
impl Catalog {
    pub fn size(&self) -> usize {
        SIZES[self.size_index]
    }

    pub fn resize(&mut self, index: usize, current: i32) -> Option<usize> {
        let inspected = (current >= 0 && (current as usize) < self.page().len())
            .then(|| self.offset + current as usize);
        if index < SIZES.len() {
            self.size_index = index;
            self.offset = inspected.unwrap_or(self.offset) / self.size() * self.size();
        }
        inspected.map(|i| i - self.offset)
    }

    pub fn resume(&self, index: i32) -> Resume {
        Resume {
            selected: self.selected_keys(),
            installation: self.sources.installation.clone(),
            offset: self.offset,
            size_index: self.size_index,
            inspected: self
                .page()
                .get(index as usize)
                .map(|&i| self.rows[i].key.clone()),
            choices: self
                .rows
                .iter()
                .map(|r| (r.key.clone(), r.chosen_copy().map(|c| c.location.clone())))
                .collect(),
        }
    }

    pub fn restore(&mut self, resume: &Resume) -> Option<usize> {
        let pos = resume.inspected.as_ref().and_then(|key| {
            self.matches
                .iter()
                .position(|&id| self.rows[id].key == *key)
        });
        let target = pos
            .unwrap_or(resume.offset)
            .min(self.matches.len().saturating_sub(1));
        self.size_index = resume.size_index;
        self.offset = target / self.size() * self.size();
        self.selected = self
            .matches
            .iter()
            .copied()
            .filter(|&id| resume.selected.contains(&self.rows[id].key))
            .collect();
        pos.map(|p| p % self.size())
    }

    pub fn filter(&mut self, search: &str, mode: i32, order: i32) {
        let query = search.to_lowercase();
        let list = self.lists.current();
        self.matches = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let date = (!self.advanced.filters.from.is_empty()
                    || !self.advanced.filters.through.is_empty())
                .then(|| timestamp(r.ticks));
                (match self.lists.section {
                    1 => self.lists.favorites.contains(&r.key),
                    2 => r.copies.len() > 1,
                    _ => true,
                }) && list.is_none_or(|l| l.keys.contains(&r.key))
                    && (mode == 0 || r.mode == mode)
                    && self.sources.matches(r, &query)
                    && self.advanced.accepts(crate::play_filters::Facts {
                        stars: r.stars,
                        pp: r.pp,
                        accuracy: r.accuracy,
                        mode: r.mode.saturating_sub(1) as usize,
                        misses: r.misses,
                        n100: r.n100,
                        n50: r.n50,
                        n_katu: r.n_katu,
                        ss: r.accuracy == Some(100.),
                        date: date.as_deref().unwrap_or_default(),
                        mods: &r.mods,
                    })
            })
            .map(|(i, _)| i)
            .collect();
        self.matches.sort_by(|&a, &b| {
            let (a, b) = (&self.rows[a], &self.rows[b]);
            match order {
                1 => a.ticks.cmp(&b.ticks),
                2 => b
                    .accuracy
                    .unwrap_or(-1.)
                    .total_cmp(&a.accuracy.unwrap_or(-1.)),
                3 => b.combo.cmp(&a.combo),
                4 => b
                    .stars
                    .partial_cmp(&a.stars)
                    .unwrap_or(std::cmp::Ordering::Equal),
                5 => a
                    .stars
                    .unwrap_or(f64::INFINITY)
                    .total_cmp(&b.stars.unwrap_or(f64::INFINITY)),
                6 => b.pp.partial_cmp(&a.pp).unwrap_or(std::cmp::Ordering::Equal),
                _ => b.ticks.cmp(&a.ticks),
            }
        });
        self.offset = 0;
    }

    pub fn missing(&self) -> BTreeSet<String> {
        let mut missing = self
            .lists
            .current()
            .map(|l| l.keys.clone())
            .unwrap_or_default();
        for row in &self.rows {
            missing.remove(&row.key);
        }
        missing
    }

    pub fn selected_keys(&self) -> BTreeSet<String> {
        self.selected
            .iter()
            .filter_map(|&id| self.rows.get(id))
            .map(|r| r.key.clone())
            .collect()
    }

    pub fn page(&self) -> &[usize] {
        &self.matches[self.offset..self.matches.len().min(self.offset + self.size())]
    }

    pub fn select_page(&mut self) {
        let size = self.size();
        self.selected
            .extend(self.matches.iter().skip(self.offset).take(size).copied());
    }
}

// The replay timestamp counts 100 ns intervals since 0001-01-01 UTC.
pub(super) fn timestamp(ticks: u64) -> String {
    if ticks == 0 {
        return "Unknown date".into();
    }
    let minutes = ticks / 600_000_000;
    let days = minutes / 1440;
    let mut year = 1 + days / 146_097 * 400;
    let mut day = days % 146_097;
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    loop {
        let length = if leap(year) { 366 } else { 365 };
        if day < length {
            break;
        }
        year += 1;
        day -= length;
    }
    let lengths = [
        31,
        if leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 1;
    for length in lengths {
        if day < length {
            break;
        }
        month += 1;
        day -= length;
    }
    format!(
        "{year:04}-{month:02}-{:02} {:02}:{:02} UTC",
        day + 1,
        minutes / 60 % 24,
        minutes % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_tracks_inspection_marks_and_refresh() {
        let mut c = Catalog {
            rows: (0..51)
                .map(|i| Recording {
                    key: i.to_string(),
                    ..Default::default()
                })
                .collect(),
            matches: (0..51).collect(),
            offset: 36,
            ..Default::default()
        };
        c.select_page();
        assert_eq!(c.resize(2, 7), Some(43));
        assert_eq!(c.page().len(), 48);
        assert_eq!(c.selected.len(), 12);
        let saved = c.resume(43);
        c.resize(0, -1);
        assert_eq!(c.restore(&saved), Some(43));
        assert_eq!(c.resize(1, 43), Some(19));
        assert_eq!(c.offset, 24);
        c.resize(0, -1);
        assert_eq!(c.offset, 24);
    }

    #[test]
    fn renamed_and_unavailable_members() -> Result<(), &'static str> {
        let mut c = Catalog::default();
        let key = "0".repeat(64);
        c.lists
            .edit("create", "List", 0, BTreeSet::from([key.clone()]))?;
        assert_eq!(c.missing().len(), 1);
        c.rows.push(Recording {
            file: "renamed.osr".into(),
            key,
            ..Default::default()
        });
        c.rows.push(Recording {
            file: "other.osr".into(),
            key: "1".repeat(64),
            ..Default::default()
        });
        c.filter("", 0, 0);
        assert_eq!(c.page(), &[0]);
        assert!(c.missing().is_empty());
        Ok(())
    }

    #[test]
    fn grouped_copies_preserve_choice_and_page_on_return() {
        let row = |i: u64, name: &str| Recording {
            key: i.to_string(),
            copies: vec![Occurrence::manual(name.into(), false)],
            ticks: i,
            ..Default::default()
        };
        let make = || {
            (0..27)
                .map(|i| row(i, "original.osr"))
                .chain([row(14, "second.osr")])
                .collect()
        };
        let mut c = Catalog {
            rows: Recording::group(make(), &Resume::default()),
            ..Default::default()
        };
        assert_eq!(c.rows.len(), 27);
        assert!(c.rows[14].chosen_copy().is_none());
        c.rows[14].chosen = Some(1);
        c.filter("", 0, 1);
        c.offset = PAGE;
        c.selected.insert(14);
        let resume = c.resume(2);
        c.rows = Recording::group(make(), &resume);
        c.filter("", 0, 1);
        assert_eq!(c.restore(&resume), Some(2));
        assert_eq!(c.offset, PAGE);
        assert!(c.selected.contains(&14));
        assert_eq!(c.rows[14].chosen, Some(1));
        c.lists.section = 2;
        c.filter("original second", 0, 1);
        assert!(c.page().is_empty());
        c.filter("second", 0, 1);
        assert_eq!(c.page(), &[14]);
        c.lists.section = 1;
        c.lists.favorites.insert("14".into());
        c.filter("", 0, 1);
        assert_eq!(c.page(), &[14]);
        c.rows = Recording::group(vec![row(14, "original.osr")], &resume);
        assert!(c.rows[0].chosen_copy().is_none());
        c.filter("", 0, 1);
        assert_eq!(c.restore(&resume), Some(0));
        c.rows.clear();
        c.filter("", 0, 1);
        assert_eq!(c.restore(&resume), None);
        assert_eq!(c.offset, 0);
    }
    #[test]
    fn source_and_filename_must_match_one_occurrence() {
        let mut c = Catalog::default();
        c.rows.push(Recording {
            search: "alpha".into(),
            copies: vec![
                Occurrence::manual("manual.osr".into(), false),
                Occurrence {
                    location: Location::Registered("id".into()),
                    installation: "Lazer 2".into(),
                    origin: "history",
                    client: "lazer",
                    file: "score.osr".into(),
                },
            ],
            ..Default::default()
        });
        c.sources.installation = Some("Lazer 2".into());
        c.filter("alpha manual", 0, 0);
        assert!(c.page().is_empty());
        c.sources.client = Some("stable");
        c.filter("", 0, 0);
        assert!(c.page().is_empty());
        c.sources.client = Some("lazer");
        c.sources.origin = Some("exports");
        c.filter("", 0, 0);
        assert!(c.page().is_empty());
        c.sources.origin = Some("history");
        c.filter("ALPHA SCORE", 0, 0);
        assert_eq!(c.page(), &[0]);
        c.sources = Sources::default();
        c.filter("manual", 0, 0);
        assert_eq!(c.page(), &[0]);
    }

    #[test]
    fn dates() {
        assert_eq!(timestamp(0), "Unknown date");
        assert_eq!(timestamp(621_355_968_000_000_000), "1970-01-01 00:00 UTC");
        assert_eq!(timestamp(630_873_792_000_000_000), "2000-02-29 00:00 UTC");
        assert_eq!(timestamp(3_155_378_975_999_999_999), "9999-12-31 23:59 UTC");
    }

    #[test]
    fn filter_then_page_and_accumulate() {
        let mut c = Catalog::default();
        for ticks in 0..27 {
            c.rows.push(Recording {
                mode: if ticks % 2 == 0 { 1 } else { 2 },
                ticks,
                search: "alpha map".into(),
                ..Default::default()
            });
        }
        c.filter("MAP alp", 1, 0);
        assert_eq!(c.page()[0], 26);
        c.select_page();
        c.offset = PAGE;
        assert_eq!(c.page(), &[2, 0]);
        c.select_page();
        c.filter("", 1, 1);
        assert_eq!(c.page()[0], 0);
        assert_eq!(c.selected.len(), 14);
        c.filter("absent", 0, 1);
        assert!(c.page().is_empty());
    }

    #[test]
    fn modded_ratings_filter_before_paging_and_unknown_sorts_last() {
        let mut c = Catalog::default();
        for i in 0..27 {
            c.rows.push(Recording {
                stars: (i != 0).then_some((i - 1) as f64),
                pp: Some(10. * i as f64),
                mods: if i == 26 { "HDHR" } else { "NM" }.into(),
                ticks: 100 - i as u64,
                ..Default::default()
            });
        }
        c.filter("", 0, 5);
        assert_eq!((c.matches[0], c.matches[26]), (1, 0));
        c.filter("", 0, 4);
        assert_eq!((c.matches[0], c.matches[26]), (26, 0));
        c.advanced.filters.bounds[0] = Some(25.);
        c.advanced.filters.mods = "HR".into();
        c.advanced.filters.matching = 1;
        c.filter("", 0, 0);
        assert_eq!(c.page(), &[26]);
        c.advanced.filters.matching = 2;
        c.filter("", 0, 0);
        assert!(c.matches.is_empty());
    }
}
