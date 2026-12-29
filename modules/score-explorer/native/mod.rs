//! Read-only session browser. Generate sample.json from ../src/sample.ts with
//! JSON.stringify(sample(), null, 2) and a trailing newline.
#![forbid(unsafe_code)]

mod atlas;
mod difficulty;
mod export;
pub(crate) mod history;
mod map;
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
    #[serde(default)]
    n_geki: u32,
    #[serde(default)]
    n_katu: u32,
    #[serde(skip)]
    preview: bool,
    replay_hash: Option<String>,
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
        crate::play_filters::legacy_mods(self.mods)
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
                if self.preview || self.id.starts_with("sample-") {
                    self.pp.is_none()
                } else {
                    self.misses > 0
                }
            }
            6 => {
                if self.preview || self.id.starts_with("sample-") {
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
        let stats = difficulty::played(self);
        let attr =
            |i: usize| stats.map_or_else(|| "—".to_owned(), |values| format!("{:.1}", values[i]));
        let raw = self.raw_score.to_string();
        let score = raw
            .as_bytes()
            .rchunks(3)
            .rev()
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>()
            .join(",");
        let counts = match self.mode {
            1 => format!("300: {}, 150: {}", self.n300, self.n100),
            2 => format!(
                "fruits: {}, droplets: {}, tiny droplets: {}, tiny droplet misses: {}",
                self.n300, self.n100, self.n50, self.n_katu
            ),
            3 => format!(
                "MAX: {}, 300: {}, 200: {}, 100: {}, 50: {}",
                self.n_geki, self.n300, self.n_katu, self.n100, self.n50
            ),
            _ => format!("300: {}, 100: {}, 50: {}", self.n300, self.n100, self.n50),
        };
        let hits = format!("{counts}, misses: {}", self.misses);
        ScoreExplorerRow {
            revision: self.map_hash.as_str().into(),
            mapper: self.mapper.as_str().into(),
            status: self.status.as_str().into(),
            detail_player: format!(
                "{} · {} · {}",
                self.player,
                ["osu!standard", "osu!taiko", "osu!catch", "osu!mania"][self.mode],
                self.clients()
            )
            .into(),
            time: format!("{} UTC", &self.date[11..19]).into(),
            raw: format!(
                "{} · {} gameplay · {score} score",
                self.mods(),
                if self.gameplay_lazer {
                    "lazer"
                } else {
                    "stable"
                }
            )
            .into(),
            hits: hits.as_str().into(),
            points: self
                .pp
                .map_or_else(|| "—".into(), |v| format!("{v:.1}").into()),
            achieved: format!("{}×", self.combo).into(),
            maximum: self
                .max_combo
                .map_or_else(Default::default, |v| format!("{v}× max").into()),
            cs: attr(0).into(),
            ar: attr(1).into(),
            od: attr(2).into(),
            hp: attr(3).into(),
            play_id: self.id.as_str().into(),
            pinned: false,
            difference: "".into(),
            gain: self
                .gain()
                .map_or_else(String::new, |gain| format!("{gain:+.1}"))
                .into(),
            played: chrono::NaiveDate::parse_from_str(
                self.date.get(..10).unwrap_or_default(),
                "%Y-%m-%d",
            )
            .map(|d| d.format("%-d %b %Y").to_string())
            .unwrap_or_default()
            .into(),
            replay: if self.preview {
                "No replay"
            } else if self.replay_hash.as_ref().is_some_and(|v| !v.is_empty()) {
                "Unverified"
            } else {
                "Not checked"
            }
            .into(),
            cover: if self.preview {
                match i32::from_str_radix(&self.map_hash, 16).unwrap_or_default() {
                    i @ 1..=8 => i - 1,
                    i @ 10..=74 => (i - 10 + 3) % 8,
                    _ => -1,
                }
            } else {
                -1
            },
            song: self.title.as_str().into(),
            artist: self.artist.as_str().into(),
            difficulty: self.difficulty.as_str().into(),
            mods: self.mods().into(),
            rating: self
                .stars
                .map_or_else(|| "—".to_owned(), |v| format!("{v:.2}"))
                .into(),
            accuracy: acc.as_str().into(),
            breakdown: format!("{} / {} / {} / {grade}", self.n300, self.n100, self.n50).into(),
            combo: format!("{} / {max}×", self.combo).into(),
            estimate: self
                .fc_pp
                .map_or_else(String::new, |v| format!("{v:.1}"))
                .into(),
            title: title.into(),
            subtitle: subtitle.into(),
            meta: format!("{}  ·  {}", self.player, self.clients()).into(),
            performance: self.performance().into(),
            stats: format!("{acc}   ·   {}×   ·   {grade}", self.combo).into(),
            details: format!(
                "{info}{base}\n{} UTC   ·   Score {}   ·   Combo {} / {max}\n{hits}",
                &self.date[11..19],
                self.raw_score,
                self.combo
            )
            .into(),
            attempts: attempts.into(),
        }
    }
}

type History = Vec<Arc<Play>>;

fn preview() -> serde_json::Result<History> {
    let plays: Vec<Play> = serde_json::from_str(include_str!("preview.json"))?;
    Ok(plays
        .into_iter()
        .map(|mut p| {
            p.preview = true;
            p.indexed()
        })
        .collect())
}

#[cfg(test)]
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

fn merge(
    history: &mut History,
    snapshot: Snapshot,
    cancel: &AtomicBool,
) -> Result<usize, &'static str> {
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
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled. Previous scores are unchanged.");
        }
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
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelled. Previous scores are unchanged.");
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
    sample_player: Option<String>,
    outcome: i32,
    client: i32,
    order: i32,
    reverse: bool,
    page: i32,
    size: usize,
    imported: bool,
}

struct Page {
    library_total: i32,
    coverage: String,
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
            sample_player: if !state.get_imported() && state.get_sample_player() > 0 {
                state
                    .get_sample_players()
                    .row_data(state.get_sample_player() as usize)
                    .map(|name| name.to_string())
            } else {
                None
            },
            outcome: state.get_outcome(),
            client: state.get_client(),
            order: state.get_order(),
            reverse: state.get_reverse(),
            page: state.get_page(),
            size: if matches!(state.get_view(), 2 | 3) {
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
            self.sample_player.as_ref()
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
            // Keep the released sample's ranking stable as the real calendar advances.
            let now = if self.imported {
                chrono::Utc::now().timestamp_millis()
            } else {
                use chrono::TimeZone;
                chrono::Utc
                    .with_ymd_and_hms(2026, 10, 19, 0, 0, 0)
                    .single()
                    .map_or(0, |day| day.timestamp_millis())
            };
            self.reports.retries(plays, &mut matches, now);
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
        let maps = matches
            .iter()
            .map(|p| (p.map_hash.as_str(), p.mode))
            .collect::<HashSet<_>>()
            .len();
        let fcs = matches.iter().filter(|p| p.fc).count();
        let years = matches
            .iter()
            .filter_map(|p| p.date.get(..4))
            .collect::<HashSet<_>>()
            .len();
        Page {
            library_total: plays.len() as i32,
            coverage: format!(
                "{maps} maps · {fcs} FCs · {years} {}",
                if years == 1 { "year" } else { "years" }
            ),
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
    Map(Box<map::Request>),
    DropMap,
    Detail(i32, Query),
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
    let mut scene = None;
    for job in rx {
        match job {
            Job::Map(request) => request.run(&ui, &history, &players, &mut scene, &revision),
            Job::DropMap => scene = None,
            Job::Detail(ticket, query) => {
                let rank = query.page;
                let play = query
                    .all(&history, &players)
                    .get(rank as usize)
                    .map(|p| Arc::clone(p));
                if ui
                    .upgrade_in_event_loop(move |ui| {
                        let state = ui.global::<ScoreExplorerState>();
                        if state.get_detail_ticket() != ticket || !state.get_details_open() {
                            return;
                        }
                        show_adjacent(&state, rank, play.as_deref());
                    })
                    .is_err()
                {
                    break;
                }
            }
            Job::Nearby(request) => request.run(&ui, &history),
            Job::Searches(edit) => edit.run(&ui),
            Job::Attempts(request) => {
                let (total, rows) = if request.imported {
                    request.find(&history)
                } else {
                    preview()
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
                    merge(&mut history, snapshot, &cancel).map(|new| (new, issues))
                });
                let count = history.len() as i32;
                let choices = if result.is_ok() {
                    scene = None;
                    players = history.iter().map(|p| p.player.clone()).collect();
                    players.sort();
                    players.dedup();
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
                                state.invoke_clear_history();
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
    if result.rows.iter().any(|(play, _)| play.preview) {
        crate::artwork::load_samples(
            ui,
            [
                include_bytes!("../src/art/0.svg"),
                include_bytes!("../src/art/1.svg"),
                include_bytes!("../src/art/2.svg"),
                include_bytes!("../src/art/3.svg"),
                include_bytes!("../src/art/4.svg"),
                include_bytes!("../src/art/5.svg"),
                include_bytes!("../src/art/6.svg"),
                include_bytes!("../src/art/7.svg"),
            ],
            |ui| ui.global::<ScoreExplorerState>().get_sample_covers(),
            |ui, images| ui.global::<ScoreExplorerState>().set_sample_covers(images),
        );
    }
    state.set_library_total(result.library_total);
    state.set_coverage(result.coverage.into());
    let keys: Vec<slint::SharedString> = result
        .rows
        .iter()
        .map(|(p, _)| {
            if p.preview {
                Default::default()
            } else {
                p.map_hash.as_str().into()
            }
        })
        .collect();
    state.invoke_artwork(ModelRc::new(VecModel::from(keys)), false);
    let rows: Vec<_> = result
        .rows
        .into_iter()
        .map(|(p, attempts)| {
            let mut row = p.row(attempts);
            if (state.get_imported() && state.get_source() > 0)
                || (!state.get_imported() && state.get_sample_player() > 0)
            {
                row.meta = format!("{} · {}", p.clients(), p.mode()).into();
            }
            row.pinned = result.pins.contains(&p.id);
            row
        })
        .collect();
    let points: Vec<_> = result
        .periods
        .into_iter()
        .map(|p| crate::bindings::ProgressionPoint {
            period: p.label.into(),
            date: chrono::NaiveDate::from_num_days_from_ce_opt(p.day)
                .map(|d| d.format("%b %-d, %Y").to_string())
                .unwrap_or_default()
                .into(),
            day: p.day,
            average: p.average.into(),
            value: p.value,
            known: p.known,
            missing: p.missing,
            plays: p.plays,
            fc: p.fc,
            mean_accuracy: p.mean_accuracy.into(),
            known_accuracy: p.known_accuracy,
            best_pp: p.best_pp.into(),
            known_pp: p.known_pp,
            older: p.older,
            newer: p.newer,
            floor: p.floor,
            step: p.step,
        })
        .collect();
    state.set_points(ModelRc::new(VecModel::from(points)));
    state.set_searching(false);
    state.set_rows(ModelRc::new(VecModel::from(rows)));
    state.set_total(result.total);
    state.set_page(result.page);
    state.set_pages(result.pages);
    if state.get_restoring() {
        state.set_restoring(false);
        state.set_restored(state.get_restored().wrapping_add(1));
    }
    state.set_loaded(true);
    // A visit may complete without another key or pointer press before a
    // settings or programmatic route change. Snapshot the settled results.
    if ui.get_route() == "score-explorer" && !ui.get_settings_open() {
        ui.invoke_observe_page();
    }
}

// Keep the original row numbers. Both the score query and saved searches resolve
// the selected player against the unfiltered roster, including row zero.
fn matching_players(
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
    ModelRc::new(VecModel::from(indices))
}

fn show_adjacent(state: &ScoreExplorerState<'_>, rank: i32, play: Option<&Play>) {
    state.set_detail_pending(false);
    if let Some(play) = play {
        let mut row = play.row(String::new());
        row.pinned = state.get_pins().iter().any(|id| id == row.play_id);
        state.set_detail_rank(rank);
        state.set_inspected(row.play_id.clone());
        state.set_detail_row(row);
        state.set_attempt_page(0);
        state.set_any_mods(false);
        state.invoke_compare();
    } else {
        state.set_detail_error("Could not open that play.".into());
    }
}

pub(crate) fn connect(ui: &Toolbox) {
    let (tx, rx) = mpsc::sync_channel(16);
    let revision = Arc::new(AtomicUsize::new(0));
    let background = Arc::clone(&revision);
    let weak = ui.as_weak();
    let state = ui.global::<ScoreExplorerState>();
    state.on_matching_players(matching_players);
    state.on_detail_artwork(crate::artwork::loader(
        ui,
        (800, 320),
        |ui| ui.global::<ScoreExplorerState>().get_detail_covers(),
        |ui, m| ui.global::<ScoreExplorerState>().set_detail_covers(m),
    ));
    state.on_artwork(crate::artwork::loader(
        ui,
        (384, 216),
        |ui| ui.global::<ScoreExplorerState>().get_covers(),
        |ui, m| ui.global::<ScoreExplorerState>().set_covers(m),
    ));
    let samples = std::cell::OnceCell::new();
    if let Ok(rows) = samples.get_or_init(preview) {
        let mut labels = vec![slint::SharedString::from("All players")];
        let players = rows
            .iter()
            .map(|p| p.player.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        labels.extend(players.into_iter().map(slint::SharedString::from));
        state.set_default_sample_player(
            labels
                .iter()
                .position(|label| label.as_str() == "Nori")
                .unwrap_or_default() as i32,
        );
        state.set_sample_players(ModelRc::new(VecModel::from(labels)));
    }
    if std::thread::Builder::new()
        .name("score-explorer".into())
        .spawn(move || worker(weak, rx, background))
        .is_err()
    {
        state.set_error("Could not start Score Explorer. Reopen the app to retry.".into());
        return;
    }
    let weak = ui.as_weak();
    map::connect(ui, tx.clone(), revision.clone());

    searches::connect(ui, tx.clone());
    nearby::connect(ui, tx.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    state.on_cancel_scan(move || signal.store(true, Ordering::Relaxed));
    let folders = tx.clone();
    let signal = Arc::clone(&cancel);
    let shared_ui = ui.as_weak();
    let shared_tx = tx.clone();
    let shared_cancel = cancel.clone();
    state.on_shared_history(move || {
        let Some(ui) = shared_ui.upgrade() else {
            return;
        };
        let s = ui.global::<ScoreExplorerState>();
        if s.get_busy() {
            return;
        }
        let Some(base) = crate::data_root() else {
            s.set_error("Storage unavailable.".into());
            return;
        };
        shared_cancel.store(false, Ordering::Relaxed);
        if shared_tx
            .try_send(Job::Import(Source::Shared(base), shared_cancel.clone()))
            .is_err()
        {
            s.set_error("Score worker busy. Try again.".into());
            return;
        }
        s.set_error("".into());
        s.set_progress("Opening imported scores…".into());
        s.set_scanning(true);
        s.set_busy(true);
    });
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
    let detail_jobs = tx.clone();
    let detail_ui = ui.as_weak();
    state.on_adjacent(move |delta| {
        let Some(ui) = detail_ui.upgrade() else {
            return;
        };
        let state = ui.global::<ScoreExplorerState>();
        let rank = state.get_detail_rank().saturating_add(delta);
        if !state.get_details_open()
            || state.get_detail_rank() < 0
            || state.get_detail_pending()
            || !(0..state.get_total()).contains(&rank)
        {
            return;
        }
        state.set_detail_error(Default::default());
        let ticket = state.get_detail_ticket().wrapping_add(1);
        state.set_detail_ticket(ticket);
        let mut q = Query::current(&ui);
        // Fetch the adjacent rank independently. Keep the grid, artwork,
        // scroll offset and opener intact even when crossing a page boundary.
        q.page = rank;
        q.size = 1;
        if q.imported {
            state.set_detail_pending(true);
            if detail_jobs.try_send(Job::Detail(ticket, q)).is_err() {
                show_adjacent(&state, rank, None);
            }
        } else {
            let rows = preview().unwrap_or_default();
            let matches = q.all(&rows, &[]);
            show_adjacent(&state, rank, matches.get(rank as usize).map(|p| p.as_ref()));
        }
    });
    state.on_refresh(move |delta| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreExplorerState>();
        if !state.get_restoring() && state.get_can_forward() {
            state.invoke_detail_branch();
        }
        if state.get_view() == 4 && !state.get_map_list() {
            state.set_searching(true);
            state.invoke_map_action(-1, 0., 0., 0.);
            return;
        }
        if state.get_map_raster().size().width > 0 || state.get_map_pending() {
            state.set_map_pending(false);
            state.set_map_raster(Default::default());
            let _ = tx.try_send(Job::DropMap);
        }
        let mut query = Query::current(&ui);
        if state.get_view() == 1 && !state.get_restoring() {
            state.set_trend_start(0.);
            state.set_trend_span(1.);
            state.set_trend_page(0);
            state.set_trend_selection(-1);
            state.set_trend_shown(true);
        }
        query.page = if delta == 0 {
            0
        } else {
            query.page.saturating_add(delta)
        };
        state.set_searching(true);
        let ticket = revision.fetch_add(1, Ordering::Relaxed) + 1;
        if !query.imported {
            // Keep the released sample immediately available to either host.
            match samples.get_or_init(preview) {
                Ok(plays) => display(&ui, query.run(plays, &[])),
                Err(_) => {
                    state.set_searching(false);
                    state.set_error("Could not read the bundled sample.".into());
                }
            }
        } else if tx.try_send(Job::Search(ticket, query)).is_err() {
            state.set_searching(false);
            state.set_restoring(false);
            state.set_error("Search busy. Please edit the search to retry.".into());
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_filter_preserves_roster_indices_and_reset_choice() {
        let players = ModelRc::from([
            "All players".into(),
            "Rin".into(),
            "Noa Star".into(),
            "NOA".into(),
            "Étoile".into(),
        ]);
        let matches = |query: &str| {
            matching_players(players.clone(), query.into())
                .iter()
                .collect::<Vec<_>>()
        };
        assert_eq!(matches("  "), [0, 1, 2, 3, 4]);
        assert_eq!(matches("all"), [0]);
        assert_eq!(matches("oA"), [2, 3]);
        assert_eq!(matches(" STAR   no "), [2]);
        assert_eq!(matches("éT"), [4]);
        assert!(matches("missing").is_empty());
    }

    #[test]
    fn username_search_reaches_the_end_of_a_large_roster() {
        let mut names = vec!["All players".into()];
        names.extend((0..1_500).map(|i| slint::SharedString::from(format!("User {i:04}"))));
        let players = ModelRc::new(VecModel::from(names));
        let rows = matching_players(players, "1499".into());
        assert_eq!(rows.row_count(), 1);
        assert_eq!(rows.row_data(0), Some(1_500));
    }

    #[test]
    fn shared_import_reads_the_tauri_suite_and_preserves_source()
    -> Result<(), Box<dyn std::error::Error>> {
        let parent = tempfile::tempdir()?;
        let base = parent.path().join("dev.acrawford.osu-toolbox.slint");
        std::fs::create_dir(&base)?;
        let shared =
            toolbox_storage::shared_home(&parent.path().join(toolbox_storage::SCORE_HOSTS[0]));
        let cancel = AtomicBool::new(false);
        assert!(sources::load(Source::Shared(base.clone()), &cancel, |_| {}).is_err());
        let peer = Profile::open_suite(&shared, &[])?;
        let path = parent.path().join("scores.db");
        std::fs::write(&path, stable_fixture())?;
        peer.import_score_file(&path)?;
        let before = peer.worker_snapshot()?;
        let (snapshot, _) = sources::load(Source::Shared(base.clone()), &cancel, |_| {})?;
        assert_eq!(snapshot.scores.len(), 2);
        assert_eq!(before, peer.worker_snapshot()?);
        cancel.store(true, Ordering::Relaxed);
        assert!(sources::load(Source::Shared(base), &cancel, |_| {}).is_err());
        assert_eq!(std::fs::read(path)?, stable_fixture());
        Ok(())
    }

    #[test]
    fn released_preview_has_matching_players_and_scores() -> Result<(), Box<dyn std::error::Error>>
    {
        let rows = preview()?;
        assert_eq!(rows.len(), 123);
        assert_eq!(
            rows.iter()
                .filter(|p| p.player == "Nori" && p.misses == 1)
                .count(),
            73
        );
        assert_eq!(
            rows.iter()
                .filter(|p| p.row(String::new()).cover >= 0)
                .count(),
            107
        );
        let selected = Attempts {
            id: "cover-0".into(),
            any_mods: false,
            page: 0,
            imported: false,
        };
        let (total, other) = selected.find(&rows);
        assert_eq!(total, 2);
        assert_eq!(other[1].id, "earlier");
        Ok(())
    }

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
        merge(&mut history, snapshot, &AtomicBool::default())?;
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
        let shared = toolbox_storage::shared_home(&base);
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
        assert_eq!(
            merge(&mut history, read_scores(&picked)?, &AtomicBool::default())?,
            2
        );
        assert_eq!(
            merge(&mut history, read_scores(&picked)?, &AtomicBool::default())?,
            0
        );
        assert!(read_scores(&sibling).is_err());
        assert_eq!(std::fs::read(&picked)?, data);
        let mut query = Query {
            filters: Default::default(),
            reports: Reports::default(),
            query: "rin hd abc".into(),
            mode: 1,
            source: 1,
            sample_player: None,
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
