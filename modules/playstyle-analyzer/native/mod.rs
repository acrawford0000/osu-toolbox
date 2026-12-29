//! Local playstyle analysis with confirmed tablet history. No installation discovery or driver writes.
#![forbid(unsafe_code)]
mod analysis;
mod history;
mod recordings;
use crate::{PlaystyleAnalyzerState as State, Toolbox};
use analysis::{Jump, Play, SKILLS, median, number, revisions};
use slint::{ComponentHandle, ModelRc, SharedString};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use analysis::Period;
use recordings::Recording;

const AIM_PAGE: usize = 6;
const SKILL_PAGE: usize = 5;

fn watch_targets(page: &[&Play]) -> Vec<Option<Recording>> {
    page.iter().map(|p| p.recording.clone()).collect()
}

#[derive(Default)]
struct Session {
    paths: Vec<PathBuf>,
    watch: Vec<Option<Recording>>,
    plays: Vec<Play>,
    players: Vec<String>,
    periods: Vec<Period>,
    history_loaded: bool,
    editing: Option<usize>,
    cancel: Arc<AtomicBool>,
    message: String,
}
fn strings(items: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::from(
        items
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>()
            .as_slice(),
    )
}
fn demo() -> Vec<Play> {
    let titles = [
        "After Hours",
        "Echo Valley",
        "Glass Lake",
        "Skyfold",
        "Paper Moon",
        "Last Light",
    ];
    (0..72usize)
        .map(|i| {
            let tag = i % 6;
            let error = (i as f64 * 0.38).sin() * 0.32;
            Play {
                player: "Nova".into(),
                title: format!("{} [{} {}]", titles[i / 6 % 6], SKILLS[tag], i / 6 + 1),
                hash: i.to_string(),
                day: format!("2026-05-{:02}T12:00:00Z", 20 - i / 4),
                mods: "NM".into(),
                stars: Some(5. + (i % 10) as f64 * 0.04),
                accuracy: Some([95.7, 97.4, 97.5, 98.6, 98.3, 96.2][tag] + (i % 4) as f64 * 0.1),
                misses: [6, 2, 3, 1, 1, 5][tag],
                total: 504,
                pp: Some(190. + (i % 23) as f64 * 2.),
                tags: vec![tag],
                community: i < 54,
                jumps: if i % 4 == 0 {
                    (0..12)
                        .map(|j| Jump {
                            at: 1000. + j as f64 * 250.,
                            error: error + (j as f64).cos() * 0.1,
                            side: 0.14,
                            timing: j as f64 * 4. - 22.,
                        })
                        .collect()
                } else {
                    Vec::new()
                },
                ..Play::default()
            }
        })
        .collect()
}

impl Session {
    fn replace(&mut self, s: &State<'_>, plays: Vec<Play>, message: String) {
        self.editing = None;
        self.plays = plays;
        self.message = message;
        self.players = self.plays.iter().map(|p| p.player.clone()).collect();
        self.players.sort();
        self.players.dedup();
        s.set_players(strings(self.players.clone()));
        s.set_player(
            self.plays
                .first()
                .and_then(|p| self.players.iter().position(|name| name == &p.player))
                .unwrap_or_default() as i32,
        );
        s.set_mode(self.plays.first().map_or(0, |p| i32::from(p.mode)));
        s.set_sample(0);
        let preferred = self
            .plays
            .first()
            .and_then(|p| p.tags.first())
            .copied()
            .unwrap_or(6);
        s.set_selected(preferred as i32);
        s.set_finding(0);
        reset_player(s);
    }
    fn player(&self, s: &State<'_>) -> &str {
        self.players
            .get(s.get_player() as usize)
            .map_or("", String::as_str)
    }
    fn edit(&mut self, s: &State<'_>, cmd: &str) -> Result<(), &'static str> {
        let player = self.player(s).to_owned();
        if player.is_empty() {
            return Err("Choose a player first.");
        }
        let sample = self.paths.is_empty();
        let index = self
            .periods
            .iter()
            .enumerate()
            .filter(|(_, p)| p.player == player && p.sample == sample)
            .nth((s.get_period() - 1) as usize)
            .map(|(i, _)| i);
        if cmd == "manual" || (cmd == "simulate" && sample) {
            self.editing = None;
            reset_player(s);
            if cmd == "simulate" {
                s.set_observed(true);
                s.set_start("2026-05-10".into());
                s.set_area("100, 56.25, 50, 30, 0".into());
                s.set_setup("Sample tablet / profile 1".into());
                s.set_client(0);
            }
            return Ok(());
        }
        if cmd == "edit" {
            let i = index.ok_or("Choose a period.")?;
            let p = &self.periods[i];
            self.editing = Some(i);
            s.set_editing(true);
            s.set_absolute(false);
            s.set_client(i32::from(p.client));
            s.set_setup(p.setup.as_str().into());
            s.set_start(p.start.as_str().into());
            s.set_finish(p.end.as_str().into());
            s.set_area(p.area.map(|x| x.to_string()).join(", ").into());
            s.set_observed(p.observed);
            return Ok(());
        }
        let before = self.periods.clone();
        if cmd == "remove" {
            if let Some(i) = index {
                self.periods.remove(i);
            }
        } else if cmd == "clear" {
            if !s.get_clearing() {
                s.set_clearing(true);
                return Ok(());
            }
            self.periods
                .retain(|p| p.player != player || p.sample != sample);
        } else {
            let setup = s.get_setup().trim().to_owned();
            if !s.get_absolute() || setup.is_empty() || setup.len() > 80 {
                return Err("Identify the setup and confirm absolute input.");
            }
            let area: [f64; 5] = s
                .get_area()
                .split(',')
                .map(|v| v.trim().parse::<f64>())
                .collect::<Result<Vec<_>, _>>()
                .ok()
                .and_then(|v| v.try_into().ok())
                .ok_or("Enter five comma-separated measurements.")?;
            if !area[..2].iter().all(|v| (1.0..=2000.).contains(v))
                || !area[2..4].iter().all(|v| v.abs() <= 2000.)
                || !(0.0..=360.).contains(&area[4].abs())
            {
                return Err("Invalid area dimensions, center or rotation.");
            }
            let start = s.get_start().trim().to_owned();
            let end = s.get_finish().trim().to_owned();
            let valid = history::valid_date;
            if !valid(&start) || (!end.is_empty() && (!valid(&end) || end <= start)) {
                return Err("Use ordered UTC dates through today in YYYY-MM-DD format.");
            }
            let client = s.get_client() == 1;
            if self.editing.is_none()
                && self
                    .periods
                    .iter()
                    .filter(|p| p.player == player && p.sample == sample)
                    .count()
                    >= 100
            {
                return Err("This player already has 100 periods.");
            }
            let observed = s.get_observed();
            if observed && (!sample || start != "2026-05-10" || area != [100., 56.25, 50., 30., 0.])
            {
                return Err("Observed dimensions and dates must match the sample profile.");
            }
            if self.periods.iter().enumerate().any(|(i, p)| {
                Some(i) != self.editing
                    && p.sample == sample
                    && p.player == player
                    && client == p.client
                    && (p.end.is_empty() || start < p.end)
                    && (end.is_empty() || p.start < end)
            }) {
                return Err("Periods cannot overlap in the same client.");
            }
            let period = Period {
                sample,
                observed,
                player,
                client,
                setup,
                area,
                start,
                end,
            };
            if let Some(i) = self.editing {
                self.periods[i] = period;
            } else {
                self.periods.push(period);
            }
        }
        if let Err(e) = history::save(&before, &self.periods) {
            self.periods = before;
            return Err(e);
        }
        self.editing = None;
        reset_player(s);
        Ok(())
    }

    fn render(&mut self, s: &State<'_>) {
        let player = self.player(s);
        s.set_demo(self.paths.is_empty());
        let periods: Vec<_> = self
            .periods
            .iter()
            .filter(|p| p.player == player && p.sample == self.paths.is_empty())
            .collect();
        s.set_periods(strings(
            std::iter::once("All dates".to_string()).chain(periods.iter().map(|p| p.label())),
        ));
        let rows = analysis::sample(
            self.plays
                .iter()
                .filter(|p| p.player == player && i32::from(p.mode) == s.get_mode())
                .collect(),
            s.get_sample(),
        );
        let maps = revisions(&rows, |_| Some(1.)).len();
        let usable: Vec<_> = rows
            .iter()
            .copied()
            .filter(|p| !p.jumps.is_empty())
            .collect();
        let matched = usable
            .iter()
            .filter(|p| periods.iter().any(|a| a.contains(p)))
            .count();
        let range = match (
            rows.iter().map(|p| &p.day).min(),
            rows.iter().map(|p| &p.day).max(),
        ) {
            (Some(a), Some(b)) => format!("{} – {}", day(a), day(b)),
            _ => "No plays in scope".into(),
        };
        s.set_metrics(strings([
            rows.len().to_string(),
            maps.to_string(),
            usable.len().to_string(),
            matched.to_string(),
            range,
            format!(
                "{} untagged plays",
                rows.iter().filter(|p| p.tags.is_empty()).count()
            ),
            format!("{} checked", rows.len()),
            format!("{} confirmed periods", periods.len()),
        ]));
        let results = analysis::skills(&rows);
        let target = ["", "Strength", "Practice", "Mixed", "Sparse"]
            .get(s.get_finding() as usize)
            .copied()
            .unwrap_or_default();
        let included = |i: usize| {
            (i != 6 || results[i].count > 0) && (target.is_empty() || results[i].finding == target)
        };
        let mut skill = (s.get_selected() as usize).min(6);
        let matching = (0..results.len())
            .filter(|&i| included(i))
            .collect::<Vec<_>>();
        if !included(skill) {
            skill = matching
                .iter()
                .copied()
                .find(|&i| results[i].count > 0)
                .or_else(|| matching.first().copied())
                .unwrap_or(0);
            s.set_selected(skill as i32);
        }
        let active = &results[skill];
        s.set_skills(strings(results.iter().map(|r| r.label.clone())));
        s.set_findings(strings(results.iter().map(|r| r.finding.to_string())));
        s.set_medians(strings(results.iter().map(|r| r.accuracy.clone())));
        s.set_rates(strings(results.iter().map(|r| r.misses.clone())));
        s.set_gaps(strings(results.iter().map(|r| r.gap.clone())));
        s.set_indices(ModelRc::from(
            matching
                .iter()
                .map(|i| *i as i32)
                .collect::<Vec<_>>()
                .as_slice(),
        ));
        s.set_heading(SKILLS[skill].into());
        s.set_details(active.coverage.as_str().into());
        s.set_advice(active.advice.into());
        let mut visible: Vec<_> = rows.iter().copied().filter(|p| p.tagged(skill)).collect();
        if s.get_page() == 1 {
            let first = periods.get((s.get_period() - 1) as usize);
            let second = periods.get((s.get_second() - 1) as usize);
            let summarize = |v: &[&Play]| {
                let values = revisions(v, |p| {
                    if p.jumps.iter().filter(|j| j.timing.abs() <= 16.).count() >= 6 {
                        p.bias()
                    } else {
                        None
                    }
                });
                format!(
                    "{} recordings · {} qualifying maps · {} radii",
                    v.len(),
                    values.len(),
                    number(median(values.into_iter()), "")
                )
            };
            visible = usable
                .into_iter()
                .filter(|p| first.is_none_or(|a| a.contains(p)))
                .take(if second.is_some() { 100 } else { 200 })
                .collect();
            let mut summary = summarize(&visible);
            if let Some(b) = second {
                if first.is_some_and(|a| a.compatible(b) && s.get_period() != s.get_second()) {
                    let other: Vec<_> = rows
                        .iter()
                        .copied()
                        .filter(|p| !p.jumps.is_empty() && b.contains(p))
                        .take(100)
                        .collect();
                    summary.push_str(&format!("   vs   {}", summarize(&other)));
                } else {
                    summary.push_str(
                        " · Choose two different periods with matching setups and aspect ratios.",
                    );
                }
            }
            if s.get_mode() != 0 {
                summary = "Aim requires osu!standard recordings.".into();
            }
            s.set_dates(summary.into());
            visible.sort_by(|a, b| b.day.cmp(&a.day));
            let trend: Vec<_> = visible
                .iter()
                .rev()
                .filter_map(|p| p.bias().map(|v| v as f32))
                .collect();
            s.set_trend(ModelRc::from(trend.as_slice()));
        }
        let aim = s.get_page() == 1;
        let size = if aim { AIM_PAGE } else { SKILL_PAGE };
        let start =
            (s.get_offset().max(0) as usize).min(visible.len().saturating_sub(1) / size * size);
        let end = (start + size).min(visible.len());
        s.set_offset(start as i32);
        s.set_more(end < visible.len());
        s.set_pagination(if visible.is_empty() {
            "No supporting plays".into()
        } else {
            let unit = if aim { "recordings" } else { "plays" };
            format!("{}–{end} of {} {unit}", start + 1, visible.len()).into()
        });
        let page = &visible[start..end];
        // Keep row order from the final filtered and paginated presentation.
        // Never use the original file-dialog order or match by beatmap hash.
        self.watch = if aim { watch_targets(page) } else { Vec::new() };
        s.set_watchable(ModelRc::from(
            self.watch
                .iter()
                .map(Option::is_some)
                .collect::<Vec<_>>()
                .as_slice(),
        ));
        if s.get_page() == 1 {
            s.set_jumps(strings(page.iter().map(|p| {
                format!(
                    "{} · {} · {} · {} jumps · {}r",
                    day(&p.day),
                    if p.lazer { "lazer" } else { "stable" },
                    p.title.chars().take(24).collect::<String>(),
                    p.jumps.len(),
                    number(p.bias(), "")
                )
            })));
            if let Some(p) = page.get(s.get_recording() as usize) {
                let on = p.jumps.iter().filter(|j| j.timing.abs() <= 16.).count();
                let early = p.jumps.iter().filter(|j| j.timing < -16.).count();
                let side = number(
                    median(
                        p.jumps
                            .iter()
                            .filter(|j| j.timing.abs() <= 16.)
                            .map(|j| j.side),
                    ),
                    "",
                );
                let late = p.jumps.len() - early - on;
                s.set_details(
                    format!(
                        "{early} early · {on} on time · {late} late · median sideways {side} radii"
                    )
                    .into(),
                );
                let offset = (s.get_jump_offset().max(0) as usize)
                    .min(p.jumps.len().saturating_sub(1) / 5 * 5);
                let finish = (offset + 5).min(p.jumps.len());
                s.set_jump_offset(offset as i32);
                s.set_more_jumps(finish < p.jumps.len());
                s.set_jump_range(format!("{}–{finish} of {}", offset + 1, p.jumps.len()).into());
                s.set_jump_rows(strings(p.jumps[offset..finish].iter().map(|j|{
                    let result=if j.timing.abs()>16. {"Timing excluded"}else if j.error>0.2{"Overshoot"}else if j.error< -0.2{"Undershoot"}else{"Central"};
                    format!("{:.0} ms   ·   {:+.0} ms timing   ·   {:+.2}r along   ·   {:.2}r sideways   ·   {result}",j.at,j.timing,j.error,j.side)
                })));
            } else {
                s.set_details(
                    "No isolated jumps in scope. Open a standard recording with its exact map."
                        .into(),
                );
                s.set_jump_rows(ModelRc::default());
            }
        } else {
            s.set_titles(strings(page.iter().map(|p| p.title.clone())));
            s.set_sources(strings(page.iter().map(|p| {
                format!(
                    "{} · {} · {}",
                    number(p.stars, "★"),
                    if p.community {
                        "community"
                    } else if p.tags.is_empty() {
                        "untagged"
                    } else {
                        "estimate"
                    },
                    if p.lazer { "lazer" } else { "stable" }
                )
            })));
            s.set_dates_played(strings(page.iter().map(|p| day(&p.day).to_owned())));
            s.set_mods(strings(page.iter().map(|p| p.mods.clone())));
            s.set_accuracy(strings(page.iter().map(|p| number(p.accuracy, "%"))));
            s.set_misses(strings(page.iter().map(|p| p.misses.to_string())));
            s.set_pp(strings(page.iter().map(|p| number(p.pp, ""))));
        }
    }
}
fn day(date: &str) -> &str {
    date.get(..10).unwrap_or(date)
}
fn reset_player(s: &State<'_>) {
    s.set_observed(false);
    s.set_editing(false);
    s.set_period(0);
    s.set_second(0);
    s.set_offset(0);
    s.set_recording(0);
    s.set_jump_offset(0);
    s.set_clearing(false);
    s.set_setup("".into());
    s.set_area("".into());
    s.set_start("".into());
    s.set_finish("".into());
    s.set_absolute(false);
}

const SAMPLE: &str = "Sample data · Synthetic plays and recordings. Open .osr and .osu files together to analyze your own.";
pub(crate) fn connect(ui: &Toolbox) {
    let s = ui.global::<State>();
    let mut session = Session::default();
    session.replace(&s, demo(), SAMPLE.into());
    session.render(&s);
    s.set_status(SAMPLE.into());
    let shared = Arc::new(Mutex::new(session));
    let weak = ui.as_weak();
    let watch_session = Arc::clone(&shared);
    s.on_watch(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<State>();
        if state.get_busy() || state.get_page() != 1 {
            return;
        }
        let target = watch_session
            .lock()
            .ok()
            .and_then(|session| session.watch.get(usize::try_from(index).ok()?)?.clone());
        let Some(Recording { path, key }) = target else {
            state.set_status(
                "Recording unavailable. Refresh the selected files and try again.".into(),
            );
            return;
        };
        // Navigation can synchronously invoke other UI callbacks. Release the session
        // lock first and leave the analyzer's selection and jump page untouched.
        crate::viewer::watch(&ui, path, key);
    });
    let weak = ui.as_weak();
    s.on_run(move |cmd|{
        let Some(ui)=weak.upgrade() else{return};
        let s=ui.global::<State>();
        let Ok(mut data)=shared.lock() else{return};
        let cmd=cmd.as_str();
        if cmd=="reload" || (!data.history_loaded && cmd!="cancel" && (s.get_page()!=0 || cmd=="open")) {
            match history::load(){
                Ok(rows)=>{
                    data.periods=rows;
                    data.history_loaded=true;
                    if cmd=="reload" {data.editing=None;reset_player(&s);}
                }
                Err(e)=>{
                    s.set_status(e.into());
                    if cmd!="open" && cmd!="filter" && cmd!="cancel" {return;}
                }
            }
        }
        match cmd{
            "cancel"=>{data.cancel.store(true,Ordering::Relaxed);s.set_status("Stopping scan…".into());return;}
            "open"|"refresh"|"scan"|"tags"=>{
                if s.get_busy(){return;}
                let paths=if cmd=="open"{
                    drop(data);
                    let Some(paths)=crate::workflows::analyzer_files().or_else(|| rfd::FileDialog::new().set_title("Select recordings and exact difficulties together").add_filter("Recordings and beatmaps",&["osr","osu"]).pick_files()) else{return};
                    let Ok(session)=shared.lock() else{return};
                    data=session;
                    if paths.len()>800{ s.set_status("Select up to 800 files at once.".into());return; }
                    paths
                }else{data.paths.clone()};
                if paths.is_empty(){
                    data.plays=demo();
                    data.message=match cmd {
                        "tags"=>"Sample data · Recalculated six skills from 54 synthetic community tags and 18 estimates.",
                        "scan"=>"Sample data · Recalculated jump summaries for 18 synthetic recordings. Period filters apply below.",
                        _=>"Sample data · Refreshed 72 synthetic plays."
                    }.into();
                }else{
                    s.set_busy(true);
                    s.set_status("Checking exact revisions and analyzing selected files…".into());
                    data.cancel=Arc::new(AtomicBool::new(false));
                    let cancel=data.cancel.clone();
                    let shared=shared.clone();
                    let weak=ui.as_weak();
                    let opening=cmd=="open";
                    let spawned=std::thread::Builder::new().name("playstyle".into()).spawn(move||{
                        let (plays,failed)=recordings::load(&paths,&cancel);
                        let _=weak.upgrade_in_event_loop(move|ui|{
                            let s=ui.global::<State>();
                            s.set_busy(false);
                            let Ok(mut data)=shared.lock() else{return};
                            if cancel.load(Ordering::Relaxed){
                                s.set_status("Scan cancelled. Previous results retained.".into());return;
                            }
                            if plays.is_empty(){
                                s.set_status(format!("No usable pairs · {failed} missing, mismatched or unsupported. Select .osr and matching .osu files together. Previous results retained.").into());return;
                            }
                            let message=format!("Selected files · {} verified pairs · {failed} missing or unsupported · Local tags and PP are estimates.",plays.len());
                            if opening || !plays.iter().any(|p|p.player==data.player(&s)){
                                data.replace(&s,plays,message);
                            }else{
                                let selected=data.player(&s).to_owned();
                                data.players=plays.iter().map(|p|p.player.clone()).collect();
                                data.players.sort();data.players.dedup();
                                data.plays=plays;data.message=message;
                                s.set_players(strings(data.players.clone()));
                                s.set_player(data.players.iter().position(|p|p==&selected).unwrap_or_default() as i32);
                            }
                            data.paths=paths;
                            s.set_status(data.message.clone().into());
                            data.render(&s);
                        });
                    });
                    if spawned.is_err(){s.set_busy(false);s.set_status("Cannot start scan. Try again.".into());}
                    return;
                }
            }
            "demo"=>{data.paths.clear();data.replace(&s,demo(),SAMPLE.into());}
            "player"|"mode"=>{
                if cmd=="player" {data.editing=None;reset_player(&s);}
                let selected=data.plays.iter().find(|p|p.player==data.player(&s) && i32::from(p.mode)==s.get_mode())
                    .map_or(0,|p|p.tags.first().copied().unwrap_or(6));
                s.set_selected(selected as i32);
                s.set_finding(0);
            },
            "manual"|"simulate"|"edit"|"save"|"clear"|"remove"=>{
                if let Err(e)=data.edit(&s,cmd){s.set_status(e.into());return;}
            },
            "skill"=>s.set_compare(false),
            "earlier"=>s.set_jump_offset((s.get_jump_offset()-5).max(0)),
            "later"=>s.set_jump_offset(s.get_jump_offset()+5),
            "next"|"prev"=>{
                let size=(if s.get_page()==1 {AIM_PAGE} else {SKILL_PAGE}) as i32;
                s.set_offset((s.get_offset()+if cmd=="next"{size}else{-size}).max(0));
            },
            _=>{}
        }
        if !matches!(cmd,"earlier"|"later"|"navigate"){
            s.set_jump_offset(0);
            if !matches!(cmd,"next"|"prev"|"jump"|"compare"){s.set_offset(0);}
            if cmd!="jump"{s.set_recording(0);}
        }
        if !s.get_busy(){
            let status=match cmd {
                "save"=>"Period saved in local tablet history.",
                "remove"=>"Period removed from local tablet history.",
                "clear" if !s.get_clearing()=>"Cleared tablet history for this player.",
                "reload"=>"Reloaded tablet history.",
                _ if !data.history_loaded && s.get_page()!=0=>"Tablet history unavailable. Use Reload history to retry.",
                _=>data.message.as_str()
            };
            s.set_status(status.into());
        }
        data.render(&s);
    });
}

#[cfg(test)]
mod watch_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn exact_inspected_bytes_and_original_path_are_retained() {
        let path = Path::new("synthetic/attempt.osr");
        let mut bytes = b"abc".to_vec();
        let source = Recording::inspected(path, &bytes);
        bytes.push(0);
        assert_eq!(source.path, path);
        assert_eq!(
            source.key,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_ne!(source.key, Recording::inspected(path, &bytes).key);
    }

    #[test]
    fn watch_follows_the_displayed_retry_after_filtering_and_paging() {
        let plays: Vec<_> = (1..=16)
            .map(|n| {
                let path = PathBuf::from(format!("synthetic/retry-{n}.osr"));
                Play {
                    day: format!("2026-05-{n:02}T00:00:00Z"),
                    hash: "same revision".into(),
                    title: "same title".into(),
                    lazer: n % 2 == 0,
                    recording: Some(Recording::inspected(&path, &[n])),
                    ..Play::default()
                }
            })
            .collect();
        let rows = analysis::sample(plays.iter().filter(|p| p.lazer).collect(), 2);
        let page = watch_targets(&rows[AIM_PAGE..]);
        assert_eq!(page.len(), 2);
        assert_eq!(page[0], plays[3].recording);
        assert_eq!(page[1], plays[1].recording);
        assert_ne!(page[0], plays[2].recording);
        assert!(page.get(2).is_none());
    }

    #[test]
    fn missing_sources_do_not_shift_watch_targets() {
        let sample = Play::default();
        let local = Play {
            recording: Some(Recording::inspected(
                Path::new("synthetic.osr"),
                b"recording",
            )),
            ..Play::default()
        };
        let page = watch_targets(&[&sample, &local]);
        assert!(page[0].is_none());
        assert_eq!(page[1], local.recording);
    }
}
