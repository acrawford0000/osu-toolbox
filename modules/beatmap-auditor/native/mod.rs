//! Shared approvals or private folder grants and read-only beatmap checks.
mod preference;

use crate::{BeatmapAuditorState, Toolbox};
use score_engine::{
    BeatmapRefresh, Installation, Profile,
    catalog::audit::{Query, Report},
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, mpsc},
    time::Instant,
};

const PAGE: usize = 6;
type Result<T> = std::result::Result<T, &'static str>;

struct Session {
    profile: Profile,
    approvals: Option<Vec<score_engine::GameSource>>,
    report: Option<Report>,
    sources: Vec<String>,
    token: String,
    // Drop the profile and its SQLite handles before removing the temporary catalog.
    directory: tempfile::TempDir,
}

impl Session {
    fn new() -> Result<Self> {
        Self::open(None)
    }

    fn approved(base: &std::path::Path) -> Result<Self> {
        let home = toolbox_storage::shared_home(&base.join(toolbox_storage::SCORE_HOSTS[0]));
        // Do not initialize an empty registry just to list approvals.
        if !home.join("game-folders-v1.json").is_file() {
            return Err("No approved installations found. Add one in Settings and try again.");
        }
        Self::open(Some(&home))
    }

    fn open(shared: Option<&std::path::Path>) -> Result<Self> {
        let directory =
            tempfile::tempdir().map_err(|_| "Temporary storage unavailable. Try again.")?;
        let private = directory.path().join("registry");
        let profile =
            Profile::open_shared(&directory.path().join("app"), shared.unwrap_or(&private))
                .map_err(|_| "Cannot open the library. Check folder settings and retry.")?;
        let approvals = if shared.is_some() {
            let grants = profile
                .sources()
                .map_err(|_| "Cannot read approved installations.")?;
            if grants.is_empty() {
                return Err("No approved installations. Add one in Settings and try again.");
            }
            Some(grants)
        } else {
            None
        };
        let inventory = profile
            .audit_inventory()
            .map_err(|_| "Cannot read the library. Try again.")?;
        Ok(Self {
            profile,
            directory,
            report: None,
            approvals,
            sources: inventory.sources,
            token: inventory.token,
        })
    }

    fn add(&mut self, path: &std::path::Path, lazer: bool) -> Result<()> {
        if self.approvals.is_some() {
            return Err("Reset the session before choosing a private folder.");
        }
        // Only the selected Songs subtree is granted. Never infer its parent as an installation.
        let root = self
            .directory
            .path()
            .join(format!("stable-{}", self.sources.len()));
        let grant = if lazer {
            Installation::Lazer(path)
        } else {
            std::fs::create_dir_all(&root).map_err(|_| "Cannot prepare a folder grant.")?;
            Installation::Stable(&root, Some(path))
        };
        self.profile
            .add(grant)
            .map_err(|_| "Folder unavailable or unsupported. Choose another folder.")?;
        self.report = None;
        self.token.clear();
        self.sources = self
            .profile
            .audit_inventory()
            .map_err(|_| "Cannot read grants. Reset and try again.")?
            .sources;
        Ok(())
    }

    fn verify_approvals(&mut self) -> Result<()> {
        if let Some(grants) = &self.approvals
            && self.profile.sources().as_ref().ok() != Some(grants)
        {
            self.report = None;
            self.token.clear();
            self.sources.clear();
            return Err("Approvals changed. Reload approved installations before checking.");
        }
        if self.approvals.is_some()
            && !self.token.is_empty()
            && !self.profile.audit_inventory().is_ok_and(|inventory| {
                inventory.token == self.token && inventory.sources == self.sources
            })
        {
            self.report = None;
            self.token.clear();
            self.sources.clear();
            return Err("Shared index changed. Reload approved installations.");
        }
        Ok(())
    }

    fn source(&self, index: i32) -> &str {
        usize::try_from(index)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| self.sources.get(n))
            .map_or("", String::as_str)
    }

    fn perform(&mut self, job: &Job) -> Result<String> {
        self.verify_approvals()?;
        let control = &job.control;
        match job.action.as_str() {
            "approved" => {
                return Ok(if self.token.is_empty() {
                    "No current index. Choose Refresh all to index approved installations."
                } else {
                    "Select a scope and check files before refreshing the library."
                }
                .into());
            }
            "stable" | "lazer" => {
                let lazer = job.action == "lazer";
                let path = job.folder.as_deref().ok_or("Selection cancelled.")?;
                self.add(path, lazer)?;
                return Ok("Folder added. Refresh library to build the index.".into());
            }
            "refresh" => {
                let result = self
                    .profile
                    .refresh_beatmaps_with(control)
                    .map_err(|_| "Refresh failed. Check folder access and retry.")?;
                self.report = None;
                self.token.clear();
                let inventory = self
                    .profile
                    .audit_inventory()
                    .map_err(|_| "Cannot read the index. Refresh again.")?;
                self.token = inventory.token;
                self.sources = inventory.sources;
                return Ok(format!(
                    "Library refreshed · {} warnings. Choose Check files before refreshing again.",
                    result.warnings
                ));
            }
            _ => {}
        }
        Ok("Open a finding for evidence. Refreshing may remove vanished entries.".into())
    }

    fn audit(
        &mut self,
        job: &mut Job,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<(Output, Option<Report>)> {
        self.verify_approvals()?;
        let control = &job.control;

        if job.action == "check" && (job.scope < 0 || job.scope as usize > self.sources.len()) {
            return Err("Choose a valid check scope.");
        }
        let old = self.report.as_ref();
        let previous = if job.action == "retry" {
            Some((old.ok_or("Check files again.")?, job.target.as_str()))
        } else {
            None
        };
        let scope = previous.map_or_else(
            || self.source(job.scope).to_owned(),
            |(report, _)| report.summary(0).scope,
        );

        let candidate =
            self.profile
                .audit_beatmaps(&self.token, &scope, previous, |done, total| {
                    progress(done, total);
                    !control.is_cancelled()
                });
        if control.is_cancelled() {
            return Err("Operation stopped. No new results published.");
        }
        let candidate =
            candidate.map_err(|_| "Check failed. Verify folder access and try again.")?;
        self.profile
            .validate_audit(&candidate)
            .map_err(|_| "Index changed. Refresh and retry.")?;
        // Keep the previous report until the rendered page has been accepted
        // on the event loop. Neither an error nor a late cancel replaces it.
        let prior = self.report.replace(candidate);
        match self.render(job) {
            Ok(output) => Ok((output, prior)),
            Err(error) => {
                if !self.token.is_empty() {
                    self.report = prior;
                }
                Err(error)
            }
        }
    }

    fn settle(
        &mut self,
        prior: Option<Report>,
        accepted: &mpsc::Receiver<()>,
        control: &BeatmapRefresh,
    ) {
        // The UI may close without servicing queued callbacks. Dispatcher
        // drop cancels the active job, so joining cannot wait on a dead UI.
        loop {
            match accepted.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(()) => break,
                Err(mpsc::RecvTimeoutError::Timeout) if !control.is_cancelled() => continue,
                Err(_) => {
                    self.report = prior;
                    break;
                }
            }
        }
    }

    fn render(&mut self, job: &mut Job) -> Result<Output> {
        self.verify_approvals()?;
        let mut output = Output {
            shared: self.approvals.is_some(),
            reload: job.action == "approved",
            sources: self.sources.clone(),
            indexed: !self.token.is_empty(),
            ..Default::default()
        };
        let Some(report) = self.report.as_ref() else {
            return Ok(output);
        };
        if self.profile.validate_audit(report).is_err() {
            self.report = None;
            self.token.clear();
            return Err("Catalog changed. Refresh and check again.");
        }
        let summary = report.summary(0);
        output.retry = summary.unchecked > 0;
        let scope = if summary.scope.is_empty() {
            "All installations"
        } else {
            &summary.scope
        };
        output.summary = format!(
            "{scope} · {} checked · {} unchecked",
            summary.checked, summary.unchecked
        );
        if !summary.unavailable.is_empty() {
            output.summary.push_str(&format!(
                " · Incomplete coverage: {}",
                summary.unavailable.join(", ")
            ));
        }
        let q = &mut job.query;
        q.source = self.source(job.source).into();
        let mut page = report
            .page(q)
            .map_err(|_| "Use at most 32 search terms and 1,024 bytes.")?;
        if q.offset >= page.total && q.offset != 0 {
            q.offset = page.total.saturating_sub(1) / PAGE * PAGE;
            page = report.page(q).map_err(|_| "Clear filters and try again.")?;
        }
        output.total = page.total as i32;
        output.page = (q.offset / PAGE) as i32;
        // The engine exposes safe finding fields through its serialized Page contract.
        let data = serde_json::to_value(page).map_err(|_| "Cannot display this page.")?;
        for row in data["items"].as_array().ok_or("Invalid findings.")? {
            let field = |key: &str| row[key].as_str().unwrap_or_default();
            let kind = match field("kind") {
                "missing" => "Missing .osu",
                "audio" => "Missing audio",
                "matching" => "Matching copies",
                "changed" => "Changed",
                _ => "Unchecked",
            };
            let asset = field("asset");
            let revision = format!("Indexed revision · {}", field("revision"));
            let checked = row["copies"][0]["checked"].as_u64().unwrap_or_default() / 60_000 % 1440;
            output.rows.push(vec![
                field("id").into(),
                field("title").into(),
                format!(
                    "{} · {} · {}",
                    field("artist"),
                    field("difficulty"),
                    field("source")
                ),
                kind.into(),
                if asset.is_empty() {
                    revision
                } else {
                    format!("{asset} · {revision}")
                },
                field("difficulty").into(),
                field("source").into(),
                format!("{:02}:{:02} UTC", checked / 60, checked % 60),
                field("artist").into(),
            ]);
            if field("id") != q.detail {
                continue;
            }
            output.selected = q.detail.clone();
            output.start = row["copyOffset"].as_i64().unwrap_or_default() as i32;
            output.copies = row["copyTotal"].as_i64().unwrap_or_default() as i32;
            for (n, copy) in row["copies"]
                .as_array()
                .ok_or("Invalid evidence.")?
                .iter()
                .enumerate()
            {
                let text = |key: &str| copy[key].as_str().unwrap_or_default();
                let seconds = copy["checked"].as_u64().unwrap_or_default() / 1000 % 86400;
                let status = match text("status") {
                    "readable" => "Readable",
                    "missing" => "Missing .osu",
                    "audio" => "Missing audio",
                    "changed" => "Changed",
                    _ => "Unchecked",
                };
                let label = if field("id").starts_with("audio-") {
                    "Difficulty"
                } else {
                    "Copy"
                };
                output.evidence.push(vec![
                    text("id").into(),
                    format!(
                        "{} · {label} {} · {status} · {:02}:{:02}:{:02} UTC\n{} {}",
                        text("source"),
                        output.start as usize + n + 1,
                        seconds / 3600,
                        seconds / 60 % 60,
                        seconds % 60,
                        text("reason"),
                        text("affected")
                    ),
                ]);
            }
        }
        Ok(output)
    }
}

#[derive(Default)]
struct Output {
    shared: bool,
    reload: bool,
    sources: Vec<String>,
    indexed: bool,
    summary: String,
    retry: bool,
    rows: Vec<Vec<String>>,
    evidence: Vec<Vec<String>>,
    selected: String,
    page: i32,
    total: i32,
    start: i32,
    copies: i32,
}

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items.collect::<Vec<_>>())).into()
}
fn strings(items: Vec<String>) -> ModelRc<SharedString> {
    model(items.into_iter().map(SharedString::from))
}

impl Output {
    fn publish(self, state: &BeatmapAuditorState<'_>) {
        state.set_shared(self.shared);
        if !self.indexed || self.reload {
            state.set_scope(0);
            state.set_source(0);
            state.set_search("".into());
            state.set_kind(0);
            state.set_sort(0);
            state.set_sources(strings(
                std::iter::once("All installations".to_owned())
                    .chain(self.sources.clone())
                    .collect(),
            ));
            state.set_filters(strings(
                std::iter::once("All sources".to_owned())
                    .chain(self.sources)
                    .collect(),
            ));
        }
        // Refresh can run while an invalid draft is still editable. The next
        // check must not depend on a disabled search field to fix that draft.
        if self.summary.is_empty() && !valid_search(state.get_search().as_str()) {
            state.set_search("".into());
        }
        state.set_indexed(self.indexed);
        state.set_checked(!self.summary.is_empty());
        state.set_summary(self.summary.into());
        state.set_retry(self.retry);
        state.set_rows(model(self.rows.into_iter().map(strings)));
        state.set_evidence(model(self.evidence.into_iter().map(strings)));
        state.set_selected(self.selected.into());
        state.set_page(self.page);
        state.set_total(self.total);
        state.set_start_copy(self.start);
        state.set_copies(self.copies);
    }
}

fn valid_search(search: &str) -> bool {
    search.len() <= 1024 && search.split_whitespace().count() <= 32
}

struct Job {
    folder: Option<std::path::PathBuf>,
    action: String,
    target: String,
    scope: i32,
    source: i32,
    query: Query,
    control: Arc<BeatmapRefresh>,
}

impl Job {
    fn read(state: &BeatmapAuditorState<'_>, action: String, target: String) -> Self {
        let page = state.get_page() as usize;
        let copies = state.get_start_copy() as usize;
        let mut query = Query {
            limit: PAGE,
            search: state.get_search().to_string(),
            sort: if state.get_sort() == 1 {
                "title".into()
            } else {
                String::new()
            },
            kind: [
                "",
                "missing",
                "audio",
                "changed",
                "matching",
                "unchecked",
                "shared",
            ]
            .get(state.get_kind() as usize)
            .copied()
            .unwrap_or_default()
            .into(),
            offset: PAGE
                * match action.as_str() {
                    "filter" | "check" => 0,
                    "next" => page + 1,
                    "previous" => page.saturating_sub(1),
                    _ => page,
                },
            ..Query::default()
        };
        if action == "retry" {
            query.detail = state.get_selected().to_string();
            query.copy_offset = copies;
        }
        if matches!(action.as_str(), "detail" | "more" | "back") {
            query.detail = target.clone();
            query.copy_offset = match action.as_str() {
                "more" => copies + 16,
                "back" => copies.saturating_sub(16),
                _ => 0,
            };
        }
        Self {
            folder: None,
            action,
            target,
            scope: state.get_scope(),
            source: state.get_source(),
            query,
            control: Arc::default(),
        }
    }
}

fn worker(rx: mpsc::Receiver<Job>, weak: slint::Weak<Toolbox>) {
    let mut session: Option<Session> = None;
    for mut job in rx {
        if job.action == "reset" {
            session = None;
        }
        let mut staged = None;
        let result: Result<(Output, String)> = if job.action == "reset" {
            Ok((
                Output::default(),
                "Session cleared. Choose a folder.".to_owned(),
            ))
        } else {
            (|| {
                if job.action == "approved" {
                    if session
                        .as_ref()
                        .is_some_and(|current| !current.sources.is_empty())
                    {
                        return Err("Reset this session before switching installations.");
                    }
                    let root = crate::data_root().ok_or("Local settings unavailable.")?;
                    session = Some(Session::approved(&root)?);
                } else if session.is_none() {
                    session = Some(Session::new()?);
                }
                let current = session.as_mut().ok_or("Session unavailable.")?;
                let attempt = if job.control.is_cancelled() {
                    Err("Operation stopped. No new results published.")
                } else if matches!(job.action.as_str(), "check" | "retry") {
                    let mut last = Instant::now();
                    current.audit(&mut job, |done, total| {
                        if last.elapsed().as_millis() >= 150 {
                            last = Instant::now();
                            let _ = weak.upgrade_in_event_loop(move |ui| {
                                let state = ui.global::<BeatmapAuditorState>();
                                if state.get_cancellable() {
                                    state.set_status(format!("Checking files · {done} of {total}").into());
                                }
                            });
                        }
                    }).map(|(output, prior)| {
                        staged = Some(prior);
                        let message = match job.action.as_str() {
                            "retry" if job.target == "unchecked" => "Unchecked files rechecked.",
                            "retry" if job.target.starts_with("audio-") => "Linked audio references rechecked.",
                            "retry" => "Copy rechecked.",
                            _ => "Open a finding for evidence. Refreshing may remove vanished entries.",
                        };
                        (output, message.to_owned())
                    })
                } else {
                    current.perform(&job).and_then(|message| {
                        current.render(&mut job).map(|output| (output, message))
                    })
                };
                if attempt.is_err() {
                    current.verify_approvals()?;
                    if current
                        .report
                        .as_ref()
                        .is_some_and(|r| current.profile.validate_audit(r).is_err())
                    {
                        current.report = None;
                        current.token.clear();
                        return Err("Catalog changed. Refresh and check again.");
                    }
                    if job.control.is_cancelled() {
                        return Err("Operation stopped. No new results published.");
                    }
                }
                attempt
            })()
        };
        let expired = session
            .as_ref()
            .filter(|s| s.report.is_none())
            .map(|s| Output {
                shared: s.approvals.is_some(),
                sources: s.sources.clone(),
                indexed: !s.token.is_empty(),
                ..Output::default()
            });
        let (accept, accepted) = mpsc::sync_channel(1);
        let control = Arc::clone(&job.control);
        let pending = staged.is_some();
        if weak
            .upgrade_in_event_loop(move |ui| {
                let state = ui.global::<BeatmapAuditorState>();
                match result {
                    Ok(_) if pending && control.is_cancelled() => {
                        state.set_status("Operation stopped. No new results published.".into());
                    }
                    Ok((output, status)) => {
                        output.publish(&state);
                        state.set_status(status.into());
                        let _ = accept.send(());
                    }
                    Err(message) => {
                        if let Some(cleared) = expired {
                            cleared.publish(&state);
                        }
                        state.set_status(SharedString::from(message));
                    }
                }
                state.set_cancellable(false);
                state.set_busy(false);
            })
            .is_err()
        {
            break;
        }
        if let (Some(prior), Some(current)) = (staged, session.as_mut()) {
            current.settle(prior, &accepted, &job.control);
        }
    }
}

// The run callback owns the only sender. Dropping the UI first cancels the
// running job and disconnects the receiver, even while it is waiting for work.
struct Dispatcher {
    active: Rc<RefCell<Arc<BeatmapRefresh>>>,
    tx: mpsc::SyncSender<Job>,
}

impl Drop for Dispatcher {
    fn drop(&mut self) {
        self.active.borrow().cancel();
    }
}

/// Drop the window and then join this worker before returning from main.
pub(crate) fn connect(ui: &Toolbox) -> Option<std::thread::JoinHandle<()>> {
    let state = ui.global::<BeatmapAuditorState>();
    preference::connect(ui);
    let (tx, rx) = mpsc::sync_channel(1);
    let weak = ui.as_weak();
    let worker_handle = ui.as_weak();
    let handle = std::thread::Builder::new()
        .name("beatmap-auditor".into())
        .spawn(move || worker(rx, worker_handle));
    let active = Rc::new(RefCell::new(Arc::new(BeatmapRefresh::default())));
    let cancel = Rc::clone(&active);
    state.on_cancel(move || cancel.borrow().cancel());
    let dispatcher = Dispatcher { active, tx };
    state.on_run(move |action, target| {
        let Some(ui) = weak.upgrade() else { return };
        let state = ui.global::<BeatmapAuditorState>();
        if state.get_busy() {
            return;
        }
        let mut job = Job::read(&state, action.to_string(), target.to_string());
        if !valid_search(&job.query.search)
            && !matches!(
                job.action.as_str(),
                "reset" | "refresh" | "stable" | "lazer" | "approved"
            )
        {
            state.set_status("Use at most 32 search terms and 1,024 bytes.".into());
            return;
        }
        // The modal picker must finish before dispatch so shutdown never has
        // to wait for an invisible native dialog in the catalog worker.
        if matches!(job.action.as_str(), "stable" | "lazer") {
            let title = if job.action == "stable" {
                "Choose a Songs folder"
            } else {
                "Choose a lazer installation"
            };
            job.folder = rfd::FileDialog::new().set_title(title).pick_folder();
            if job.folder.is_none() {
                state.set_status("Selection cancelled.".into());
                return;
            }
        }
        dispatcher.active.replace(Arc::clone(&job.control));
        let status = match job.action.as_str() {
            "approved" => "Loading approved installations…",
            "refresh" => "Refreshing library…",
            "retry" if job.target.starts_with("audio-") => "Rechecking linked audio…",
            "retry" if job.target == "unchecked" => "Retrying unchecked files…",
            "retry" => "Rechecking copy…",
            "check" => "Checking files…",
            "stable" | "lazer" => "Adding folder…",
            _ => "Updating findings…",
        };
        let cancellable = matches!(job.action.as_str(), "refresh" | "check" | "retry");
        if dispatcher.tx.try_send(job).is_ok() {
            state.set_cancellable(cancellable);
            state.set_busy(true);
            state.set_status(status.into());
        } else {
            state.set_status("Audit worker unavailable. Reopen the app.".into());
        }
    });
    handle.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_audio_and_duplicate_copy_rechecks_keep_complete_evidence()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let set = folder.path().join("set");
        std::fs::create_dir(&set)?;
        let map = "osu file format v14\n[General]\nAudioFilename: absent.ogg\n[Metadata]\nArtist:Example\nTitle:Fixture\nVersion:Test\nCreator:Author\n";
        std::fs::write(set.join("first.osu"), map)?;
        std::fs::write(set.join("second.osu"), map)?;
        std::fs::write(
            set.join("third.osu"),
            map.replace("Version:Test", "Version:Other"),
        )?;
        let mut session = Session::new()?;
        session.add(folder.path(), false)?;
        let mut job = Job {
            action: "refresh".into(),
            target: String::new(),
            folder: None,
            source: 0,
            scope: 0,
            control: Arc::default(),
            query: Query {
                limit: PAGE,
                ..Query::default()
            },
        };
        session.perform(&job)?;
        job.action = "check".into();
        let (page, _) = session.audit(&mut job, |_, _| {})?;
        assert_eq!(page.total, 2);
        let audio = page
            .rows
            .iter()
            .find(|row| row[3] == "Missing audio")
            .ok_or("audio group")?[0]
            .clone();
        let copies = page
            .rows
            .iter()
            .find(|row| row[3] == "Matching copies")
            .ok_or("matching copies")?[0]
            .clone();
        job.query.detail = copies.clone();
        let matching = session.render(&mut job)?;
        assert_eq!(matching.copies, 2);
        assert_ne!(matching.evidence[0][0], matching.evidence[1][0]);
        job.query.detail = audio.clone();
        let missing = session.render(&mut job)?;
        assert_eq!(missing.copies, 2); // two distinct difficulties, three locations
        std::fs::write(set.join("absent.ogg"), b"presence only")?;
        job.action = "retry".into();
        job.target = audio.clone();

        // Each UI dispatch creates a new control. The earlier catalog refresh
        // committed and can no longer be cancelled.
        job.control = Arc::default();
        let cancel = Arc::clone(&job.control);
        assert!(
            session
                .audit(&mut job, |done, total| {
                    if done == 1 && total == 3 {
                        cancel.cancel();
                    }
                })
                .is_err()
        );
        assert!(cancel.is_cancelled());
        assert_eq!(session.render(&mut job)?.evidence, missing.evidence);

        // Cancelling a refresh preserves the same committed catalog and page.
        job.action = "refresh".into();
        assert!(session.perform(&job).is_err());
        assert_eq!(session.render(&mut job)?.evidence, missing.evidence);
        job.action = "retry".into();

        // Cancel after page construction, before the queued UI callback.
        job.control = Arc::default();
        let (candidate, prior) = session.audit(&mut job, |_, _| {})?;
        assert_eq!(candidate.total, 1);
        let (_sender, receiver) = mpsc::sync_channel(1);
        job.control.cancel();
        session.settle(prior, &receiver, &job.control);
        assert_eq!(session.render(&mut job)?.evidence, missing.evidence);

        job.control = Arc::default();
        job.target = "invalid-id".into();
        assert!(session.audit(&mut job, |_, _| {}).is_err());
        assert_eq!(session.render(&mut job)?.evidence, missing.evidence);

        // Rechecking one copy leaves its sibling's evidence unchanged.
        job.target = matching.evidence[0][0].clone();
        job.query.detail = copies.clone();
        let mut count = 0;
        let (single, _) = session.audit(&mut job, |_, total| count = total)?;
        assert_eq!(count, 1);
        assert_eq!(single.selected, copies);
        assert_eq!(single.evidence[1], matching.evidence[1]);
        assert_eq!(single.total, 2);

        job.target = audio.clone();
        job.query.detail = audio;
        let (fixed, prior) = session.audit(&mut job, |_, _| {})?;
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(())?;
        session.settle(prior, &receiver, &job.control);
        assert_eq!(fixed.total, 1);
        assert!(fixed.selected.is_empty());
        assert_eq!(session.render(&mut job)?.rows[0][0], copies);
        Ok(())
    }

    #[test]
    fn approved_scope_uses_published_revision_and_expires_on_revocation()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let base = temp.path();
        let home = toolbox_storage::shared_home(&base.join(toolbox_storage::SCORE_HOSTS[0]));
        assert!(Session::approved(base).is_err());
        let publisher = Profile::open_shared(&base.join("publisher"), &home)?;
        for name in ["first", "second"] {
            let root = base.join(name);
            std::fs::create_dir_all(root.join("Songs"))?;
            std::fs::write(
                root.join("Songs/map.osu"),
                "osu file format v14\n[General]\nAudioFilename: absent.ogg\n[Metadata]\nTitle:Fixture\nArtist:Example\nVersion:Test\nCreator:Author\n",
            )?;
            publisher.add(Installation::Stable(&root, None))?;
        }
        let grants = home.join("game-folders-v1.json");
        let before = std::fs::read(&grants)?;
        assert!(Session::approved(base)?.token.is_empty());
        publisher.refresh_beatmaps()?;
        let mut session = Session::approved(base)?;
        assert_eq!(session.sources, ["stable 1", "stable 2"]);
        assert!(session.add(&base.join("second/Songs"), false).is_err());
        std::fs::remove_file(base.join("second/Songs/map.osu"))?;
        let report =
            session
                .profile
                .audit_beatmaps(&session.token, session.source(2), None, |_, _| true)?;
        assert_eq!(report.summary(0).checked, 1);
        let page = report.page(&Query {
            limit: PAGE,
            ..Query::default()
        })?;
        assert_eq!(serde_json::to_value(page)?["items"][0]["kind"], "missing");
        session.report = Some(report);
        session.verify_approvals()?;
        assert_eq!(std::fs::read(&grants)?, before);
        publisher.remove(1)?;
        assert!(session.verify_approvals().is_err());
        assert!(session.report.is_none());
        assert!(session.token.is_empty());
        Ok(())
    }

    #[test]
    fn search_limits_match_engine_bytes_and_terms() {
        assert!(valid_search(&"é".repeat(512)));
        assert!(!valid_search(&"é".repeat(513)));
        assert!(valid_search(&"word ".repeat(32)));
        assert!(!valid_search(&"word ".repeat(33)));
    }

    #[test]
    fn dropping_dispatcher_cancels_and_closes_temporary_catalog()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (tx, rx) = mpsc::sync_channel(1);
        let control = Arc::new(BeatmapRefresh::default());
        let dispatcher = Dispatcher {
            active: Rc::new(RefCell::new(Arc::clone(&control))),
            tx,
        };
        let handle = std::thread::spawn(move || -> Result<_> {
            let session = Session::new()?;
            let path = session.directory.path().to_path_buf();
            assert!(path.exists());
            assert!(matches!(
                rx.recv_timeout(std::time::Duration::from_secs(5)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
            Ok(path)
        });
        drop(dispatcher);
        assert!(control.is_cancelled());
        let path = handle.join().map_err(|_| "worker panicked")??;
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn selected_songs_folder_preserves_prior_report_on_cancel()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let set = folder.path().join("set");
        std::fs::create_dir(&set)?;
        let map = set.join("one.osu");
        std::fs::write(
            &map,
            "osu file format v14\n[General]\nAudioFilename: absent.ogg\n[Metadata]\nArtist:Example\nTitle:Fixture\nVersion:Test\nCreator:Author\n",
        )?;
        let mut session = Session::new()?;
        session.add(folder.path(), false)?;
        assert_eq!(session.sources, ["stable 1"]);
        session.profile.refresh_beatmaps()?;
        let token = session.profile.audit_inventory()?.token;
        let query = Query {
            limit: PAGE,
            ..Query::default()
        };
        let previous = session
            .profile
            .audit_beatmaps(&token, "", None, |_, _| true)?;
        assert_eq!(
            serde_json::to_value(previous.page(&query)?)?["items"][0]["kind"],
            "audio"
        );
        std::fs::remove_file(map)?;
        assert!(
            session
                .profile
                .audit_beatmaps(&token, "", None, |_, _| false)
                .is_err()
        );
        assert_eq!(
            serde_json::to_value(previous.page(&query)?)?["items"][0]["kind"],
            "audio"
        );
        let next = session
            .profile
            .audit_beatmaps(&token, "", None, |_, _| true)?;
        assert_eq!(
            serde_json::to_value(next.page(&query)?)?["items"][0]["kind"],
            "missing"
        );
        Ok(())
    }
}
