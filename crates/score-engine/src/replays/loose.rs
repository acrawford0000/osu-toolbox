//! Discover loose exports in registered installation folders.
use super::{ReplayAttempt, within};
use crate::{Error, Profile, sources::GameSource};
use chrono::{DateTime, SecondsFormat, Utc};
use osu_replay::wire::{Header, Input};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

const MAX_DIRECTORY_ENTRIES: usize = 8192;
pub(super) const MAX_HEADER: usize = 4 << 20;
const DIRECTORY_PROBE_BYTES: usize = 64 << 20;
const FRESH_FOR: Duration = Duration::from_secs(600);

#[derive(Clone, PartialEq, Eq)]
struct Folder {
    root: PathBuf,
    name: &'static str,
    source: String,
    changed: SystemTime,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Stamp {
    length: u64,
    changed: SystemTime,
}

impl Stamp {
    fn read(meta: fs::Metadata) -> Option<Self> {
        (meta.len() <= osu_replay::MAX_REPLAY_BYTES as u64).then_some(Self {
            length: meta.len(),
            changed: meta.modified().ok()?,
        })
    }
}

pub(super) struct Export {
    pub(super) attempt: ReplayAttempt,
    pub(super) search_text: String,
    pub(super) identity: [u8; 32],
    pub(super) root: PathBuf,
    relative: PathBuf,
    stamp: Stamp,
}

impl Export {
    pub(super) fn open(&self) -> Option<Vec<u8>> {
        self.open_verified(&mut super::ReadBudget::default())
            .map(|(_, bytes)| bytes)
    }

    pub(super) fn open_verified(
        &self,
        budget: &mut super::ReadBudget,
    ) -> Option<(PathBuf, Vec<u8>)> {
        let path = within(&self.root, &self.relative)?;
        if Stamp::read(osu_media::open_file(&path).ok()?.metadata().ok()?)? != self.stamp {
            return None;
        }
        let bytes = budget.read(&path).ok()?;
        let parts = osu_replay::sections(&bytes).ok()?;
        let header = parts.header;
        if header.hash?.eq_ignore_ascii_case(&self.attempt.hash)
            && header.player.unwrap_or_default() == self.attempt.player
            && u8::from(header.mode) == self.attempt.mode
            && iso_date(header.ticks)? == self.attempt.date
            && header.score == self.attempt.raw_score
            && header.mods == self.attempt.mods
            && u32::from(header.combo) == self.attempt.combo
            && parts.frames.len() >= 13
        {
            return Some((path, bytes));
        }
        None
    }
}

#[derive(Default)]
pub(crate) struct ReplayFolders {
    folders: Vec<Folder>,
    running: Option<Arc<AtomicBool>>,
    refreshed: Option<Instant>,
    rows: Arc<[Export]>,
    incomplete: bool,
    revision: u32,
}

#[derive(Default)]
pub(super) struct ExportSnapshot {
    pub(super) rows: Arc<[Export]>,
    pub(super) unavailable: bool,
    pub(super) indexing: bool,
    pub(super) revision: u32,
}

fn folders(sources: &[GameSource]) -> (Vec<Folder>, Vec<usize>) {
    let mut unavailable = Vec::new();
    let mut folders = Vec::with_capacity(sources.len());
    for (index, source) in sources.iter().enumerate() {
        let root = Path::new(&source.root);
        if !osu_media::pinned_directory(root) {
            unavailable.push(index);
            continue;
        }
        let name = match source.kind.as_str() {
            "stable" => "Replays",
            "lazer" => "exports",
            _ => continue,
        };
        let path = root.join(name);
        if let Err(e) = path.symlink_metadata() {
            if e.kind() != std::io::ErrorKind::NotFound {
                unavailable.push(index);
            }
            continue;
        }
        if osu_media::pinned_directory(&path)
            && let Ok(changed) = path.metadata().and_then(|meta| meta.modified())
        {
            folders.push(Folder {
                root: root.to_path_buf(),
                name,
                source: source.kind.clone(),
                changed,
            });
        } else {
            unavailable.push(index);
        }
    }
    (folders, unavailable)
}

// Manager owns this iterator for one scan. Viewer keeps its separate bounded
// preview cache. Never seek by skipping entries in a newly opened directory.
pub(super) struct ExportCursor {
    folders: Vec<Folder>,
    index: usize,
    entries: Option<fs::ReadDir>,
}

pub(super) enum Entry {
    File(Box<Export>),
    Skipped,
    Failed,
    End,
}

impl ExportCursor {
    pub(super) fn start(sources: &[GameSource]) -> (Self, Vec<usize>) {
        let (folders, offline) = folders(sources);
        (
            Self {
                folders,
                index: 0,
                entries: None,
            },
            offline,
        )
    }

    pub(super) fn unchanged(&self, sources: &[GameSource]) -> bool {
        self.folders == folders(sources).0
    }

    // Charge one step even for unrelated names, I/O failures or empty folders.
    pub(super) fn step(&mut self, catalog: &rusqlite::Connection, remaining: &mut usize) -> Entry {
        let Some(folder) = self.folders.get(self.index) else {
            return Entry::End;
        };
        if self.entries.is_none() {
            let dir = folder.root.join(folder.name);
            if !osu_media::pinned_directory(&dir) {
                self.index += 1;
                return Entry::Failed;
            }
            let Ok(entries) = fs::read_dir(dir) else {
                self.index += 1;
                return Entry::Failed;
            };
            self.entries = Some(entries);
        }
        let Some(entry) = self.entries.as_mut().and_then(Iterator::next) else {
            self.entries = None;
            self.index += 1;
            return Entry::Skipped;
        };
        let Ok(entry) = entry else {
            return Entry::Failed;
        };
        let name = entry.file_name();
        if Path::new(&name)
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("osr"))
        {
            return Entry::Skipped;
        }
        let path = Path::new(folder.name).join(name);
        read_export(folder, path, Some(catalog), remaining)
            .map_or(Entry::Failed, |export| Entry::File(Box::new(export)))
    }
}

impl Profile {
    /// Schedule a rebuild of the loose export inventory on the next replay search.
    ///
    /// # Errors
    /// Returns an error if the inventory state is inaccessible.
    pub fn refresh_replay_search(&self) -> Result<(), Error> {
        let mut cache = self.replay_folders.lock().map_err(|_| Error::Busy)?;
        cache.refreshed = None;
        Ok(())
    }

    pub(super) fn replay_exports(&self, sources: &[GameSource]) -> Result<ExportSnapshot, Error> {
        let (folders, unavailable) = folders(sources);
        let mut cache = self.replay_folders.lock().map_err(|_| Error::Busy)?;
        if cache.folders != folders
            || cache.running.is_none()
                && !folders.is_empty()
                && cache
                    .refreshed
                    .is_none_or(|when| when.elapsed() >= FRESH_FOR)
        {
            if let Some(running) = cache.running.take() {
                running.store(true, Ordering::Relaxed);
            }
            if !cache
                .folders
                .iter()
                .map(|f| (&f.root, f.name, &f.source))
                .eq(folders.iter().map(|f| (&f.root, f.name, &f.source)))
            {
                cache.rows = Arc::default();
                cache.revision = cache.revision.wrapping_add(1).max(1);
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let worker_cancel = Arc::clone(&cancel);
            let state = Arc::downgrade(&self.replay_folders);
            let targets = folders.clone();
            // Resolve the same published catalog used by normal media reads.
            // Release its read transaction before opening individual exports.
            let catalog = if targets.is_empty() {
                None
            } else {
                self.catalog_reader()
                    .ok()
                    .filter(|db| db.execute_batch("COMMIT").is_ok())
            };
            cache.incomplete = false;
            if !targets.is_empty() {
                std::thread::Builder::new()
                    .name("osu-replay-exports".into())
                    .spawn(move || {
                        let (rows, incomplete) = collect(&targets, catalog.as_ref(), || {
                            worker_cancel.load(Ordering::Relaxed) || state.strong_count() == 0
                        });
                        let Some(state) = state.upgrade() else { return };
                        if let Ok(mut cache) = state.lock()
                            && cache
                                .running
                                .as_ref()
                                .is_some_and(|running| Arc::ptr_eq(running, &worker_cancel))
                        {
                            cache.rows = rows.into();
                            cache.revision = cache.revision.wrapping_add(1).max(1);
                            cache.incomplete = incomplete;
                            cache.refreshed = Some(Instant::now());
                            cache.running = None;
                        }
                    })?;
                cache.running = Some(cancel);
            }
            cache.folders = folders;
        }
        Ok(ExportSnapshot {
            rows: Arc::clone(&cache.rows),
            unavailable: !unavailable.is_empty() || cache.incomplete,
            indexing: cache.running.is_some(),
            revision: cache.revision,
        })
    }
}

fn collect(
    folders: &[Folder],
    catalog: Option<&rusqlite::Connection>,
    cancelled: impl Fn() -> bool,
) -> (Vec<Export>, bool) {
    let mut exports = Vec::new();
    let mut incomplete = false;
    let mut remaining = MAX_DIRECTORY_ENTRIES;
    let mut probe_bytes = DIRECTORY_PROBE_BYTES;
    for folder in folders {
        let Ok(entries) = fs::read_dir(folder.root.join(folder.name)) else {
            incomplete = true;
            continue;
        };
        for entry in entries {
            if cancelled() || probe_bytes == 0 {
                return (sorted(exports), true);
            }
            let Some(left) = remaining.checked_sub(1) else {
                return (sorted(exports), true);
            };
            remaining = left;
            let Ok(entry) = entry else {
                incomplete = true;
                continue;
            };
            let name = entry.file_name();
            let file = Path::new(&name);
            if file
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("osr"))
            {
                continue;
            }
            let relative = Path::new(folder.name).join(file);
            if let Some(export) = read_export(folder, relative, catalog, &mut probe_bytes) {
                exports.push(export);
            }
        }
    }
    (sorted(exports), incomplete)
}

fn sorted(mut exports: Vec<Export>) -> Vec<Export> {
    exports.sort_unstable_by(|a, b| {
        b.attempt
            .date
            .cmp(&a.attempt.date)
            .then_with(|| a.attempt.id.cmp(&b.attempt.id))
    });
    exports
}

// Read a small prefix for ordinary recordings, growing only when a long
// health graph makes the frame section start beyond it. Never decompress.
pub(super) fn inspect<T>(
    file: &Path,
    budget: &mut usize,
    project: impl FnOnce(Header<'_>, Stamp) -> Option<T>,
) -> Option<T> {
    let mut file = osu_media::open_file(file).ok()?;
    let stamp = Stamp::read(file.metadata().ok()?)?;
    let mut prefix = Vec::with_capacity(4096);
    let mut target = 4096;
    loop {
        let limit = (target - prefix.len()).min(*budget);
        let read = (&mut file)
            .take(u64::try_from(limit).ok()?)
            .read_to_end(&mut prefix)
            .ok()?;
        *budget -= read;
        let mut input = Input::new(&prefix, MAX_HEADER).ok()?;
        if let Ok(header) = input.header(None)
            && let Ok(length) = input.length()
        {
            let frames_start = prefix.len() - input.left();
            if length < 13 || u64::try_from(frames_start.checked_add(length)?).ok()? > stamp.length
            {
                return None;
            }
            return project(header, stamp);
        }
        if prefix.len() < target || target >= MAX_HEADER || prefix.len() as u64 >= stamp.length {
            return None;
        }
        target = (target * 4).min(MAX_HEADER);
    }
}

pub(super) fn iso_date(ticks: u64) -> Option<String> {
    let since_unix = i64::try_from(ticks).ok()? - 621_355_968_000_000_000;
    let seconds = since_unix.div_euclid(10_000_000);
    let nanos = u32::try_from(since_unix.rem_euclid(10_000_000)).ok()? * 100;
    DateTime::<Utc>::from_timestamp(seconds, nanos)
        .map(|d| d.to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

fn read_export(
    folder: &Folder,
    relative: PathBuf,
    catalog: Option<&rusqlite::Connection>,
    budget: &mut usize,
) -> Option<Export> {
    use rusqlite::OptionalExtension;

    let path = within(&folder.root, &relative)?;
    let (mut attempt, stamp, identity) = inspect(&path, budget, |header, stamp| {
        let hash = header.hash?;
        osu_source::revision_md5(hash)?;
        let filename = path.file_name()?.to_string_lossy().into_owned();
        let date = iso_date(header.ticks)?;
        let mut digest = Sha256::new();
        digest.update(stamp.length.to_le_bytes());
        digest.update(header.score.to_le_bytes());
        digest.update(header.mods.to_le_bytes());
        digest.update(header.combo.to_le_bytes());
        digest.update(header.version.to_le_bytes());
        digest.update([u8::from(header.mode)]);
        digest.update(header.ticks.to_le_bytes());
        digest.update(hash.as_bytes());
        digest.update(header.player.unwrap_or_default().as_bytes());
        let identity = digest.clone().finalize().into();
        digest.update(folder.source.as_bytes());
        digest.update(path.as_os_str().as_encoded_bytes());
        Some((
            ReplayAttempt {
                id: format!("export:{:x}", digest.finalize()),
                source: folder.source.clone(),
                filename: Some(filename.clone()),
                hash: hash.to_ascii_lowercase(),
                mode: header.mode.into(),
                player: header.player.unwrap_or_default().to_owned(),
                date,
                title: filename,
                title_reading: None,
                title_romanized: None,
                artist: String::new(),
                difficulty: String::new(),
                mapper: String::new(),
                // Newer headers omit custom speed settings. Only a matching
                // imported score can supply them without inflating the replay.
                rate: if header.version < 30_000_000 {
                    osu_replay::fixed_rate(header.mods, None).ok()?
                } else {
                    None
                },
                mods: header.mods,
                difficulty_adjust: None,
                mods_display: if header.version >= 30_000_000 {
                    "Unknown".into()
                } else {
                    super::legacy_mod_text(header.mods)
                },
                accuracy: (header.version < 30_000_000)
                    .then(|| header.hits.stable_accuracy(header.mode))
                    .flatten(),
                pp: None,
                stars: None,
                played: None,
                raw_score: header.score,
                combo: header.combo.into(),
                n300: header.hits.n300,
                n100: header.hits.n100,
                n50: header.hits.n50,
                n_geki: header.hits.n_geki,
                n_katu: header.hits.n_katu,
                misses: header.hits.misses,
            },
            stamp,
            identity,
        ))
    })?;
    if let Some(catalog) = catalog
        && let Ok(mut query) = catalog.prepare_cached(
            "SELECT json_extract(data,'$.title'), json_extract(data,'$.artist'),
                    json_extract(data,'$.difficulty'), json_extract(data,'$.mapper'),
                    json_extract(data,'$.title_romanized') FROM beatmap_files
             WHERE hash=?1 AND present=1 ORDER BY path LIMIT 1",
        )
        && let Ok(Some((title, artist, difficulty, mapper, supplied))) = query
            .query_row([&attempt.hash], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .optional()
    {
        attempt.title_reading = crate::readings::reading(&title);
        attempt.title_romanized = supplied.filter(|s| s.len() <= 512 && s != &title);
        attempt.title = title;
        attempt.artist = artist;
        attempt.difficulty = difficulty;
        attempt.mapper = mapper;
    }
    let search_text = super::search::fold(
        &[
            attempt.title.as_str(),
            attempt.title_romanized.as_deref().unwrap_or_default(),
            &attempt
                .title_reading
                .as_deref()
                .unwrap_or_default()
                .replace(char::is_whitespace, ""),
            attempt.artist.as_str(),
            attempt.difficulty.as_str(),
            attempt.mapper.as_str(),
            attempt.player.as_str(),
            attempt.date.as_str(),
            attempt.mods_display.as_str(),
            attempt.filename.as_deref().unwrap_or_default(),
        ]
        .join(" "),
    );
    Some(Export {
        attempt,
        search_text,
        identity,
        root: folder.root.clone(),
        relative,
        stamp,
    })
}
