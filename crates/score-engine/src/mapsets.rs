//! Read saved sets from explicit game grants or a pinned native picker selection.
//! Pass opaque IDs across IPC. Keep paths and bytes in the native worker.
//!
//! # Examples
//!
//!     use score_engine::mapsets::{self, Error};
//!     assert!(matches!(mapsets::folder(std::path::Path::new("unused"), || true),
//!         Err(Error::Cancelled)));

mod catalog;
mod stable;

use crate::{GameSource, Profile};
pub(crate) use catalog::forget;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

const MAX_ENTRIES: usize = 500_000;
const MAX_FILES: usize = 8192;
const MAX_DEPTH: usize = 12;
const MAX_MAP: usize = 8 << 20;
const MAX_MEDIA: usize = 16 << 20;
const MAX_COVER: usize = 3 << 20;

/// Path-free errors suitable for the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The worker has been cancelled.
    #[error("Mapset check cancelled.")]
    Cancelled,
    /// The selected grant is missing, unreadable or no longer valid.
    #[error("This installation is unavailable. Check your game folders and refresh.")]
    Installation,
    /// The local set is no longer present.
    #[error("This saved set is no longer available. Refresh and select it again.")]
    Missing,
    /// No saved difficulty was found in this location.
    #[error("No .osu files found. Choose a saved mapset folder.")]
    Empty,
    /// The selected folder or files changed during the read.
    #[error("This set changed while it was being read. Retry after saving finishes.")]
    Changed,
    /// Too much work for a single scan or request.
    #[error("The selected library, set or search exceeds the supported limits.")]
    Limit,
    /// The private Realm snapshot could not be read.
    #[error(transparent)]
    Lazer(osu_lazer::Error),
}

impl From<osu_lazer::Error> for Error {
    fn from(e: osu_lazer::Error) -> Self {
        match e {
            osu_lazer::Error::Cancelled => Self::Cancelled,
            other => Self::Lazer(other),
        }
    }
}

/// One native selection with no absolute paths.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Installation-scoped local ID, independent of saved file contents.
    pub id: String,
    /// Folder label or Realm artist and title.
    pub title: String,
    /// Client, stable or lazer.
    pub client: String,
    /// Shared grant ID, or "folder" for a manual selection.
    pub installation: String,
}

/// Bounded results from a single installation.
#[derive(Clone, Debug, Serialize)]
pub struct Page {
    /// Search results sorted by label and local identity.
    pub items: Vec<Summary>,
    /// Number of matches before pagination.
    pub total: usize,
    /// Card metadata keyed by the opaque ID, independent of selection identity.
    pub previews: HashMap<String, Preview>,
    #[serde(skip)]
    grant: GameSource,
}

/// Optional display data from a saved difficulty on this page.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// Saved song title, independent of the folder label.
    pub title: String,
    /// Original title when the saved preview uses a distinct Latin spelling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_original: Option<String>,
    /// Optional offline reading of the original title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_reading: Option<String>,
    /// Artist credited in this saved difficulty.
    pub artist: String,
    /// Saved Creator or Realm author. Empty when the attribution is unknown.
    pub mapper: String,
    /// An image is referenced. The file may still be missing or unsupported.
    pub has_artwork: bool,
    #[serde(skip)]
    background: Option<Background>,
}

#[derive(Clone, Debug)]
enum Background {
    Stable { directory: PathBuf, name: PathBuf },
    Lazer(String),
}

impl Page {
    /// Read one referenced background from this search after rechecking the grant.
    /// Missing, oversized, changed and unsafe files yield no image.
    ///
    /// # Errors
    /// Returns [Error::Installation] for a changed or expired grant, and
    /// [Error::Missing] for a selection outside this page.
    pub fn artwork(
        &self,
        profile: &Profile,
        installation: &str,
        id: &str,
    ) -> Result<Option<Vec<u8>>, Error> {
        let preview = self.previews.get(id).ok_or(Error::Missing)?;
        if self.grant.id() != installation || source(profile, installation)? != self.grant {
            return Err(Error::Installation);
        }
        let bytes = match &preview.background {
            Some(Background::Stable { directory, name }) => {
                if directory.parent() != Some(songs(&self.grant)?.as_path())
                    || key(installation, directory) != id
                {
                    return Err(Error::Missing);
                }
                confined_read(directory, name, MAX_COVER)
            }
            Some(Background::Lazer(hash)) => {
                let root = Path::new(&self.grant.root);
                osu_lazer::store_file(root, hash)
                    .and_then(|path| confined_read(root, &path, MAX_COVER))
                    .filter(|data| {
                        hash.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(data)))
                    })
            }
            None => None,
        };
        if source(profile, installation)? != self.grant {
            return Err(Error::Installation);
        }
        Ok(bytes)
    }
}

fn confined_read(root: &Path, file: &Path, limit: usize) -> Option<Vec<u8>> {
    if !osu_media::pinned_directory(root) {
        return None;
    }
    let path = osu_media::safe_file(root, file)?;
    let bytes = osu_media::read_file(&path, limit).ok()?;
    (osu_media::pinned_directory(root) && osu_media::safe_file(root, file)? == path)
        .then_some(bytes)
}

fn stable_preview(
    db: Option<&rusqlite::Connection>,
    directory: &Path,
    map: &Path,
    remaining: &mut usize,
) -> Option<Preview> {
    let preview = |song: &str,
                   supplied: Option<&str>,
                   artist: &str,
                   mapper: &str,
                   background: Option<PathBuf>| Preview {
        title: title(supplied.filter(|s| !s.trim().is_empty()).unwrap_or(song)),
        title_original: supplied
            .filter(|s| *s != song && !song.is_empty())
            .map(|_| title(song)),
        title_reading: crate::readings::reading(song),
        artist: title(artist),
        mapper: title(mapper),
        has_artwork: background.is_some(),
        background: background.map(|name| Background::Stable {
            directory: directory.to_owned(),
            name,
        }),
    };
    // A stable score or music scan may have parsed this exact revision.
    // Keep the same containment checks as a live read on a cache hit.
    if let Some(db) = db
        && osu_media::pinned_directory(directory)
        && let Some(file) = osu_media::safe_file(directory, map)
        && let Some(meta) = crate::catalog::preview(db, &file)
    {
        return Some(preview(
            &meta.title,
            meta.title_romanized.as_deref(),
            meta.artist_romanized.as_deref().unwrap_or(&meta.artist),
            &meta.mapper,
            meta.background.and_then(|name| {
                Path::new(&name)
                    .strip_prefix(directory)
                    .ok()
                    .map(Path::to_owned)
            }),
        ));
    }
    let data = confined_read(directory, map, (*remaining).min(MAX_MAP))?;
    *remaining -= data.len();
    let metadata = osu_media::parse(&data).ok()?;
    Some(preview(
        &metadata.title,
        metadata.title_romanized.as_deref(),
        metadata
            .artist_romanized
            .as_deref()
            .unwrap_or(&metadata.artist),
        &metadata.mapper,
        metadata.background,
    ))
}

/// A logical file from the selected set. Never open a path supplied by a map.
#[derive(Clone)]
pub struct Asset {
    /// Relative filename using forward slashes.
    pub name: String,
    /// Original length, zero when the physical file could not be opened.
    pub size: u64,
    /// Complete data when available within the read budget.
    pub bytes: Option<Arc<[u8]>>,
    /// SHA-256 content identity, or a missing lazer blob's expected digest.
    pub hash: Option<String>,
}

/// A single in-memory snapshot. Never serialize the bytes to a webview.
#[derive(Clone)]
pub struct Mapset {
    /// Selection identity.
    pub summary: Summary,
    /// Complete logical manifest including unavailable entries.
    pub files: Vec<Asset>,
    /// Incomplete inputs. Suppress checks requiring a complete set if nonempty.
    pub warnings: Vec<String>,
}

fn checkpoint(cancel: &mut impl FnMut() -> bool) -> Result<(), Error> {
    if cancel() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn source(profile: &Profile, installation: &str) -> Result<GameSource, Error> {
    profile
        .sources()
        .map_err(|_| Error::Installation)?
        .into_iter()
        .find(|s| s.id() == installation && s.available())
        .ok_or(Error::Installation)
}

fn songs(source: &GameSource) -> Result<PathBuf, Error> {
    let path = source
        .songs
        .as_ref()
        .map_or_else(|| Path::new(&source.root).join("Songs"), PathBuf::from);
    if !osu_media::pinned_directory(&path) {
        return Err(Error::Installation);
    }
    osu_media::directory(&path).ok_or(Error::Installation)
}

pub(crate) fn key(installation: &str, path: &Path) -> String {
    let hash = Sha256::new()
        .chain_update(installation)
        .chain_update([0])
        .chain_update(path.as_os_str().as_encoded_bytes())
        .finalize();
    format!("{hash:x}")
}

fn title(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_control())
        .take(240)
        .collect()
}

fn stable_folders<F: FnMut() -> bool>(
    root: &Path,
    cancel: &mut F,
    mut visit: impl FnMut(&fs::DirEntry, &str, &mut F) -> Result<bool, Error>,
) -> Result<(), Error> {
    for (i, entry) in fs::read_dir(root)
        .map_err(|_| Error::Installation)?
        .enumerate()
    {
        checkpoint(cancel)?;
        if i >= MAX_ENTRIES {
            return Err(Error::Limit);
        }
        let entry = entry.map_err(|_| Error::Installation)?;
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = entry.file_name();
        if let Some(label) = name.to_str()
            && visit(&entry, label, cancel)?
        {
            break;
        }
    }
    Ok(())
}

/// Search a single current grant by case-insensitive stable folder name or
/// lazer artist and title. No score import, online ID or network is needed.
/// Shared profiles reuse a local index while the source revision matches.
/// Use [load] with the returned ID for a fresh view of the selected files.
///
/// # Errors
/// Returns [Error] for revoked grants, overlong searches, unsupported databases,
/// excessive work or cancellation. Page sizes must be between 1 and 100.
pub fn search(
    profile: &Profile,
    installation: &str,
    query: &str,
    offset: usize,
    limit: usize,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Page, Error> {
    checkpoint(&mut cancelled)?;
    if query.len() > 512 || !(1..=100).contains(&limit) {
        return Err(Error::Limit);
    }
    let grant = source(profile, installation)?;
    let lookup = catalog::Lookup {
        installation,
        query: query.trim().to_lowercase(),
        offset: offset.min(MAX_ENTRIES),
        limit,
    };
    let mut db = catalog::open(profile);
    let mut items = Vec::with_capacity(limit);
    let mut previews = HashMap::with_capacity(limit);
    let mut push = |title, id: String, preview: Option<Preview>| {
        if let Some(preview) = preview {
            previews.insert(id.clone(), preview);
        }
        items.push(Summary {
            title,
            id,
            client: grant.kind.clone(),
            installation: installation.to_owned(),
        });
    };
    let total;
    if grant.kind == "stable" {
        let (matches, count) = lookup.stable(&grant, db.as_mut(), &mut cancelled)?;
        total = count;
        // Inspect at most one difficulty per returned set and defer all image
        // reads to the viewport.
        let mut remaining = 32 << 20;
        for (label, map) in matches {
            checkpoint(&mut cancelled)?;
            let directory = map.parent().ok_or(Error::Missing)?;
            push(
                label,
                key(installation, directory),
                stable_preview(db.as_ref(), directory, &map, &mut remaining),
            );
        }
    } else {
        let (rows, count) = lookup.lazer(&grant, db.as_mut(), &mut cancelled)?;
        total = count;
        for row in rows {
            let preview = Preview {
                title: title(&row.title),
                title_original: row.title_original.as_deref().map(title),
                title_reading: crate::readings::reading(
                    row.title_original.as_deref().unwrap_or(&row.title),
                ),
                artist: title(&row.artist),
                mapper: title(&row.mapper),
                has_artwork: row.background.is_some(),
                background: row.background.map(Background::Lazer),
            };
            push(
                title(&row.set.title),
                format!("{installation}.{}", row.set.id),
                Some(preview),
            );
        }
    }
    let granted = profile.sources().map_err(|_| Error::Installation)?;
    if !granted.contains(&grant) {
        // A revoke or Songs edit may have raced this refresh and its cleanup
        // in another host. Never return those rows, even if cleanup is busy.
        if let Some(db) = db.as_ref() {
            let _ = forget(db, installation);
        }
        return Err(Error::Installation);
    }
    if !grant.available() {
        return Err(Error::Installation);
    }
    checkpoint(&mut cancelled)?;
    Ok(Page {
        items,
        total,
        previews,
        grant,
    })
}

/// Resolve an opaque ID against a fresh view of the same installation.
///
/// # Errors
/// Returns [Error] for unavailable or removed sets and grants, unsupported or
/// changing sources, excessive work and cancellation.
pub fn load(
    profile: &Profile,
    installation: &str,
    id: &str,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Mapset, Error> {
    checkpoint(&mut cancelled)?;
    let grant = source(profile, installation)?;
    let mut result = if grant.kind == "stable" {
        let mut selected = None;
        stable_folders(&songs(&grant)?, &mut cancelled, |entry, _, _| {
            let path = entry.path();
            if key(installation, &path) == id {
                selected = Some(path);
                return Ok(true);
            }
            Ok(false)
        })?;
        folder(&selected.ok_or(Error::Missing)?, &mut cancelled)?
    } else {
        let guid = id
            .strip_prefix(installation)
            .and_then(|s| s.strip_prefix('.'))
            .filter(|s| s.len() == 36)
            .ok_or(Error::Missing)?;
        lazer(Path::new(&grant.root), guid, &mut cancelled)?
    };
    checkpoint(&mut cancelled)?;
    if source(profile, installation)? != grant {
        return Err(Error::Installation);
    }
    result.summary.id = id.to_owned();
    result.summary.installation = installation.to_owned();
    Ok(result)
}

struct Pending {
    name: String,
    hash: Option<String>,
    path: Option<PathBuf>,
}

fn priority(name: &str) -> u8 {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    match ext.to_ascii_lowercase().as_str() {
        "osu" => 0,
        "osb" => 1,
        "mp3" | "ogg" | "wav" | "flac" => 2,
        "png" | "jpeg" | "jpg" | "bmp" | "gif" => 3,
        "avi" | "mp4" | "webm" | "mkv" | "mov" | "flv" => 4,
        _ => 5,
    }
}

fn stamp(path: &Path) -> Result<(u64, SystemTime), Error> {
    let metadata = path.symlink_metadata().map_err(|_| Error::Changed)?;
    Ok((
        metadata.len(),
        metadata.modified().map_err(|_| Error::Changed)?,
    ))
}

fn warn(warnings: &mut Vec<String>, message: &str) {
    match warnings.len() {
        0..24 => warnings.push(message.to_owned()),
        24 => warnings.push("Additional files could not be checked.".into()),
        _ => (),
    }
}

/// Read a single, already pinned mapset folder from a native picker.
/// Call [osu_media::selected_directory] once when the user picks the path.
/// Retain that destination for rechecks. Never pass a path from the WebView.
///
/// # Errors
/// Returns [Error] when the directory is missing, redirected, empty, changed,
/// over the supported limits or the caller cancels the scan.
pub fn folder(path: &Path, cancelled: impl FnMut() -> bool) -> Result<Mapset, Error> {
    folder_impl(path, None, cancelled)
}

// A plan needs verified chart revisions and logical member sizes, not decoded media.
// Bound aggregate work across sets, in addition to per-mapset resource limits.
pub(crate) struct EstimateBudget {
    files: usize,
    charts: u64,
}
impl Default for EstimateBudget {
    fn default() -> Self {
        Self {
            files: 1_000_000,
            charts: 4u64 << 30,
        }
    }
}

pub(crate) fn estimate_folder(
    path: &Path,
    budget: &mut EstimateBudget,
    cancel: impl FnMut() -> bool,
) -> Result<Mapset, Error> {
    folder_impl(path, Some(budget), cancel)
}

fn folder_impl(
    path: &Path,
    estimate: Option<&mut EstimateBudget>,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Mapset, Error> {
    checkpoint(&mut cancelled)?;
    if !osu_media::pinned_directory(path) {
        return Err(Error::Missing);
    }
    let root = osu_media::directory(path).ok_or(Error::Missing)?;
    let summary = Summary {
        id: key("folder", &root),
        title: title(
            root.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Saved set"),
        ),
        client: "stable".into(),
        installation: "folder".into(),
    };
    let mut warnings = Vec::new();
    let mut pending = Vec::new();
    let mut stack = vec![(root.clone(), 0)];
    let mut directories = Vec::new();
    let mut count = 0;
    while let Some((dir, depth)) = stack.pop() {
        checkpoint(&mut cancelled)?;
        if !osu_media::pinned_directory(&dir) {
            return Err(Error::Changed);
        }
        directories.push((dir.clone(), stamp(&dir)?));
        let Ok(entries) = fs::read_dir(&dir) else {
            warn(&mut warnings, "A subfolder was unreadable.");
            continue;
        };
        for entry in entries {
            checkpoint(&mut cancelled)?;
            count += 1;
            if count > MAX_FILES * 2 || pending.len() >= MAX_FILES {
                return Err(Error::Limit);
            }
            let Ok(entry) = entry else {
                warn(&mut warnings, "A directory entry was unreadable.");
                continue;
            };
            let path = entry.path();
            let Some(name) = path.strip_prefix(&root).ok().and_then(Path::to_str) else {
                warn(&mut warnings, "A filename could not be read as Unicode.");
                continue;
            };
            if name.len() > 1024 || name.chars().any(char::is_control) {
                warn(&mut warnings, "A filename was invalid or too long.");
                continue;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if depth == MAX_DEPTH {
                    return Err(Error::Limit);
                }
                if osu_media::pinned_directory(&path) {
                    stack.push((path, depth + 1));
                } else {
                    warn(
                        &mut warnings,
                        "A linked or inaccessible subfolder was skipped.",
                    );
                }
                continue;
            }
            let name = name.replace('\\', "/");
            pending.push(Pending {
                name,
                hash: None,
                path: Some(path),
            });
        }
        // Selecting Songs or a parent must not combine several mapsets.
        if depth == 0 && !pending.iter().any(|item| priority(&item.name) == 0) {
            return Err(Error::Empty);
        }
    }
    let result = read_assets(&root, summary, pending, warnings, estimate, &mut cancelled)?;
    for (dir, before) in directories {
        checkpoint(&mut cancelled)?;
        if !osu_media::pinned_directory(&dir) || stamp(&dir)? != before {
            return Err(Error::Changed);
        }
    }
    Ok(result)
}

fn lazer(root: &Path, id: &str, cancel: &mut impl FnMut() -> bool) -> Result<Mapset, Error> {
    let root = osu_media::directory(root).ok_or(Error::Installation)?;
    let realm = root.join("client.realm");
    let before = stamp(&realm)?;
    let manifest = osu_lazer::manifest(&root, id, &mut *cancel)?.ok_or(Error::Missing)?;
    let result = lazer_assets(&root, manifest, None, cancel)?;
    if before != stamp(&realm)? {
        return Err(Error::Changed);
    }
    Ok(result)
}

pub(crate) fn lazer_assets(
    root: &Path,
    manifest: osu_lazer::Manifest,
    estimate: Option<&mut EstimateBudget>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Mapset, Error> {
    if !osu_media::pinned_directory(root) {
        return Err(Error::Installation);
    }
    let root = osu_media::directory(root).ok_or(Error::Installation)?;
    let summary = Summary {
        id: manifest.id,
        title: "Saved mapset".into(),
        client: "lazer".into(),
        installation: String::new(),
    };
    let mut warnings = Vec::new();
    let mut pending = Vec::new();
    let mut revisions = HashMap::new();
    for file in manifest.files {
        checkpoint(cancel)?;
        let name = file.name.replace('\\', "/");
        if name.len() > 1024 || osu_media::relative_asset(&name).is_none() {
            warn(&mut warnings, "An unsafe lazer filename was skipped.");
            continue;
        }
        if priority(&name) == 0
            && let Some(digest) = &file.hash
        {
            *revisions
                .entry(digest.to_ascii_lowercase())
                .or_insert(0usize) += 1;
        }
        pending.push(Pending {
            name,
            hash: file.hash,
            path: None,
        });
    }
    for difficulty in manifest.difficulties {
        let count = difficulty
            .hash
            .as_deref()
            .and_then(|h| revisions.get_mut(&h.to_ascii_lowercase()));
        if let Some(n) = count
            && *n > 0
        {
            *n -= 1;
        } else {
            warn(
                &mut warnings,
                "A saved lazer difficulty has no matching .osu file in the manifest.",
            );
        }
    }
    if revisions.values().any(|n| *n > 0) {
        warn(
            &mut warnings,
            "An .osu file has no matching saved lazer difficulty.",
        );
    }
    let mut result = read_assets(&root, summary, pending, warnings, estimate, cancel)?;

    if let Some(meta) = result
        .files
        .iter()
        .filter(|f| priority(&f.name) == 0)
        .find_map(|file| osu_media::parse(file.bytes.as_deref()?).ok())
    {
        result.summary.title = title(&format!("{} - {}", meta.artist, meta.title));
    }
    Ok(result)
}

fn read_assets(
    root: &Path,
    summary: Summary,
    mut pending: Vec<Pending>,
    mut warnings: Vec<String>,
    mut estimate: Option<&mut EstimateBudget>,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Mapset, Error> {
    if let Some(budget) = estimate.as_deref_mut() {
        budget.files = budget
            .files
            .checked_sub(pending.len())
            .ok_or(Error::Limit)?;
    }
    if pending.len() > MAX_FILES {
        return Err(Error::Limit);
    }
    pending.sort_by_cached_key(|item| (priority(&item.name), item.name.clone()));
    if pending.first().is_none_or(|item| priority(&item.name) != 0) {
        return Err(Error::Empty);
    }
    let mut names = HashSet::new();
    let mut cached: HashMap<String, Arc<[u8]>> = HashMap::new();
    let mut stamps = Vec::new();
    let mut files = Vec::with_capacity(pending.len());
    let mut budgets = [32 << 20, 16 << 20, 64 << 20];
    for item in pending {
        checkpoint(cancel)?;
        if !names.insert(item.name.to_lowercase()) {
            warn(
                &mut warnings,
                "Some filenames differ only by case or are duplicated. File references may be ambiguous.",
            );
        }
        let mut asset = Asset {
            name: item.name,
            size: 0,
            bytes: None,
            hash: item.hash,
        };
        let kind = priority(&asset.name);
        let candidate = item
            .path
            .or_else(|| osu_lazer::store_file(root, asset.hash.as_deref()?));
        let Some(path) = candidate.filter(|p| osu_media::safe_file(root, p).as_ref() == Some(p))
        else {
            warn(
                &mut warnings,
                &format!("{} is missing, linked or unreadable.", title(&asset.name)),
            );
            files.push(asset);
            continue;
        };
        let (size, time) = stamp(&path)?;
        asset.size = size;
        if let Some(budget) = estimate.as_deref_mut() {
            if kind != 0 {
                stamps.push((path, (size, time)));
                files.push(asset);
                continue;
            }
            budget.charts = budget.charts.checked_sub(size).ok_or(Error::Limit)?;
        }
        let budget = &mut budgets[usize::from(kind.min(2))];
        let max = if kind < 2 { MAX_MAP } else { MAX_MEDIA };
        if size > max.min(*budget) as u64 {
            if kind < 2 {
                warn(
                    &mut warnings,
                    &format!("{} exceeds the map data limit.", title(&asset.name)),
                );
            }
        } else if let Some(bytes) = asset.hash.as_ref().and_then(|hash| cached.get(hash)) {
            // Aliases share the allocation but each name may trigger decoding
            // in the verifier, so they still count towards the work limit.
            if bytes.len() as u64 != size {
                return Err(Error::Changed);
            }
            *budget -= bytes.len();
            asset.bytes = Some(Arc::clone(bytes));
        } else if let Ok((data, meta)) = osu_media::read_indexed_map(root, &path) {
            if size != meta.len() || meta.modified().ok() != Some(time) {
                return Err(Error::Changed);
            }
            *budget -= data.len();
            let digest = format!("{:x}", Sha256::digest(&data));
            if asset
                .hash
                .as_ref()
                .is_some_and(|h| !h.eq_ignore_ascii_case(&digest))
            {
                warn(
                    &mut warnings,
                    &format!("{} does not match its saved hash.", title(&asset.name)),
                );
            } else {
                let bytes: Arc<[u8]> = data.into();
                if let Some(hash) = &asset.hash {
                    cached.insert(hash.clone(), Arc::clone(&bytes));
                }
                asset.hash = Some(digest);
                asset.bytes = Some(bytes);
            }
        } else {
            warn(
                &mut warnings,
                &format!("{} could not be read.", title(&asset.name)),
            );
        }
        stamps.push((path, (size, time)));
        files.push(asset);
    }
    for (path, before) in stamps {
        checkpoint(cancel)?;
        if osu_media::safe_file(root, &path).as_ref() != Some(&path) || stamp(&path)? != before {
            return Err(Error::Changed);
        }
    }
    Ok(Mapset {
        summary,
        files,
        warnings,
    })
}
