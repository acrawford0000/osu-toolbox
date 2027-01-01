//! User-selected exports. A staged archive never registers a Songs folder or replaces a score job.
use super::{Bundle, Controller, mirrors, queue};
use crate::{FolderRegistry, Profile, ReplayDestination, catalog};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    sync::{Mutex, atomic::Ordering},
};

const FOLDER: &str = "Select a writable folder outside all game installations.";
const STORAGE: &str = "Could not save the package. Check free space and folder permissions.";
const STOPPED: &str = "Stopped before saving. Retry to continue.";
const LIMIT: &str = "Package limit reached. Retry remaining maps in a new batch.";
const UNAVAILABLE: &str = "No exact difficulty with audio was available from the selected mirrors.";

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Phase {
    Waiting,
    LookingUp,
    Queued,
    Downloading,
    Verifying,
    Saved,
    Installed,
    Failed,
    Stopped,
}

/// Per-difficulty progress. No paths, raw service errors or credentials leave the worker.
#[derive(Clone, Debug, Serialize)]
pub struct DownloadEntry {
    hash: String,
    set: Option<u32>,
    phase: Phase,
    detail: String,
}

impl DownloadEntry {
    fn set(&mut self, phase: Phase, detail: &str) {
        self.phase = phase;
        self.detail = detail.into();
    }
}

/// One short-lived, cancellable collection request. Independent of score history recovery.
pub struct CollectionDownload {
    hashes: Vec<String>,
    rows: Mutex<Vec<DownloadEntry>>,
    ctl: Controller,
}

impl CollectionDownload {
    /// Retain the first occurrence of each exact revision.
    ///
    /// # Errors
    /// Rejects empty requests, more than 32 entries or invalid MD5 text.
    pub fn new(hashes: &[String]) -> Result<Self, &'static str> {
        if !(1..=32).contains(&hashes.len()) {
            return Err("Choose up to 32 missing difficulties at a time.");
        }
        let mut unique = Vec::with_capacity(hashes.len());
        for hash in hashes {
            let hash = catalog::query::revision(hash).map_err(|_| "Invalid difficulty MD5.")?;
            if !unique.contains(&hash) {
                unique.push(hash);
            }
        }
        let rows = unique
            .iter()
            .map(|hash| DownloadEntry {
                hash: hash.clone(),
                set: None,
                phase: Phase::Waiting,
                detail: String::new(),
            })
            .collect();
        Ok(Self {
            hashes: unique,
            rows: Mutex::new(rows),
            ctl: Controller::default(),
        })
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<DownloadEntry>> {
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Inspect a bounded, path-free snapshot without waiting on the network.
    pub fn progress(&self) -> Vec<DownloadEntry> {
        self.entries().clone()
    }

    /// Stop pending lookups and transfers. Already saved packages stay in place.
    pub fn cancel(&self) {
        self.ctl.pause();
    }

    fn stopped(&self) -> bool {
        self.ctl.pause.load(Ordering::Acquire)
    }

    fn update(&self, indices: &[usize], phase: Phase, detail: &str) {
        let mut rows = self.entries();
        for &i in indices {
            rows[i].set(phase, detail);
        }
    }

    fn run(
        &self,
        registry: &FolderRegistry,
        dest: &ReplayDestination,
        providers: Vec<osu_downloader::Mirror>,
        installed: &HashSet<String>,
        mut resolve: impl FnMut(&str) -> Result<Option<u32>, String>,
    ) -> Result<Vec<DownloadEntry>, &'static str> {
        if providers.is_empty() {
            return Err(mirrors::NONE);
        }
        let routes =
            queue::routes(providers).map_err(|_| "Could not start the mapset downloader.")?;
        let mut groups = BTreeMap::<u32, Vec<usize>>::new();
        for (i, hash) in self.hashes.iter().enumerate() {
            if self.stopped() {
                break;
            }
            if installed.contains(hash) {
                self.entries()[i].set(Phase::Installed, "Found in the catalog. Refresh & recheck.");
                continue;
            }
            self.entries()[i].set(Phase::LookingUp, "");
            let result = resolve(hash);
            if self.stopped() {
                break;
            }
            match result {
                Ok(Some(id)) if id > 0 => {
                    let mut rows = self.entries();
                    rows[i].set = Some(id);
                    rows[i].set(Phase::Queued, "");
                    groups.entry(id).or_default().push(i);
                }
                Ok(_) => {
                    self.entries()[i].set(Phase::Failed, "No online mapset matched this exact MD5.")
                }
                Err(reason) => self.entries()[i].set(Phase::Failed, &reason),
            }
        }

        let mut remaining = 1_u64 << 30;
        for (set, mut pending) in groups {
            if self.stopped() {
                break;
            }
            let mut failure = "Download failed. Check the connection and mirror settings.";
            for route in routes.iter() {
                if self.stopped() || pending.is_empty() {
                    break;
                }
                if remaining == 0 {
                    failure = LIMIT;
                    break;
                }
                self.update(&pending, Phase::Downloading, "");
                let Ok(scratch) = tempfile::tempdir() else {
                    failure = STORAGE;
                    break;
                };
                let Ok(path) =
                    queue::one_set_on(set, scratch.path(), std::slice::from_ref(route), &self.ctl)
                else {
                    continue;
                };
                if self.stopped() {
                    break;
                }
                self.update(&pending, Phase::Verifying, "");
                let wanted: Vec<_> = pending.iter().map(|&i| self.hashes[i].as_str()).collect();
                failure = UNAVAILABLE;
                let Ok((bundle, matched)) =
                    Bundle::matching(&path, set, &wanted, || self.stopped())
                else {
                    continue;
                };
                let Some(&first) = pending.iter().find(|&&i| matched.contains(&self.hashes[i]))
                else {
                    continue;
                };
                let name = format!("mapset-{set}-{}.osz", self.hashes[first]);
                if let Err(error) = self.publish(registry, dest, &bundle, &name, &mut remaining) {
                    failure = error;
                    break;
                }
                // A provider may have only part of an older spread. Keep successes
                // and try the next enabled provider only for still missing MD5s.
                pending.retain(|&i| {
                    if !matched.contains(&self.hashes[i]) {
                        return true;
                    }
                    self.entries()[i].set(Phase::Saved, &name);
                    false
                });
            }
            if !self.stopped() {
                self.update(&pending, Phase::Failed, failure);
            }
        }
        for row in self.entries().iter_mut() {
            if !matches!(row.phase, Phase::Saved | Phase::Failed | Phase::Installed) {
                row.set(Phase::Stopped, STOPPED);
            }
        }
        Ok(self.progress())
    }

    fn publish(
        &self,
        registry: &FolderRegistry,
        dest: &ReplayDestination,
        bundle: &Bundle,
        name: &str,
        remaining: &mut u64,
    ) -> Result<(), &'static str> {
        let size = bundle.size().ok_or(STORAGE)?;
        let Some(left) = remaining.checked_sub(size) else {
            *remaining = 0;
            return Err(LIMIT);
        };
        if self.stopped() {
            return Err(STOPPED);
        }
        dest.check(registry).map_err(|_| FOLDER)?;
        let staged = bundle.stage(&dest.path).map_err(|_| STORAGE)?;
        dest.check(registry).map_err(|_| FOLDER)?;
        if self.stopped() {
            return Err(STOPPED);
        }
        staged
            .persist_noclobber(dest.path.join(name))
            .map_err(|error| {
                if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                    "A package with this name exists. Choose another folder."
                } else {
                    STORAGE
                }
            })?;
        *remaining = left;
        Ok(())
    }
}

impl Profile {
    /// Save validated mapsets for a selected collection outside game folders.
    /// Only a subsequent catalog recheck can establish installation.
    ///
    /// ```no_run
    /// # fn example(profile: &score_engine::Profile, registry: &score_engine::FolderRegistry,
    /// # folder: &std::path::Path, hashes: &[String]) -> Result<(), &'static str> {
    /// let job = score_engine::CollectionDownload::new(hashes)?;
    /// let results = profile.download_collection(&job, registry, folder)?;
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Returns a safe error if the grant, catalog or mirror configuration is unavailable.
    /// Individual lookup, transfer and revision failures stay attached to their entries.
    pub fn download_collection(
        &self,
        job: &CollectionDownload,
        registry: &FolderRegistry,
        folder: &Path,
    ) -> Result<Vec<DownloadEntry>, &'static str> {
        let dest = ReplayDestination::select(registry, folder).map_err(|_| FOLDER)?;
        const CATALOG: &str = "Check the local catalog and retry.";
        let mut installed = HashSet::new();
        let listed = self.collection_maps(&job.hashes, "").map_err(|_| CATALOG)?;
        if !listed.is_empty() {
            let catalog = self.read_published(false).map_err(|_| CATALOG)?;
            let roots = crate::maps::media_roots(&catalog).map_err(|_| CATALOG)?;
            let mut budget = 256_u64 << 20;
            for map in listed {
                if job.stopped() {
                    break;
                }
                let hash = map.beatmap.revision;
                if catalog::query::read_md5(&catalog, &roots, &hash, Some(&mut budget))
                    .map_err(|_| CATALOG)?
                    .is_some()
                {
                    installed.insert(hash);
                }
            }
        }
        // Resolve known hashes without a network lookup. Do not start a score scan
        // or write to its batch, even when the media profile has no cached IDs.
        let db = self.music_reader().ok();
        let mut offline = None;
        job.run(
            registry,
            &dest,
            self.download_mirrors()?,
            &installed,
            |hash| {
                if let Some(id) = db.as_ref().and_then(|db| {
                    db.query_row(
                        "SELECT set_id FROM map_ids WHERE hash=?1 AND set_id>0",
                        [hash],
                        |r| r.get::<_, u32>(0),
                    )
                    .optional()
                    .ok()
                    .flatten()
                }) {
                    return Ok(Some(id));
                }
                if let Some(message) = &offline {
                    return Err(String::clone(message));
                }
                self.online
                    .api
                    .beatmap(hash, || job.stopped())
                    .map(|map| map.map(|map| map.set_id))
                    .map_err(|error| {
                        let message = error.to_string();
                        offline = Some(message.clone());
                        message
                    })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::tests::{archive, map, server};
    use std::fs;

    fn mirror(data: Vec<u8>) -> (osu_downloader::Mirror, std::thread::JoinHandle<()>) {
        let (base, _, worker) = server(vec![(
            200,
            "Content-Type: application/octet-stream\r\n",
            data,
        )]);
        (
            osu_downloader::Mirror::custom(format!("{base}/{{id}}")).unwrap(),
            worker,
        )
    }

    #[test]
    fn recovery_groups_repeats_verifies_each_revision_and_rechecks_only_installed_maps() {
        let tmp = tempfile::tempdir().unwrap();
        let shared = tmp.path().join("shared");
        let registry = FolderRegistry::open(&shared).unwrap();
        let profile = Profile::open_shared(&tmp.path().join("profile"), &shared).unwrap();
        let output = tmp.path().join("exports");
        fs::create_dir(&output).unwrap();
        let dest = ReplayDestination::select(&registry, &output).unwrap();
        let a = map("A");
        let b = map("B");
        let c = map("C");
        let ah = format!("{:x}", md5::compute(&a));
        let bh = format!("{:x}", md5::compute(&b));
        let ch = format!("{:x}", md5::compute(&c));
        let old = "7".repeat(32);
        let hashes = [
            ah.clone(),
            bh.clone(),
            ah.to_uppercase(),
            ch.clone(),
            old.clone(),
        ];
        let job = CollectionDownload::new(&hashes).unwrap();
        let (first, primary) = mirror(archive(&[
            ("A.osu", &a),
            ("B.osu", &b),
            ("audio.mp3", b"sample"),
            ("unsafe.exe", b"ignored"),
        ]));
        let (next, fallback) = mirror(archive(&[("C.osu", &c), ("audio.mp3", b"sample")]));
        let mut lookups = 0;
        let rows = job
            .run(&registry, &dest, vec![first, next], &HashSet::new(), |_| {
                lookups += 1;
                Ok(Some(5))
            })
            .unwrap();
        primary.join().unwrap();
        fallback.join().unwrap();
        assert_eq!(lookups, 4);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].detail, rows[1].detail);
        assert_ne!(rows[1].detail, rows[2].detail);
        assert!(rows[..3].iter().all(|r| r.phase == Phase::Saved));
        assert_eq!(rows[3].phase, Phase::Failed);
        assert_eq!(rows[3].detail, UNAVAILABLE);
        assert_eq!(fs::read_dir(&output).unwrap().count(), 2);
        let package = fs::File::open(output.join(&rows[0].detail)).unwrap();
        let zip = zip::ZipArchive::new(package).unwrap();
        assert_eq!(zip.len(), 3);
        assert!(!zip.file_names().any(|s| s == "unsafe.exe"));
        assert!(profile.collection_maps(&hashes, "").unwrap().is_empty());

        let stable = tmp.path().join("stable");
        let set = stable.join("Songs/Test");
        fs::create_dir_all(&set).unwrap();
        fs::write(set.join("A.osu"), &a).unwrap();
        fs::write(set.join("audio.mp3"), b"sample").unwrap();
        profile
            .add(crate::Installation::Stable(&stable, None))
            .unwrap();
        profile.refresh_beatmaps().unwrap();
        let found = profile.collection_maps(&hashes, "").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].beatmap.revision, ah);
        let check = CollectionDownload::new(&[ah]).unwrap();
        let rechecked = profile
            .download_collection(&check, &registry, &output)
            .unwrap();
        assert_eq!(rechecked[0].phase, Phase::Installed);
        assert_eq!(fs::read_dir(&output).unwrap().count(), 2);
        assert!(ReplayDestination::select(&registry, &set).is_err());
        assert_eq!(fs::read(set.join("A.osu")).unwrap(), a);
    }

    #[test]
    fn recovery_rejects_invalid_inputs_disabled_mirrors_and_collisions_and_honors_cancel() {
        assert!(CollectionDownload::new(&[]).is_err());
        assert!(CollectionDownload::new(&["bad".into()]).is_err());
        assert!(CollectionDownload::new(&vec!["a".repeat(32); 33]).is_err());
        let tmp = tempfile::tempdir().unwrap();
        let registry = FolderRegistry::open(&tmp.path().join("shared")).unwrap();
        let dest = ReplayDestination::select(&registry, tmp.path()).unwrap();
        let chart = map("Kept");
        let hash = format!("{:x}", md5::compute(&chart));
        let output = tmp.path().join(format!("mapset-5-{hash}.osz"));
        fs::write(&output, b"original").unwrap();
        let job = CollectionDownload::new(std::slice::from_ref(&hash)).unwrap();
        assert_eq!(
            job.run(
                &registry,
                &dest,
                vec![],
                &HashSet::new(),
                |_| unreachable!()
            )
            .unwrap_err(),
            mirrors::NONE
        );
        let (route, server) = mirror(archive(&[("A.osu", &chart), ("audio.mp3", b"x")]));
        let result = job
            .run(&registry, &dest, vec![route], &HashSet::new(), |_| {
                Ok(Some(5))
            })
            .unwrap();
        server.join().unwrap();
        assert_eq!(result[0].phase, Phase::Failed);
        assert!(result[0].detail.contains("exists"));
        assert_eq!(fs::read(&output).unwrap(), b"original");

        let cancelled = CollectionDownload::new(&[hash]).unwrap();
        let route = osu_downloader::Mirror::custom("http://127.0.0.1:1/{id}".to_owned()).unwrap();
        let result = cancelled
            .run(&registry, &dest, vec![route], &HashSet::new(), |_| {
                cancelled.cancel();
                Ok(Some(5))
            })
            .unwrap();
        assert_eq!(result[0].phase, Phase::Stopped);
    }
}
