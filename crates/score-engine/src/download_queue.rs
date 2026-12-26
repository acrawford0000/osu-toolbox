//! Concurrent mirror scheduling from osu-shelf's osu-downloader; one installation/DB writer.
use super::*;
use futures_util::StreamExt;
use osu_downloader::{
    ArchiveValidation, Downloader, Event, Mirror, MirrorKind, OnExists, SchedulerHandle,
};
use std::{collections::BTreeMap, sync::mpsc};

const POLICY: &str = "osu-downloader-0.22-mirrors-1";
pub(super) fn sources() -> Vec<Mirror> {
    // Keep the previously used provider first; adding fallbacks should not force
    // every map through slower providers before it can use the existing one.
    let mut sources = vec![
        Mirror::custom("https://mirror.nekoha.moe/api/download/{id}?noVideo=1")
            .expect("static mirror template includes the required set ID"),
    ];
    sources.extend(
        Mirror::builtins()
            .into_iter()
            .filter(|m| {
                !m.kind().requires_auth()
                    && m.kind() != MirrorKind::Nzbasic
                    && m.kind() != MirrorKind::Nekoha
            })
            .map(Mirror::no_video),
    );
    sources
}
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
struct Routes {
    primary: Arc<Downloader>,
    fallback: Option<Arc<Downloader>>,
}
fn routes(mut mirrors: Vec<Mirror>, scheduler: SchedulerHandle) -> Result<Arc<Routes>, String> {
    if mirrors.is_empty() {
        return Err("No beatmap mirrors configured".into());
    }
    let fallback = mirrors.split_off(1);
    Ok(Arc::new(Routes {
        primary: downloader(mirrors, scheduler.clone())?,
        fallback: if fallback.is_empty() {
            None
        } else {
            Some(downloader(fallback, scheduler)?)
        },
    }))
}
async fn transfer(
    downloader: Arc<Downloader>,
    id: u32,
    dir: &Path,
    ctl: &Controller,
    out: &tokio::sync::mpsc::UnboundedSender<Event>,
    fallback_available: bool,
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
                match &event {
                    Event::BeatmapsetFailed{..}|Event::BeatmapsetSkipped{..}=>{terminal=Some(event);continue;},
                    Event::BeatmapsetCompleted{..}=>completed=true,
                    Event::BeatmapsetStatus{status:osu_downloader::Status::RateLimited{..},..} if fallback_available=>cooling=true,
                    Event::BeatmapsetDeferred{reason,..} if fallback_available && *reason!=osu_downloader::DeferReason::Spacing=>{cooling=true;session.skip_rate_limited();},
                    Event::Progress{downloaded_bytes,total_bytes,..} => {
                        if *downloaded_bytes > MAX_ARCHIVE || total_bytes.is_some_and(|n| n > MAX_ARCHIVE) {
                            ctl.pause.store(true, Ordering::Release);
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
    downloader: Arc<Routes>,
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
                        if signal.pause.load(Ordering::Acquire){return;}
                        if let Err(primary)=transfer(downloader.primary.clone(),id,&dir,&signal,&out,downloader.fallback.is_some()).await {
                            if signal.pause.load(Ordering::Acquire){return;}
                            if let Some(fallback)=&downloader.fallback {
                                if let Err(last)=transfer(fallback.clone(),id,&dir,&signal,&out,false).await {let _=out.send(last);}
                            }else{let _=out.send(primary);}
                        }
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
pub(super) fn run(path: &Path, options: Options, ctl: Arc<Controller>) -> Result<(), String> {
    run_with(path, options, ctl, sources())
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
    let scheduler = SchedulerHandle::new();
    let downloader = routes(mirrors, scheduler)?;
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
pub(super) fn one_set(id: u32, dir: &Path) -> Result<PathBuf, String> {
    one_set_with(id, dir, sources())
}
pub(super) fn one_set_with(id: u32, dir: &Path, mirrors: Vec<Mirror>) -> Result<PathBuf, String> {
    const ERROR: &str = "Could not download this mapset. Check your connection and retry.";
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| ERROR)?;
                runtime.block_on(async {
                    let routes = routes(mirrors, SchedulerHandle::new()).map_err(|_| ERROR)?;
                    let ctl = Controller::default();
                    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
                    let run = async {
                        if transfer(
                            routes.primary.clone(),
                            id,
                            dir,
                            &ctl,
                            &sender,
                            routes.fallback.is_some(),
                        )
                        .await
                        .is_err()
                            && !ctl.pause.load(Ordering::Acquire)
                            && let Some(other) = &routes.fallback
                        {
                            let _ = transfer(other.clone(), id, dir, &ctl, &sender, false).await;
                        }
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
