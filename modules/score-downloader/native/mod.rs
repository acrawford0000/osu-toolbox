//! Session-only queue for inspecting user-selected replay files offline.
#![forbid(unsafe_code)]

mod online;

use crate::{ScoreDownloaderState, Toolbox};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{self, TryRecvError},
    time::Duration,
};

const LIMIT: usize = 200;
const PAGE: usize = 25;
const MODES: [&str; 4] = ["osu!", "Taiko", "Catch", "Mania"];

#[derive(Default)]
struct Score {
    link: String,
    hash: String,
    total: u64,
    player: String,
    mode: u8,
    summary: String,
    details: String,
}

fn inspect(path: &Path) -> Result<Score, String> {
    const UNREADABLE: &str = "Cannot read this recording. Check the file and retry.";
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("osr"))
    {
        return Err("Choose an .osr recording.".into());
    }
    let metadata = path.symlink_metadata().map_err(|_| UNREADABLE)?;
    if !metadata.is_file() {
        return Err("Choose a regular replay file.".into());
    }
    let limit = osu_replay::MAX_REPLAY_BYTES as u64;
    if metadata.len() > limit {
        return Err(osu_replay::Error::Limit.to_string());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| UNREADABLE)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNREADABLE)?;
    let play = osu_replay::decode(&bytes).map_err(|error| error.to_string())?;
    let mode = MODES
        .get(usize::from(play.mode))
        .ok_or("Unsupported game mode.")?;
    let accuracy = play
        .accuracy
        .map_or_else(|| "Accuracy unknown".into(), |v| format!("{v:.2}%"));
    let summary = format!("{mode} · {} · {accuracy} · {}×", play.score, play.combo);
    let link = play.online_id.as_deref().map_or_else(
        || "No online score ID".into(),
        |id| {
            if play.legacy_id.as_deref() == Some(id) {
                let namespace = ["osu", "taiko", "fruits", "mania"][usize::from(play.mode)];
                format!("https://osu.ppy.sh/scores/{namespace}/{id}")
            } else {
                format!("https://osu.ppy.sh/scores/{id}")
            }
        },
    );
    let player: String = play
        .player
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let details = format!(
        "{player}\n{}\n\n{summary}\n{} misses · {} frames\n\nBeatmap MD5\n{}\n\n{link}",
        play.date,
        play.misses,
        play.frames.len(),
        play.hash
    );
    Ok(Score {
        link,
        hash: play.hash,
        total: play.score,
        player,
        mode: play.mode,
        summary,
        details,
    })
}

struct Entry {
    path: PathBuf,
    selected: bool,
    pinned: bool,
    result: Option<Result<Score, String>>,
}

impl Entry {
    fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    fn score(&self) -> Option<&Score> {
        self.result.as_ref()?.as_ref().ok()
    }

    fn matches(&self, query: &str, mode: i32) -> bool {
        let score = self.score();
        (mode == 0 || score.is_some_and(|s| i32::from(s.mode) + 1 == mode))
            && (query.is_empty()
                || self.name().to_lowercase().contains(query)
                || score.is_some_and(|s| {
                    s.player.to_lowercase().contains(query)
                        || s.hash == query
                        || (s.link.starts_with("https://")
                            && (s.link == query.trim_end_matches('/')
                                || s.link.rsplit('/').next() == Some(query)))
                }))
    }
}

#[derive(Default)]
struct Queue {
    entries: Vec<Entry>,
    visible: Vec<usize>,
    inspected: Option<PathBuf>,
    page: usize,
    category: i32,
    query: String,
    mode: i32,
    stopping: bool,
    active: Option<(usize, mpsc::Receiver<Result<Score, String>>)>,
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items)).into()
}

impl Queue {
    fn add(&mut self, paths: Vec<PathBuf>) -> usize {
        let before = self.entries.len();
        for path in paths {
            if self.entries.len() >= LIMIT {
                break;
            }
            if !self.entries.iter().any(|entry| entry.path == path) {
                self.entries.push(Entry {
                    path,
                    selected: false,
                    pinned: false,
                    result: None,
                });
            }
        }
        self.entries.len() - before
    }

    fn start(&mut self) {
        if self.active.is_some() || self.stopping {
            return;
        }
        let Some((index, entry)) = self
            .entries
            .iter()
            .enumerate()
            .find(|(_, e)| e.result.is_none())
        else {
            return;
        };
        let path = entry.path.clone();
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("replay-check".into())
            .spawn(move || {
                let _ = tx.send(inspect(&path));
            })
            .is_ok()
        {
            self.active = Some((index, rx));
        } else {
            self.entries[index].result =
                Some(Err("Could not start validation. Retry later.".into()));
            self.stopping = true;
        }
    }

    fn poll(&mut self) -> bool {
        let Some((index, rx)) = &self.active else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err("Validation stopped unexpectedly. Retry this file.".into())
            }
        };
        self.entries[*index].result = Some(result);
        self.active = None;
        self.start();
        true
    }

    fn matches(&self) -> Vec<usize> {
        let mut all: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.matches(&self.query, self.mode))
            .filter(|(_, e)| match self.category {
                1 | 3 => e.score().is_some(),
                2 => e.pinned,
                _ => true,
            })
            .map(|(i, _)| i)
            .collect();
        if matches!(self.category, 1 | 3) {
            all.sort_by_key(|&i| std::cmp::Reverse(self.entries[i].score().map(|s| s.total)));
        }
        if self.category == 3 {
            // Determine the best recording per exact chart and mode across the local
            // queue, even when the search is narrowed to a particular player.
            let mut highest = std::collections::HashMap::new();
            for score in self.entries.iter().filter_map(Entry::score) {
                let best = highest.entry((&score.hash, score.mode)).or_insert(0);
                *best = (*best).max(score.total);
            }
            all.retain(|&i| {
                self.entries[i]
                    .score()
                    .is_some_and(|s| highest.get(&(&s.hash, s.mode)) == Some(&s.total))
            });
        }
        all
    }

    fn retry(&mut self, selected_only: bool) {
        for entry in &mut self.entries {
            if (!selected_only || entry.selected) && matches!(entry.result, Some(Err(_))) {
                entry.result = None;
            }
        }
    }

    fn render(&mut self, state: &ScoreDownloaderState<'_>) {
        let matches = self.matches();
        let count = matches.len();
        state.set_category(self.category);
        state.set_total(count as i32);
        state.set_selected_failed(
            self.entries
                .iter()
                .any(|e| e.selected && matches!(e.result, Some(Err(_)))),
        );
        state.set_all_selected(count > 0 && matches.iter().all(|&i| self.entries[i].selected));
        let pages = matches.len().div_ceil(PAGE).max(1);
        self.page = self.page.min(pages - 1);
        self.visible = matches
            .into_iter()
            .skip(self.page * PAGE)
            .take(PAGE)
            .collect();
        state.set_offset((self.page * PAGE) as i32);
        let mut names = Vec::<SharedString>::new();
        let mut summaries = Vec::<SharedString>::new();
        let mut marked = Vec::new();
        for &i in &self.visible {
            let entry = &self.entries[i];
            names.push(entry.name().into());
            marked.push(entry.selected);
            summaries.push(match &entry.result {
                Some(Ok(score)) => format!("{} · {}", score.player, score.summary).into(),
                Some(Err(error)) => format!("Failed · {error}").into(),
                None if self.active.as_ref().is_some_and(|(active, _)| *active == i) => {
                    "Checking…".into()
                }
                None => "Pending".into(),
            });
        }
        state.set_marked(model(marked));
        state.set_summaries(model(summaries));
        state.set_rows(model(names));
        state.set_previous(self.page > 0);
        state.set_next(self.page + 1 < pages);
        state.set_page(format!("{} / {pages}", self.page + 1).into());
        let inspected = self
            .inspected
            .as_ref()
            .and_then(|path| self.entries.iter().position(|e| e.path == *path));
        state.set_inspecting(
            self.visible
                .iter()
                .position(|i| Some(*i) == inspected)
                .map_or(-1, |v| v as i32),
        );
        state.set_pinned(inspected.is_some_and(|i| self.entries[i].pinned));
        state.set_retryable(
            inspected.is_some_and(|i| matches!(self.entries[i].result, Some(Err(_)))),
        );
        state.set_verified(inspected.is_some_and(|i| self.entries[i].score().is_some()));
        if let Some(index) = inspected {
            let entry = &self.entries[index];
            state.set_title(entry.name().into());
            state.set_detail(match &entry.result {
                None => "Awaiting validation".into(),
                Some(Ok(score)) => score.details.as_str().into(),
                Some(Err(message)) => message.as_str().into(),
            });
        } else {
            state.set_title(Default::default());
            state.set_detail(Default::default());
        }
        let total = self.entries.len();
        let pending = self.entries.iter().filter(|e| e.result.is_none()).count();
        let failed = self
            .entries
            .iter()
            .filter(|e| matches!(e.result, Some(Err(_))))
            .count();
        let status = match (self.active.is_some(), self.stopping, pending) {
            (true, true, _) => "Stopping",
            (true, false, _) => "Checking",
            (false, _, 0) => "Checked",
            _ => "Paused",
        };
        state.set_progress(
            format!(
                "{status} · {} of {total} files · {failed} failed",
                total - pending
            )
            .into(),
        );
        state.set_running(self.active.is_some());
        state.set_stopping(self.stopping);
        state.set_pending(pending > 0);
        state.set_failed(failed > 0);
        state.set_count(total as i32);
        state.set_selected(self.entries.iter().filter(|e| e.selected).count() as i32);
    }
}

pub(crate) fn connect(ui: &Toolbox) {
    online::connect(ui);
    let weak = ui.as_weak();
    let queue = Rc::new(RefCell::new(Queue::default()));
    let timer = Rc::new(slint::Timer::default());
    let state = ui.global::<ScoreDownloaderState>();
    state.on_action(move |action, row| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<ScoreDownloaderState>();
        let paths = if action == "pick" {
            let Some(paths) = rfd::FileDialog::new().add_filter("osu! replays", &["osr"]).pick_files() else { return };
            Some(paths)
        } else { None };
        let mut q = queue.borrow_mut();
        let idle = q.active.is_none();
        let index = q.visible.get(row as usize).copied();
        state.set_message(Default::default());
        match action.as_str() {
            "pick" if idle => {
                let paths = paths.unwrap_or_default();
                let count = paths.len();
                let added = q.add(paths);
                if added < count {
                    state.set_message(format!("Added {added} of {count}. Duplicate paths are skipped. The queue holds {LIMIT} files.").into());
                }
                if added > 0 {
                    state.set_query(Default::default());
                    state.set_mode(0);
                    q.category = 0;
                    q.query.clear();
                    q.mode = 0;
                    q.page = (q.entries.len() - added) / PAGE;
                    q.stopping = false;
                    q.start();
                }
            }
            "filter" | "navigate" => {
                q.query = state.get_query().trim().to_lowercase();
                q.mode = state.get_mode();
                q.page = if action=="navigate"{row.max(0) as usize / PAGE}else{0};
                q.inspected = None;
                if q.entries.is_empty() { state.set_message("Import .osr files before searching offline.".into()); }
            }
            "category" => {
                q.category = row;
                q.page = 0;
                q.inspected = None;
            }
            "all" => {
                let matches = q.matches();
                let select = !matches.iter().all(|&i| q.entries[i].selected);
                for i in matches { q.entries[i].selected = select; }
            }
            "pin" => {
                if let Some(i) = q.entries.iter().position(|e| Some(&e.path) == q.inspected.as_ref() && e.score().is_some()) {
                    q.entries[i].pinned = !q.entries[i].pinned;
                    if q.category == 2 { q.inspected = None; }
                }
            }
            "retry-one" if idle && !state.get_pending() => {
                if let Some(i) = q.entries.iter().position(|e| Some(&e.path) == q.inspected.as_ref() && matches!(e.result, Some(Err(_)))) {
                    q.entries[i].result = None;
                    q.stopping = false;
                    q.start();
                }
            }
            "select" => if let Some(i) = index { q.entries[i].selected = !q.entries[i].selected; },
            "details" => if let Some(i) = index { q.inspected = Some(q.entries[i].path.clone()); },
            "previous" => q.page = q.page.saturating_sub(1),
            "next" => q.page += 1,
            "clear" => q.entries.iter_mut().for_each(|e| e.selected = false),
            "remove" if idle => q.entries.retain(|e| !e.selected),
            "stop" => q.stopping = true,
            "discard" if idle => q.entries.retain(|e| e.result.is_some()),
            "retry" | "retry-selected" | "resume" if idle => {
                if action != "resume" {
                    q.retry(action == "retry-selected");
                }
                q.stopping = false;
                q.start();
            }
            _ => return,
        }
        q.render(&state);
        if q.active.is_some() && !timer.running() {
            let weak = weak.clone();
            let queue = Rc::clone(&queue);
            let handle = Rc::downgrade(&timer);
            timer.start(slint::TimerMode::Repeated, Duration::from_millis(60), move || {
                let Some(ui) = weak.upgrade() else { return };
                let mut queue = queue.borrow_mut();
                if queue.poll() { queue.render(&ui.global::<ScoreDownloaderState>()); }
                if queue.active.is_none() && let Some(timer) = handle.upgrade() { timer.stop(); }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_paths_and_queue_limit() {
        let mut queue = Queue::default();
        assert_eq!(queue.add(vec!["sample.osr".into(), "sample.osr".into()]), 1);
        assert_eq!(
            queue.add(
                (0..LIMIT)
                    .map(|i| PathBuf::from(format!("{i}.osr")))
                    .collect()
            ),
            LIMIT - 1
        );
        assert_eq!(queue.entries.len(), LIMIT);
    }

    #[test]
    fn selection_survives_filtering() {
        let entry = Entry {
            path: "Example.osr".into(),
            selected: true,
            pinned: false,
            result: Some(Ok(Score {
                player: "Sample".into(),
                mode: 3,
                summary: String::new(),
                ..Score::default()
            })),
        };
        assert!(entry.matches("example", 0));
        assert!(entry.matches("sample", 4));
        assert!(!entry.matches("sample", 1));
        assert!(entry.selected);
    }

    #[test]
    fn local_ranking_uses_exact_chart_and_mode_before_player_filter() {
        let mut queue = Queue::default();
        queue.add(vec!["a.osr".into(), "b.osr".into(), "c.osr".into()]);
        for (i, entry) in queue.entries.iter_mut().enumerate() {
            entry.result = Some(Ok(Score {
                hash: "chart".into(),
                total: [500, 800, 120][i],
                mode: [0, 0, 1][i],
                player: ["First", "Second", "First"][i].into(),
                link: format!("https://osu.ppy.sh/scores/{}", 100 + i),
                ..Score::default()
            }));
        }
        queue.category = 1;
        assert_eq!(queue.matches(), [1, 0, 2]);
        queue.category = 3;
        assert_eq!(queue.matches(), [1, 2]);
        queue.query = "first".into();
        assert_eq!(queue.matches(), [2]);
        queue.category = 2;
        queue.entries[0].pinned = true;
        queue.query = "https://osu.ppy.sh/scores/100/".into();
        assert_eq!(queue.matches(), [0]);
        queue.query = "100".into();
        assert_eq!(queue.matches(), [0]);
    }

    #[test]
    fn targeted_retry_preserves_successes_and_other_failures() {
        let mut queue = Queue::default();
        queue.add(vec!["a.osr".into(), "b.osr".into(), "c.osr".into()]);
        queue.entries[0].selected = true;
        queue.entries[0].result = Some(Err("missing".into()));
        queue.entries[1].selected = true;
        queue.entries[1].result = Some(Ok(Score::default()));
        queue.entries[2].result = Some(Err("malformed".into()));
        queue.retry(true);
        assert!(queue.entries[0].result.is_none());
        assert!(queue.entries[1].score().is_some());
        assert!(matches!(queue.entries[2].result, Some(Err(_))));
    }

    #[test]
    fn stop_finishes_only_current_recording() {
        let mut queue = Queue::default();
        queue.add(vec!["first.osr".into(), "second.osr".into()]);
        let (tx, rx) = mpsc::channel();
        queue.active = Some((0, rx));
        queue.stopping = true;
        assert!(tx.send(Err("Malformed".into())).is_ok());
        assert!(queue.poll());
        assert!(queue.active.is_none());
        assert!(matches!(queue.entries[0].result, Some(Err(_))));
        assert!(queue.entries[1].result.is_none());
    }

    #[test]
    fn reject_bad_files_without_modifying_them() -> std::io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("sample.osr");
        std::fs::write(&path, b"broken")?;
        assert!(inspect(&path).is_err());
        assert_eq!(std::fs::read(&path)?, b"broken");
        assert!(inspect(Path::new("invalid.txt")).is_err());
        Ok(())
    }
}
