//! Group exact difficulties before encoding. Only one copy of shared media enters each set.
use super::{MAX_POOL, package};
use crate::{Error, Profile, mapsets::Asset, osz::Encoder};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Seek, Write},
};

/// Path-free messages safe for both desktop hosts. The source chain is private diagnostic data.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PoolExportError {
    /// The map or grant could not be verified.
    #[error(
        "Recheck the revision, original audio, samples and media limits. Choose a complete mapset."
    )]
    Map(#[from] Error),
    /// Writing or finalizing a staging file failed.
    #[error("Could not write the export. Check free space and folder permissions.")]
    Storage(#[from] std::io::Error),
    /// An individual set or the pool is too large.
    #[error("The mapset or pool exceeds the export limits. Split it into smaller rounds.")]
    Limit,
    /// Siblings disagree about the contents of a shared file.
    #[error("Conflicting filenames in a mapset. Choose the same set revision for every slot.")]
    Conflict,
    /// A previous addition failed.
    #[error("Discard the incomplete export and try again.")]
    Incomplete,
}

struct Set {
    archive: Encoder<File>,
    members: BTreeMap<String, [u8; 32]>,
    size: u64,
    directory: usize,
}

/// One private temporary archive per mapset for a tournament export.
///
/// Submit each unique difficulty once. A failed addition invalidates the whole
/// batch, and dropping the batch removes all temporary files.
#[derive(Default)]
pub struct PoolSets {
    sets: BTreeMap<(bool, u32), Set>,
    count: usize,
    size: u64,
    failed: bool,
}

impl PoolSets {
    /// Add an exact revision from an operator-selected, bounded asset snapshot.
    ///
    /// # Errors
    /// Rejects unsafe paths, changed or missing media, conflicting siblings,
    /// exceeded pool limits and temporary-file failures.
    pub fn add_selected(
        &mut self,
        files: &[Asset],
        id: u32,
        revision: &str,
    ) -> Result<(), PoolExportError> {
        if self.failed {
            return Err(PoolExportError::Incomplete);
        }
        self.failed = true;
        let selection = package::select(files, id, revision)?;
        self.append(id, selection)?;
        self.failed = false;
        Ok(())
    }

    /// Resolve and recheck the installation grant before adding this revision.
    ///
    /// # Errors
    /// Fails on changed installations or revisions and any [Self::add_selected] error.
    pub fn add_installed(
        &mut self,
        profile: &Profile,
        installation: &str,
        id: u32,
        revision: &str,
    ) -> Result<(), PoolExportError> {
        if self.failed {
            return Err(PoolExportError::Incomplete);
        }
        self.failed = true;
        let set = profile.tournament_files(installation, id, revision)?;
        self.failed = false;
        self.add_selected(&set.files, id, revision)
    }

    fn append(
        &mut self,
        id: u32,
        selection: package::Selection<'_>,
    ) -> Result<(), PoolExportError> {
        if self.count >= MAX_POOL {
            return Err(PoolExportError::Limit);
        }
        self.count += 1;
        // Charge each slot before deduplication, preserving the original ZIP32
        // budget (end record, local header, directory entry and two names).
        self.size += 22;
        let key = selection.set.map_or((false, id), |set| (true, set));
        let set = match self.sets.entry(key) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(Set {
                archive: Encoder::new(tempfile::tempfile()?)?,
                members: BTreeMap::new(),
                size: 0,
                directory: 0,
            }),
        };
        for (name, data) in selection.members {
            self.size += 76 + 2 * name.len() as u64 + data.len() as u64;
            if self.size > 2 << 30 {
                return Err(PoolExportError::Limit);
            }
            let key = name.to_lowercase();
            let hash: [u8; 32] = Sha256::digest(data).into();
            if let Some(first) = set.members.get(&key) {
                if first != &hash {
                    return Err(PoolExportError::Conflict);
                }
                continue;
            }
            set.size += data.len() as u64;
            set.directory += 46 + name.len();
            if set.size > 256 << 20 || set.members.len() >= 8192 || set.directory > 8 << 20 {
                return Err(PoolExportError::Limit);
            }
            set.archive.start(&name)?.write_all(data)?;
            set.members.insert(key, hash);
        }
        Ok(())
    }

    /// Finalize all sets and return rewound temporary files with safe relative names.
    /// Stream them into the staged player ZIP or host folder before publishing.
    ///
    /// # Errors
    /// Fails if any addition, archive finalization or rewind failed.
    pub fn finish(self) -> Result<Vec<(String, File)>, PoolExportError> {
        if self.failed {
            return Err(PoolExportError::Incomplete);
        }
        self.sets
            .into_iter()
            .map(|((online, id), set)| {
                let mut file = set.archive.finish()?;
                file.rewind()?;
                let path = if online {
                    format!("Songs/{id}.osz")
                } else {
                    format!("Songs/difficulty-{id}.osz")
                };
                Ok((path, file))
            })
            .collect()
    }
}
