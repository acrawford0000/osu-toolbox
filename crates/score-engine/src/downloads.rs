//! Persistent missing-map recovery with concurrent downloads and one installation writer.
use crate::{library::Score, sources};
mod chart;
pub(crate) use chart::fetch_set;
#[cfg(test)]
pub(crate) use chart::pack_chart;
pub use chart::pool_chart;
pub(crate) use chart::{asset, visit_references};
mod bundle;
pub(crate) mod collection;
pub(crate) mod mirrors;
pub(crate) use bundle::{Bundle, installed_chart};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

// Archive acceptance limit. The downloader samples progress, so cancellation during a
// transfer is best effort and cannot enforce a strict network or scratch disk quota.
const MAX_ARCHIVE: u64 = 300 * 1024 * 1024;
#[cfg(test)]
use std::{collections::HashMap, io::Write};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub songs: String,
    pub player: Option<String>,
    pub player_label: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Request {
    New(Selection),
    Automatic(Selection),
    Resume,
}

#[derive(Clone, Deserialize)]
pub struct Options {
    #[serde(flatten)]
    pub request: Request,
    #[serde(skip, default = "default_api")]
    pub api: osu_api::OsuApi,
}

#[cfg(test)]
fn default_api() -> osu_api::OsuApi {
    osu_api::OsuApi::fixture(0)
}
#[cfg(not(test))]
fn default_api() -> osu_api::OsuApi {
    osu_api::OsuApi::default()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchInfo {
    pub songs: String,
    pub player: Option<String>,
    pub player_label: Option<String>,
    pub legacy: bool,
    pub resumable: bool,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    pub phase: String,
    pub message: String,
    pub total: usize,
    pub completed: usize,
    pub unavailable: usize,
    pub pending: usize,
    pub bytes: u64,
    pub total_bytes: Option<u64>,
    pub installed_sets: usize,
    pub active_downloads: usize,
    pub downloaded_sets: usize,
    pub updates: Vec<Score>,
    pub issues: Vec<String>,
    pub batch: Option<BatchInfo>,
}
#[derive(Default)]
pub struct Controller {
    pub running: AtomicBool,
    pub pause: AtomicBool,
    state: Mutex<Status>,
}
impl Controller {
    pub fn restore(&self, path: &Path) {
        if let Err(error) = saved_batch::restore(path, self) {
            self.change(|s| {
                s.phase = "error".into();
                s.message = format!("Could not restore the download batch: {error}");
            });
        }
    }
    pub fn status(&self) -> Status {
        let mut s = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        s.running = self.running.load(Ordering::Acquire);
        let mut updates = std::mem::take(&mut s.updates);
        let remaining = updates.split_off(updates.len().min(1000));
        let mut result = s.clone();
        result.updates = updates;
        s.updates = remaining;
        result
    }
    fn change(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner));
    }
    pub fn pause(&self) {
        self.pause.store(true, Ordering::Release);
        self.change(|s| s.message = "Pausing the download queue…".into());
    }
}
pub fn schema(c: &Connection) -> Result<(), String> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS map_ids(hash TEXT PRIMARY KEY,beatmap_id INTEGER NOT NULL,set_id INTEGER NOT NULL,origin TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS map_ids_set ON map_ids(set_id);
         CREATE TABLE IF NOT EXISTS download_jobs(hash TEXT NOT NULL,target TEXT NOT NULL,state TEXT NOT NULL,error TEXT NOT NULL DEFAULT '',PRIMARY KEY(hash,target));
         CREATE TABLE IF NOT EXISTS download_installs(target TEXT NOT NULL,set_id INTEGER NOT NULL,path TEXT NOT NULL,PRIMARY KEY(target,set_id));
         CREATE TABLE IF NOT EXISTS download_batch(id INTEGER PRIMARY KEY CHECK(id=1),target TEXT NOT NULL,player TEXT,player_label TEXT,legacy INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS download_batch_maps(hash TEXT PRIMARY KEY);",
    )
    .map_err(|e| e.to_string())
}
fn valid_hash(h: &str) -> bool {
    h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit())
}
fn catalogs(c: &mut Connection) -> Result<(), String> {
    for source in sources::list(c)?
        .into_iter()
        .filter(|s| s.kind == "stable" && s.available())
    {
        let Some(path) = osu_media::safe_file(Path::new(&source.root), Path::new("osu!.db")) else {
            continue;
        };
        let Ok(stamp) = crate::library::stamp(&path) else {
            continue;
        };
        let key = format!(
            "download-catalog:{}",
            sources::key("stable", Path::new(&source.root))
        );
        if sources::value(c, &key).as_deref() == Some(&stamp) {
            continue;
        }
        let Ok(list) = osu_stable::catalog(&path) else {
            continue;
        };
        if crate::library::stamp(&path).ok().as_deref() != Some(&stamp) {
            return Err(
                "A beatmap catalog changed while being read; retry after copying finishes".into(),
            );
        }
        let tx = c.transaction().map_err(|e| e.to_string())?;
        for m in list.beatmaps {
            if let Some(hash) = m.hash
                && valid_hash(&hash)
                && m.beatmap_id > 0
                && m.beatmapset_id > 0
            {
                tx.execute(
                    "INSERT OR REPLACE INTO map_ids VALUES(?1,?2,?3,?4)",
                    params![
                        hash.to_ascii_lowercase(),
                        m.beatmap_id,
                        m.beatmapset_id,
                        "catalog"
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            params![key, stamp],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn job(c: &Connection, root: &Path, hash: &str, state: &str, error: &str) -> Result<(), String> {
    c.execute(
        "UPDATE download_jobs SET state=?3,error=?4 WHERE hash=?1 AND target=?2",
        params![hash, root.to_string_lossy(), state, error],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn wait(ctl: &Controller, d: Duration) -> Result<(), String> {
    let until = Instant::now() + d;
    while Instant::now() < until {
        if ctl.pause.load(Ordering::Acquire) {
            return Err("Paused".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
struct Http {
    api: osu_api::OsuApi,
    #[cfg(test)]
    client: reqwest::blocking::Client,
    #[cfg(test)]
    mirror: String,
}
impl Http {
    fn new(o: &Options) -> Result<Self, String> {
        Ok(Self {
            api: o.api.clone(),
            #[cfg(test)]
            client: reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(180))
                .https_only(true)
                .build()
                .map_err(|_| "Could not initialize HTTPS downloads")?,
            #[cfg(test)]
            mirror: "https://mirror.nekoha.moe/api/download".into(),
        })
    }
    #[cfg(test)]
    fn response(
        &self,
        make: impl Fn() -> reqwest::blocking::RequestBuilder,
        ctl: &Controller,
    ) -> Result<reqwest::blocking::Response, String> {
        for attempt in 0..3 {
            if ctl.pause.load(Ordering::Acquire) {
                return Err("Paused".into());
            }
            match make().send() {
                Ok(r) if r.status().is_success() || r.status().as_u16() == 404 => return Ok(r),
                Ok(r) if r.status().as_u16() == 429 || r.status().is_server_error() => {
                    let delay = r
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(2u64.pow(attempt + 1))
                        .min(300);
                    if attempt == 2 {
                        return Err(format!(
                            "Service temporarily unavailable (HTTP {}). Resume to retry.",
                            r.status().as_u16()
                        ));
                    }
                    ctl.change(|s| s.message = format!("Service is busy; retrying in {delay}s…"));
                    wait(ctl, Duration::from_secs(delay))?;
                }
                Ok(r) => return Err(format!("Request failed (HTTP {})", r.status().as_u16())),
                Err(_) => {
                    if attempt == 2 {
                        return Err("Network request failed or timed out. Resume to retry.".into());
                    }
                    wait(ctl, Duration::from_secs(2u64.pow(attempt + 1)))?;
                }
            }
        }
        Err("Network request failed".into())
    }
    fn resolve(&self, hash: &str, ctl: &Controller) -> Result<Option<(u32, u32)>, String> {
        for attempt in 0..3 {
            let result = self.api.beatmap(hash, || ctl.pause.load(Ordering::Acquire));
            let delay = match result {
                Ok(map) => return Ok(map.map(|map| (map.id, map.set_id))),
                Err(osu_api::Error::RateLimited(seconds)) if attempt < 2 && seconds <= 300 => {
                    seconds
                }
                Err(osu_api::Error::Network | osu_api::Error::Http(500..=599)) if attempt < 2 => {
                    2u64.pow(attempt + 1)
                }
                Err(error) => return Err(error.to_string()),
            };
            ctl.change(|s| s.message = format!("Service is busy. Retrying in {delay}s…"));
            wait(ctl, Duration::from_secs(delay))?;
        }
        Err("Network request failed".into())
    }
    #[cfg(test)]
    fn download(&self, id: i64, path: &Path, ctl: &Controller) -> Result<(), String> {
        let url = format!("{}/{id}?noVideo=1", self.mirror);
        let mut r = self.response(|| self.client.get(&url), ctl)?;
        if r.status().as_u16() == 404 {
            return Err("This beatmapset is unavailable on the mirror".into());
        }
        let size = r.content_length();
        if size.is_some_and(|n| n > MAX_ARCHIVE) {
            return Err("Beatmap archive exceeds the 300 MiB download limit".into());
        }
        ctl.change(|s| {
            s.bytes = 0;
            s.total_bytes = size;
        });
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        let mut buffer = [0; 65536];
        let mut total = 0;
        loop {
            if ctl.pause.load(Ordering::Acquire) {
                return Err("Paused".into());
            }
            let n = r
                .read(&mut buffer)
                .map_err(|_| "Download interrupted. Resume to retry.")?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > MAX_ARCHIVE {
                return Err("Beatmap archive exceeds the download limit".into());
            }
            f.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
            ctl.change(|s| s.bytes = total);
        }
        f.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    }
}
fn safe_entry(name: &str) -> Result<PathBuf, String> {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/')
        || normalized.split('/').any(|p| {
            (p != "." && p.ends_with(['.', ' ']))
                || p.contains(':')
                || p.chars().any(char::is_control)
        })
    {
        return Err("Archive contains an unsafe path".into());
    }
    let p = PathBuf::from(normalized);
    if p.is_absolute()
        || p.components().any(|v| {
            matches!(
                v,
                std::path::Component::ParentDir
                    | std::path::Component::Prefix(_)
                    | std::path::Component::RootDir
            )
        })
    {
        return Err("Archive contains an unsafe path".into());
    }
    Ok(p)
}
fn video(path: &Path) -> bool {
    path.extension().and_then(|v| v.to_str()).is_some_and(|v| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "mp4" | "avi" | "mkv" | "webm" | "flv" | "wmv" | "m4v" | "mov" | "mpg" | "mpeg" | "3gp"
        )
    })
}
fn install(
    c: &mut Connection,
    archive: &Path,
    root: &Path,
    set: i64,
    requested: &[String],
    ctl: &Controller,
) -> Result<HashSet<String>, String> {
    publish(c, root, set, Install::Batch { archive, requested }, ctl)
}

#[derive(Clone, Copy)]
enum Install<'a> {
    ReplaySet {
        archive: &'a Path,
        hash: &'a str,
    },
    Batch {
        archive: &'a Path,
        requested: &'a [String],
    },
    #[cfg(test)]
    Exact {
        hash: &'a str,
        bytes: &'a [u8],
    },
}

// Explicit replay imports share staging, parsing, revision indexing and rollback
// with recovery. Their chart-only result must not replace a full batch manifest.
fn publish(
    c: &mut Connection,
    root: &Path,
    set: i64,
    purpose: Install<'_>,
    ctl: &Controller,
) -> Result<HashSet<String>, String> {
    let root_handle = same_file::Handle::from_path(root).map_err(|_| chart::STORAGE)?;
    let stage = tempfile::Builder::new()
        .prefix(".score-explorer-")
        .tempdir_in(root)
        .map_err(|e| e.to_string())?;
    let maps = match purpose {
        Install::Batch { archive, .. } | Install::ReplaySet { archive, .. } => {
            let archive = osu_media::open_file(archive).map_err(|e| e.to_string())?;
            if archive.metadata().map_err(|e| e.to_string())?.len() > MAX_ARCHIVE {
                return Err("Archive exceeds the 300 MiB installation limit".into());
            }
            extract(archive, stage.path(), ctl)?
        }
        #[cfg(test)]
        Install::Exact { bytes, .. } => {
            use std::io::Write;
            let name = PathBuf::from(chart::NAME);
            let mut file =
                File::create_new(stage.path().join(&name)).map_err(|_| chart::STORAGE)?;
            file.write_all(bytes)
                .and_then(|()| file.sync_all())
                .map_err(|_| chart::STORAGE)?;
            vec![name]
        }
    };
    // Keep existing folders and custom revisions intact.
    let mut dest = root.join(format!("{set} Score Explorer"));
    let mut suffix = 1;
    while dest.try_exists().map_err(|e| e.to_string())? {
        dest = root.join(format!("{set} Score Explorer ({suffix})"));
        suffix += 1;
    }
    let files: Vec<_> = maps.into_iter().map(|p| dest.join(p)).collect();
    let tx = c.transaction().map_err(|e| e.to_string())?;
    let (hashes, updates) = crate::recovery::prepare(&tx, root, &files, |path| {
        if ctl.pause.load(Ordering::Acquire) {
            return None;
        }
        crate::maps::safe_file(stage.path(), path.strip_prefix(&dest).ok()?)
    })?;
    // A legitimate set can lack a historical revision. Report mismatch separately
    // from a corrupt archive, without publishing anything or committing any rows.
    match purpose {
        Install::ReplaySet { hash, .. } => {
            if !hashes.contains(hash) {
                return Err(chart::MISMATCH.into());
            }
        }
        #[cfg(test)]
        Install::Exact { hash: expected, .. } => {
            if hashes.len() != 1 || !hashes.contains(expected) {
                return Err(chart::MISMATCH.into());
            }
        }
        Install::Batch { requested, .. } => {
            if !requested.iter().any(|hash| hashes.contains(hash)) {
                return Ok(HashSet::new());
            }
            for hash in requested {
                if hashes.contains(hash) {
                    job(&tx, root, hash, "installed", "")?;
                } else {
                    job(
                        &tx,
                        root,
                        hash,
                        "mismatch",
                        "Mirror archive does not contain this historical revision",
                    )?;
                }
            }
            tx.execute(
                "INSERT OR REPLACE INTO download_installs VALUES(?1,?2,?3)",
                params![
                    root.to_string_lossy(),
                    set,
                    serde_json::to_string(&files).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if ctl.pause.load(Ordering::Acquire) {
        return Err("Paused".into());
    }
    // Repair may take time. Refuse a destination claimed during that work, including
    // dangling symlinks, which would be invisible to Path::try_exists.
    if !osu_media::pinned_directory(root)
        || same_file::Handle::from_path(root).map_err(|_| chart::STORAGE)? != root_handle
    {
        return Err("The registered folder changed. Confirm the destination again.".into());
    }
    if !matches!(dest.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Err("The installation destination changed. Retry the download.".into());
    }
    fs::rename(stage.path(), &dest).map_err(|e| e.to_string())?;
    if let Err(error) = tx.commit() {
        // Move only our new folder back into the private staging location for cleanup.
        fs::rename(&dest, stage.path())
            .map_err(|_| "Could not save recovery or roll back the new beatmap folder")?;
        return Err(error.to_string());
    }
    let _ = stage.keep();
    ctl.change(|s| {
        s.updates.extend(updates);
        s.installed_sets += 1;
    });
    Ok(hashes)
}

fn extract(archive: File, stage: &Path, ctl: &Controller) -> Result<Vec<PathBuf>, String> {
    let mut zip = zip::ZipArchive::new(archive)
        .map_err(|_| "The mirror did not return a valid .osz archive")?;
    if zip.len() > 10000 {
        return Err("Beatmap archive has too many files".into());
    }
    let mut expanded = 0u64;
    let mut maps = Vec::new();
    for i in 0..zip.len() {
        if ctl.pause.load(Ordering::Acquire) {
            return Err("Paused".into());
        }
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = safe_entry(file.name())?;
        if file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("Archive contains a symbolic link".into());
        }
        if video(&name) {
            continue;
        }
        expanded = expanded
            .checked_add(file.size())
            .ok_or("Archive is too large")?;
        if file.size() > 200 * 1024 * 1024 || expanded > 1024 * 1024 * 1024 {
            return Err("Beatmap archive exceeds extraction limits".into());
        }
        let dest = stage.join(&name);
        if file.is_dir() {
            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            continue;
        }
        let is_map = name
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("osu"));
        let declared = file.size();
        if is_map && declared > osu_media::MAX_MAP_BYTES as u64 {
            return Err("A beatmap file exceeds the size limit".into());
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .map_err(|e| e.to_string())?;
        let actual = std::io::copy(&mut file.by_ref().take(declared + 1), &mut out)
            .map_err(|e| e.to_string())?;
        if actual != declared {
            return Err("An archive entry has an invalid size".into());
        }
        if is_map {
            maps.push(name);
        }
    }
    if maps.is_empty() {
        return Err("The archive contains no beatmap files".into());
    }
    Ok(maps)
}
pub fn run(
    path: &Path,
    options: Options,
    ctl: Arc<Controller>,
    mirrors: Vec<osu_downloader::Mirror>,
) -> Result<(), String> {
    queue::run_with(path, options, ctl, mirrors)
}
#[cfg(test)]
fn run_http(path: &Path, options: Options, ctl: Arc<Controller>, http: Http) -> Result<(), String> {
    ctl.change(|s| {
        s.running = true;
        s.phase = "preparing".into();
        s.message = "Finding missing maps and reading beatmap IDs…".into();
        s.issues.clear();
    });
    let Some((mut c, root)) = prepare(path, &options, &ctl)? else {
        return Ok(());
    };
    let jobs = pending_jobs(&c, &root)?;
    let scratch = path.parent().unwrap().join("beatmap-downloads");
    fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let media = crate::maps::media_roots(&c)?;
    let mut attempts: HashMap<i64, Result<HashSet<String>, String>> = HashMap::new();
    for hash in jobs {
        if ctl.pause.load(Ordering::Acquire) {
            break;
        }
        totals(&c, &root, &ctl)?;
        if saved_batch::ready_on_disk(&c, &root, &media, &hash)? {
            continue;
        }
        ctl.change(|s| {
            s.phase = "resolving".into();
            s.message = format!("Finding beatmap {hash}…");
            s.bytes = 0;
            s.total_bytes = None;
        });
        let cached: Option<(i64, i64)> = c
            .query_row(
                "SELECT beatmap_id,set_id FROM map_ids WHERE hash=?1",
                [&hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let ids = if let Some(ids) = cached {
            Some(ids)
        } else if !http.api.status().is_ok_and(|state| state.enabled) {
            job(
                &c,
                &root,
                &hash,
                "needs_api",
                "No catalog ID found. Add osu! API credentials to resolve this hash.",
            )?;
            continue;
        } else {
            match http.resolve(&hash, &ctl) {
                Ok(Some(ids)) => {
                    c.execute(
                        "INSERT OR REPLACE INTO map_ids VALUES(?1,?2,?3,'api')",
                        params![hash, ids.0, ids.1],
                    )
                    .map_err(|e| e.to_string())?;
                    Some((i64::from(ids.0), i64::from(ids.1)))
                }
                Ok(None) => {
                    job(
                        &c,
                        &root,
                        &hash,
                        "not_found",
                        "osu! API could not identify this exact revision",
                    )?;
                    None
                }
                Err(e) => {
                    job(&c, &root, &hash, "failed", &e)?;
                    ctl.change(|s| s.issues.push(e));
                    break;
                }
            }
        };
        let Some((_, set)) = ids else { continue };
        if let std::collections::hash_map::Entry::Vacant(attempt) = attempts.entry(set) {
            ctl.change(|s| {
                s.phase = "downloading".into();
                s.message = format!("Downloading mapset {set} without video…");
            });
            let archive = scratch.join(format!("{set}.osz.part"));
            let _ = fs::remove_file(&archive);
            let requested = c
                .prepare(
                    "SELECT hash FROM download_batch_maps JOIN map_ids USING(hash) WHERE set_id=?1",
                )
                .map_err(|e| e.to_string())?
                .query_map([set], |r| r.get(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<String>, _>>()
                .map_err(|e| e.to_string())?;
            let result = http
                .download(set, &archive, &ctl)
                .and_then(|_| install(&mut c, &archive, &root, set, &requested, &ctl));
            let _ = fs::remove_file(&archive);
            attempt.insert(result);
            if ctl.pause.load(Ordering::Acquire) {
                break;
            }
            wait(&ctl, Duration::from_millis(1500)).ok();
        }
        match attempts.get(&set).unwrap() {
            Ok(hashes) => {
                let found = hashes.contains(&hash);
                job(
                    &c,
                    &root,
                    &hash,
                    if found { "installed" } else { "mismatch" },
                    if found {
                        ""
                    } else {
                        "Downloaded set does not contain this historical map revision"
                    },
                )?;
            }
            Err(e) => {
                job(&c, &root, &hash, "failed", e)?;
                ctl.change(|s| {
                    if s.issues.len() < 8 {
                        s.issues.push(format!("Mapset {set}: {e}"));
                    }
                });
            }
        }
    }
    totals(&c, &root, &ctl)?;
    ctl.change(|s| {
        s.running = false;
        s.phase = if ctl.pause.load(Ordering::Acquire) {
            "paused"
        } else {
            "finished"
        }
        .into();
        s.message = if s.phase == "paused" {
            "Download queue paused. Resume when ready.".into()
        } else {
            format!(
                "{} map revisions ready · {} unavailable or need API lookup",
                s.completed, s.unavailable
            )
        };
    });
    Ok(())
}
pub fn finish(ctl: &Controller, result: Result<(), String>) {
    ctl.change(|s| {
        s.active_downloads = 0;
        s.bytes = 0;
        s.total_bytes = None;
    });
    if let Err(e) = result {
        ctl.change(|s| {
            s.running = false;
            s.phase = "error".into();
            s.message = e;
        });
    }
    ctl.running.store(false, Ordering::Release);
}

#[path = "download_queue.rs"]
mod queue;
#[path = "download_batch.rs"]
mod saved_batch;
use saved_batch::{pending_jobs, prepare, totals};
#[cfg(test)]
#[path = "downloads_tests.rs"]
pub(crate) mod tests;
