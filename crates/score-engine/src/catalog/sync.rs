//! Offline comparison of two approved installations. No file names cross IPC.
//!
//! ```no_run
//! # fn example(profile: &score_engine::Profile, stable: &str, lazer: &str) -> Result<(), score_engine::Error> {
//! let inventory = profile.sync_inventory()?;
//! let plan = profile.compare_beatmaps(&inventory.token, stable, lazer, |_, _| true)?;
//! let _totals = plan.summary(1);
//! # Ok(()) }
//! ```
mod group;
mod report;
use super::{has_set_projection, identity};
use crate::{Error, GameSource, Profile, collections::sql, mapsets, sources};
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

#[derive(Serialize, PartialEq, Eq)]
struct Source {
    id: String,
    name: String,
    kind: String,
    status: &'static str,
}

/// Readiness of each selected folder, without filesystem paths.
#[derive(Serialize, PartialEq, Eq)]
pub struct Inventory {
    /// Empty until a shared publication covers the configured grants.
    pub token: String,
    sources: Vec<Source>,
}

fn roots(folder: &GameSource, signature: &mut Sha256) -> Option<HashSet<PathBuf>> {
    if !folder.available() {
        return None;
    }
    let path = Path::new(&folder.root);
    if folder.kind == "lazer" {
        let files = path.join("files");
        let revision = osu_lazer::revision(path).ok()?;
        signature.update(Sha256::digest(revision));
        return osu_media::pinned_directory(&files).then(|| HashSet::from([files]));
    }
    let mut result = HashSet::new();
    let songs = path.join("Songs");
    if songs.try_exists().ok()? || folder.songs.is_none() {
        if !osu_media::pinned_directory(&songs) {
            return None;
        }
        result.insert(osu_media::directory(&songs)?);
    }
    if let Some(custom) = &folder.songs {
        result.insert(osu_media::directory(Path::new(custom))?);
    }
    Some(result)
}

fn snapshot(db: &Connection, folders: &[GameSource]) -> Result<Inventory, Error> {
    let commit = sources::checked_value(db, "catalog_commit")?;
    let published = commit.is_some() && sources::list(db)? == folders && has_set_projection(db)?;
    let mut signature = Sha256::new();
    let mut counts = HashMap::new();
    let mut sources = Vec::new();
    let mut indexed = Vec::new();
    if let Some(commit) = commit {
        signature.update(commit);
    }
    for f in folders {
        let id = f.id();
        let count = counts.entry(&f.kind).or_insert(0);
        *count += 1;
        let name = format!("{} {}", f.kind, *count);
        signature.update(id.as_bytes());
        if let Some(custom) = &f.songs {
            signature.update(Sha256::digest(custom.as_bytes()));
        }
        let mut paths = HashSet::new();
        if published {
            let mut stmt = db
                .prepare_cached("SELECT root FROM catalog_roots WHERE installation=?1 LIMIT 3")
                .map_err(sql)?;
            for root in stmt
                .query_map([&id], |r| r.get::<_, String>(0))
                .map_err(sql)?
            {
                paths.insert(PathBuf::from(root.map_err(sql)?));
            }
        }
        for path in paths.iter().collect::<std::collections::BTreeSet<_>>() {
            signature.update(Sha256::digest(path.as_os_str().as_encoded_bytes()));
        }
        let status = match roots(f, &mut signature) {
            None => "unavailable",
            Some(_) if !published => "unindexed",
            Some(actual) if actual != paths => "partial",
            Some(_) => "ready",
        };
        indexed.push(paths);
        sources.push(Source {
            id,
            name,
            kind: f.kind.clone(),
            status,
        });
    }
    for (i, paths) in indexed.iter().enumerate() {
        if indexed.iter().enumerate().any(|(j, other)| {
            i != j
                && paths
                    .iter()
                    .any(|a| other.iter().any(|b| a.starts_with(b) || b.starts_with(a)))
        }) {
            sources[i].status = "overlap";
        }
    }
    Ok(Inventory {
        token: if published {
            format!("{:x}", signature.finalize())
        } else {
            String::new()
        },
        sources,
    })
}

impl Inventory {
    fn check(&self, token: &str, pair: &[String; 2]) -> Result<(), Error> {
        if token.is_empty() || self.token != token {
            return Err(Error::Unmanaged);
        }
        for (id, kind) in pair.iter().zip(["stable", "lazer"]) {
            if !self
                .sources
                .iter()
                .any(|s| &s.id == id && s.kind == kind && s.status == "ready")
            {
                return Err(Error::Unmanaged);
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
enum Target {
    Stable(PathBuf),
    Lazer(String),
}
struct Set {
    entry: report::Entry,
    target: Option<Target>,
    terms: String,
}
#[derive(Clone, Copy)]
enum Estimate {
    Pending,
    Failed,
    Known(usize, u64),
}

/// Immutable catalog rows shared by a comparison and its estimate retries.
pub struct Report {
    token: String,
    pair: [String; 2],
    time: u64,
    rows: Arc<Vec<Set>>,
    estimates: Vec<Estimate>,
    checked: bool,
}

impl Profile {
    /// Return registered aliases and catalog coverage without scanning beatmaps.
    /// # Errors
    /// Rejects inaccessible or inconsistent local storage.
    pub fn sync_inventory(&self) -> Result<Inventory, Error> {
        let folders = self.sources()?;
        snapshot(&self.read_published(false)?, &folders)
    }

    /// Validate the pair before serving a page or committing a new result.
    /// # Errors
    /// Rejects changes to grants, index generation or source availability.
    pub fn validate_sync(&self, report: &Report) -> Result<(), Error> {
        self.sync_inventory()?.check(&report.token, &report.pair)
    }

    /// Compare exact indexed revisions. No archives or media are opened.
    /// # Errors
    /// Rejects stale, ambiguous or incomplete coverage, cancellation and excessive work.
    pub fn compare_beatmaps(
        &self,
        token: &str,
        stable: &str,
        lazer: &str,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Report, Error> {
        let pair = [stable.to_owned(), lazer.to_owned()];
        let folders = self.sources()?;
        let db = self.read_published(false)?;
        snapshot(&db, &folders)?.check(token, &pair)?;
        let rows = group::read(&db, &pair, &mut progress)?;
        drop(db);
        let report = Report {
            token: token.into(),
            pair,
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            estimates: vec![Estimate::Pending; rows.len()],
            rows: Arc::new(rows),
            checked: false,
        };
        self.validate_sync(&report)?;
        Ok(report)
    }

    /// Estimate source payloads for all proposed additions, or only failed sets.
    /// # Errors
    /// Rejects revoked grants, stale results, cancellation or invalid retries.
    pub fn check_sync_files(
        &self,
        prior: &Report,
        retry: bool,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Report, Error> {
        let grants = self.audit_registry()?;
        self.validate_sync(prior)?;
        let sources = self.sources()?;
        let lazer = sources
            .iter()
            .find(|f| f.id() == prior.pair[1])
            .ok_or(Error::Unmanaged)?;
        let tasks: Vec<_> = prior
            .rows
            .iter()
            .enumerate()
            .filter(|(i, row)| {
                row.target.is_some() && (!retry || matches!(prior.estimates[*i], Estimate::Failed))
            })
            .collect();
        if tasks.is_empty() {
            return Err(Error::Unmanaged);
        }
        let total = tasks.len();
        let stable = sources
            .iter()
            .find(|f| f.id() == prior.pair[0])
            .ok_or(Error::Unmanaged)?;
        let allowed = roots(stable, &mut Sha256::new()).ok_or(Error::Unmanaged)?;
        let root = Path::new(&lazer.root);
        let wanted: HashSet<_> = tasks
            .iter()
            .filter_map(|(_, s)| match &s.target {
                Some(Target::Lazer(id)) => Some(id.as_str()),
                _ => None,
            })
            .collect();
        let mut manifests = if wanted.is_empty() {
            HashMap::new()
        } else {
            if !osu_media::pinned_directory(root) || self.audit_registry()? != grants {
                return Err(Error::Unmanaged);
            }
            osu_lazer::manifests(root, &wanted, || !progress(0, total))
                .map_err(|_| Error::Unmanaged)?
        };
        let mut estimates = prior.estimates.clone();
        let mut budget = mapsets::EstimateBudget::default();
        for (n, (i, set)) in tasks.into_iter().enumerate() {
            if !progress(n, total) {
                return Err(Error::Busy);
            }
            if self.audit_registry()? != grants {
                return Err(Error::Unmanaged);
            }
            let mut cancel = || !progress(n, total);
            let result = match set.target.as_ref().ok_or(Error::Unmanaged)? {
                Target::Stable(dir) => {
                    let parent = dir.parent().ok_or(Error::Unmanaged)?;
                    if !allowed.contains(parent)
                        || dir.file_name().is_none()
                        || dir
                            .components()
                            .any(|c| matches!(c, std::path::Component::ParentDir))
                        || !osu_media::pinned_directory(parent)
                    {
                        return Err(Error::Unmanaged);
                    }
                    mapsets::estimate_folder(dir, &mut budget, &mut cancel)
                }
                Target::Lazer(id) => manifests
                    .remove(id)
                    .ok_or(mapsets::Error::Missing)
                    .and_then(|manifest| {
                        mapsets::lazer_assets(root, manifest, Some(&mut budget), &mut cancel)
                    }),
            };
            estimates[i] = result
                .ok()
                .and_then(|data| estimate(set, data))
                .unwrap_or(Estimate::Failed);
        }
        if !progress(total, total) {
            return Err(Error::Busy);
        }
        self.validate_sync(prior)?;
        Ok(Report {
            token: prior.token.clone(),
            pair: prior.pair.clone(),
            time: prior.time,
            rows: prior.rows.clone(),
            estimates,
            checked: true,
        })
    }
}

fn estimate(set: &Set, data: mapsets::Mapset) -> Option<Estimate> {
    if !data.warnings.is_empty() {
        return None;
    }
    let mut expected: HashSet<_> = set
        .entry
        .difficulties
        .iter()
        .filter_map(|d| {
            d.stable
                .as_ref()
                .or(d.lazer.as_ref())
                .map(|s| s.revision.as_str())
        })
        .collect();
    let names: HashSet<_> = data.files.iter().map(|a| a.name.to_lowercase()).collect();
    let mut bytes = 0u64;
    for asset in &data.files {
        if asset.name.to_ascii_lowercase().ends_with(".osu") {
            let content = asset.bytes.as_deref()?;
            let meta = osu_media::parse(content).ok()?;
            let audio = meta.audio?;
            if !names.contains(&audio.to_str()?.replace('\\', "/").to_lowercase()) {
                return None;
            }
            let hash = meta.hash;
            if !expected.remove(hash.as_str()) {
                return None;
            }
        }
        bytes = bytes.checked_add(asset.size)?;
    }
    (expected.is_empty() && bytes <= 9_007_199_254_740_991)
        .then_some(Estimate::Known(data.files.len(), bytes))
}
