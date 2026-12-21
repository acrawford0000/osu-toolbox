//! Resolve the linked tables by their schema targets, including embedded
//! .NET classes. Only the columns needed by the current operation are read.

use super::{
    Error, Reader,
    schema::{Catalog, Table},
    score, uuid,
};
use crate::{
    Audio, Map, Media, Replay, Scores,
    export::{Budget, Item, MAX_MAPS, MAX_SCORES, hash},
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    path::Path,
};

pub(super) const MAX_FILES: usize = 2_000_000;
const MAX_VISITS: usize = 20_000_000;
const MAX_INDEX: usize = 384 * 1024 * 1024;

/// Clusters are visited in strictly increasing object-key order. A binary
/// search works for compact as well as sparse keys and avoids a hash table
/// per class. An absent target for a non-null link is a broken reference.
pub(super) struct Index<T>(pub(super) Vec<(u64, T)>);

impl<T> Index<T> {
    pub(super) fn new() -> Self {
        Self(Vec::new())
    }

    pub(super) fn push(
        &mut self,
        remaining: &mut usize,
        key: u64,
        item: T,
        heap: usize,
    ) -> Result<(), Error> {
        *remaining = remaining
            .checked_sub(size_of::<(u64, T)>() + heap)
            .ok_or(Error::Limit)?;
        self.0.push((key, item));
        Ok(())
    }

    fn find(&self, key: u64) -> Result<&T, Error> {
        let i = self
            .0
            .binary_search_by_key(&key, |entry| entry.0)
            .map_err(|_| Error::Invalid)?;
        Ok(&self.0[i].1)
    }

    pub(super) fn linked(&self, key: Option<u64>) -> Result<Option<&T>, Error> {
        key.map(|k| self.find(k)).transpose()
    }
}

struct Usage {
    name: Box<str>,
    file: Option<u64>,
}

pub(super) struct Assets {
    sets: Index<Vec<u64>>,
    memberships: Index<Membership>,
    lookup: Lookup,
}

fn normalized(name: &str) -> Box<str> {
    name.replace('\\', "/").to_lowercase().into_boxed_str()
}

impl Assets {
    fn load<F: FnMut() -> bool>(
        r: &mut Reader<F>,
        catalog: &Catalog,
        maps: &Table,
        scores: &Table,
        remaining: &mut usize,
        include_membership: bool,
    ) -> Result<Self, Error> {
        let sets = catalog.linked(r, maps, "BeatmapSet", false)?;
        let usages = catalog.linked(r, &sets, "Files", true)?;
        scores.check_target("Files", true, &usages)?;
        let files = catalog.linked(r, &usages, "File", false)?;
        let mut result = Self {
            sets: Index::new(),
            memberships: Index::new(),
            lookup: Lookup {
                files: Index::new(),
                usages: Index::new(),
                visits: 0,
            },
        };
        files.scan(r, MAX_FILES, |p| {
            let hashes = p.text("Hash")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let digest = hashes.optional(i)?.filter(|v| hash(v, 64));
                result.lookup.files.push(
                    remaining,
                    key,
                    digest.map(Box::from),
                    digest.map_or(0, str::len),
                )?;
            }
            Ok(())
        })?;
        usages.scan(r, MAX_FILES, |p| {
            let names = p.text("Filename")?;
            let links = p.link("File")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let name = normalized(names.optional(i)?.unwrap_or_default());
                let size = name.len();
                let usage = Usage {
                    name,
                    file: links.link(i)?,
                };
                result.lookup.usages.push(remaining, key, usage, size)?;
            }
            Ok(())
        })?;
        let mut active = HashMap::new();
        let track = include_membership && sets.has_field("DeletePending");
        sets.scan(r, MAX_MAPS, |p| {
            let lists = p.lists("Files")?;
            let deleted = track.then(|| p.flag("DeletePending")).transpose()?;
            let ids = (track && sets.has_field("ID"))
                .then(|| p.ids())
                .transpose()?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let keys = p.file_keys(&lists, i)?;
                let size = size_of_val(keys.as_slice());
                result.sets.push(remaining, key, keys, size)?;
                if let Some(deleted) = &deleted {
                    let guid = ids.as_ref().map(|ids| uuid(&ids.data, i)).transpose()?;
                    result.memberships.record(
                        remaining,
                        key,
                        &mut active,
                        deleted.flag(i)?,
                        guid,
                    )?;
                }
            }
            Ok(())
        })?;
        Ok(result)
    }

    pub(super) fn asset<F: FnMut() -> bool>(
        &mut self,
        r: &mut Reader<F>,
        set: Option<u64>,
        filename: &str,
    ) -> Result<Option<String>, Error> {
        if filename.is_empty() {
            return Ok(None);
        }
        let Some(keys) = self.sets.linked(set)? else {
            return Ok(None);
        };
        let name = normalized(filename);
        self.lookup
            .first(r, keys, |candidate| candidate == name.as_ref())
    }
}

struct Lookup {
    files: Index<Option<Box<str>>>,
    usages: Index<Usage>,
    visits: usize,
}

impl Lookup {
    fn first<F: FnMut() -> bool>(
        &mut self,
        r: &mut Reader<F>,
        keys: &[u64],
        matches: impl Fn(&str) -> bool,
    ) -> Result<Option<String>, Error> {
        for &key in keys {
            self.visits += 1;
            if self.visits > MAX_VISITS {
                return Err(Error::Limit);
            }
            if self.visits.is_multiple_of(1024) {
                r.poll()?;
            }
            let usage = self.usages.find(key)?;
            if !usage.name.is_empty() && matches(&usage.name) {
                return Ok(self
                    .files
                    .linked(usage.file)?
                    .and_then(|v| v.as_deref())
                    .map(str::to_owned));
            }
        }
        Ok(None)
    }
}

pub(super) struct Game<F> {
    pub(super) reader: Reader<F>,
    pub(super) schema: u64,
    pub(super) catalog: Catalog,
    pub(super) scores: Table,
    pub(super) maps: Table,
    pub(super) metadata: Table,
    pub(super) assets: Assets,
    pub(super) remaining: usize,
}

impl<F: FnMut() -> bool> Game<F> {
    fn open(file: File, cancel: F, include_membership: bool) -> Result<Self, Error> {
        let (mut reader, group) = Reader::open(file, cancel)?;
        reader.game_tables();
        let catalog = Catalog::read(&mut reader, &group)?;
        let metadata = catalog.named(&mut reader, "metadata")?;
        let mut version = None;
        metadata.scan(&mut reader, 1, |p| {
            let value = p.numbers("version")?.get(0)?;
            if !(0..=9_007_199_254_740_991).contains(&value) {
                return Err(Error::Schema);
            }
            version = Some(value as u64);
            Ok(())
        })?;
        let schema = version.ok_or(Error::Schema)?;
        let scores = catalog.named(&mut reader, "class_Score")?;
        let maps = catalog.named(&mut reader, "class_Beatmap")?;
        scores.check_target("BeatmapInfo", false, &maps)?;
        let metadata = catalog.linked(&mut reader, &maps, "Metadata", false)?;
        let mut remaining = MAX_INDEX;
        let assets = Assets::load(
            &mut reader,
            &catalog,
            &maps,
            &scores,
            &mut remaining,
            include_membership,
        )?;
        Ok(Self {
            reader,
            schema,
            catalog,
            scores,
            maps,
            metadata,
            assets,
            remaining,
        })
    }
}

pub(crate) fn scores(
    root: &Path,
    file: File,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Scores, Error> {
    score::read(root, Game::open(file, cancel, false)?)
}

struct Filenames {
    audio: Box<str>,
    background: Box<str>,
}

enum Membership {
    Pending,
    Unknown,
    Active(Box<str>),
}

// A link is meaningful only inside this snapshot. Read the persistent GUID
// from its actual target, independently of online IDs and score metadata.
// Older schemas without the deletion flag cannot prove active membership.
impl Index<Membership> {
    fn record(
        &mut self,
        remaining: &mut usize,
        key: u64,
        active: &mut HashMap<String, usize>,
        deleted: bool,
        id: Option<String>,
    ) -> Result<(), Error> {
        if deleted {
            return self.push(remaining, key, Membership::Pending, 0);
        }
        let Some(id) = id.filter(|id| id != "00000000-0000-0000-0000-000000000000") else {
            return self.push(remaining, key, Membership::Unknown, 0);
        };
        // A duplicated GUID cannot safely identify either set.
        if let Some(prior) = active.insert(id.clone(), self.0.len()) {
            self.0[prior].1 = Membership::Unknown;
            return self.push(remaining, key, Membership::Unknown, 0);
        }
        let size = 2 * id.len() + size_of::<(String, usize)>();
        self.push(
            remaining,
            key,
            Membership::Active(id.into_boxed_str()),
            size,
        )
    }
}

pub(crate) fn media(
    root: &Path,
    file: File,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Media, Error> {
    let Game {
        mut reader,
        schema,
        scores,
        maps,
        metadata,
        mut assets,
        mut remaining,
        ..
    } = Game::open(file, cancel, true)?;
    let mut budget = Budget::new(root, schema);
    let mut media = Media {
        schema,
        ..Media::default()
    };
    let mut accept = |item| {
        budget.charge(&item)?;
        media.accept(root, item)
    };
    let mut names = Index::new();
    metadata.scan(&mut reader, MAX_MAPS, |p| {
        let audio = p.text("AudioFile")?;
        let background = p.text("BackgroundFile")?;
        for (i, &key) in p.leaf.keys.iter().enumerate() {
            let audio = audio.optional(i)?.unwrap_or_default();
            let background = background.optional(i)?.unwrap_or_default();
            names.push(
                &mut remaining,
                key,
                Filenames {
                    audio: audio.into(),
                    background: background.into(),
                },
                audio.len() + background.len(),
            )?;
        }
        Ok(())
    })?;
    maps.scan(&mut reader, MAX_MAPS, |p| {
        let hashes = p.text("Hash")?;
        let md5s = p.text("MD5Hash")?;
        let data = p.link("Metadata")?;
        let sets = p.link("BeatmapSet")?;
        for i in 0..p.leaf.len() {
            let Some(path) = hashes.optional(i)?.filter(|v| hash(v, 64)) else {
                continue;
            };
            let set = sets.link(i)?;
            let membership = if assets.memberships.0.is_empty() {
                None
            } else {
                assets.memberships.linked(set)?
            };
            let set_id = match membership {
                Some(Membership::Active(id)) => Some(id.to_string()),
                _ => None,
            };
            let delete_pending = matches!(membership, Some(Membership::Pending));
            let (audio, background) = if let Some(names) = names.linked(data.link(i)?)? {
                (
                    assets.asset(p.r, set, &names.audio)?,
                    assets.asset(p.r, set, &names.background)?,
                )
            } else {
                (None, None)
            };
            if let Some(file) = &audio {
                let digest = md5s.optional(i)?.filter(|v| !v.is_empty()).unwrap_or(path);
                accept(Item::Audio(Audio {
                    hash: digest.to_owned(),
                    path: file.clone(),
                }))?;
            }
            accept(Item::Map(Map {
                path: path.to_owned(),
                audio,
                background,
                set_id,
                delete_pending,
            }))?;
        }
        Ok(())
    })?;
    let mut ids = HashSet::new();
    scores.scan(&mut reader, MAX_SCORES, |p| {
        let deleted = p.flag("DeletePending")?;
        let keys = p.ids()?;
        let lists = p.lists("Files")?;
        for i in 0..p.leaf.len() {
            if deleted.flag(i)? {
                continue;
            }
            let id = uuid(&keys.data, i)?;
            if !ids.insert(id.clone()) {
                return Err(Error::Invalid);
            }
            let files = p.file_keys(&lists, i)?;
            let path = assets
                .lookup
                .first(p.r, &files, |name| name.ends_with(".osr"))?;
            accept(Item::Replay(Replay {
                id: format!("lazer:{id}"),
                path,
            }))?;
        }
        Ok(())
    })?;
    Ok(media)
}
