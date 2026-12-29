use super::{Play, ScoreExplorerState, Toolbox};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model, ModelRc, SharedString};
use std::{
    io::{self, Write},
    path::Path,
    sync::mpsc::SyncSender,
};

const FILE: &str = "score-searches-v1.json";
const LIMIT: usize = 512 * 1024;
const INVALID: &str = "Check numeric limits, mod pairs and dates (YYYY-MM-DD).";

#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Filters {
    // UI field pairs in order: stars, PP, accuracy.
    bounds: [Option<f64>; 6],
    misses: Option<u32>,
    non300: Option<u32>,
    from: String,
    through: String,
    mods: String,
    matching: i32,
}

fn parse<T: std::str::FromStr>(s: &str) -> Result<Option<T>, &'static str> {
    (!s.trim().is_empty())
        .then(|| s.trim().parse().map_err(|_| INVALID))
        .transpose()
}

impl Filters {
    fn valid(&self) -> bool {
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

    fn fields(&self) -> ModelRc<SharedString> {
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

    pub(super) fn read(fields: ModelRc<SharedString>, matching: i32) -> Result<Self, &'static str> {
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
        filters.valid().then_some(filters).ok_or(INVALID)
    }

    pub(super) fn current(state: &ScoreExplorerState<'_>) -> Self {
        Self::read(state.get_limits(), state.get_matching()).unwrap_or_default()
    }

    pub(super) fn matches(&self, p: &Play) -> bool {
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
            let Some(day) = p.date.get(..10) else {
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
        let actual = p.mods().to_ascii_uppercase();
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    name: String,
    query: String,
    player: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sample_player: Option<String>,
    client: i32,
    mode: i32,
    outcome: i32,
    order: i32,
    reverse: bool,
    filters: Filters,
}

impl Saved {
    fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name.trim() == self.name
            && !self.name.contains(char::is_control)
            && self.name.encode_utf16().count() <= 80
            && self.query.chars().count() <= 512
            && self.player.as_ref().is_none_or(|s| s.len() <= 512)
            && (0..=2).contains(&self.client)
            && (0..=4).contains(&self.mode)
            && (0..=6).contains(&self.outcome)
            && (0..=8).contains(&self.order)
            && self.filters.valid()
    }

    fn capture(s: &ScoreExplorerState<'_>, name: String, filters: Filters) -> Self {
        let imported = s.get_imported();
        let source = s.get_source();
        Self {
            name,
            filters,
            query: s.get_query().to_string(),
            sample_player: if !imported && s.get_sample_player() > 0 {
                s.get_sample_players()
                    .row_data(s.get_sample_player() as usize)
                    .map(|v| v.to_string())
            } else {
                None
            },
            player: if imported && source > 0 {
                s.get_players()
                    .row_data(source as usize)
                    .map(|v| v.to_string())
            } else {
                None
            },
            client: if imported { s.get_client() } else { source },
            mode: s.get_mode(),
            outcome: outcome(imported, s.get_draft_outcome()),
            order: sort_key(imported, s.get_order()),
            reverse: s.get_reverse(),
        }
    }

    fn restore(self, s: &ScoreExplorerState<'_>) -> Result<(), &'static str> {
        let player = if let Some(name) = self.player {
            if !s.get_imported() {
                return Err("Open imported scores to use this player search.");
            }
            s.get_players()
                .iter()
                .skip(1)
                .position(|v| v.as_str() == name)
                .ok_or("The player in this search is no longer in the open library.")?
                as i32
                + 1
        } else {
            0
        };
        let sample_player = if let Some(name) = self.sample_player {
            if s.get_imported() {
                return Err("Open the sample to use this player search.");
            }
            s.get_sample_players()
                .iter()
                .skip(1)
                .position(|v| v.as_str() == name)
                .ok_or("Sample player unavailable.")? as i32
                + 1
        } else {
            0
        };
        s.invoke_visit(-1, Default::default(), -1);
        s.set_sample_player(sample_player);
        s.set_source(if s.get_imported() {
            player
        } else {
            self.client
        });
        s.set_client(self.client);
        s.set_mode(self.mode);
        s.set_outcome(outcome(s.get_imported(), self.outcome));
        s.set_order(sort_index(s.get_imported(), self.order));
        s.set_reverse(self.reverse);
        s.set_query(self.query.into());
        s.set_period("".into());
        s.set_view(0);
        apply(s, &self.filters);
        Ok(())
    }
}

fn apply(s: &ScoreExplorerState<'_>, f: &Filters) {
    s.set_limits(f.fields());
    s.set_matching(f.matching);
    s.set_filtered(*f != Filters::default());
    s.set_editing_filters(false);
    s.invoke_refresh(0);
}

pub(super) enum Edit {
    List,
    Save(Box<Saved>),
    Remove(String),
    Open(String),
}

fn update(root: &Path, edit: Edit) -> io::Result<(Vec<String>, Option<Saved>)> {
    if !osu_media::pinned_directory(root) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = root.join(FILE);
    let guard = crate::preferences::open_lock(&root.join("score-searches-v1.lock"))?;
    guard.try_lock()?;
    let mut searches: Vec<Saved> = match osu_media::read_file(&path, LIMIT) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e),
    };
    if searches.len() > 50
        || searches
            .iter()
            .enumerate()
            .any(|(i, s)| !s.valid() || searches[..i].iter().any(|v| v.name == s.name))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let write = matches!(edit, Edit::Save(_) | Edit::Remove(_));
    let mut open = None;
    match edit {
        Edit::List => {}
        Edit::Save(item) => {
            if !item.valid() || searches.len() >= 50 || searches.iter().any(|v| v.name == item.name)
            {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            searches.insert(0, *item);
        }
        Edit::Remove(name) => searches.retain(|v| v.name != name),
        Edit::Open(name) => open = Some(name),
    }
    if write {
        let bytes = serde_json::to_vec(&searches)?;
        if bytes.len() > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
    }
    let names = searches.iter().map(|v| v.name.clone()).collect();
    let item = open
        .map(|name| {
            searches
                .into_iter()
                .find(|v| v.name == name)
                .ok_or(io::ErrorKind::NotFound)
        })
        .transpose()?;
    Ok((names, item))
}

// Store the imported library sort key, independent of the menu order.
const SAMPLE_SORT: [i32; 9] = [7, 1, 2, 3, 4, 8, 6, 5, 0];
pub(super) fn sort_key(imported: bool, index: i32) -> i32 {
    if imported {
        index
    } else {
        SAMPLE_SORT.get(index as usize).copied().unwrap_or(7)
    }
}
fn sort_index(imported: bool, key: i32) -> i32 {
    if imported {
        key
    } else {
        SAMPLE_SORT
            .iter()
            .position(|&v| v == key)
            .unwrap_or_default() as i32
    }
}
fn outcome(imported: bool, index: i32) -> i32 {
    if imported && (5..=6).contains(&index) {
        11 - index
    } else {
        index
    }
}

impl Edit {
    pub(super) fn run(self, ui: &slint::Weak<Toolbox>) {
        let saving = matches!(self, Self::Save(_));
        let result = crate::data_root()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
            .and_then(|root| update(&root, self));
        let _ = ui.upgrade_in_event_loop(move |ui| {
            let s = ui.global::<ScoreExplorerState>();
            s.set_search_pending(false);
            match result {
                Ok((names, item)) => {
                    let labels: Vec<SharedString> = names.into_iter().map(Into::into).collect();
                    s.set_search_names(ModelRc::from(labels.as_slice()));
                    if saving {
                        s.set_search_name("".into());
                    }
                    if let Some(item) = item
                        && let Err(e) = item.restore(&s)
                    {
                        s.set_search_message(e.into());
                    }
                }
                Err(e) => s.set_search_message(
                    match e.kind() {
                        io::ErrorKind::AlreadyExists => {
                            "Use a unique name (up to 80 characters). Maximum 50 searches."
                        }
                        _ => "Saved searches unavailable. Reopen filters to retry.",
                    }
                    .into(),
                ),
            }
        });
    }
}

pub(super) fn connect(ui: &Toolbox, tx: SyncSender<super::Job>) {
    let weak = ui.as_weak();
    ui.global::<ScoreExplorerState>()
        .on_manage_search(move |action, name| {
            let Some(ui) = weak.upgrade() else { return };
            let s = ui.global::<ScoreExplorerState>();
            if s.get_search_pending() {
                return;
            }
            s.set_search_message("".into());
            let edit = match action {
                0 => {
                    s.set_draft_limits(Filters::current(&s).fields());
                    s.set_draft_matching(s.get_matching());
                    s.set_draft_outcome(s.get_outcome());
                    s.set_editing_filters(true);
                    Edit::List
                }
                1 | 2 => {
                    let Ok(f) = Filters::read(s.get_draft_limits(), s.get_draft_matching()) else {
                        s.set_search_message(INVALID.into());
                        return;
                    };
                    if action == 1 {
                        s.set_outcome(s.get_draft_outcome());
                        apply(&s, &f);
                        return;
                    }
                    let saved = Saved::capture(&s, name.trim().to_owned(), f);
                    if !saved.valid() {
                        s.set_search_message(
                            "Use a name of 1–80 characters and a query of at most 512 characters."
                                .into(),
                        );
                        return;
                    }
                    Edit::Save(Box::new(saved))
                }
                3 => Edit::Open(name.to_string()),
                4 => Edit::Remove(name.to_string()),
                _ => return,
            };
            if tx.try_send(super::Job::Searches(edit)).is_ok() {
                s.set_search_pending(true);
            } else {
                s.set_search_message("Search busy. Try again.".into());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(name: &str) -> Edit {
        Edit::Save(Box::new(Saved {
            name: name.into(),
            query: "rin".into(),
            player: Some("Rin".into()),
            sample_player: None,
            client: 1,
            mode: 1,
            outcome: 5,
            order: 7,
            reverse: true,
            filters: Filters {
                mods: "HD".into(),
                ..Default::default()
            },
        }))
    }

    #[test]
    fn searches_round_trip_and_reject_duplicates_or_corruption() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        update(&root, save("First"))?;
        assert!(update(&root, save("First")).is_err());
        assert!(update(&root, save(&"x".repeat(81))).is_err());
        assert_eq!(update(&root, save("Second"))?.0, ["Second", "First"]);
        let item = update(&root, Edit::Open("First".into()))?
            .1
            .ok_or(io::ErrorKind::NotFound)?;
        assert_eq!(item.player.as_deref(), Some("Rin"));
        assert_eq!(item.filters.mods, "HD");
        assert!(item.reverse);
        assert_eq!(update(&root, Edit::Remove("First".into()))?.0, ["Second"]);
        assert!(update(&root, Edit::Open("First".into())).is_err());
        let path = root.join(FILE);
        std::fs::write(&path, b"[invalid")?;
        assert!(update(&root, save("Third")).is_err());
        assert_eq!(std::fs::read(path)?, b"[invalid");
        Ok(())
    }

    #[test]
    fn sort_and_outcome_translate_between_libraries() {
        assert_eq!(sort_key(false, 0), 7);
        assert_eq!(sort_index(false, 0), 8);
        for key in 0..9 {
            for imported in [false, true] {
                assert_eq!(sort_key(imported, sort_index(imported, key)), key);
                assert_eq!(outcome(imported, outcome(imported, key)), key);
            }
        }
    }

    #[test]
    fn inclusive_ranges_and_mod_matching() -> Result<(), Box<dyn std::error::Error>> {
        let plays = super::super::sample()?;
        let play = &plays[0];
        let mut f = Filters {
            bounds: [
                Some(6.22),
                Some(6.22),
                Some(318.4),
                Some(318.4),
                Some(99.8),
                Some(99.8),
            ],
            misses: Some(1),
            non300: Some(1),
            from: "2026-06-27".into(),
            through: "2026-06-27".into(),
            mods: "HD".into(),
            matching: 0,
        };
        assert!(f.valid() && f.matches(play));
        assert!(Filters::read(f.fields(), 0)? == f);
        f.matching = 2;
        assert!(!f.matches(play));
        f.mods = "DT".into();
        assert!(f.matches(play));
        f.from = "2026-02-30".into();
        assert!(!f.valid());
        f.from.clear();
        f.bounds[1] = Some(5.);
        assert!(!f.valid());
        let missing = plays
            .iter()
            .find(|p| p.pp.is_none())
            .ok_or("missing sample fixture")?;
        let mut any = Filters::default();
        assert!(any.matches(missing));
        any.bounds[2] = Some(0.);
        assert!(!any.matches(missing));
        Ok(())
    }
}
