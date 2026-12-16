//! Read saved sets from explicit game grants or a pinned native picker selection.
//! Pass opaque IDs across IPC. Keep paths and bytes in the native worker.
//!
//! # Examples
//!
//!     use score_engine::mapsets::{self, Error};
//!     assert!(matches!(mapsets::folder(std::path::Path::new("unused"), || true),
//!         Err(Error::Cancelled)));

use crate::{GameSource, Profile};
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
    /// Search results sorted by label and local ID.
    pub items: Vec<Summary>,
    /// Number of matches before pagination.
    pub total: usize,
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

fn key(installation: &str, path: &Path) -> String {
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
    source: &GameSource,
    cancel: &mut F,
    mut visit: impl FnMut(PathBuf, &str, &mut F) -> Result<bool, Error>,
) -> Result<(), Error> {
    let root = songs(source)?;
    for (i, entry) in fs::read_dir(&root)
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
            && visit(entry.path(), label, cancel)?
        {
            break;
        }
    }
    Ok(())
}

/// Search a single current grant by case-insensitive stable folder name or
/// lazer artist and title. No score import, online ID or network is needed.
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
    let query = query.trim().to_lowercase();
    let mut matches = Vec::new();
    let mut budget = 64_usize << 20;
    let mut push = |label: &str, id: String| -> Result<(), Error> {
        let label = title(label);
        budget = budget
            .checked_sub(label.len() + id.len() + 64)
            .ok_or(Error::Limit)?;
        matches.push((label, id));
        Ok(())
    };
    if grant.kind == "stable" {
        let mut entries = 0;
        stable_folders(&grant, &mut cancelled, |path, label, cancel| {
            if !label.to_lowercase().contains(&query) || !osu_media::pinned_directory(&path) {
                return Ok(false);
            }
            let Ok(contents) = fs::read_dir(&path) else {
                return Ok(false);
            };
            for item in contents {
                checkpoint(cancel)?;
                entries += 1;
                if entries > 2_000_000 {
                    return Err(Error::Limit);
                }
                if let Ok(file) = item
                    && file
                        .path()
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("osu"))
                    && file.file_type().is_ok_and(|t| t.is_file())
                {
                    push(label, key(installation, &path))?;
                    break;
                }
            }
            Ok(false)
        })?;
    } else {
        for row in osu_lazer::mapsets(Path::new(&grant.root), &mut cancelled)? {
            checkpoint(&mut cancelled)?;
            if row.title.to_lowercase().contains(&query) {
                push(&row.title, format!("{installation}.{}", row.id))?;
            }
        }
    }
    let total = matches.len();
    matches.sort_unstable();
    checkpoint(&mut cancelled)?;
    if source(profile, installation)? != grant {
        return Err(Error::Installation);
    }
    let items = matches
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(title, id)| Summary {
            title,
            id,
            client: grant.kind.clone(),
            installation: installation.to_owned(),
        })
        .collect();
    Ok(Page { items, total })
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
        stable_folders(&grant, &mut cancelled, |path, _, _| {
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
pub fn folder(path: &Path, mut cancelled: impl FnMut() -> bool) -> Result<Mapset, Error> {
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
    let result = read_assets(&root, summary, pending, warnings, &mut cancelled)?;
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
    let mut result = read_assets(&root, summary, pending, warnings, cancel)?;
    if before != stamp(&realm)? {
        return Err(Error::Changed);
    }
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
    cancel: &mut impl FnMut() -> bool,
) -> Result<Mapset, Error> {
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
