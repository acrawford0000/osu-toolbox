//! Read custom skins independently of scores and beatmaps. See upstream SkinInfo
//! and SkinImporter for the persisted schema and layout filenames.

use super::{
    Error, Reader,
    mapsets::{NamedFile, named_files},
    schema::{Catalog, Table},
    uuid,
};
use crate::reader;
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    path::Path,
};

const MAX_SKINS: usize = 4096;
const MAX_SKIN_FILES: usize = 4096;
const MAX_SELECTED_SKINS: usize = 128;
const MAX_SELECTED_FILES: usize = 32_768;

/// Custom skin metadata from a read-only client.realm snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinInfo {
    /// Local Realm GUID. Object keys and file links belong to one snapshot.
    pub id: String,
    /// Display name from SkinInfo, including import-time disambiguation.
    pub name: String,
    /// Display creator recorded by lazer.
    pub author: String,
}

struct Tables<F> {
    reader: Reader<F>,
    catalog: Catalog,
    skins: Table,
}

impl<F: FnMut() -> bool> Tables<F> {
    fn open(file: File, cancel: F) -> Result<Self, Error> {
        let (mut reader, group) = Reader::open(file, cancel)?;
        reader.game_tables();
        let catalog = Catalog::read(&mut reader, &group)?;
        let skins = catalog.named(&mut reader, "class_Skin")?;
        Ok(Self {
            reader,
            catalog,
            skins,
        })
    }

    fn list(&mut self) -> Result<Vec<SkinInfo>, Error> {
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        self.skins.scan(&mut self.reader, MAX_SKINS, |p| {
            let ids = p.ids()?;
            let names = p.text("Name")?;
            let creators = p.text("Creator")?;
            let deleted = p.flag("DeletePending")?;
            let protected = p.flag("Protected")?;
            for i in 0..p.leaf.len() {
                if deleted.flag(i)? || protected.flag(i)? {
                    continue;
                }
                let id = uuid(&ids.data, i)?;
                if !seen.insert(id.clone()) {
                    return Err(Error::Invalid);
                }
                rows.push(SkinInfo {
                    id,
                    name: label(names.optional(i)?.unwrap_or_default()),
                    author: label(creators.optional(i)?.unwrap_or_default()),
                });
            }
            Ok(())
        })?;
        Ok(rows)
    }

    fn manifests(&mut self, ids: &[&str]) -> Result<BTreeMap<String, Vec<NamedFile>>, Error> {
        let wanted: HashSet<&str> = ids.iter().copied().collect();
        let mut selected = BTreeMap::new();
        let mut members = Vec::new();
        self.skins.scan(&mut self.reader, MAX_SKINS, |p| {
            let ids = p.ids()?;
            let deleted = p.flag("DeletePending")?;
            let protected = p.flag("Protected")?;
            for i in 0..p.leaf.len() {
                if deleted.flag(i)? || protected.flag(i)? {
                    continue;
                }
                let id = uuid(&ids.data, i)?;
                if wanted.contains(id.as_str()) {
                    let lists = p.lists("Files")?;
                    let keys = p.bounded_file_keys(&lists, i, MAX_SKIN_FILES)?;
                    let start = members.len();
                    let end = start + keys.len();
                    if end > MAX_SELECTED_FILES {
                        return Err(Error::Limit);
                    }
                    if selected.insert(id, start..end).is_some() {
                        return Err(Error::Invalid);
                    }
                    members.extend(keys);
                }
            }
            Ok(())
        })?;
        let resolved = named_files(&mut self.reader, &self.catalog, &self.skins, &members)?;
        let mut selected: Vec<_> = selected.into_iter().collect();
        selected.sort_unstable_by_key(|(_, range)| (range.start, range.end));
        let mut resolved = resolved.into_iter();
        Ok(selected
            .into_iter()
            .map(|(id, range)| (id, resolved.by_ref().take(range.len()).collect()))
            .collect())
    }
}

fn label(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

/// List installed custom skins, excluding built-in and deleted entries.
///
/// Does not load asset blobs or scan the score and beatmap tables.
///
/// # Errors
/// Returns [`Error`] for inaccessible, unsupported or changing installations,
/// corrupt records, budget exhaustion or cancellation.
pub fn skins(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Vec<SkinInfo>, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        Tables::open(reader::file(scratch)?, cancel)?.list()
    })
}

/// Read the file references of one active custom skin by its local GUID.
///
/// Resolve each SHA-256 through [`crate::store_file`] and verify its contents
/// before use. The logical filename identifies an asset in the skin only.
///
/// # Errors
/// Returns the same failures as [`skins`]. An unavailable GUID returns `None`.
pub fn skin_manifest(
    root: &Path,
    id: &str,
    cancelled: impl FnMut() -> bool,
) -> Result<Option<Vec<NamedFile>>, Error> {
    Ok(skin_manifests(root, &[id], cancelled)?.remove(id))
}

/// Read several active skins' file references in one private snapshot and one
/// scan of the skin, file usage and file tables. Missing GUIDs are omitted.
///
/// # Errors
/// Returns the same failures as [`skins`] or a budget error for more than
/// 128 requested skins or 32,768 selected file references.
///
/// ```
/// use osu_lazer::{Error, skin_manifests};
/// assert_eq!(skin_manifests(std::path::Path::new("unused"), &["skin"], || true), Err(Error::Cancelled));
/// ```
pub fn skin_manifests(
    root: &Path,
    ids: &[&str],
    cancelled: impl FnMut() -> bool,
) -> Result<BTreeMap<String, Vec<NamedFile>>, Error> {
    if ids.len() > MAX_SELECTED_SKINS || ids.iter().any(|id| id.len() > 128) {
        return Err(Error::Limit);
    }
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    reader::snapshot(root, cancelled, |scratch, cancel| {
        Tables::open(reader::file(scratch)?, cancel)?.manifests(ids)
    })
}
