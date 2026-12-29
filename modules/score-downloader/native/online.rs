//! Online requests are started only by the online screen's explicit actions.
use super::{PAGE, ScoreDownloaderState, Toolbox, model};
use crate::destination::Guard;
use osu_api::{OsuApi, PublicScore, ScoreCategory, ScorePage};
use slint::{ComponentHandle, SharedString};
use std::{
    cell::RefCell,
    io::Write,
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

type State<'a> = ScoreDownloaderState<'a>;

#[derive(Clone)]
struct Query {
    player: String,
    mode: u8,
    category: ScoreCategory,
}

#[derive(Default)]
enum Status {
    #[default]
    Ready,
    Saved,
    Failed(String),
    Pending,
}

struct Row {
    score: PublicScore,
    marked: bool,
    status: Status,
}

impl Row {
    fn eligible(&self) -> bool {
        self.score.has_replay && !matches!(self.status, Status::Saved)
    }

    fn label(&self) -> &str {
        match &self.status {
            Status::Saved => "Saved",
            Status::Failed(_) => "Failed",
            Status::Pending => "Pending",
            Status::Ready if self.score.has_replay => "Replay available",
            Status::Ready => "No replay",
        }
    }
}

enum Event {
    Page(Result<ScorePage, String>),
    Export(usize, Result<(), String>),
    Error(String),
}

#[derive(Default)]
struct Session {
    query: Option<Query>,
    player: Option<u32>,
    name: String,
    next: Option<u32>,
    rows: Vec<Row>,
    page: usize,
    current: Option<usize>,
    error: String,
    receiver: Option<mpsc::Receiver<Event>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Session {
    fn launch(&mut self, work: impl FnOnce(mpsc::Sender<Event>, Arc<AtomicBool>) + Send + 'static) {
        self.error.clear();
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::default();
        let cancel = self.stop.clone();
        match std::thread::Builder::new()
            .name("public-scores".into())
            .spawn(move || work(tx, cancel))
        {
            Ok(_) => self.receiver = Some(rx),
            Err(_) => self.error = "Could not start a worker. Retry.".into(),
        }
    }

    fn lookup(&mut self) {
        let (Some(q), Some(offset)) = (self.query.clone(), self.next) else {
            return;
        };
        self.launch(move |tx, cancel| {
            let result = OsuApi::default()
                .user_scores(&q.player, q.mode, q.category, offset, || {
                    cancel.load(Ordering::Acquire)
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Page(result));
        });
    }

    fn receive(&mut self) -> bool {
        let mut changed = false;
        let Some(rx) = self.receiver.take() else {
            return false;
        };
        loop {
            match rx.try_recv() {
                Ok(Event::Page(Ok(page))) => {
                    if self.player.is_some_and(|id| id != page.player.id) {
                        self.error = "The player changed. Start a new lookup.".into();
                        self.next = None;
                        continue;
                    }
                    self.player = Some(page.player.id);
                    self.name = page.player.username;
                    self.next = page.next_offset;
                    for score in page.scores {
                        if !self.rows.iter().any(|r| r.score.id == score.id) {
                            self.rows.push(Row {
                                score,
                                marked: false,
                                status: Status::Ready,
                            });
                        }
                    }
                    if self.current.is_none() && !self.rows.is_empty() {
                        self.current = Some(0);
                    }
                }
                Ok(Event::Page(Err(msg)) | Event::Error(msg)) => self.error = msg,
                Ok(Event::Export(i, result)) => {
                    let row = &mut self.rows[i];
                    match result {
                        Ok(()) => {
                            row.marked = false;
                            row.status = Status::Saved;
                        }
                        Err(msg) => {
                            self.error.clone_from(&msg);
                            row.status = Status::Failed(msg);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.receiver = Some(rx);
                    return changed;
                }
                Err(mpsc::TryRecvError::Disconnected) => return true,
            }
            changed = true;
        }
    }

    fn jobs(&self, action: &str) -> Vec<(usize, String, Option<String>)> {
        let selected = self.rows.iter().any(|r| r.marked);
        self.rows
            .iter()
            .enumerate()
            .filter(|(i, r)| {
                r.eligible()
                    && match action {
                        "save" => self.current == Some(*i),
                        "retry" => matches!(r.status, Status::Failed(_) | Status::Pending),
                        "export" => !selected || r.marked,
                        _ => false,
                    }
            })
            .map(|(i, r)| (i, r.score.id.clone(), r.score.checksum.clone()))
            .collect()
    }

    fn export(&mut self, action: &str) {
        let Some(mode) = self.query.as_ref().map(|q| q.mode) else {
            return;
        };
        let jobs = self.jobs(action);
        if jobs.is_empty() {
            return;
        }
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Save new .osr files outside osu! and Toolbox")
            .pick_folder()
        else {
            return;
        };
        for (i, _, _) in &jobs {
            self.rows[*i].status = Status::Pending;
        }
        self.launch(move |tx, cancel| {
            let guard = match Guard::new(&dir) {
                Ok(g) => g,
                Err(reason) => {
                    let _ = tx.send(Event::Error(reason.into()));
                    return;
                }
            };
            for (i, id, hash) in jobs {
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                let result = save(&dir, &guard, &id, mode, hash.as_deref(), &cancel);
                let failed = result.is_err();
                if tx.send(Event::Export(i, result)).is_err() || failed {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }

    fn render(&self, s: &State<'_>) {
        let start = self.page * PAGE;
        let shown = self.rows.iter().skip(start).take(PAGE);
        let mut titles = Vec::<SharedString>::new();
        let mut summaries = Vec::<SharedString>::new();
        let mut marked = Vec::new();
        let mut eligible = Vec::new();
        for row in shown {
            let score = &row.score;
            titles.push(score.title.as_str().into());
            summaries.push(
                format!(
                    "{} · {} · {:.2}% · {}",
                    score.artist,
                    score.version,
                    score.accuracy * 100.,
                    row.label()
                )
                .into(),
            );
            marked.push(row.marked);
            eligible.push(row.eligible());
        }
        s.set_online_marked(model(marked));
        s.set_online_eligible(model(eligible));
        s.set_online_summaries(model(summaries));
        s.set_online_titles(model(titles));
        s.set_busy(self.receiver.is_some());
        s.set_more(self.next.is_some());
        s.set_online_error(self.error.as_str().into());
        s.set_online_offset(start as i32);
        s.set_online_count(self.rows.len() as i32);
        s.set_online_selected(self.rows.iter().filter(|r| r.marked).count() as i32);
        s.set_available(self.rows.iter().filter(|r| r.eligible()).count() as i32);
        s.set_unfinished(
            self.rows
                .iter()
                .any(|r| matches!(r.status, Status::Pending | Status::Failed(_))),
        );
        let saved = self
            .rows
            .iter()
            .filter(|r| matches!(r.status, Status::Saved))
            .count();
        let missing = self.rows.iter().filter(|r| !r.score.has_replay).count();
        let subtitle = match &self.query {
            None => "Connect osu! in Settings to browse public scores, or choose Offline for saved files.".to_string(),
            Some(q) => format!("{} · {} · {} · {} scores · {missing} unavailable · {saved} saved",
                if self.name.is_empty() {&q.player} else {&self.name},
                super::MODES[usize::from(q.mode)],
                match q.category { ScoreCategory::Best=>"Best",ScoreCategory::Pinned=>"Pinned",ScoreCategory::Firsts=>"#1s" },self.rows.len()),
        };
        s.set_online_status(subtitle.into());
        s.set_online_current(self.current.map_or(-1, |i| i as i32));
        let current = self.current.and_then(|i| self.rows.get(i));
        s.set_can_save(current.is_some_and(Row::eligible));
        let detail = current.map_or_else(String::new, |r| {
            let p = &r.score;
            let pp = p.pp.map_or_else(|| "—".into(), |v|format!("{v:.1} pp"));
            let mods = if p.mods.is_empty() {"NM".into()} else {p.mods.join(" ")};
            let status = match &r.status { Status::Failed(message)=>message.as_str(), _=>r.label() };
            format!("{} · {}\n{}\n\n{}   {}   {:.2}%   {pp}\n{}×   {} misses   {}\n{}\n\nhttps://osu.ppy.sh/scores/{}\n\n{status}",p.artist,p.title,p.version,p.rank,mods,p.accuracy*100.,p.combo,p.misses.map_or_else(||"—".into(),|m|m.to_string()),p.score,p.ended_at,p.id)
        });
        s.set_online_detail(detail.into());
    }
}

fn filename(id: &str) -> Result<String, String> {
    if !id.bytes().all(|b| b.is_ascii_digit()) || !id.parse::<u64>().is_ok_and(|n| n > 0) {
        return Err("Invalid score ID.".into());
    }
    Ok(format!("score-{id}.osr"))
}

fn save(
    parent: &Path,
    guard: &Guard,
    id: &str,
    mode: u8,
    checksum: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let dest = parent.join(filename(id)?);
    guard.check(parent)?;
    if dest
        .try_exists()
        .map_err(|_| "Cannot check the destination.")?
    {
        return Err("File already exists. Choose another folder.".into());
    }
    let bytes = score_engine::replay_from_link(&format!("https://osu.ppy.sh/scores/{id}"))
        .map_err(|e| e.to_string())?;
    let play = osu_replay::decode(&bytes).map_err(|e| e.to_string())?;
    let modern = play
        .lazer
        .as_ref()
        .and_then(|v| v["online_id"].as_u64())
        .filter(|v| *v > 0);
    if play.mode != mode
        || play.frames.is_empty()
        || modern.is_some_and(|n| n.to_string() != id)
        || checksum.map_or(modern.is_none(), |hash| {
            !play.hash.eq_ignore_ascii_case(hash)
        })
    {
        return Err("Recording does not match the selected score.".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Stopped before saving.".into());
    }
    guard.check(parent)?;
    let mut tmp =
        tempfile::NamedTempFile::new_in(parent).map_err(|_| "Cannot create a temporary file.")?;
    tmp.write_all(&bytes)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| "Could not write the recording.")?;
    if cancel.load(Ordering::Acquire) {
        return Err("Stopped before saving.".into());
    }
    guard.check(parent)?;
    publish(tmp, &dest)
}

fn publish(tmp: tempfile::NamedTempFile, dest: &Path) -> Result<(), String> {
    tmp.persist_noclobber(dest)
        .map_err(|_| "Cannot save a new file. Check for an existing copy.")?;
    Ok(())
}

pub(super) fn connect(ui: &Toolbox) {
    let weak = ui.as_weak();
    let session = Rc::new(RefCell::new(Session::default()));
    let timer = Rc::new(slint::Timer::default());
    let state = ui.global::<ScoreDownloaderState>();
    session.borrow().render(&state);
    state.on_public_action(move |action, row| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<ScoreDownloaderState>();
        let Ok(mut data) = session.try_borrow_mut() else {
            return;
        };
        let index = data.page * PAGE + row.max(0) as usize;
        if action == "stop" {
            data.stop.store(true, Ordering::Release);
            return;
        }
        if data.receiver.is_some() {
            return;
        }
        match action.as_str() {
            "lookup" => {
                let player = s.get_username().trim().to_owned();
                if player.is_empty() || player.len() > 128 {
                    s.set_online_error("Enter an osu! username.".into());
                    return;
                }
                let category = match s.get_list_kind() {
                    1 => ScoreCategory::Pinned,
                    2 => ScoreCategory::Firsts,
                    _ => ScoreCategory::Best,
                };
                *data = Session::default();
                data.query = Some(Query {
                    player,
                    mode: s.get_ruleset().clamp(0, 3) as u8,
                    category,
                });
                data.next = Some(0);
                data.lookup();
            }
            "more" => data.lookup(),
            "save" | "export" | "retry" => data.export(action.as_str()),
            "navigate" => {
                data.page = (row.max(0) as usize).min(data.rows.len().saturating_sub(1)) / PAGE
            }
            "previous" => data.page = data.page.saturating_sub(1),
            "next" if (data.page + 1) * PAGE < data.rows.len() => data.page += 1,
            "details" if index < data.rows.len() => data.current = Some(index),
            "mark" => {
                if let Some(r) = data.rows.get_mut(index)
                    && r.eligible()
                {
                    r.marked = !r.marked;
                }
            }
            "clear" => data.rows.iter_mut().for_each(|r| r.marked = false),
            _ => return,
        }
        data.render(&s);
        if data.receiver.is_some() && !timer.running() {
            let session = session.clone();
            let weak = weak.clone();
            let handle = Rc::downgrade(&timer);
            timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(100),
                move || {
                    let Some(ui) = weak.upgrade() else { return };
                    let Ok(mut data) = session.try_borrow_mut() else {
                        return;
                    };
                    if data.receive() {
                        data.render(&ui.global::<ScoreDownloaderState>());
                    }
                    if data.receiver.is_none()
                        && let Some(timer) = handle.upgrade()
                    {
                        timer.stop();
                    }
                },
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publication_never_replaces_a_file() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let dest = dir.path().join("score-123.osr");
        let mut staged = tempfile::NamedTempFile::new_in(dir.path())?;
        staged.write_all(b"new")?;
        std::fs::write(&dest, b"original")?;
        assert!(publish(staged, &dest).is_err());
        assert_eq!(std::fs::read(dest)?, b"original");
        Ok(())
    }

    fn row(id: u32, status: Status) -> Row {
        Row {
            marked: false,
            status,
            score: PublicScore {
                id: id.to_string(),
                beatmap_id: 1,
                beatmapset_id: None,
                checksum: None,
                artist: String::new(),
                title: String::new(),
                version: String::new(),
                stars: None,
                rating_mods: None,
                gameplay_lazer: false,
                mods: vec![],
                accuracy: 1.,
                pp: None,
                rank: String::new(),
                combo: 0,
                misses: None,
                score: 0,
                ended_at: String::new(),
                has_replay: true,
            },
        }
    }

    #[test]
    fn retries_exclude_successes_unavailable_and_unrequested_scores() {
        let mut data = Session::default();
        data.rows = vec![
            row(1, Status::Saved),
            row(2, Status::Failed("offline".into())),
            row(3, Status::Pending),
            row(4, Status::Ready),
            row(5, Status::Ready),
        ];
        data.rows[4].score.has_replay = false;
        assert_eq!(
            data.jobs("retry"),
            [(1, "2".into(), None), (2, "3".into(), None)]
        );
        assert_eq!(data.jobs("export").len(), 3);
        data.rows[3].marked = true;
        assert_eq!(data.jobs("export"), [(3, "4".into(), None)]);
        data.current = Some(4);
        assert!(data.jobs("save").is_empty());
    }

    #[test]
    fn destination_names_are_flat() {
        assert_eq!(filename("123").as_deref(), Ok("score-123.osr"));
        for input in ["", "0", "../1", "1:2", "+2", "1/2", "18446744073709551616"] {
            assert!(filename(input).is_err());
        }
    }

    #[test]
    fn disconnected_worker_retains_resume_offset() {
        let mut session = Session::default();
        session.next = Some(100);
        let (tx, rx) = mpsc::channel();
        session.receiver = Some(rx);
        assert!(tx.send(Event::Page(Err("Offline".into()))).is_ok());
        drop(tx);
        assert!(session.receive());
        assert_eq!(session.next, Some(100));
        assert_eq!(session.error, "Offline");
        assert!(session.receiver.is_none());
    }
}
