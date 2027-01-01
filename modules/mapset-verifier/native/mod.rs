//! Toolbox-only local verification. No installation or profile is opened.
#![forbid(unsafe_code)]
mod matrix;
mod review;
mod snapshot;
use crate::{MapsetVerifierState as State, Toolbox};
use serde::Deserialize;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use snapshot::Snapshot;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use verifier_core::Asset;

type Overrides = BTreeMap<String, u8>;
type Scope = Option<usize>;
const LEVELS: [&str; 6] = ["All", "Error", "Problem", "Warning", "Minor", "Info"];
const TIERS: [&str; 7] = [
    "Unclassified",
    "Easy",
    "Normal",
    "Hard",
    "Insane",
    "Expert",
    "Ultra",
];
const MODES: [&str; 4] = ["Standard", "Taiko", "Catch", "Mania"];

#[derive(Deserialize)]
struct Difficulty {
    name: String,
    file: String,
    creator: String,
    mode: usize,
    tier: usize,
    inferred: usize,
    objects: usize,
    ar: f64,
    od: f64,
    cs: f64,
    hp: f64,
    stars: Option<f64>,
    incomplete: bool,
}
#[derive(Deserialize)]
struct Resource {
    name: String,
    size: u64,
    available: bool,
    detail: Option<String>,
}
#[derive(Deserialize)]
struct Issue {
    check: String,
    map: Scope,
    level: String,
    time: Option<f64>,
    message: String,
    evidence: Vec<[String; 3]>,
    file: Option<String>,
}
#[derive(Deserialize)]
struct Report {
    title: String,
    artist: String,
    maps: Vec<Difficulty>,
    files: Vec<Resource>,
    issues: Vec<Issue>,
    states: Vec<(String, Scope, Option<String>)>,
    warnings: Vec<String>,
}
struct Run {
    source: Option<PathBuf>,
    id: String,
    overrides: Overrides,
    report: Report,
}
impl Report {
    fn scope(&self, m: Scope) -> &str {
        m.and_then(|i| self.maps.get(i))
            .map_or("General", |d| &d.name)
    }
    fn describe(&self, i: usize) -> String {
        let f = &self.issues[i];
        let time = f
            .time
            .and_then(verifier_core::timestamp)
            .unwrap_or_else(|| "Untimed".into());
        let level = if f.level == "Minor" {
            "Negligible"
        } else {
            &f.level
        };
        format!(
            "{time}  ·  {level}  ·  {}  ·  {}\n{}",
            self.scope(f.map),
            label(&f.check),
            f.message
        )
    }
}
fn label(check: &str) -> String {
    match check {
        "CheckConcurrentLines" => return "Concurrent timing points".into(),
        "CheckBeforeLine" => return "Slider timing".into(),
        "CheckKiaiUnsnap" => return "Kiai timing".into(),
        "CheckBitrate" => return "Audio bitrate".into(),
        "CheckUnsnaps" => return "Off-grid objects".into(),
        "CheckWrongSnapping" => return "Snap consistency".into(),
        "CheckPreview" => return "Preview time".into(),
        "CheckInconsistentLines" => return "Timing across difficulties".into(),
        _ => {}
    }
    let mut name = String::new();
    for c in check.trim_start_matches("Check").chars() {
        if c.is_uppercase() && name.ends_with(char::is_lowercase) {
            name.push(' ');
        }
        name.push(c);
    }
    name
}
fn catalog() -> &'static BTreeMap<String, Vec<String>> {
    static CATALOG: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str::<Vec<Vec<String>>>(include_str!("../src/catalog.json"))
            .expect("bundled check catalog")
            .into_iter()
            .map(|r| (r[0].clone(), r))
            .collect()
    })
}
fn category(check: &str) -> &str {
    catalog().get(check).map_or("Other", |r| r[1].as_str())
}
fn wiki(key: &str) -> Option<&'static str> {
    include_str!("../../../docs/mapset-verifier-criteria.csv").lines()
        .find(|l|l.split_once(',').is_some_and(|(k,_)|k==key))?.split(',').nth(7)
        .filter(|u|u.starts_with("https://github.com/ppy/osu-wiki/blob/d70f1fe4fa2443a114d7e17be144d8900247fca4/wiki/Ranking_criteria/"))
}

fn example() -> Vec<Asset> {
    ["Easy","Normal","Hard","Insane"].into_iter().enumerate().map(|(i,tier)|{
        let points=if i==3 {"84375,-100,4,2,0,70,0,0\n84375,-80,4,2,0,60,0,0\n"} else {""};
        let text=format!("osu file format v14\n\n[General]\nAudioFilename: example.ogg\nMode: 0\nPreviewTime: 12000\n\n[Metadata]\nTitle:Afterimage\nArtist:Luma Tide\nCreator:nori\nVersion:{tier}\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:{}\nApproachRate:7\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,2,0,70,1,0\n{points}\n[HitObjects]\n128,192,1500,1,0,0:0:0:0:\n256,192,2000,1,0,0:0:0:0:\n384,192,84375,1,0,0:0:0:0:\n256,128,126012,1,0,0:0:0:0:\n",i+3);
        Asset{name:format!("Luma Tide - Afterimage (nori) [{tier}].osu"),size:text.len() as u64,bytes:Some(Arc::from(text.into_bytes())),hash:None}
    }).collect()
}

fn verify(
    source: Option<PathBuf>,
    overrides: Overrides,
    stop: &AtomicBool,
) -> Result<Run, &'static str> {
    let cancelled = || stop.load(Ordering::Acquire);
    let (files, warnings, id) = if let Some(path) = &source {
        let set = score_engine::mapsets::folder(path, cancelled).map_err(
            |_| "Could not read this folder. Choose a readable local set with saved .osu files.",
        )?;
        let files = set
            .files
            .into_iter()
            .map(|a| Asset {
                name: a.name,
                size: a.size,
                bytes: a.bytes,
                hash: a.hash,
            })
            .collect();
        (files, set.warnings, set.summary.id)
    } else {
        (example(), vec![], "example".into())
    };
    let mut report = verifier_core::verify(&files, warnings, &overrides, cancelled)?;
    report.omit_records();
    report.omit_inspection();
    let bytes = serde_json::to_vec(&report).map_err(|_| "Could not encode the report.")?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("Report exceeds 16 MiB. Try a smaller set.");
    }
    let report =
        serde_json::from_slice(&bytes).map_err(|_| "Could not read the verification report.")?;
    Ok(Run {
        source,
        id,
        overrides,
        report,
    })
}

#[derive(Clone, PartialEq, Eq)]
enum Row {
    Finding(usize),
    Cell(String, Scope),
    Map(usize),
    File(usize),
    Rule(String, String),
    History,
}
#[derive(Default)]
struct Session {
    current: Option<Run>,
    rows: Vec<Row>,
    cells: Vec<matrix::Cell>,
    grid_findings: Vec<usize>,
    filtered: Vec<usize>,
    closed: BTreeSet<String>,
    preferred: review::Selection,
    finding: Option<usize>,
    checks: Vec<String>,
    categories: Vec<String>,
    stop: Arc<AtomicBool>,
    baseline: Option<Snapshot>,
}
fn model(values: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        values
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}
fn scope_id(map: Scope) -> i32 {
    map.map_or(1, |i| i as i32 + 2)
}
fn reset(s: &State<'_>) {
    s.set_scope(0);
    s.set_matrix_filter(0);
    s.set_level(0);
    s.set_check(0);
    s.set_category(0);
    s.set_query("".into());
    s.set_untimed(false);
}
impl Session {
    fn install(&mut self, s: &State<'_>, run: Run, recheck: bool) {
        let r = &run.report;
        let old = self
            .current
            .as_ref()
            .filter(|prior| recheck && prior.id == run.id);
        let keep = old.is_some();
        let scope = old
            .and_then(|prior| {
                if s.get_scope() < 2 {
                    return Some(s.get_scope());
                }
                review::remap_scope(&prior.report, r, Some((s.get_scope() - 2) as usize))
                    .map(scope_id)
            })
            .unwrap_or_default();
        let check = self.checks.get(s.get_check() as usize).cloned();
        let category_filter = self.categories.get(s.get_category() as usize).cloned();
        self.preferred = old
            .map(|prior| self.preferred.refresh(&prior.report, r))
            .unwrap_or_default();
        s.set_example(run.source.is_none());
        s.set_title(r.title.as_str().into());
        s.set_subtitle(
            format!(
                "{}  ·  Mapped by {}  ·  {} difficulties",
                r.artist,
                r.maps[0].creator,
                r.maps.len()
            )
            .into(),
        );
        s.set_scopes(model(
            ["All difficulties".into(), "General".into()]
                .into_iter()
                .chain(r.maps.iter().map(|d| d.name.clone())),
        ));
        self.checks = std::iter::once("All checks".into())
            .chain(
                catalog()
                    .keys()
                    .chain(r.issues.iter().map(|f| &f.check))
                    .cloned()
                    .collect::<BTreeSet<_>>(),
            )
            .collect();
        self.categories = std::iter::once("All categories".into())
            .chain(
                self.checks
                    .iter()
                    .skip(1)
                    .map(|k| category(k).to_owned())
                    .collect::<BTreeSet<_>>(),
            )
            .collect();
        let mut tabs = vec!["All".to_owned(), "General".to_owned()];
        tabs.extend(r.maps.iter().map(|d| d.name.clone()));
        let fits = tabs.len() <= 6
            && tabs.iter().all(|name| name.chars().count() <= 10)
            && tabs.iter().map(|name| name.chars().count()).sum::<usize>() <= 42;
        s.set_short_scopes(model(if fits { tabs } else { Vec::new() }));
        s.set_checks(model(self.checks.iter().map(|k| label(k))));
        s.set_categories(model(self.categories.clone()));
        s.set_status(if run.source.is_none(){"Example uses synthetic .osu files without media. Editor jumps are disabled.".into()}else{format!("{} findings  ·  {} input warnings  ·  Open the matching difficulty in the editor before jumping.",r.issues.len(),r.warnings.len()).into()});
        self.current = Some(run);
        self.finding = self.preferred.issue;
        self.rows.clear();
        s.set_ready(true);
        if keep {
            s.set_scope(scope);
            s.set_check(
                self.checks
                    .iter()
                    .position(|item| Some(item) == check.as_ref())
                    .unwrap_or_default() as i32,
            );
            s.set_category(
                self.categories
                    .iter()
                    .position(|item| Some(item) == category_filter.as_ref())
                    .unwrap_or_default() as i32,
            );
        } else {
            self.closed.clear();
            s.set_page(0);
            s.set_rule_query("".into());
            reset(s);
        }
        self.render(s, None);
    }

    fn render(&mut self, s: &State<'_>, requested: Option<usize>) {
        let Some(run) = &self.current else { return };
        let r = &run.report;
        let page = s.get_page();
        let scope = s.get_scope();
        s.set_tier(
            usize::try_from(scope - 2)
                .ok()
                .and_then(|i| r.maps.get(i))
                .and_then(|d| run.overrides.get(&d.file))
                .copied()
                .unwrap_or_default()
                .into(),
        );
        let query = if page == 4 {
            s.get_rule_query()
        } else {
            s.get_query()
        }
        .trim()
        .to_lowercase();
        let category_index = s.get_category();
        let check_index = s.get_check();
        let level = s.get_level();
        let minor = s.get_minor();
        let untimed = s.get_untimed();
        let include = |check: &str, map: Scope| {
            (page == 2 || scope == 0 || scope == scope_id(map))
                && (category_index == 0
                    || self
                        .categories
                        .get(category_index as usize)
                        .is_some_and(|v| v == category(check)))
                && (check_index == 0
                    || self
                        .checks
                        .get(check_index as usize)
                        .is_some_and(|v| v == check))
        };
        let visible = |i: usize, f: &Issue| {
            include(&f.check, f.map)
                && (!untimed || f.time.is_none())
                && (minor || f.level != "Minor")
                && (level == 0
                    || LEVELS
                        .get(level as usize)
                        .is_some_and(|level| *level == f.level))
                && (query.is_empty()
                    || r.describe(i).to_lowercase().contains(&query)
                    || f.check.to_lowercase().contains(&query)
                    || category(&f.check).to_lowercase().contains(&query))
        };
        let mut rows = Vec::new();
        let mut headers = Vec::new();
        let mut times = Vec::new();
        let mut collapsed = Vec::new();
        let mut filtered = Vec::new();
        let mut cells = Vec::new();
        let mut grid_labels = Vec::new();
        let mut first_match = None;
        let mut labels = Vec::new();
        let mut push = |row, text| {
            rows.push(row);
            labels.push(text);
        };
        match page {
            0 | 1 => {
                let mut ids: Vec<_> = r
                    .issues
                    .iter()
                    .enumerate()
                    .filter(|(i, f)| visible(*i, f))
                    .map(|(i, _)| i)
                    .collect();
                if page == 1 {
                    ids.sort_by(|a, b| {
                        r.issues[*a]
                            .time
                            .unwrap_or(f64::INFINITY)
                            .total_cmp(&r.issues[*b].time.unwrap_or(f64::INFINITY))
                    });
                    filtered = ids.clone();
                } else {
                    let groups = review::group(
                        r,
                        ids,
                        s.get_by_category(),
                        &self.closed,
                        self.preferred.issue,
                    );
                    headers = groups.headers;
                    collapsed = groups.collapsed;
                    filtered = groups.ordered;
                    ids = groups.shown;
                }
                for i in ids {
                    let f = &r.issues[i];
                    let level = if f.level == "Minor" {
                        "Negligible"
                    } else {
                        &f.level
                    };
                    let prefix = if page == 1 || s.get_by_category() {
                        format!("{}  ·  ", label(&f.check))
                    } else {
                        String::new()
                    };
                    times.push(
                        f.time
                            .and_then(verifier_core::timestamp)
                            .unwrap_or_default(),
                    );
                    push(
                        Row::Finding(i),
                        format!("{prefix}{level}  ·  {}\n{}", r.scope(f.map), f.message),
                    );
                }
            }
            2 => {
                let lines = matrix::build(
                    r,
                    self.checks
                        .iter()
                        .skip(1)
                        .map(String::as_str)
                        .filter(|k| include(k, None)),
                    matrix::Filter {
                        kind: s.get_matrix_filter(),
                        query: &query,
                        require_match: s.get_level() != 0 || s.get_untimed(),
                    },
                    |i| visible(i, &r.issues[i]),
                );
                self.grid_findings = lines
                    .iter()
                    .flat_map(|line| line.cells.iter())
                    .flat_map(|cell| cell.items.iter().copied())
                    .collect();
                s.set_report_count(self.grid_findings.len() as i32);
                let pages = lines.len().div_ceil(16).max(1);
                let active = requested
                    .or_else(|| {
                        self.preferred.target(r, true).and_then(|row| {
                            let Row::Cell(check, _) = row else {
                                return None;
                            };
                            lines
                                .iter()
                                .position(|line| line.check == check)
                                .map(|n| n / 16)
                        })
                    })
                    .unwrap_or_default()
                    .min(pages - 1);
                s.set_grid_page(active as i32);
                s.set_grid_pages(pages as i32);
                s.set_summary(
                    format!("{} checks  ·  Page {} of {pages}", lines.len(), active + 1).into(),
                );
                s.set_columns(model(
                    std::iter::once("General".to_owned()).chain(
                        r.maps
                            .iter()
                            .map(|d| format!("{}\n{}", d.name, MODES[d.mode])),
                    ),
                ));
                for line in lines.into_iter().skip(active * 16).take(16) {
                    grid_labels.push(label(line.check));
                    for (col, cell) in line.cells.into_iter().enumerate() {
                        if first_match.is_none() && !cell.items.is_empty() {
                            first_match = Some(cells.len());
                        }
                        push(
                            Row::Cell(line.check.to_owned(), col.checked_sub(1)),
                            cell.caption.clone(),
                        );
                        cells.push(cell);
                    }
                }
            }
            3 => {
                for (i, d) in r.maps.iter().enumerate() {
                    push(
                        Row::Map(i),
                        format!(
                            "{}  ·  {}  ·  {}\n{} objects  ·  {}",
                            d.name, MODES[d.mode], TIERS[d.tier], d.objects, d.file
                        ),
                    );
                }
                for (i, f) in r.files.iter().enumerate() {
                    push(
                        Row::File(i),
                        format!(
                            "{}\n{} bytes  ·  {}",
                            f.name,
                            f.size,
                            if f.available {
                                "Available"
                            } else {
                                "Missing data"
                            }
                        ),
                    );
                }
            }
            4 => {
                for (k, v) in catalog() {
                    for criterion in v[4].split('|') {
                        let text = format!("{}  ·  {}\n{}", label(k), v[1], criterion);
                        if query.is_empty()
                            || text.to_lowercase().contains(&query)
                            || k.to_lowercase().contains(&query)
                        {
                            push(Row::Rule(k.clone(), criterion.into()), text);
                        }
                    }
                }
            }
            _ => push(
                Row::History,
                "Current check\nCompare with the pinned session baseline".to_owned(),
            ),
        }
        let target = self.preferred.target(r, page == 2);
        let index = target
            .and_then(|v| rows.iter().position(|row| *row == v))
            .or(first_match)
            .unwrap_or_default();
        let name = [
            "findings",
            "in timeline",
            "cells",
            "items",
            "references",
            "report",
        ][page as usize];
        if page != 2 {
            let count = if page < 2 { filtered.len() } else { rows.len() };
            let summary = if page < 2 && scope > 0 {
                format!(
                    "{}  ·  {count} {name}",
                    r.scope(usize::try_from(scope - 2).ok())
                )
            } else {
                format!("{count} {name}")
            };
            s.set_summary(summary.into());
        }
        self.filtered = filtered;
        s.set_times(model(times));
        s.set_has_closed(collapsed.contains(&true));
        s.set_collapsed(ModelRc::new(VecModel::from(collapsed)));
        self.cells = cells;
        s.set_grid_labels(model(grid_labels));
        s.set_headers(model(headers));
        self.rows = rows;
        s.set_rows(model(labels));
        if requested.is_some() || self.preferred.target(r, true).is_none() {
            self.select(s, index);
        } else {
            self.show(s, index);
        }
    }
    fn select(&mut self, s: &State<'_>, index: usize) {
        self.show(s, index);
        if let Some(row) = self.rows.get(index) {
            self.preferred.remember(row, self.finding);
        }
    }
    fn show(&mut self, s: &State<'_>, index: usize) {
        s.set_confirm(false);
        s.set_confirm_group(false);
        s.set_stamp("".into());
        s.set_inspector_title("".into());
        s.set_inspector_meta("".into());
        s.set_occurrence(0);
        s.set_occurrences(0);
        s.set_linked(false);
        let Some(row) = self.rows.get(index) else {
            s.set_selected(-1);
            s.set_detail("No matching results. Try changing your filters.".into());
            return;
        };
        s.set_selected(index as i32);
        let Some(run) = &self.current else { return };
        let r = &run.report;
        let detail = match row {
            Row::Finding(i) => {
                self.finding = Some(*i);
                let f = &r.issues[*i];
                if let Some(t) = f.time.and_then(verifier_core::timestamp) {
                    s.set_stamp(t.into());
                }
                let evidence = f
                    .evidence
                    .iter()
                    .map(|v| v.join("  ·  "))
                    .collect::<Vec<_>>()
                    .join("\n");
                s.set_inspector_title(label(&f.check).into());
                let level = if f.level == "Minor" { "Negligible" } else { &f.level };
                s.set_inspector_meta(
                    format!("{level}  ·  {}  ·  {}", r.scope(f.map), category(&f.check)).into(),
                );
                let file = f.file.as_deref()
                    .or_else(|| f.map.map(|m| r.maps[m].file.as_str()))
                    .unwrap_or("General");
                if evidence.is_empty() {
                    format!("{}\n\n{file}", f.message)
                } else {
                    format!("{}\n\n{evidence}\n\n{file}", f.message)
                }
            }
            Row::Cell(k, m) => {
                let cell=&self.cells[index];
                let position=self.preferred.occurrence(&cell.items);
                self.finding=cell.items.get(position).copied();
                s.set_linked(self.finding.is_some());
                s.set_occurrences(cell.items.len() as i32);
                if let Some(i)=self.finding{
                    s.set_occurrence(position as i32+1);
                    let f=&r.issues[i];
                    if let Some(time)=f.time.and_then(verifier_core::timestamp){s.set_stamp(time.into());}
                    let evidence=f.evidence.iter().map(|v|v.join("  ·  ")).collect::<Vec<_>>().join("\n");
                    format!("{}\n{}\n{evidence}",r.describe(i),cell.reason)
                }else{format!("{}  ·  {}\n{}",label(k),r.scope(*m),cell.reason)}
            }
            Row::Map(i) => {
                let d = &r.maps[*i];
                let stars = d
                    .stars
                    .map_or_else(|| "Unavailable".into(), |v| format!("{v:.2} ★"));
                format!(
                    "{}  ·  {stars}\n{}\n\nMapped by {}\n{}  ·  Inferred {}\nAR {}   OD {}   CS {}   HP {}\n\n{}\n{}",
                    d.name,
                    d.file,
                    d.creator,
                    TIERS[d.tier],
                    TIERS[d.inferred],
                    d.ar,
                    d.od,
                    d.cs,
                    d.hp,
                    if d.incomplete { "Partial data" } else { "" },
                    r.warnings.join("\n")
                )
            }
            Row::File(i) => {
                let f = &r.files[*i];
                format!(
                    "{}\n\n{}\n\n{}",
                    f.name,
                    f.detail.as_deref().unwrap_or("No extra metadata"),
                    r.warnings.join("\n")
                )
            }
            Row::Rule(k, c) => {
                s.set_linked(wiki(c).is_some());
                let rule = &catalog()[k];
                format!(
                    "{k}\n\n{}  ·  {}  ·  {}\n\n{}\n\nReview the criteria and mapping intent manually. Automated checks cannot certify rankability.",
                    rule[1],
                    rule[2],
                    rule[3],
                    c.replace('-', " ")
                )
            }
            Row::History => self.baseline.as_ref().and_then(|old|old.compare(run,s.get_minor()))
                .unwrap_or_else(||"Pin this report, then recheck the same source. Save a snapshot as a new JSON file to compare after restarting Toolbox. Snapshots include finding descriptions and an opaque source ID.".into()),
        };
        s.set_detail(detail.into());
    }
    fn action(&mut self, s: &State<'_>, command: &str, arg: i32) {
        let row = self.rows.get(s.get_selected() as usize).cloned();
        let Some(run) = &self.current else { return };
        let r = &run.report;
        match (command, row) {
            ("return", _) => s.set_ready(true),
            ("change", _) => s.set_ready(false),
            ("page", row) => {
                if arg == 4 {
                    s.set_rule_query("".into());
                }
                if s.get_page() == 2
                    && arg < 2
                    && let Some(Row::Cell(_, m)) = row
                {
                    s.set_scope(scope_id(m));
                }
                s.set_page(arg);
                self.render(s, None);
            }
            ("refresh", _) => self.render(s, None),
            ("difficulty" | "scope", _) => {
                if command == "difficulty" {
                    s.set_scope(arg);
                }
                self.closed.clear();
                self.render(s, None);
                // Changing difficulty is explicit navigation. Carry the displayed
                // result into the matrix even when the prior scope is filtered out.
                if let Some(row) = self.rows.get(s.get_selected() as usize) {
                    self.preferred.remember(row, self.finding);
                }
            }
            ("header-copy", _) => {
                if s.get_selected() != arg {
                    self.select(s, arg as usize);
                }
                self.action(s, "group", 0);
            }
            ("toggle", _) => {
                let Some(Row::Finding(id)) = self.rows.get(arg as usize) else {
                    return;
                };
                let key = review::group_key(&r.issues[*id], s.get_by_category());
                if !self.closed.remove(key) {
                    self.closed.insert(key.to_owned());
                }
                self.render(s, None);
            }
            ("expand", _) => {
                self.closed.clear();
                self.render(s, None);
            }
            ("grid-page", _) => self.render(s, Some(arg.max(0) as usize)),
            ("grid-filter", _) => self.render(s, None),
            ("grouping", _) => {
                self.closed.clear();
                s.set_by_category(!s.get_by_category());
                self.render(s, None);
            }
            ("narrow", Some(Row::Finding(i))) => {
                let f = &r.issues[i];
                if s.get_by_category() {
                    s.set_category(
                        self.categories
                            .iter()
                            .position(|v| v == category(&f.check))
                            .unwrap_or_default() as i32,
                    );
                } else {
                    s.set_check(
                        self.checks
                            .iter()
                            .position(|v| v == &f.check)
                            .unwrap_or_default() as i32,
                    );
                }
                self.render(s, None);
            }
            ("grid-rule", _) => {
                let index = arg as usize * (r.maps.len() + 1);
                if let Some(Row::Cell(check, _)) = self.rows.get(index) {
                    s.set_rule_query(check.as_str().into());
                    s.set_page(4);
                    self.render(s, None);
                }
            }
            ("step", Some(Row::Cell(_, _))) => {
                let index = s.get_selected() as usize;
                let next = s.get_occurrence() - 1 + arg;
                if let Some(&id) = self.cells[index].items.get(next as usize) {
                    self.preferred.issue = Some(id);
                    self.select(s, index);
                }
            }
            ("reset", _) => {
                reset(s);
                self.closed.clear();
                s.set_minor(false);
                self.render(s, None);
            }
            ("select", _) => self.select(s, arg as usize),
            ("step", _) => {
                let next = s.get_selected() + arg;
                if (next as usize) < self.rows.len() {
                    self.select(s, next as usize);
                }
            }
            ("inspect", Some(Row::Cell(k, m))) => {
                self.closed.clear();
                self.preferred
                    .remember(&Row::Cell(k.clone(), m), self.finding);
                s.set_scope(scope_id(m));
                s.set_check(self.checks.iter().position(|v| v == &k).unwrap_or_default() as i32);
                s.set_page(0);
                self.render(s, None);
            }
            ("rule", Some(Row::Finding(i))) => {
                s.set_page(4);
                s.set_rule_query(r.issues[i].check.as_str().into());
                self.render(s, None);
            }
            ("wiki", Some(Row::Rule(_, key))) => {
                if let Some(url) = wiki(&key) {
                    open(s, url);
                }
            }
            ("pin", _) => {
                self.baseline = Some(Snapshot::capture(run));
                self.select(s, 0);
            }
            ("copy", Some(Row::Cell(_, _))) => {
                if let Some(i) = self.finding {
                    copy(s, r.describe(i));
                }
            }
            ("copy", Some(Row::Finding(i))) => copy(s, r.describe(i)),
            ("bulk" | "group", selection) => {
                let group = command == "group";
                let ids: Vec<_> = if s.get_page() == 2 {
                    self.grid_findings.clone()
                } else {
                    let Some(Row::Finding(selected)) = selection else {
                        return;
                    };
                    let by_category = s.get_page() == 0 && s.get_by_category();
                    let key = review::group_key(&r.issues[selected], by_category);
                    self.filtered
                        .iter()
                        .copied()
                        .filter(|&id| {
                            !group || review::group_key(&r.issues[id], by_category) == key
                        })
                        .collect()
                };
                let confirmed = if group {
                    s.get_confirm_group()
                } else {
                    s.get_confirm()
                };
                let ask = ids.len() > 25 && !confirmed;
                s.set_confirm_group(ask && group);
                s.set_confirm(ask && !group);
                if ask {
                    s.set_status(
                        format!(
                            "Copy {} visible findings? Click Confirm copy to continue.",
                            ids.len()
                        )
                        .into(),
                    );
                    return;
                }
                copy(
                    s,
                    ids.into_iter()
                        .map(|i| r.describe(i))
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                );
            }
            ("time" | "jump", Some(Row::Finding(_) | Row::Cell(_, _))) => {
                let Some(i) = self.finding else { return };
                if let Some(t) = r.issues[i].time.and_then(verifier_core::timestamp) {
                    if command == "jump" && run.source.is_some() {
                        open(s, &format!("osu://edit/{t}"));
                    } else {
                        copy(s, t);
                    }
                }
            }
            _ => {}
        }
    }
}
fn open(s: &State<'_>, url: &str) {
    if opener::open(url).is_err() {
        s.set_status("No registered application could open this link.".into());
    }
}
fn copy(s: &State<'_>, text: String) {
    let ok = arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .is_ok();
    s.set_status(
        if ok {
            "Copied to clipboard."
        } else {
            "Could not access the clipboard."
        }
        .into(),
    );
}

pub(crate) fn connect(ui: &Toolbox) {
    let session = Arc::new(Mutex::new(Session::default()));
    let weak = ui.as_weak();
    ui.global::<State>().on_run(move |cmd, arg| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<State>();
        let command = cmd.as_str();
        if matches!(command, "save" | "compare") {
            if !s.get_snapshot_busy() && !s.get_busy() {
                snapshot::choose(&ui, Arc::clone(&session), command == "save");
            }
            return;
        }
        let Ok(mut data) = session.try_lock() else {
            return;
        };
        if command == "cancel" {
            data.stop.store(true, Ordering::Release);
            s.set_status("Cancelling…".into());
            return;
        }
        if !matches!(command, "folder" | "example" | "recheck" | "tier") {
            data.action(&s, command, arg);
            return;
        }
        if s.get_busy() {
            return;
        }
        let recheck = matches!(command, "recheck" | "tier");
        let mut overrides = Overrides::new();
        let source = match command {
            "folder" => {
                let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose a saved mapset folder")
                    .pick_folder()
                else {
                    return;
                };
                let Ok(path) = osu_media::selected_directory(&path) else {
                    s.set_status("Choose a readable local folder.".into());
                    return;
                };
                Some(path)
            }
            "example" => None,
            _ => {
                let Some(run) = &data.current else { return };
                overrides = run.overrides.clone();
                if command == "tier" {
                    let Some(d) = run.report.maps.get((s.get_scope() - 2) as usize) else {
                        return;
                    };
                    s.set_tier(overrides.get(&d.file).copied().unwrap_or_default().into());
                    if arg == 0 {
                        overrides.remove(&d.file);
                    } else {
                        overrides.insert(d.file.clone(), arg as u8);
                    }
                }
                run.source.clone()
            }
        };
        s.set_busy(true);
        s.set_status("Checking saved difficulties and resources…".into());
        data.stop = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&data.stop);
        let session = Arc::clone(&session);
        let weak = ui.as_weak();
        let worker = std::thread::Builder::new()
            .name("mapset-verifier".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| verify(source, overrides, &stop))
                    .unwrap_or(Err("Verification stopped. Try a smaller set."));
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    let s = ui.global::<State>();
                    s.set_busy(false);
                    if stop.load(Ordering::Acquire) {
                        s.set_status("Verification cancelled.".into());
                        return;
                    }
                    match result {
                        Ok(run) => {
                            if let Ok(mut session) = session.lock() {
                                session.install(&s, run, recheck);
                            }
                        }
                        Err(e) => s.set_status(e.into()),
                    }
                });
            });
        if worker.is_err() {
            s.set_busy(false);
            s.set_status("Could not start verification. Try again.".into());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn example_is_verified() {
        let run = verify(None, Overrides::new(), &AtomicBool::new(false))
            .expect("valid synthetic example");
        assert_eq!(run.report.maps.len(), 4);
        assert!(!run.report.issues.is_empty());
        assert!(catalog().contains_key("CheckConcurrentLines"));
        assert!(wiki("catch/avoid-using-combo-colours-220").is_some());
    }
    #[test]
    fn cancelled_scan_has_no_report() {
        assert!(verify(None, Overrides::new(), &AtomicBool::new(true)).is_err());
    }
}
