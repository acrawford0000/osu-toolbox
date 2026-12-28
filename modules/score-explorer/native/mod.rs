//! Read-only session browser. Generate sample.json from ../src/sample.ts with
//! JSON.stringify(sample(), null, 2) and a trailing newline.
#![forbid(unsafe_code)]

mod export;
mod nearby;
pub(crate) use nearby::connect_nearby;
mod reports;
use reports::Reports;
mod searches;
mod sources;

#[cfg(test)]
#[path = "../../../crates/osu-lazer/tests/common/mod.rs"]
mod realm_fixture;
use crate::{ScoreExplorerRow, ScoreExplorerState, Toolbox};
use score_engine::{Calculator, Client, Profile};
use serde::Deserialize;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use sources::Source;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
};

#[derive(Deserialize)]
struct BaseStats {
    ar: f32,
    cs: f32,
    od: f32,
    hp: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Play {
    id: String,
    #[serde(default)]
    status: String,
    map_stats: Option<BaseStats>,
    #[serde(skip)]
    identity: String,
    #[serde(default)]
    map_hash: String,
    #[serde(skip)]
    search: String,
    title: String,
    title_romanized: Option<String>,
    artist: String,
    artist_romanized: Option<String>,
    player_id: Option<u64>,
    difficulty: String,
    mapper: String,
    player: String,
    date: String,
    mode: usize,
    sources: Vec<Client>,
    mods: u32,
    #[serde(default)]
    mods_display: String,
    #[serde(default)]
    mods_json: String,
    #[serde(default)]
    gameplay_lazer: bool,
    n300: u32,
    n100: u32,
    n50: u32,
    n_geki: u32,
    n_katu: u32,
    misses: u32,
    combo: u32,
    max_combo: Option<u32>,
    raw_score: u32,
    accuracy: Option<f64>,
    fc: bool,
    ss: bool,
    stars: Option<f64>,
    pp: Option<f64>,
    fc_pp: Option<f64>,
}

impl Play {
    fn mods(&self) -> String {
        if !self.mods_display.is_empty() {
            return self.mods_display.clone();
        }
        if self.mods == 0 {
            return "NM".into();
        }
        let mut bits = self.mods;
        if bits & 512 != 0 {
            bits &= !64;
        }
        if bits & 16384 != 0 {
            bits &= !32;
        }
        [
            "NF", "EZ", "TD", "HD", "HR", "SD", "DT", "RX", "HT", "NC", "FL", "AT", "SO", "AP",
            "PF", "4K", "5K", "6K", "7K", "8K", "FI", "RD", "CN", "TP", "9K", "CO", "1K", "3K",
            "2K", "V2", "MR", "??",
        ]
        .into_iter()
        .enumerate()
        .filter_map(|(i, name)| (bits & (1 << i) != 0).then_some(name))
        .collect()
    }

    fn mode(&self) -> &'static str {
        ["osu!", "taiko", "catch", "mania"][self.mode]
    }

    fn clients(&self) -> &'static str {
        match self.sources.as_slice() {
            [Client::Stable] => "stable",
            [Client::Lazer] => "lazer",
            _ => "stable + lazer",
        }
    }

    fn matches(&self, query: &str, mode: i32, source: i32, outcome: i32) -> bool {
        if mode > 0 && mode != self.mode as i32 + 1 {
            return false;
        }
        if source > 0
            && !self.sources.contains(&if source == 1 {
                Client::Stable
            } else {
                Client::Lazer
            })
        {
            return false;
        }
        let qualifies = match outcome {
            1 => self.misses == 1,
            2 => self.fc,
            3 => self.ss,
            4 => self.misses == 0 && !self.fc,
            5 => {
                if self.id.starts_with("sample-") {
                    self.pp.is_none()
                } else {
                    self.misses > 0
                }
            }
            6 => {
                if self.id.starts_with("sample-") {
                    self.misses > 0
                } else {
                    self.pp.is_none()
                }
            }
            _ => true,
        };
        qualifies
            && query
                .split_whitespace()
                .all(|word| self.search.contains(word))
    }

    fn indexed(mut self) -> Arc<Self> {
        self.map_hash.make_ascii_lowercase();
        self.identity = self.player_id.filter(|&id| id > 1).map_or_else(
            || format!("name:{}", self.player.trim().to_lowercase()),
            |id| format!("id:{id}"),
        );
        self.search = [
            self.title.as_str(),
            self.title_romanized.as_deref().unwrap_or_default(),
            &self.artist,
            &self.difficulty,
            &self.mapper,
            &self.player,
            &self.mods(),
            self.clients(),
            self.mode(),
            &self.map_hash,
            &self.date,
            &self.raw_score.to_string(),
        ]
        .join(" ")
        .to_lowercase();
        Arc::new(self)
    }

    fn map_key(&self) -> (&str, usize, &str) {
        let map = if self.id.starts_with("sample-") {
            &self.title
        } else if self.map_hash.is_empty() {
            &self.id
        } else {
            &self.map_hash
        };
        (map, self.mode, &self.identity)
    }

    fn key(&self) -> ((&str, usize, &str), u32, bool, &str) {
        (
            self.map_key(),
            self.mods,
            self.gameplay_lazer,
            &self.mods_json,
        )
    }

    fn performance(&self) -> String {
        if !self.id.starts_with("sample-") && self.pp.is_none() {
            return self.raw_score.to_string();
        }
        self.pp
            .map_or_else(|| "— pp".into(), |v| format!("{v:.1} pp"))
    }

    fn row(&self, attempts: String) -> ScoreExplorerRow {
        let acc = self
            .accuracy
            .map_or_else(|| "—".to_owned(), |v| format!("{v:.2}%"));
        let grade = if self.ss {
            "SS".into()
        } else if self.fc {
            "FC".into()
        } else {
            format!("{}× miss", self.misses)
        };
        let estimate = self
            .fc_pp
            .map_or_else(|| "—".into(), |v| format!("{v:.1} pp"));
        let max = self.max_combo.map_or_else(|| "—".into(), |v| v.to_string());
        let (title, subtitle, info) = if self.id.starts_with("sample-")
            || (!self.title.trim().is_empty() && self.title != "Unmatched beatmap")
        {
            let stars = self
                .stars
                .map_or_else(|| "—".into(), |v| format!("{v:.2} ★"));
            (
                format!("{}  [{}]", self.title, self.difficulty),
                format!(
                    "{}  ·  {}  ·  {}  ·  {stars}",
                    self.artist,
                    self.mode(),
                    self.mods()
                ),
                format!(
                    "Mapped by {}   ·   FC estimate {estimate}",
                    if self.mapper.is_empty() {
                        "—"
                    } else {
                        &self.mapper
                    }
                ),
            )
        } else {
            let hash = if self.map_hash.is_empty() {
                "Unknown"
            } else {
                self.map_hash.as_str()
            };
            (
                format!("{}  ·  {}", self.player, self.mode()),
                format!("{}  ·  Map {hash}", self.mods()),
                format!("Map hash: {hash}\nPP and stars require a matching beatmap."),
            )
        };
        let base = self.map_stats.as_ref().map_or_else(String::new, |m| {
            format!(
                "\nBase difficulty   ·   AR {:.1}   CS {:.1}   OD {:.1}   HP {:.1}",
                m.ar, m.cs, m.od, m.hp
            )
        });
        ScoreExplorerRow {
            play_id: self.id.as_str().into(),
            pinned: false,
            difference: "".into(),
            gain: self.gain().map_or_else(String::new, |gain| format!("{gain:+.1} pp if FC")).into(),
            cover: self.id.strip_prefix("sample-").and_then(|s|s.parse::<i32>().ok()).map_or(-1,|i|i%8),
            song: self.title.as_str().into(),
            artist: self.artist.as_str().into(),
            difficulty: self.difficulty.as_str().into(),
            mods: self.mods().into(),
            rating: self.stars.map_or_else(||"—".to_owned(),|v|format!("★ {v:.2}")).into(),
            accuracy: acc.as_str().into(),
            breakdown: format!("{} / {} / {} / {grade}", self.n300,self.n100,self.n50).into(),
            combo: format!("{} / {max}× combo",self.combo).into(),
            estimate: self.fc_pp.map_or_else(String::new,|v|format!("{v:.1} pp if FC")).into(),
            title: title.into(), subtitle: subtitle.into(),
            meta: format!("{}  ·  {}  ·  {}", self.player, self.clients(), &self.date[..10]).into(),
            performance: self.performance().into(),
            stats: format!("{acc}   ·   {}×   ·   {grade}",self.combo).into(),
            details: format!("{info}{base}\n{} UTC   ·   Score {}   ·   Combo {} / {max}\n300: {}    100: {}    50: {}    Geki: {}    Katu: {}    Miss: {}",
                &self.date[11..19],self.raw_score,self.combo,self.n300,self.n100,self.n50,self.n_geki,self.n_katu,self.misses).into(),
            attempts: attempts.into(),
        }
    }
}

type History = Vec<Arc<Play>>;

fn sample() -> serde_json::Result<History> {
    let plays: Vec<Play> = serde_json::from_str(include_str!("sample.json"))?;
    Ok(plays.into_iter().map(Play::indexed).collect())
}

#[derive(Deserialize)]
struct Snapshot {
    scores: Vec<Play>,
}

// The engine owns validation, read limits, canonical play IDs and accuracy.
// Only a new temporary database is opened, never a configured user library.
fn read_scores(path: &Path) -> Result<Snapshot, Box<dyn std::error::Error>> {
    let scratch = tempfile::tempdir()?;
    let database = Profile::open(scratch.path())?;
    database.select(Calculator::Rosu)?;
    database.import_score_file(path)?;
    let snapshot = database.worker_snapshot()?;
    drop(database);
    scratch.close()?;
    Ok(serde_json::from_slice(&snapshot)?)
}

fn merge(history: &mut History, snapshot: Snapshot) -> Result<usize, &'static str> {
    if snapshot.scores.is_empty() {
        return Err("No saved scores found. Try another score source.");
    }
    let ids: HashMap<_, _> = history
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.clone(), i))
        .collect();
    let mut updated = Vec::new();
    let mut seen = HashSet::new();
    let mut bytes: usize = history.iter().map(|p| p.search.len()).sum();
    let mut added = Vec::new();
    for p in snapshot.scores {
        if p.player.len() > 512 {
            return Err("A player name exceeds the supported length.");
        }
        if !seen.insert(p.id.clone()) {
            continue;
        }
        if let Some(index) = ids.get(&p.id).copied() {
            let previous = &history[index];
            if previous.sources.len() > p.sources.len()
                || (previous.pp.is_some() && p.pp.is_none())
                || (previous.title != "Unmatched beatmap" && p.title == "Unmatched beatmap")
            {
                continue;
            }
            let p = p.indexed();
            bytes = bytes - previous.search.len() + p.search.len();
            if bytes > 64 * 1024 * 1024 {
                return Err("This import exceeds the session limit.");
            }
            updated.push((index, p));
        } else {
            let p = p.indexed();
            bytes += p.search.len();
            if history.len() + added.len() >= 100_000 || bytes > 64 * 1024 * 1024 {
                return Err(
                    "This import exceeds the session limit. Your current scores are unchanged.",
                );
            }
            added.push(p);
        }
    }
    let count = added.len();
    for (i, p) in updated {
        history[i] = p;
    }
    history.extend(added);
    history.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(count)
}

struct Query {
    filters: searches::Filters,
    reports: Reports,
    query: String,
    mode: i32,
    source: i32,
    outcome: i32,
    client: i32,
    order: i32,
    reverse: bool,
    page: i32,
    size: usize,
    imported: bool,
}

struct Page {
    periods: Vec<reports::Period>,
    pins: HashSet<String>,
    total: i32,
    page: i32,
    pages: i32,
    rows: Vec<(Arc<Play>, String)>,
}

impl Query {
    fn current(ui: &Toolbox) -> Self {
        let state = ui.global::<ScoreExplorerState>();
        Self {
            filters: searches::Filters::current(&state),
            reports: Reports {
                view: state.get_view(),
                yearly: state.get_yearly(),
                metric: state.get_metric().clamp(0, 2),
                unique: state.get_unique(),
                ss: state.get_ss_goal(),
                pins: state.get_pins().iter().map(|id| id.to_string()).collect(),
                period: state.get_period().to_string(),
            },
            query: state
                .get_query()
                .chars()
                .take(512)
                .collect::<String>()
                .to_lowercase(),
            mode: state.get_mode(),
            source: state.get_source(),
            outcome: state.get_outcome(),
            client: state.get_client(),
            order: state.get_order(),
            reverse: state.get_reverse(),
            page: state.get_page(),
            size: if state.get_view() >= 2 {
                state.get_retry_size().clamp(10, 50)
            } else {
                state.get_size().clamp(1, 96)
            } as usize,
            imported: state.get_imported(),
        }
    }

    fn all<'a>(&self, plays: &'a History, players: &[String]) -> Vec<&'a Arc<Play>> {
        let player = if self.imported && self.source > 0 {
            let Some(name) = players.get((self.source - 1) as usize) else {
                return Vec::new();
            };
            Some(name)
        } else {
            None
        };
        let source = if self.imported {
            self.client
        } else {
            self.source
        };
        let mut matches: Vec<_> = plays
            .iter()
            .filter(|p| {
                player.is_none_or(|name| name == &p.player)
                    && p.matches(&self.query, self.mode, source, self.outcome)
                    && self.filters.matches(p)
            })
            .collect();
        if !self.reports.period.is_empty() {
            self.reports.drill(&mut matches);
        }
        if self.reports.view == 2 {
            self.reports
                .retries(plays, &mut matches, chrono::Utc::now().timestamp_millis());
            return matches;
        }
        if self.reports.view == 3 {
            matches.retain(|p| self.reports.pins.contains(&p.id));
        }
        let sort = searches::sort_key(self.imported, self.order);
        let reverse = self.reverse;
        matches.sort_by(|a, b| {
            let (x, y) = if reverse { (b, a) } else { (a, b) };
            let metric = |left: Option<f64>, right: Option<f64>| match (left, right) {
                (Some(l), Some(r)) => r.total_cmp(&l),
                _ => {
                    if reverse {
                        left.is_some().cmp(&right.is_some())
                    } else {
                        right.is_some().cmp(&left.is_some())
                    }
                }
            };
            match sort {
                0 => x.player.cmp(&y.player),
                5 => y.misses.cmp(&x.misses),
                1 => y.date.cmp(&x.date),
                2 => metric(x.accuracy, y.accuracy),
                3 => y.raw_score.cmp(&x.raw_score),
                4 => y.combo.cmp(&x.combo),
                7 => metric(x.pp, y.pp),
                8 => metric(x.stars, y.stars),
                6 => x
                    .title
                    .cmp(&y.title)
                    .then_with(|| x.map_hash.cmp(&y.map_hash)),
                _ => metric(x.pp, y.pp),
            }
        });
        matches
    }

    fn run(&self, plays: &History, players: &[String]) -> Page {
        let matches = self.all(plays, players);
        let periods = if self.reports.view == 1 {
            self.reports.progression(&matches)
        } else {
            Vec::new()
        };
        let pages = matches.len().div_ceil(self.size).max(1) as i32;
        let page = self.page.clamp(0, pages - 1);
        let visible = matches
            .iter()
            .skip(page as usize * self.size)
            .take(self.size);
        // Group only the visible keys. Keep the ten newest attempts even when
        // the other attempts are outside the active filters or page.
        let mut groups: HashMap<_, Vec<String>> =
            visible.clone().map(|p| (p.key(), Vec::new())).collect();
        for p in plays {
            if let Some(list) = groups.get_mut(&p.key())
                && list.len() < 10
            {
                list.push(format!(
                    "{}   ·   {}   ·   {}× miss",
                    p.date[..19].replace('T', " "),
                    p.performance(),
                    p.misses
                ));
            }
        }
        let rows = visible
            .map(|p| (Arc::clone(p), groups[&p.key()].join("\n")))
            .collect();
        Page {
            periods,
            pins: self.reports.pins.clone(),
            total: matches.len() as i32,
            page,
            pages,
            rows,
        }
    }
}

struct Attempts {
    id: String,
    any_mods: bool,
    page: usize,
    imported: bool,
}

impl Attempts {
    fn find(&self, history: &History) -> (usize, History) {
        let Some(play) = history.iter().find(|p| p.id == self.id) else {
            return (0, vec![]);
        };
        let mut others: Vec<_> = history
            .iter()
            .filter(|p| {
                p.id != self.id
                    && if self.any_mods {
                        p.map_key() == play.map_key()
                    } else {
                        p.key() == play.key()
                    }
            })
            .collect();
        others.sort_by(|a, b| b.date.cmp(&a.date));
        let count = others.len();
        let mut rows = vec![Arc::clone(play)];
        rows.extend(others.into_iter().skip(self.page * 8).take(8).cloned());
        (count, rows)
    }
}

fn difference(play: &Play, other: &Play) -> String {
    let delta = |a: Option<f64>, b: Option<f64>, unit: &str| {
        a.zip(b)
            .map_or_else(|| "—".to_owned(), |(a, b)| format!("{:+.2} {unit}", a - b))
    };
    let misses = i64::from(play.misses) - i64::from(other.misses);
    let label = if misses.abs() == 1 { "miss" } else { "misses" };
    format!(
        "{}   ·   {}   ·   {:+}× combo   ·   {misses:+} {label}   ·   {:+} score",
        delta(play.pp, other.pp, "pp"),
        delta(play.accuracy, other.accuracy, "pts"),
        i64::from(play.combo) - i64::from(other.combo),
        i64::from(play.raw_score) - i64::from(other.raw_score)
    )
}

enum Job {
    Nearby(nearby::Request),
    Searches(searches::Edit),
    Attempts(Attempts),
    Import(Source, Arc<AtomicBool>),
    Search(usize, Query),
    Export(Query, export::Target),
}

fn worker(ui: slint::Weak<Toolbox>, rx: mpsc::Receiver<Job>, revision: Arc<AtomicUsize>) {
    let mut history = Vec::new();
    let mut players = Vec::new();
    for job in rx {
        match job {
            Job::Nearby(request) => request.run(&ui, &history),
            Job::Searches(edit) => edit.run(&ui),
            Job::Attempts(request) => {
                let (total, rows) = if request.imported {
                    request.find(&history)
                } else {
                    sample()
                        .map(|plays| request.find(&plays))
                        .unwrap_or_default()
                };
                if ui
                    .upgrade_in_event_loop(move |ui| {
                        let state = ui.global::<ScoreExplorerState>();
                        if state.get_inspected().as_str() != request.id.as_str()
                            || state.get_attempt_page() != request.page as i32
                            || state.get_any_mods() != request.any_mods
                            || state.get_imported() != request.imported
                        {
                            return;
                        }
                        let mut models = Vec::new();
                        if let Some(play) = rows.first() {
                            for other in rows.iter().skip(1) {
                                let mut row = other.row(String::new());
                                row.difference = difference(play, other).into();
                                models.push(row);
                            }
                        }
                        state.set_comparisons(ModelRc::new(VecModel::from(models)));
                        state.set_attempt_total(total as i32);
                    })
                    .is_err()
                {
                    break;
                }
            }
            Job::Import(source, cancel) => {
                let result = sources::load(source, &cancel, |message| {
                    if ui
                        .upgrade_in_event_loop(move |ui| {
                            ui.global::<ScoreExplorerState>()
                                .set_progress(message.into())
                        })
                        .is_err()
                    {
                        cancel.store(true, Ordering::Relaxed);
                    }
                })
                .and_then(|(snapshot, issues)| {
                    merge(&mut history, snapshot).map(|new| (new, issues))
                });
                let count = history.len() as i32;
                let choices = if result.is_ok() {
                    players = history.iter().map(|p| p.player.clone()).collect();
                    players.sort();
                    players.dedup();
                    // Very large rosters remain searchable through the text field.
                    players.truncate(1000);
                    players.clone()
                } else {
                    Vec::new()
                };
                if ui
                    .upgrade_in_event_loop(move |ui| {
                        let state = ui.global::<ScoreExplorerState>();
                        state.set_busy(false);
                        match result {
                            Ok((new,issues)) => {
                                state.set_import_count(count);
                                let labels: Vec<slint::SharedString> =
                                    std::iter::once("All players".into())
                                        .chain(choices.into_iter().map(Into::into))
                                        .collect();
                                // The roster is sorted again after every merge. Resolve the
                                // old label before replacing the model and its selected index.
                                let resume = state.get_loaded() && state.get_imported();
                                let old = state.get_source();
                                let player = state.get_players().row_data(old as usize);
                                let position = player.and_then(|name| labels.iter().skip(1).position(|v| *v == name));
                                state.set_players(ModelRc::new(VecModel::from(labels)));
                                state.set_notice(
                                    format!("{new} new · {count} imported this session").into(),
                                );
                                if resume {
                                    state.set_choosing(false);
                                    state.set_error("".into());
                                    state.set_source(if old > 0 {position.map_or(0, |i| i as i32 + 1)} else {0});
                                    if old > 0 && position.is_none() {
                                        state.set_error("Player unavailable after import. Showing all players.".into());
                                    }
                                    let page = state.get_page();
                                    state.set_page(0);
                                    state.invoke_refresh(page);
                                } else {
                                    state.invoke_open_history(true);
                                }
                                if issues > 0 {
                                    let warning = format!("Scan issues: {issues}. Check unavailable folders and retry.");
                                    state.set_error(warning.into());
                                }
                            }
                            Err(message) => state.set_error(message.into()),
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
            Job::Export(query, target) => {
                let result = export::output(&query, target, &history, &players);
                if ui
                    .upgrade_in_event_loop(move |ui| {
                        let state = ui.global::<ScoreExplorerState>();
                        state.set_exporting(false);
                        state.set_export_status(result.unwrap_or_else(String::from).into());
                    })
                    .is_err()
                {
                    break;
                }
            }
            Job::Search(ticket, q) => {
                if ticket != revision.load(Ordering::Relaxed) {
                    continue;
                }
                let result = q.run(&history, &players);
                let latest = Arc::clone(&revision);
                if ui
                    .upgrade_in_event_loop(move |ui| {
                        if ticket != latest.load(Ordering::Relaxed) {
                            return;
                        }
                        display(&ui, result);
                    })
                    .is_err()
                {
                    break;
                }
            }
        }
    }
}

fn display(ui: &Toolbox, result: Page) {
    let state = ui.global::<ScoreExplorerState>();
    let rows: Vec<_> = result
        .rows
        .into_iter()
        .map(|(p, attempts)| {
            let mut row = p.row(attempts);
            row.pinned = result.pins.contains(&p.id);
            row
        })
        .collect();
    let labels: Vec<slint::SharedString> = result
        .periods
        .iter()
        .map(|p| p.label.as_str().into())
        .collect();
    let summaries: Vec<slint::SharedString> = result
        .periods
        .iter()
        .map(|p| p.summary.as_str().into())
        .collect();
    let fractions: Vec<f32> = result.periods.iter().map(|p| p.fraction).collect();
    state.set_summaries(ModelRc::new(VecModel::from(summaries)));
    state.set_fractions(ModelRc::new(VecModel::from(fractions)));
    state.set_periods(ModelRc::new(VecModel::from(labels)));
    state.set_searching(false);
    state.set_rows(ModelRc::new(VecModel::from(rows)));
    state.set_total(result.total);
    state.set_page(result.page);
    state.set_pages(result.pages);
    state.set_loaded(true);
}

pub(crate) fn connect(ui: &Toolbox) {
    let (tx, rx) = mpsc::sync_channel(16);
    let revision = Arc::new(AtomicUsize::new(0));
    let background = Arc::clone(&revision);
    let weak = ui.as_weak();
    let state = ui.global::<ScoreExplorerState>();
    if std::thread::Builder::new()
        .name("score-explorer".into())
        .spawn(move || worker(weak, rx, background))
        .is_err()
    {
        state.set_error("Could not start Score Explorer. Reopen the app to retry.".into());
        return;
    }
    let weak = ui.as_weak();
    searches::connect(ui, tx.clone());
    nearby::connect(ui, tx.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    state.on_cancel_scan(move || signal.store(true, Ordering::Relaxed));
    let folders = tx.clone();
    let signal = Arc::clone(&cancel);
    state.on_scan_folders(move |approved| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        if state.get_busy() {
            return;
        }
        let source = if approved {
            let Some(base) = crate::data_root() else {
                state.set_error("Shared folder settings unavailable.".into());
                return;
            };
            Source::Approved(base)
        } else {
            let Some(path) = rfd::FileDialog::new()
                .set_title("Choose osu!lazer folder containing client.realm")
                .pick_folder()
            else {
                return;
            };
            Source::Lazer(path)
        };
        state.set_error("".into());
        state.set_progress("Checking installations…".into());
        state.set_scanning(true);
        state.set_busy(true);
        signal.store(false, Ordering::Relaxed);
        if folders
            .try_send(Job::Import(source, Arc::clone(&signal)))
            .is_err()
        {
            state.set_busy(false);
            state.set_error("Scan unavailable. Please retry.".into());
        }
    });
    let weak = ui.as_weak();
    let files = tx.clone();
    state.on_import_file(move || {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        if state.get_busy() {
            return;
        }
        state.set_error("".into());
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import score file — osu!stable scores.db")
            .pick_file()
        else {
            return;
        };
        state.set_busy(true);
        state.set_scanning(false);
        state.set_progress("Reading scores.db…".into());
        if files
            .try_send(Job::Import(Source::File(path), Arc::clone(&cancel)))
            .is_err()
        {
            state.set_busy(false);
            state.set_error("Import unavailable. Please retry.".into());
        }
    });
    let weak = ui.as_weak();
    let exports = tx.clone();
    state.on_export_results(move |copy| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        if state.get_busy()
            || state.get_searching()
            || state.get_exporting()
            || state.get_total() == 0
        {
            return;
        }
        let query = Query::current(&ui);
        state.set_exporting(true);
        let target = if copy {
            export::Target::Clipboard
        } else {
            let Some(path) = rfd::FileDialog::new()
                .set_title("Save scores to a new CSV file")
                .add_filter("CSV", &["csv"])
                .set_file_name("scores.csv")
                .save_file()
            else {
                state.set_exporting(false);
                state.set_export_status("Export cancelled.".into());
                return;
            };
            export::Target::File(path)
        };
        state.set_export_status(
            if copy {
                "Copying page…"
            } else {
                "Exporting scores…"
            }
            .into(),
        );
        if exports.try_send(Job::Export(query, target)).is_err() {
            state.set_exporting(false);
            state.set_export_status("Export unavailable. Please retry.".into());
        }
    });
    let weak = ui.as_weak();
    let attempts = tx.clone();
    state.on_compare(move || {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        state.set_attempt_total(-1);
        state.set_comparisons(ModelRc::default());
        let request = Attempts {
            id: state.get_inspected().to_string(),
            page: state.get_attempt_page().max(0) as usize,
            any_mods: state.get_any_mods(),
            imported: state.get_imported(),
        };
        if attempts.try_send(Job::Attempts(request)).is_err() {
            state.set_attempt_total(-2);
        }
    });
    let weak = ui.as_weak();
    state.on_toggle_pin(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        let mut pins: Vec<_> = state.get_pins().iter().collect();
        if let Some(i) = pins.iter().position(|pin| pin == &id) {
            pins.remove(i);
        } else {
            pins.push(id);
        }
        state.set_pins(ModelRc::new(VecModel::from(pins)));
        state.invoke_refresh(0);
    });
    let weak = ui.as_weak();
    let samples = std::cell::OnceCell::new();
    state.on_refresh(move |delta| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        let mut query = Query::current(&ui);
        query.page = if delta == 0 {
            0
        } else {
            query.page.saturating_add(delta)
        };
        state.set_searching(true);
        let ticket = revision.fetch_add(1, Ordering::Relaxed) + 1;
        if !query.imported {
            // Keep the fixed sixteen-row sample immediately available to either host.
            match samples.get_or_init(sample) {
                Ok(plays) => display(&ui, query.run(plays, &[])),
                Err(_) => {
                    state.set_searching(false);
                    state.set_error("Could not read the bundled sample.".into());
                }
            }
        } else if tx.try_send(Job::Search(ticket, query)).is_err() {
            state.set_searching(false);
            state.set_error("Search busy. Please edit the search to retry.".into());
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;

    fn stable_fixture() -> Vec<u8> {
        let version = 20250107_u32.to_le_bytes();
        let mut data = version.to_vec();
        data.extend(1_u32.to_le_bytes());
        data.extend(b"\x0b\x03abc");
        data.extend(2_u32.to_le_bytes());
        for score in [1000_u32, 2000] {
            data.push(0);
            data.extend(version);
            data.extend(b"\x0b\x03abc\x0b\x03Rin\x00");
            for hits in [15_u16, 1, 0, 0, 0, 0] {
                data.extend(hits.to_le_bytes());
            }
            data.extend(score.to_le_bytes());
            data.extend(16_u16.to_le_bytes());
            data.push(1);
            data.extend(8_u32.to_le_bytes());
            data.push(0);
            data.extend(638_000_000_000_000_000_u64.to_le_bytes());
            data.extend(u32::MAX.to_le_bytes());
            data.extend(0_u64.to_le_bytes());
        }
        data
    }

    #[test]
    #[ignore = "requires the development Realm fixture generator"]
    fn selected_lazer_scan_reads_only_the_generated_snapshot()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = realm_fixture::fixture("scores");
        let path = folder.path().join("client.realm");
        let before = std::fs::read(&path)?;
        let time = path.metadata()?.modified()?;
        let (snapshot, issues) = sources::load(
            Source::Lazer(folder.path().to_owned()),
            &AtomicBool::new(false),
            |_| {},
        )?;
        assert_eq!(issues, 0);
        assert_eq!(snapshot.scores.len(), 1);
        let mut history = Vec::new();
        merge(&mut history, snapshot)?;
        assert!(history[0].matches("synthetic hd", 0, 2, 0));
        assert!(!history[0].matches("", 0, 1, 0));
        assert_eq!(std::fs::read(&path)?, before);
        assert_eq!(path.metadata()?.modified()?, time);
        Ok(())
    }

    #[test]
    fn approved_scan_keeps_settings_and_scores_read_only() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = tempfile::tempdir()?;
        let game = tempfile::tempdir()?;
        let data = stable_fixture();
        let base = osu_media::selected_directory(root.path())?;
        let shared = toolbox_storage::shared_home(&base.join(toolbox_storage::SCORE_HOSTS[0]));
        let path = game.path().join("scores.db");
        std::fs::create_dir(game.path().join("Songs"))?;
        std::fs::write(&path, &data)?;
        let registry = score_engine::FolderRegistry::open(&shared)?;
        registry.add(score_engine::Installation::Stable(game.path(), None), false)?;
        let settings = shared.join("game-folders-v1.json");
        let before = std::fs::read(&settings)?;
        let signal = AtomicBool::new(false);
        let (snapshot, _) = sources::load(Source::Approved(base.clone()), &signal, |_| {})?;
        assert_eq!(snapshot.scores.len(), 2);
        assert!(
            snapshot
                .scores
                .iter()
                .all(|s| s.sources == [Client::Stable])
        );
        assert_eq!(std::fs::read(&settings)?, before);
        assert_eq!(std::fs::read(&path)?, data);
        signal.store(true, Ordering::Relaxed);
        assert!(sources::load(Source::Approved(base), &signal, |_| {}).is_err());
        assert_eq!(std::fs::read(&settings)?, before);
        Ok(())
    }

    #[test]
    fn detached_import_checks_content_and_preserves_the_original()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let picked = folder.path().join("renamed.backup");
        let sibling = folder.path().join("scores.db");
        std::fs::write(&sibling, b"broken")?;
        let data = stable_fixture();
        std::fs::write(&picked, &data)?;
        let mut history = Vec::new();
        assert_eq!(merge(&mut history, read_scores(&picked)?)?, 2);
        assert_eq!(merge(&mut history, read_scores(&picked)?)?, 0);
        assert!(read_scores(&sibling).is_err());
        assert_eq!(std::fs::read(&picked)?, data);
        let mut query = Query {
            filters: Default::default(),
            reports: Reports::default(),
            query: "rin hd abc".into(),
            mode: 1,
            source: 1,
            outcome: 2,
            client: 1,
            order: 3,
            reverse: false,
            page: 0,
            size: 1,
            imported: true,
        };
        let first = query.run(&history, &["Rin".into()]);
        assert_eq!((first.total, first.pages), (2, 2));
        assert_eq!(first.rows[0].0.raw_score, 2000);
        assert_eq!(first.rows[0].1.lines().count(), 2);
        query.page = 1;
        assert_eq!(
            query.run(&history, &["Rin".into()]).rows[0].0.raw_score,
            1000
        );
        Ok(())
    }

    #[test]
    fn sample_filters_preserve_links_and_missing_values() -> serde_json::Result<()> {
        let plays = sample()?;
        assert_eq!(plays.len(), 16);
        for source in [1, 2] {
            assert!(plays[0].matches("hoshi rin hd", 1, source, 1));
        }
        assert!(!plays[0].matches("hoshi", 2, 0, 0));
        assert_eq!(plays.iter().filter(|p| p.matches("", 0, 0, 5)).count(), 3);
        assert!(plays[3].row(String::new()).stats.starts_with('—'));
        assert_eq!(plays[1].key(), plays[9].key());
        Ok(())
    }
}
