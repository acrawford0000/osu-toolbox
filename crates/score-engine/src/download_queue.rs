//! Concurrent mirror scheduling from osu-shelf's osu-downloader; one installation/DB writer.
use super::*;
use futures_util::StreamExt;
use osu_downloader::{ArchiveValidation, Downloader, Event, Mirror, OnExists, SchedulerHandle};
use std::{collections::BTreeMap, sync::mpsc};

const POLICY: &str = "osu-downloader-0.22-mirrors-1";
fn downloader(mirrors: Vec<Mirror>, scheduler: SchedulerHandle) -> Result<Arc<Downloader>, String> {
    downloader_with_timeout(mirrors, scheduler, Duration::from_secs(8))
}
pub(super) fn downloader_with_timeout(
    mirrors: Vec<Mirror>,
    scheduler: SchedulerHandle,
    read_timeout: Duration,
) -> Result<Arc<Downloader>, String> {
    // The library's progress watchdog only covers the body stream. Its client
    // override feature lets us also bound waiting for response headers, without
    // limiting total duration for a large download that continues making progress.
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(read_timeout)
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(10)
        .user_agent(concat!("osu-score-explorer/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    Downloader::builder()
        .client(client)
        .mirrors(mirrors)
        .scheduler(scheduler)
        .concurrent_downloads(3)
        .archive_validation(ArchiveValidation::Eocd)
        .progress_timeout(read_timeout)
        .network_retry_attempts(0)
        .on_exists(OnExists::Overwrite)
        .user_agent(concat!("osu-score-explorer/", env!("CARGO_PKG_VERSION")))
        .build()
        .map(Arc::new)
        .map_err(|e| e.to_string())
}
pub(super) enum Finished {
    Complete(u32, String),
    Failed(u32, String),
}
// One downloader per provider keeps priority strict even when a higher
// priority source is spacing requests. All routes share the same scheduler.
pub(super) type Routes = Arc<[Arc<Downloader>]>;

pub(super) fn routes(mirrors: Vec<Mirror>) -> Result<Routes, String> {
    let scheduler = SchedulerHandle::new();
    mirrors
        .into_iter()
        .map(|mirror| downloader(vec![mirror], scheduler.clone()))
        .collect()
}

#[derive(Clone, Copy)]
enum Job {
    Batch,
    Import,
}

impl Job {
    fn oversize(self, ctl: &Controller) {
        // Persistent score batches pause together. One bad provider must not
        // stop an explicit collection job or prevent its next mirror attempt.
        if matches!(self, Self::Batch) {
            ctl.pause.store(true, Ordering::Release);
        }
    }
}

async fn transfer_ordered(
    routes: &[Arc<Downloader>],
    job: Job,
    id: u32,
    dir: &Path,
    ctl: &Controller,
    out: &tokio::sync::mpsc::UnboundedSender<Event>,
) {
    for (index, route) in routes.iter().enumerate() {
        if ctl.pause.load(Ordering::Acquire) {
            return;
        }
        let more = index + 1 < routes.len();
        // A batch can be paused while waiting on its last provider. A game
        // import holds a destination grant and must return for explicit retry.
        let skip_cooldown = more || matches!(job, Job::Import);
        match transfer(route.clone(), id, dir, ctl, out, skip_cooldown, job).await {
            Ok(()) => return,
            Err(last) if !more && !ctl.pause.load(Ordering::Acquire) => {
                let _ = out.send(last);
            }
            Err(_) => {}
        }
    }
}

async fn transfer(
    downloader: Arc<Downloader>,
    id: u32,
    dir: &Path,
    ctl: &Controller,
    out: &tokio::sync::mpsc::UnboundedSender<Event>,
    skip_cooldown: bool,
    job: Job,
) -> Result<(), Event> {
    let failure = |error| Event::BeatmapsetFailed {
        beatmapset_id: id,
        error,
        mirror: None,
    };
    // Mirrors may use the same Content-Disposition filename for different sets.
    let mut session = downloader.download_many([id], dir.join(id.to_string()));
    let mut events = session.events().ok_or_else(|| {
        failure(osu_downloader::Error::Network(
            "No download event stream".into(),
        ))
    })?;
    let mut terminal = None;
    let mut completed = false;
    let mut cooling = false;
    let mut oversized = false;
    loop {
        if ctl.pause.load(Ordering::Acquire) {
            session.cancel();
        }
        tokio::select! {
            _=tokio::time::sleep(Duration::from_millis(100))=>{
                if ctl.pause.load(Ordering::Acquire){session.cancel();}
                else if cooling {session.skip_rate_limited();}
            },
            event=events.next()=>{
                let Some(event)=event else{break};
                if oversized {continue;}
                match &event {
                    Event::BeatmapsetFailed{..}|Event::BeatmapsetSkipped{..}=>{terminal=Some(event);continue;},
                    Event::BeatmapsetCompleted{..}=>completed=true,
                    Event::BeatmapsetStatus{status:osu_downloader::Status::RateLimited{..},..} if skip_cooldown=>cooling=true,
                    Event::BeatmapsetDeferred{reason,..} if skip_cooldown && *reason!=osu_downloader::DeferReason::Spacing=>{cooling=true;session.skip_rate_limited();},
                    Event::Progress{downloaded_bytes,total_bytes,..} => {
                        if *downloaded_bytes > MAX_ARCHIVE || total_bytes.is_some_and(|n| n > MAX_ARCHIVE) {
                            job.oversize(ctl);
                            oversized = true;
                            session.cancel();
                        }
                    }
                    Event::BeatmapsetStatus{..}=>{},
                    _=>continue,
                }
                let _=out.send(event);
            }
        }
    }
    session.wait().await.map_err(failure)?;
    if oversized {
        return Err(failure(osu_downloader::Error::Network(
            "Archive exceeds the download size limit".into(),
        )));
    }
    if completed || ctl.pause.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err(terminal.unwrap_or_else(|| {
            failure(osu_downloader::Error::Network(
                "No usable archive returned".into(),
            ))
        }))
    }
}
// A failed database write must stop the network side before its scratch directory
// can be released. Dropping the receiver also wakes a sender blocked on a full queue.
pub(super) fn pipeline(
    ctl: &Controller,
    network: impl FnOnce(mpsc::SyncSender<Finished>) -> Result<(), String> + Send,
    receive: impl FnMut(Finished) -> Result<(), String>,
) -> Result<(), String> {
    std::thread::scope(|scope| {
        let (sender, receiver) = mpsc::sync_channel(8);
        let worker = scope.spawn(move || network(sender));
        let result = receiver.iter().try_for_each(receive);
        if result.is_err() {
            ctl.pause.store(true, Ordering::Release);
        }
        drop(receiver);
        let joined = worker.join();
        result?;
        joined.map_err(|_| "Download scheduler stopped")?
    })
}

fn batch(
    c: &mut Connection,
    root: &Path,
    scratch: &Path,
    sets: &BTreeMap<u32, Vec<String>>,
    ctl: &Arc<Controller>,
    downloader: Routes,
) -> Result<(), String> {
    if sets.is_empty() {
        return Ok(());
    }
    let ids: Vec<u32> = sets.keys().copied().collect();
    let dir = scratch.to_path_buf();
    let signal = ctl.clone();
    pipeline(
        ctl,
        move |sender| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            runtime.block_on(async move{
            let (out,mut events)=tokio::sync::mpsc::unbounded_channel();
            let worker_signal=signal.clone();
            // One global three-transfer limit covers primary and fallback work.
            // Healthy primary spacing must not spill requests onto slower mirrors.
            let jobs=async move {
                futures_util::stream::iter(ids).map(|id|{
                    let downloader=downloader.clone();let signal=worker_signal.clone();let out=out.clone();let dir=dir.clone();
                    async move{
                        transfer_ordered(&downloader, Job::Batch, id, &dir, &signal, &out).await;
                    }
                }).buffer_unordered(3).collect::<Vec<_>>().await;
            };
            tokio::pin!(jobs);let mut finished=false;
            let mut active=BTreeMap::<u32,(u64,Option<u64>)>::new();
            loop {
                tokio::select!{
                    _=&mut jobs,if !finished=>{finished=true;},
                    event=events.recv()=>{
                        let Some(event)=event else {break};
                        match event {
                            Event::BeatmapsetCompleted{beatmapset_id,filename,..}=>{active.remove(&beatmapset_id);signal.change(|s|s.downloaded_sets+=1);if sender.send(Finished::Complete(beatmapset_id,filename)).is_err(){signal.pause.store(true,Ordering::Release);break;}},
                            Event::BeatmapsetFailed{beatmapset_id,error,..}=>{active.remove(&beatmapset_id);let _=sender.send(Finished::Failed(beatmapset_id,error.to_string()));},
                            Event::BeatmapsetSkipped{beatmapset_id,reason}=>{active.remove(&beatmapset_id);let _=sender.send(Finished::Failed(beatmapset_id,format!("Download deferred or unavailable: {reason:?}")));},
                            Event::Progress{beatmapset_id,downloaded_bytes,total_bytes,..}=>{
                                active.insert(beatmapset_id,(downloaded_bytes,total_bytes));
                                if downloaded_bytes>MAX_ARCHIVE || total_bytes.is_some_and(|n|n>MAX_ARCHIVE){let _=sender.send(Finished::Failed(beatmapset_id,"Archive exceeds the download size limit".into()));signal.pause.store(true,Ordering::Release);}
                            },
                            Event::BeatmapsetStatus{beatmapset_id,status}=>{active.entry(beatmapset_id).or_insert((0,None));signal.change(|s|{s.phase="downloading".into();s.message=match status {
                                osu_downloader::Status::Contacting{mirror}|osu_downloader::Status::Downloading{mirror}=>format!("Mapset {beatmapset_id} · downloading without video via {}",mirror.host),
                                osu_downloader::Status::Verifying{..}=>format!("Mapset {beatmapset_id} · checking downloaded archive"),
                                osu_downloader::Status::RateLimited{cooldown,..}=>format!("Mirrors are busy; automatically waiting {}s for an available source",cooldown.as_secs()),
                                osu_downloader::Status::RetryingTransient{mirror,..}=>format!("Mapset {beatmapset_id} · retrying {} or switching sources",mirror.host),
                            };});},
                            Event::BeatmapsetDeferred{beatmapset_id,retry_in,..}=>{active.remove(&beatmapset_id);signal.change(|s|s.message=format!("Mirrors busy for mapset {beatmapset_id}; automatically retrying in {}s",retry_in.as_secs()));},
                            _=>{},
                        }
                        signal.change(|s|{s.active_downloads=active.len();s.bytes=active.values().fold(0u64,|sum,v|sum.saturating_add(v.0));s.total_bytes=active.values().try_fold(0u64,|sum,v|v.1.and_then(|n|sum.checked_add(n)));});
                    }
                }
            }
            signal.change(|s|{s.active_downloads=0;s.bytes=0;s.total_bytes=None;});Ok(())
        })
        },
        // Network workers continue while this thread installs and computes one finished set at a time.
        |event| {
            match event {
                Finished::Complete(id, name) => {
                    let dir = scratch.join(id.to_string());
                    let file = crate::maps::safe_file(&dir, Path::new(&name))
                        .ok_or("Downloader returned an invalid archive path")?;
                    ctl.change(|s| {
                        s.phase = "installing".into();
                        s.message = format!(
                            "Installing mapset {id} · other downloads continue in the background"
                        );
                    });
                    let result = install(c, &file, root, i64::from(id), &sets[&id], ctl);
                    let _ = fs::remove_file(file);
                    match result {
                        Ok(hashes) if hashes.is_empty() => {
                            for hash in &sets[&id] {
                                job(
                                    c,
                                    root,
                                    hash,
                                    "mismatch",
                                    "Mirror archive does not contain this historical revision",
                                )?;
                            }
                        }
                        Err(e) if !ctl.pause.load(Ordering::Acquire) => {
                            for hash in &sets[&id] {
                                job(c, root, hash, "failed", &e)?;
                            }
                            ctl.change(|s| {
                                if s.issues.len() < 8 {
                                    s.issues.push(format!("Mapset {id}: {e}"));
                                }
                            });
                        }
                        // Successful installs committed the individual revision states together.
                        _ => {}
                    }
                }
                Finished::Failed(id, error) => {
                    if !ctl.pause.load(Ordering::Acquire) {
                        for hash in &sets[&id] {
                            job(c, root, hash, "failed", &error)?;
                        }
                        ctl.change(|s| {
                            if s.issues.len() < 8 {
                                s.issues.push(format!(
                                    "Mapset {id}: all available sources failed ({error})"
                                ));
                            }
                        });
                    }
                }
            }
            totals(c, root, ctl)
        },
    )
}
pub(super) fn run_with(
    path: &Path,
    options: Options,
    ctl: Arc<Controller>,
    mirrors: Vec<Mirror>,
) -> Result<(), String> {
    ctl.change(|s| {
        s.phase = "preparing".into();
        s.message = "Preparing automatic mirror downloads (up to 3 at once)…".into();
        s.issues.clear();
        s.downloaded_sets = 0;
        s.active_downloads = 0;
        s.installed_sets = 0;
    });
    let Some((mut c, root)) = prepare(path, &options, &ctl)? else {
        return Ok(());
    };
    // Give entries declared unavailable by the old single-mirror implementation a fresh chance once.
    if sources::value(&c, "mirror_policy").as_deref() != Some(POLICY) {
        c.execute(
            "UPDATE download_jobs SET state='pending',error=''
             WHERE target=?1 AND state IN ('failed','mismatch')
                 AND hash IN (SELECT hash FROM download_batch_maps)",
            [root.to_string_lossy()],
        )
        .map_err(|e| e.to_string())?;
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES('mirror_policy',?1)",
            [POLICY],
        )
        .map_err(|e| e.to_string())?;
    }
    let jobs = pending_jobs(&c, &root)?;
    let media = crate::maps::media_roots(&c)?;
    let mut known: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut unknown = Vec::new();
    for hash in jobs {
        if ctl.pause.load(Ordering::Acquire) {
            break;
        }
        if matches!(options.request, Request::Resume)
            && saved_batch::ready_on_disk(&c, &root, &media, &hash)?
        {
            continue;
        }
        let id: Option<u32> = c
            .query_row("SELECT set_id FROM map_ids WHERE hash=?1", [&hash], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(id) = id {
            known.entry(id).or_default().push(hash);
        } else {
            unknown.push(hash);
        }
    }
    if mirrors.is_empty() && (!known.is_empty() || !unknown.is_empty()) {
        totals(&c, &root, &ctl)?;
        return Err(super::mirrors::NONE.into());
    }
    let downloader = routes(mirrors)?;
    let parent = path.parent().ok_or("Invalid profile location")?;
    let scratch_dir = tempfile::Builder::new()
        .prefix("beatmap-download-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let scratch = scratch_dir.path();
    let mut seen = HashSet::new();
    let http = Http::new(&options)?;
    // Probe a missing or locked credential only once per batch. The API
    // itself rechecks the shared entry before every authenticated request.
    let api_unavailable = std::cell::OnceCell::new();
    loop {
        if ctl.pause.load(Ordering::Acquire) {
            break;
        }
        if !known.is_empty() {
            totals(&c, &root, &ctl)?;
            batch(&mut c, &root, scratch, &known, &ctl, downloader.clone())?;
            seen.extend(known.keys().copied());
            known.clear();
        }
        if unknown.is_empty() {
            break;
        }
        for _ in 0..16 {
            if ctl.pause.load(Ordering::Acquire) {
                break;
            }
            let Some(hash) = unknown.pop() else { break };
            if let Some(message) = api_unavailable.get_or_init(|| match http.api.status() {
                Ok(state) if state.enabled => None,
                Ok(_) => {
                    Some("No catalog ID found. Connect the osu! API in Toolbox settings.".into())
                }
                Err(error) => Some(error.to_string()),
            }) {
                job(&c, &root, &hash, "needs_api", message)?;
                continue;
            }
            ctl.change(|s| {
                s.phase = "resolving".into();
                s.message = format!("Looking up beatmap ID {hash}…");
            });
            match http.resolve(&hash, &ctl) {
                Ok(Some((id, set))) => {
                    c.execute(
                        "INSERT OR REPLACE INTO map_ids VALUES(?1,?2,?3,'api')",
                        params![hash, id, set],
                    )
                    .map_err(|e| e.to_string())?;
                    if saved_batch::ready_on_disk(&c, &root, &media, &hash)? {
                        continue;
                    }
                    if seen.contains(&set) {
                        job(
                            &c,
                            &root,
                            &hash,
                            "mismatch",
                            "Downloaded mapset lacks this historical revision",
                        )?;
                    } else {
                        known.entry(set).or_default().push(hash);
                    }
                }
                Ok(None) => job(
                    &c,
                    &root,
                    &hash,
                    "not_found",
                    "osu! API could not identify this exact revision",
                )?,
                Err(e) => {
                    job(&c, &root, &hash, "failed", &e)?;
                    ctl.change(|s| s.issues.push(e));
                    unknown.clear();
                    break;
                }
            }
        }
    }
    drop(scratch_dir);
    totals(&c, &root, &ctl)?;
    ctl.change(|s| {
        s.phase = if ctl.pause.load(Ordering::Acquire) || s.pending > 0 {
            "paused"
        } else {
            "finished"
        }
        .into();
        s.message = if ctl.pause.load(Ordering::Acquire) {
            "Downloads paused. Resume when ready.".into()
        } else if s.pending > 0 {
            "Some downloads are still queued. Resume to continue.".into()
        } else {
            format!(
                "{} revisions ready · {} unavailable after automatic mirror recovery",
                s.completed, s.unavailable
            )
        };
    });
    Ok(())
}

// Reuse the same mirror fallback, size watchdog and spacing as map recovery.
// Run on a separate thread even when the bridge is inside a Tokio runtime.
pub(super) fn one_set_with(id: u32, dir: &Path, mirrors: Vec<Mirror>) -> Result<PathBuf, String> {
    if mirrors.is_empty() {
        return Err(super::mirrors::NONE.into());
    }
    let routes = routes(mirrors).map_err(|_| "Could not start the mapset downloader.")?;
    one_set_on(id, dir, &routes, &Controller::default())
}

// Keep the scheduler and cancellation handle for a whole collection job. The
// caller can also retry a different provider after an exact-revision mismatch.
pub(super) fn one_set_on(
    id: u32,
    dir: &Path,
    routes: &[Arc<Downloader>],
    ctl: &Controller,
) -> Result<PathBuf, String> {
    const ERROR: &str = "Could not download this mapset. Check your connection and retry.";
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| ERROR)?;
                runtime.block_on(async {
                    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
                    let run = async {
                        transfer_ordered(routes, Job::Import, id, dir, ctl, &sender).await;
                        drop(sender);
                    };
                    let receive = async {
                        let mut result = None;
                        while let Some(event) = events.recv().await {
                            if let Event::BeatmapsetCompleted {
                                beatmapset_id,
                                filename,
                                ..
                            } = event
                                && beatmapset_id == id
                            {
                                result = Some(filename);
                            }
                        }
                        result
                    };
                    let (_, name) = tokio::join!(run, receive);
                    if ctl.pause.load(Ordering::Acquire) {
                        return Err("Mapset exceeds the download limit.".into());
                    }
                    crate::maps::safe_file(
                        &dir.join(id.to_string()),
                        Path::new(&name.ok_or(ERROR)?),
                    )
                    .ok_or_else(|| ERROR.into())
                })
            })
            .join()
            .map_err(|_| ERROR)?
    })
}

#[cfg(test)]
mod size_tests {
    use super::*;
    #[test]
    fn oversized_import_keeps_mirror_fallback_and_later_sets_available() {
        let ctl = Controller::default();
        Job::Import.oversize(&ctl);
        assert!(!ctl.pause.load(Ordering::Acquire));
        Job::Batch.oversize(&ctl);
        assert!(ctl.pause.load(Ordering::Acquire));
    }
}
