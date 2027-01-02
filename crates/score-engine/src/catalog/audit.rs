//! Read-only evidence for individual occurrences in one committed map catalog.
mod audio;
mod report;
use crate::{Error, GameSource, Profile, collections::sql, maps, sources};
pub use report::{Page, Query, Summary};
use rusqlite::Connection;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// Check scope from the current registry. Empty token means refresh is required.
#[derive(Serialize, PartialEq, Eq)]
pub struct Inventory {
    /// Publication and folder generation, never an authority to open paths.
    pub token: String,
    /// Stable aliases within this snapshot.
    pub sources: Vec<String>,
}

fn inventory(db: &Connection, folders: &[GameSource]) -> Result<Inventory, Error> {
    let mut counts = HashMap::new();
    let sources = folders
        .iter()
        .map(|f| {
            let count = counts.entry(f.kind.as_str()).or_insert(0);
            *count += 1;
            format!("{} {count}", f.kind)
        })
        .collect();
    let token = sources::checked_value(db, "catalog_commit")?
        .map(|v| format!("{:x}", md5::compute(v)))
        .unwrap_or_default();
    Ok(Inventory { token, sources })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |v| u64::try_from(v.as_millis()).unwrap_or_default())
}
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Missing,
    Audio,
    Changed,
    Unchecked,
    Readable,
}

#[derive(Clone)]
struct Entry {
    source: usize,
    root: Arc<PathBuf>,
    path: PathBuf,
    audio: Option<PathBuf>,
    asset: usize,
    revision: String,
    title: String,
    title_romanized: Option<String>,
    artist: String,
    difficulty: String,
}
#[derive(Clone)]
struct Observation {
    status: Status,
    audio: audio::Check,
    reason: &'static str,
    checked: u64,
    digest: Option<[u8; 32]>,
}
impl Observation {
    fn unchecked(&self) -> bool {
        self.status == Status::Unchecked || self.audio == audio::Check::Unchecked
    }
}
fn observation(status: Status, reason: &'static str) -> Observation {
    Observation {
        status,
        audio: audio::Check::Clear,
        reason,
        checked: now(),
        digest: None,
    }
}
fn probe(item: &Entry, folder: &GameSource, available: bool, remaining: &mut u64) -> Observation {
    let root = item.root.as_path();
    let path = &item.path;
    let unknown = || {
        observation(
            Status::Unchecked,
            "The folder or file could not be accessed safely.",
        )
    };
    if !available || !osu_media::pinned_directory(root) {
        return unknown();
    }
    let sha = if folder.kind == "lazer" {
        let Some(key) = path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            return unknown();
        };
        if !path.ends_with(Path::new(&key[..1]).join(&key[..2]).join(key)) {
            return unknown();
        }
        key
    } else {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("osu"))
        {
            return unknown();
        }
        ""
    };
    let read = osu_media::read_indexed_map(root, path);
    // A racing replacement can invalidate a read after all bytes were consumed.
    // Charge a full attempt on error, including inconclusive access.
    let charge = read
        .as_ref()
        .map_or(osu_media::MAX_MAP_BYTES, |(bytes, _)| bytes.len());
    *remaining = remaining.saturating_sub(charge as u64);
    match read {
        Ok((bytes, _)) => {
            let digest = Sha256::digest(&bytes);
            if !crate::lazer::matches_map(&bytes, "", &item.revision)
                || (!sha.is_empty() && !sha.eq_ignore_ascii_case(&format!("{digest:x}")))
            {
                return observation(
                    Status::Changed,
                    "File contents differ from the indexed revision.",
                );
            }
            Observation {
                digest: Some(digest.into()),
                ..observation(Status::Readable, "The indexed revision was readable here.")
            }
        }
        Err(_) if folder.available() && osu_media::missing_indexed_file(root, path) => observation(
            Status::Missing,
            "The indexed file was absent from its accessible folder.",
        ),
        Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => {
            observation(Status::Unchecked, "The file exceeds the safe read limit.")
        }
        Err(_) => unknown(),
    }
}

fn display(value: &str) -> String {
    if value.contains(['/', '\\']) {
        return "Hidden metadata".into();
    }
    let text: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(240)
        .collect();
    if text.trim().is_empty() {
        "Unknown".into()
    } else {
        text
    }
}

// Materialize bounded metadata, then release the SQLite snapshot before filesystem work.
fn entries(
    db: &Connection,
    folders: &[GameSource],
    scope: Option<usize>,
    progress: &mut impl FnMut(usize, usize) -> bool,
) -> Result<(Vec<Entry>, HashSet<usize>), Error> {
    let mut roots = HashMap::new();
    let mut covered = HashSet::new();
    let mut overlap = HashSet::new();
    for (idx, f) in folders
        .iter()
        .enumerate()
        .filter(|(i, _)| scope.is_none_or(|n| n == *i))
    {
        let mut q = db
            .prepare_cached("SELECT root FROM catalog_roots WHERE installation=?1")
            .map_err(sql)?;
        let mut rows = q.query([f.id()]).map_err(sql)?;
        while let Some(row) = rows.next().map_err(sql)? {
            let root = PathBuf::from(row.get::<_, String>(0).map_err(sql)?);
            covered.insert(idx);
            let first = roots.entry(root.clone()).or_insert((idx, Arc::new(root))).0;
            if first != idx {
                overlap.extend([first, idx]);
            }
        }
    }
    let mut items = Vec::new();
    let mut budget = 256_usize * 1024 * 1024;
    let mut q = db
        .prepare("SELECT root,data,path,hash FROM beatmap_files WHERE present=1 ORDER BY path")
        .map_err(sql)?;
    let mut rows = q.query([]).map_err(sql)?;
    while let Some(row) = rows.next().map_err(sql)? {
        if items.len().is_multiple_of(256) && !progress(0, 0) {
            return Err(Error::Busy);
        }
        let root: String = row.get(0).map_err(sql)?;
        let Some((source, root)) = roots.get(Path::new(&root)) else {
            continue;
        };
        let bytes = row
            .get_ref(1)
            .map_err(sql)?
            .as_bytes()
            .map_err(|_| Error::Unmanaged)?;
        budget = budget
            .checked_sub(bytes.len() + 280)
            .ok_or(Error::Unmanaged)?;
        if items.len() >= maps::MAX_MAPS || bytes.len() > 512 * 1024 {
            return Err(Error::Unmanaged);
        }
        let map = super::decode(bytes)?;
        if map.path != row.get::<_, String>(2).map_err(sql)?
            || map.hash != row.get::<_, String>(3).map_err(sql)?
            || osu_source::revision_md5(&map.hash).is_none()
        {
            return Err(Error::Unmanaged);
        }
        items.push(Entry {
            source: *source,
            root: root.clone(),
            audio: map.audio.as_deref().and_then(|path| {
                audio::reference(
                    root,
                    Path::new(&map.path),
                    Path::new(path),
                    folders[*source].kind == "lazer",
                )
            }),
            asset: items.len(),
            path: PathBuf::from(map.path),
            revision: map.hash,
            title: display(&map.title),
            title_romanized: map.title_romanized.filter(|name| {
                name != &map.title
                    && name.len() <= 512
                    && !name.trim().is_empty()
                    && !name.contains(['/', '\\'])
                    && !map.title.contains(['/', '\\'])
                    && !name.chars().any(char::is_control)
            }),
            artist: display(&map.artist),
            difficulty: display(&map.difficulty),
        });
    }
    // Keep only compact group IDs on the report. Different installations
    // and mapset folders may use the same filename.
    let mut assets = HashMap::new();
    for (idx, item) in items.iter_mut().enumerate() {
        if idx.is_multiple_of(256) && !progress(0, 0) {
            return Err(Error::Busy);
        }
        if let Some(path) = &item.audio {
            // Fold only for grouping on Windows. Always probe each distinct
            // spelling independently so an alias cannot hide blocked access.
            #[cfg(windows)]
            let path = path.to_string_lossy().to_lowercase();
            item.asset = *assets.entry((item.source, path)).or_insert(idx);
        }
    }
    covered.retain(|i| !overlap.contains(i));
    Ok((items, covered))
}

fn active_roots(f: &GameSource) -> Vec<PathBuf> {
    if !f.available() {
        return vec![];
    }
    let base = Path::new(&f.root);
    if f.kind == "lazer" {
        if osu_lazer::revision(base).is_err() {
            return vec![];
        }
        return vec![base.join("files")];
    }
    let mut roots = vec![base.join("Songs")];
    if let Some(extra) = &f.songs {
        roots.push(PathBuf::from(extra))
    }
    roots
}

/// Native, session-only observations. File references never cross IPC.
pub struct Report {
    inventory: Inventory,
    folders: Vec<GameSource>,
    scope: String,
    time: u64,
    items: Arc<Vec<Entry>>,
    observations: Vec<Observation>,
    covered: HashSet<usize>,
    unavailable: Vec<String>,
    findings: Vec<report::Row>,
}

impl Profile {
    /// Read source aliases and freshness without indexing or importing scores.
    /// # Errors
    /// Reports registry or catalog failures.
    pub fn audit_inventory(&self) -> Result<Inventory, Error> {
        self.check_folders()?;
        let db = self.read_published(false)?;
        inventory(&db, &sources::list(&db)?)
    }
    /// Verify that a report can still be used after navigation or publication.
    /// # Errors
    /// Reports revoked or expired evidence.
    pub fn validate_audit(&self, r: &Report) -> Result<(), Error> {
        if self.sources()? != r.folders || self.audit_inventory()? != r.inventory {
            return Err(Error::Unmanaged);
        }
        Ok(())
    }
    /// Check a named source or all approved locations. A retry carries the original
    /// report and an occurrence ID, audio group ID or the reserved target "unchecked".
    /// # Errors
    /// Returns an error on stale authorization, cancellation or inventory limits.
    pub fn audit_beatmaps(
        &self,
        token: &str,
        scope: &str,
        retry: Option<(&Report, &str)>,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Report, Error> {
        let folders = self.sources()?;
        let db = self.read_published(false)?;
        let inv = inventory(&db, &folders)?;
        if token.is_empty() || token != inv.token || sources::list(&db)? != folders {
            return Err(Error::Unmanaged);
        }
        let index = if scope.is_empty() {
            None
        } else {
            Some(
                inv.sources
                    .iter()
                    .position(|s| s == scope)
                    .ok_or(Error::Unmanaged)?,
            )
        };
        let (items, covered, mut observations, target) = if let Some((prior, target)) = retry {
            if prior.inventory != inv || prior.folders != folders || prior.scope != scope {
                return Err(Error::Unmanaged);
            }
            (
                prior.items.clone(),
                prior.covered.clone(),
                prior.observations.clone(),
                target,
            )
        } else {
            let (items, covered) = entries(&db, &folders, index, &mut progress)?;
            let obs = vec![observation(Status::Unchecked, "Pending check."); items.len()];
            (Arc::new(items), covered, obs, "")
        };
        drop(db);
        let registry = self.audit_registry()?;
        if self.sources()? != folders {
            return Err(Error::Unmanaged);
        }
        let mut unavailable = Vec::new();
        let roots: Vec<_> = folders
            .iter()
            .enumerate()
            .map(|(i, f)| {
                if index.is_some_and(|n| n != i) {
                    return Ok(vec![]);
                }
                if self.audit_registry()? != registry {
                    return Err(Error::Unmanaged);
                }
                let roots = active_roots(f);
                if !covered.contains(&i) || !roots.iter().any(|r| osu_media::pinned_directory(r)) {
                    unavailable.push(inv.sources[i].clone());
                }
                Ok(roots)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let audio_target = target
            .strip_prefix("audio-unchecked-")
            .or_else(|| target.strip_prefix("audio-"));
        let single = match audio_target.unwrap_or(target) {
            "" | "unchecked" => None,
            value => Some(
                value
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n < items.len())
                    .ok_or(Error::Unmanaged)?,
            ),
        };
        if audio_target.is_some() && !single.is_some_and(|idx| items[idx].asset == idx) {
            return Err(Error::Unmanaged);
        }
        let tasks: Vec<_> = observations
            .iter()
            .enumerate()
            .filter(|(i, o)| {
                single.is_none_or(|n| {
                    if audio_target.is_some() {
                        items[*i].asset == n
                    } else {
                        n == *i
                    }
                }) && (target != "unchecked" || o.unchecked())
            })
            .map(|(i, _)| i)
            .collect();
        if let Some((prior, _)) = retry
            && single.is_some()
        {
            for source in &prior.unavailable {
                if !unavailable.contains(source) {
                    unavailable.push(source.clone())
                }
            }
        }
        // Each run receives a fresh budget. At most one bounded file is held at a time.
        let mut remaining = 32_u64 * 1024 * 1024 * 1024;
        let mut audio_checks = HashMap::new();
        for (done, &i) in tasks.iter().enumerate() {
            if !progress(done, tasks.len()) {
                return Err(Error::Busy);
            }
            if remaining < osu_media::MAX_MAP_BYTES as u64 {
                observations[i] = observation(
                    Status::Unchecked,
                    "Check budget reached. Retry unchecked files.",
                );
                continue;
            }
            if self.audit_registry()? != registry {
                return Err(Error::Unmanaged);
            }
            let item = &items[i];
            let allowed = roots[item.source].iter().any(|r| {
                osu_media::pinned_directory(r) && osu_media::matches_directory(r, &item.root)
            });
            let folder = &folders[item.source];
            let mut observed = probe(item, folder, allowed, &mut remaining);
            if observed.status == Status::Readable {
                if self.audit_registry()? != registry {
                    return Err(Error::Unmanaged);
                }
                observed.audio = *audio_checks
                    .entry((item.source, &item.audio))
                    .or_insert_with(|| audio::check(item, folder));
            }
            observations[i] = observed;
        }
        if !progress(tasks.len(), tasks.len()) {
            return Err(Error::Busy);
        }
        let mut result = Report {
            inventory: inv,
            scope: scope.into(),
            items,
            covered,
            folders,
            observations,
            time: now(),
            unavailable,
            findings: vec![],
        };
        result.group();
        self.validate_audit(&result)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{error::Error as StdError, fs};

    #[test]
    fn stable_audio_stays_inside_the_map_folder() -> Result<(), Box<dyn StdError>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let set = root.join("set");
        let map = set.join("map.osu");
        for path in [
            root.join("outside.ogg"),
            set.join("../outside.ogg"),
            set.join("NUL.mp3"),
            set.join("file:stream"),
            set.join("*.ogg"),
            PathBuf::from("relative.mp3"),
        ] {
            assert!(audio::reference(&root, &map, &path, false).is_none());
        }
        Ok(())
    }

    #[test]
    fn lazer_store_requires_verified_digest_and_confined_leaf() -> Result<(), Box<dyn StdError>> {
        let temp = tempfile::tempdir()?;
        let base = temp.path().canonicalize()?;
        let bytes = b"osu file format v14\n[Metadata]\nTitle:Test";
        let digest = format!("{:x}", Sha256::digest(bytes));
        let root = base.join("files");
        let parent = root.join(&digest[..1]).join(&digest[..2]);
        fs::create_dir_all(&parent)?;
        let path = parent.join(&digest);
        fs::write(&path, bytes)?;
        let folder = GameSource {
            kind: "lazer".into(),
            root: base.to_str().ok_or("root")?.into(),
            songs: None,
        };
        let mut entry = Entry {
            source: 0,
            root: Arc::new(root),
            path: path.clone(),
            audio: None,
            asset: 0,
            revision: format!("{:x}", md5::compute(bytes)),
            title: String::new(),
            title_romanized: None,
            artist: String::new(),
            difficulty: String::new(),
        };
        let mut budget = 2 * osu_media::MAX_MAP_BYTES as u64;
        assert!(probe(&entry, &folder, true, &mut budget).status == Status::Readable);
        assert!(probe(&entry, &folder, false, &mut budget).status == Status::Unchecked);
        let object = "a".repeat(64);
        let audio_path = entry.root.join("a").join("aa").join(&object);
        entry.audio = audio::reference(&entry.root, &path, &audio_path, true);
        assert!(entry.audio.is_some());
        assert!(audio::reference(&entry.root, &path, &entry.root.join(&object), true).is_none());
        assert!(audio::check(&entry, &folder) == audio::Check::Unchecked);
        fs::create_dir_all(audio_path.parent().ok_or("shard")?)?;
        assert!(audio::check(&entry, &folder) == audio::Check::Missing);
        fs::write(&audio_path, b"presence only")?;
        assert!(audio::check(&entry, &folder) == audio::Check::Clear);
        fs::write(&path, b"edited")?;
        assert!(probe(&entry, &folder, true, &mut budget).status == Status::Changed);
        let before_missing = budget;
        fs::remove_file(&path)?;
        assert!(probe(&entry, &folder, true, &mut budget).status == Status::Missing);
        assert_eq!(budget, before_missing - osu_media::MAX_MAP_BYTES as u64);
        fs::write(base.join("client.realm"), b"unsupported")?;
        assert!(active_roots(&folder).is_empty());
        Ok(())
    }
}
