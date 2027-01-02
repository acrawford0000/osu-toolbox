//! Read saved mapsets independently of scores, online IDs and the music index.
//! Only the GUID survives a reload. Object keys belong to the snapshot.

use super::{
    Error, Reader,
    game::{Index, MAX_FILES},
    schema::{Catalog, Table},
    uuid,
};
use crate::{
    export::{MAX_MAPS, hash},
    reader,
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    path::Path,
};

/// A locally saved set, including sets never submitted to osu!.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapset {
    /// Local Realm GUID, independent of the online beatmapset ID.
    pub id: String,
    /// Artist and title of a representative difficulty.
    pub title: String,
}

/// Saved metadata for one search result. No file blobs are read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapsetPreview {
    /// Identity and display label.
    pub set: Mapset,
    /// Saved song title for a report-style heading.
    pub title: String,
    /// Distinct Unicode spelling, when also supplied.
    pub title_original: Option<String>,
    /// Saved artist, independent of punctuation in the title.
    pub artist: String,
    /// Username of the linked author of the representative difficulty.
    pub mapper: String,
    /// SHA-256 of the background in this set's own file list, if unambiguous.
    pub background: Option<String>,
}

struct Listing {
    set: Mapset,
    links: Links,
}

struct Links {
    key: u64,
    metadata: Option<u64>,
}

struct DisplayMetadata {
    title: String,
    title_original: Option<String>,
    artist: String,
    author: Option<u64>,
    background: String,
}

/// One entry of Files. Never treat the logical name as a path to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedFile {
    /// Name preserving original case and separators.
    pub name: String,
    /// SHA-256 reference, absent for an invalid or missing file link.
    pub hash: Option<String>,
}

/// A saved difficulty. Equal content does not imply equal identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difficulty {
    /// Local beatmap GUID.
    pub id: String,
    /// Saved difficulty name.
    pub name: String,
    /// SHA-256 reference to its current .osu revision, if valid.
    pub hash: Option<String>,
}

/// Logical file list and saved difficulties from the same snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Local set GUID.
    pub id: String,
    /// File usages in original order, including repeated hashes.
    pub files: Vec<NamedFile>,
    /// Saved maps linked to this set.
    pub difficulties: Vec<Difficulty>,
}

struct Tables<F> {
    reader: Reader<F>,
    catalog: Catalog,
    maps: Table,
    sets: Table,
}

impl<F: FnMut() -> bool> Tables<F> {
    fn open(file: File, cancel: F) -> Result<Self, Error> {
        let (mut reader, group) = Reader::open(file, cancel)?;
        reader.game_tables();
        let catalog = Catalog::read(&mut reader, &group)?;
        let maps = catalog.named(&mut reader, "class_Beatmap")?;
        let sets = catalog.linked(&mut reader, &maps, "BeatmapSet", false)?;
        Ok(Self {
            reader,
            catalog,
            maps,
            sets,
        })
    }

    fn list(&mut self) -> Result<Vec<Listing>, Error> {
        let metadata = self
            .catalog
            .linked(&mut self.reader, &self.maps, "Metadata", false)?;
        let mut names = Index::new();
        let mut remaining = 96_usize << 20;
        metadata.scan(&mut self.reader, MAX_MAPS, |p| {
            let titles = p.text("Title")?;
            let artists = p.text("Artist")?;
            let titles_unicode = p.text("TitleUnicode")?;
            let artists_unicode = p.text("ArtistUnicode")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                let mut display = String::new();
                for (artist, title) in [(&artists, &titles), (&artists_unicode, &titles_unicode)] {
                    let artist = artist.optional(i)?.unwrap_or_default().trim();
                    let title = title.optional(i)?.unwrap_or_default().trim();
                    if artist.len() + title.len() > 4096 {
                        return Err(Error::Limit);
                    }
                    let label = match (artist, title) {
                        ("", t) => t.to_owned(),
                        (a, "") => a.to_owned(),
                        (a, t) => format!("{a} - {t}"),
                    };
                    if !label.is_empty() && !display.contains(&label) {
                        if !display.is_empty() {
                            display.push_str(" / ");
                        }
                        display.push_str(&label);
                    }
                }
                let size = display.len();
                names.push(&mut remaining, key, display, size)?;
            }
            Ok(())
        })?;
        let mut by_set = HashMap::new();
        self.maps.scan(&mut self.reader, MAX_MAPS, |p| {
            let sets = p.link("BeatmapSet")?;
            let meta = p.link("Metadata")?;
            for i in 0..p.leaf.len() {
                if let Some(set) = sets.link(i)? {
                    let link = meta.link(i)?;
                    let name = names.linked(link)?.filter(|s| !s.is_empty());
                    by_set.entry(set).or_insert((link, name));
                }
            }
            Ok(())
        })?;
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        self.sets.scan(&mut self.reader, MAX_MAPS, |p| {
            let ids = p.ids()?;
            let deleted = p.flag("DeletePending")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                if deleted.flag(i)? {
                    continue;
                }
                let Some(&(metadata, title)) = by_set.get(&key) else {
                    continue;
                };
                let id = uuid(&ids.data, i)?;
                if !seen.insert(id.clone()) {
                    return Err(Error::Invalid);
                }
                let title = title.map_or("Untitled mapset", String::as_str);
                remaining = remaining.checked_sub(title.len()).ok_or(Error::Limit)?;
                rows.push(Listing {
                    links: Links { key, metadata },
                    set: Mapset {
                        id,
                        title: title.to_owned(),
                    },
                });
            }
            Ok(())
        })?;
        Ok(rows)
    }

    // Join the requested page in this snapshot. Copying the Realm or scanning
    // the Files tables per visible card would make browsing prohibitively slow.
    fn previews(
        &mut self,
        rows: &[Links],
        result: &mut [MapsetPreview],
        max_keys: usize,
    ) -> Result<(), Error> {
        let metadata = self
            .catalog
            .linked(&mut self.reader, &self.maps, "Metadata", false)?;
        let users = self
            .catalog
            .linked(&mut self.reader, &metadata, "Author", false)?;
        let wanted: HashSet<_> = rows.iter().filter_map(|row| row.metadata).collect();
        let mut details = HashMap::new();
        let mut authors = HashMap::new();
        let mut remaining = 96_usize << 20;
        metadata.scan(&mut self.reader, MAX_MAPS, |p| {
            if !p.leaf.keys.iter().any(|key| wanted.contains(key)) {
                return Ok(());
            }
            let author = p.link("Author")?;
            let background = p.text("BackgroundFile")?;
            let titles = p.text("Title")?;
            let unicode = p.text("TitleUnicode")?;
            let artists = p.text("Artist")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                if wanted.contains(&key) {
                    let user = author.link(i)?;
                    if let Some(user) = user {
                        authors.insert(user, String::new());
                    }
                    let name = background
                        .optional(i)?
                        .filter(|s| s.len() <= 4096)
                        .unwrap_or_default();
                    let supplied = titles.optional(i)?.unwrap_or_default().trim();
                    let original = unicode.optional(i)?.unwrap_or_default().trim();
                    let title = if supplied.is_empty() {
                        original
                    } else {
                        supplied
                    };
                    let distinct = (!original.is_empty() && original != title).then_some(original);
                    let artist = artists.optional(i)?.unwrap_or_default().trim();
                    let background = name.replace('\\', "/").to_lowercase();
                    remaining = remaining
                        .checked_sub(
                            title.len()
                                + distinct.map_or(0, str::len)
                                + artist.len()
                                + background.len(),
                        )
                        .ok_or(Error::Limit)?;
                    details.insert(
                        key,
                        DisplayMetadata {
                            title: title.to_owned(),
                            title_original: distinct.map(str::to_owned),
                            artist: artist.to_owned(),
                            author: user,
                            background,
                        },
                    );
                }
            }
            Ok(())
        })?;
        users.scan(&mut self.reader, 2_000_000, |p| {
            if !p.leaf.keys.iter().any(|key| authors.contains_key(key)) {
                return Ok(());
            }
            let names = p.text("Username")?;
            for (i, key) in p.leaf.keys.iter().enumerate() {
                if let Some(author) = authors.get_mut(key) {
                    let name = names.optional(i)?.unwrap_or_default();
                    if name.len() <= 4096 {
                        remaining = remaining.checked_sub(name.len()).ok_or(Error::Limit)?;
                        *author = name.trim().to_owned();
                    }
                }
            }
            Ok(())
        })?;
        let mut backgrounds = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            if let Some(meta) = row.metadata.and_then(|key| details.get(&key)) {
                let username = meta.author.and_then(|key| authors.get(&key));
                remaining = remaining
                    .checked_sub(
                        meta.title.len()
                            + meta.title_original.as_ref().map_or(0, String::len)
                            + meta.artist.len()
                            + username.map_or(0, String::len),
                    )
                    .ok_or(Error::Limit)?;
                result[i].title.clone_from(&meta.title);
                result[i].title_original.clone_from(&meta.title_original);
                result[i].artist.clone_from(&meta.artist);
                if let Some(username) = username {
                    result[i].mapper.clone_from(username);
                }
                if !meta.background.is_empty() {
                    backgrounds.insert(row.key, (i, meta.background.as_str()));
                }
            }
        }
        if backgrounds.is_empty() {
            return Ok(());
        }
        // Resolve only unambiguous covers. Keeping every file name and hash in
        // memory would turn a catalog refresh into a full manifest import.
        let mut owners = HashMap::new();
        self.sets.scan(&mut self.reader, MAX_MAPS, |p| {
            if !p.leaf.keys.iter().any(|key| backgrounds.contains_key(key)) {
                return Ok(());
            }
            let lists = p.lists("Files")?;
            for i in 0..p.leaf.len() {
                if let Some(&owner) = backgrounds.get(&p.leaf.keys[i]) {
                    let usages = p.file_keys(&lists, i)?;
                    if usages.len() <= 16_384 && owners.len() + usages.len() <= max_keys {
                        for key in usages {
                            if owners.insert(key, owner).is_some() {
                                return Err(Error::Invalid);
                            }
                        }
                    }
                }
            }
            Ok(())
        })?;
        let usages = self
            .catalog
            .linked(&mut self.reader, &self.sets, "Files", true)?;
        let files = self
            .catalog
            .linked(&mut self.reader, &usages, "File", false)?;
        let mut covers = HashMap::new();
        usages.scan(&mut self.reader, MAX_FILES, |p| {
            if !p.leaf.keys.iter().any(|key| owners.contains_key(key)) {
                return Ok(());
            }
            let names = p.text("Filename")?;
            let links = p.link("File")?;
            for (i, key) in p.leaf.keys.iter().enumerate() {
                let Some((index, name)) = owners.remove(key) else {
                    continue;
                };
                let candidate = names.optional(i)?.unwrap_or_default();
                if candidate.len() > 4096 {
                    return Err(Error::Limit);
                }
                if candidate.replace('\\', "/").to_lowercase() == name {
                    covers
                        .entry(index)
                        .and_modify(|file| *file = None)
                        .or_insert(links.link(i)?);
                }
            }
            Ok(())
        })?;
        if !owners.is_empty() {
            return Err(Error::Invalid);
        }
        drop(owners);
        let mut by_file = HashMap::<_, Vec<_>>::new();
        for (index, file) in covers {
            if let Some(file) = file {
                by_file.entry(file).or_default().push(index);
            }
        }
        files.scan(&mut self.reader, MAX_FILES, |p| {
            if !p.leaf.keys.iter().any(|key| by_file.contains_key(key)) {
                return Ok(());
            }
            let hashes = p.text("Hash")?;
            for (i, key) in p.leaf.keys.iter().enumerate() {
                if let Some(indices) = by_file.get(key)
                    && let Some(hash) = hashes.optional(i)?.filter(|v| hash(v, 64))
                {
                    for &index in indices {
                        result[index].background = Some(hash.to_owned());
                    }
                }
            }
            Ok(())
        })
    }

    fn selected(mut self, wanted: &HashSet<&str>) -> Result<HashMap<String, Manifest>, Error> {
        let mut selected = HashMap::new();
        let mut keys = Vec::new();
        let mut result = HashMap::new();
        self.sets.scan(&mut self.reader, MAX_MAPS, |p| {
            let ids = p.ids()?;
            let deleted = p.flag("DeletePending")?;
            let lists = p.lists("Files")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                if deleted.flag(i)? {
                    continue;
                }
                let id = uuid(&ids.data, i)?;
                if !wanted.contains(id.as_str()) {
                    continue;
                }
                let usages = p.file_keys(&lists, i)?;
                if usages.len() > 16_384 || keys.len() + usages.len() > 262_144 {
                    return Err(Error::Limit);
                }
                let offset = keys.len();
                keys.extend(usages);
                selected.insert(key, (id.clone(), offset..keys.len()));
                let manifest = Manifest {
                    id: id.clone(),
                    files: Vec::new(),
                    difficulties: Vec::new(),
                };
                if result.insert(id, manifest).is_some() {
                    return Err(Error::Invalid);
                }
            }
            Ok(())
        })?;
        if selected.is_empty() {
            return Ok(result);
        }
        let mut seen = HashSet::new();
        let mut budget = 32usize << 20;
        self.maps.scan(&mut self.reader, MAX_MAPS, |p| {
            let sets = p.link("BeatmapSet")?;
            let mut members = Vec::new();
            for i in 0..p.leaf.len() {
                if let Some((set, _)) = sets.link(i)?.and_then(|k| selected.get(&k)) {
                    members.push((i, set));
                }
            }
            if members.is_empty() {
                return Ok(());
            }
            let ids = p.ids()?;
            let names = p.text("DifficultyName")?;
            let hashes = p.text("Hash")?;
            for (i, set) in members {
                let id = uuid(&ids.data, i)?;
                if !seen.insert(id.clone()) {
                    return Err(Error::Invalid);
                }
                let name = names.optional(i)?.unwrap_or_default();
                let manifest = result.get_mut(set).ok_or(Error::Invalid)?;
                if name.len() > 4096 || manifest.difficulties.len() >= 1024 {
                    return Err(Error::Limit);
                }
                budget = budget.checked_sub(name.len() + 256).ok_or(Error::Limit)?;
                manifest.difficulties.push(Difficulty {
                    id,
                    name: name.to_owned(),
                    hash: hashes
                        .optional(i)?
                        .filter(|h| hash(h, 64))
                        .map(str::to_owned),
                });
            }
            Ok(())
        })?;
        // Resolve all embedded usages in a single pass, preserving per-set order.
        let mut files = self.files(&keys)?.into_iter().map(Some).collect::<Vec<_>>();
        for (id, range) in selected.into_values() {
            let manifest = result.get_mut(&id).ok_or(Error::Invalid)?;
            for slot in &mut files[range] {
                manifest.files.push(slot.take().ok_or(Error::Invalid)?);
            }
        }
        Ok(result)
    }

    fn files(&mut self, keys: &[u64]) -> Result<Vec<NamedFile>, Error> {
        named_files(&mut self.reader, &self.catalog, &self.sets, keys)
    }
}

pub(super) fn named_files<F: FnMut() -> bool>(
    reader: &mut Reader<F>,
    catalog: &Catalog,
    owner: &Table,
    keys: &[u64],
) -> Result<Vec<NamedFile>, Error> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let usages = catalog.linked(reader, owner, "Files", true)?;
    let files = catalog.linked(reader, &usages, "File", false)?;
    let wanted: HashSet<_> = keys.iter().copied().collect();
    let mut by_key = HashMap::new();
    let mut remaining = 8_usize << 20;
    let mut hashes = HashMap::new();
    usages.scan(reader, MAX_FILES, |p| {
        if !p.leaf.keys.iter().any(|k| wanted.contains(k)) {
            return Ok(());
        }
        let names = p.text("Filename")?;
        let links = p.link("File")?;
        for (i, &key) in p.leaf.keys.iter().enumerate() {
            if wanted.contains(&key) {
                let name = names.optional(i)?.unwrap_or_default();
                if name.len() > 4096 {
                    return Err(Error::Limit);
                }
                remaining = remaining.checked_sub(name.len()).ok_or(Error::Limit)?;
                let file = links.link(i)?;
                if let Some(file) = file {
                    hashes.insert(file, None);
                }
                by_key.insert(key, (name.to_owned(), file));
            }
        }
        Ok(())
    })?;
    files.scan(reader, MAX_FILES, |p| {
        if !p.leaf.keys.iter().any(|k| hashes.contains_key(k)) {
            return Ok(());
        }
        let digests = p.text("Hash")?;
        for (i, key) in p.leaf.keys.iter().enumerate() {
            if let Some(value) = hashes.get_mut(key) {
                *value = digests
                    .optional(i)?
                    .filter(|h| hash(h, 64))
                    .map(str::to_owned);
            }
        }
        Ok(())
    })?;
    keys.iter()
        .map(|key| {
            // An embedded usage has exactly one owner. Reusing the same
            // link would make this join ambiguous.
            let (name, file) = by_key.remove(key).ok_or(Error::Invalid)?;
            let hash = file.and_then(|k| hashes.get(&k)?.clone());
            Ok(NamedFile { name, hash })
        })
        .collect()
}

/// List live saved sets without inspecting file blobs or the score table.
///
/// # Errors
/// Returns [Error] for unsafe, unsupported, corrupt or changing databases,
/// resource limits, snapshot I/O errors or cancellation.
///
/// # Examples
///
///     use osu_lazer::{Error, mapsets};
///     assert_eq!(mapsets(std::path::Path::new("unused"), || true), Err(Error::Cancelled));
pub fn mapsets(root: &Path, cancelled: impl FnMut() -> bool) -> Result<Vec<Mapset>, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        let rows = Tables::open(reader::file(scratch)?, cancel)?.list()?;
        Ok(rows.into_iter().map(|row| row.set).collect())
    })
}

fn preview_rows(
    scratch: &Path,
    rows: Vec<Listing>,
    max_keys: usize,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Vec<MapsetPreview>, Error> {
    let (links, mut result): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .map(|row| {
            (
                row.links,
                MapsetPreview {
                    set: row.set,
                    title: String::new(),
                    title_original: None,
                    artist: String::new(),
                    mapper: String::new(),
                    background: None,
                },
            )
        })
        .unzip();
    if !links.is_empty() {
        // A reader rejects revisiting nodes as possible cycles. Read the
        // selected columns with a fresh cursor on the same private copy.
        let mut tables = Tables::open(reader::file(scratch)?, cancel)?;
        match tables.previews(&links, &mut result, max_keys) {
            // A missing optional table or damaged media link does not
            // invalidate the already checked list of saved mapsets.
            Ok(()) | Err(Error::Schema | Error::Invalid | Error::Limit) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(result)
}

/// Collect the current saved sets and optional preview metadata from one snapshot.
///
/// Use this to populate a local index. [mapset_page] limits one-off requests.
/// Neither operation reads media blobs, builds a score index or requires an online ID.
///
/// # Errors
/// Returns the same errors as [mapsets].
///
/// # Examples
///
///     use osu_lazer::{Error, mapset_catalog};
///     assert_eq!(mapset_catalog(std::path::Path::new("unused"), || true), Err(Error::Cancelled));
pub fn mapset_catalog(
    root: &Path,
    cancelled: impl FnMut() -> bool,
) -> Result<Vec<MapsetPreview>, Error> {
    reader::snapshot(root, cancelled, |scratch, cancel| {
        let rows = Tables::open(reader::file(scratch)?, &mut *cancel)?.list()?;
        preview_rows(scratch, rows, MAX_FILES, cancel)
    })
}

/// Search one snapshot and resolve optional artwork and mapper links for up to 100 matches.
///
/// # Errors
/// Returns the same errors as [mapsets], or [Error::Limit] for invalid page sizes
/// or searches over 512 bytes. Missing optional preview data leaves the set selectable.
pub fn mapset_page(
    root: &Path,
    query: &str,
    offset: usize,
    limit: usize,
    cancelled: impl FnMut() -> bool,
) -> Result<(Vec<MapsetPreview>, usize), Error> {
    if query.len() > 512 || !(1..=100).contains(&limit) {
        return Err(Error::Limit);
    }
    let query = query.trim().to_lowercase();
    mapset_page_matching(
        root,
        |label| query.is_empty() || label.to_lowercase().contains(&query),
        offset,
        limit,
        cancelled,
    )
}

/// Match a local catalog label before paging. Only the selected page requires
/// preview data. The caller can reuse its own offline search rules.
///
/// # Errors
/// Returns the same errors as [mapsets], or [Error::Limit] for invalid page sizes.
pub fn mapset_page_matching(
    root: &Path,
    mut matches: impl FnMut(&str) -> bool,
    offset: usize,
    limit: usize,
    cancelled: impl FnMut() -> bool,
) -> Result<(Vec<MapsetPreview>, usize), Error> {
    if !(1..=100).contains(&limit) {
        return Err(Error::Limit);
    }
    reader::snapshot(root, cancelled, |scratch, cancel| {
        let mut rows = Tables::open(reader::file(scratch)?, &mut *cancel)?.list()?;
        let mut stopped = false;
        rows.retain(|row| {
            stopped = stopped || cancel();
            !stopped && matches(&row.set.title)
        });
        if stopped {
            return Err(Error::Cancelled);
        }
        let total = rows.len();
        rows.sort_unstable_by(|a, b| {
            a.set
                .title
                .cmp(&b.set.title)
                .then_with(|| a.set.id.cmp(&b.set.id))
        });
        let rows: Vec<_> = rows.into_iter().skip(offset).take(limit).collect();
        Ok((preview_rows(scratch, rows, 65_536, cancel)?, total))
    })
}

/// Resolve one local set GUID from a fresh snapshot. A removed set yields None.
///
/// # Errors
/// Returns the same errors as [mapsets]. Duplicate identities and missing
/// file usages reject the snapshot. A missing file hash stays visible as None.
pub fn manifest(
    root: &Path,
    id: &str,
    cancelled: impl FnMut() -> bool,
) -> Result<Option<Manifest>, Error> {
    Ok(manifests(root, &HashSet::from([id]), cancelled)?.remove(id))
}

/// Read selected active set manifests from one private snapshot. Missing IDs
/// are absent from the result. No media file is opened.
///
/// # Errors
/// Rejects ambiguous membership, malformed data, more than 262144 usages,
/// aggregate metadata budget exhaustion or cancellation.
///
/// # Examples
/// ```no_run
/// let wanted = std::collections::HashSet::from(["01234567-89ab-4def-89ab-000000000001"]);
/// let manifests = osu_lazer::manifests(std::path::Path::new("fixture"), &wanted, || false);
/// ```
pub fn manifests(
    root: &Path,
    ids: &HashSet<&str>,
    cancelled: impl FnMut() -> bool,
) -> Result<HashMap<String, Manifest>, Error> {
    if ids.len() > MAX_MAPS || ids.iter().any(|id| id.len() > 36) {
        return Err(Error::Limit);
    }
    reader::snapshot(root, cancelled, |scratch, cancel| {
        Tables::open(reader::file(scratch)?, cancel)?.selected(ids)
    })
}

/// Active membership of a replay's exact chart in a single installation.
#[derive(Debug, PartialEq, Eq)]
pub enum ImportMap {
    /// Candidate store digest. The caller must also verify the actual file.
    Present(String),
    /// No active set with that online ID.
    Missing,
    /// Importing a replacement could discard other local difficulties.
    Conflict,
}

/// Probe a live game without taking ownership of its database.
/// # Errors
/// Rejects an unreadable, unsupported or changing Realm snapshot.
pub fn import_map(root: &Path, md5: &str, set: Option<u32>) -> Result<ImportMap, Error> {
    if !hash(md5, 32) {
        return Err(Error::Invalid);
    }
    crate::snapshot::observe(root, |file| {
        let mut db = Tables::open(file, || false)?;
        let mut active = HashSet::new();
        let mut conflict = false;
        db.sets.scan(&mut db.reader, MAX_MAPS, |p| {
            let deleted = p.flag("DeletePending")?;
            let ids = p.numbers("OnlineID")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                if !deleted.flag(i)? {
                    active.insert(key);
                    conflict |= Some(ids.get(i)?) == set.map(i64::from);
                }
            }
            Ok(())
        })?;
        let mut result = if conflict {
            ImportMap::Conflict
        } else {
            ImportMap::Missing
        };
        db.maps.scan(&mut db.reader, MAX_MAPS, |p| {
            let hashes = p.text("MD5Hash")?;
            let links = p.link("BeatmapSet")?;
            let digests = p.text("Hash")?;
            for i in 0..p.leaf.len() {
                if hashes
                    .optional(i)?
                    .is_some_and(|v| v.eq_ignore_ascii_case(md5))
                    && links.link(i)?.is_some_and(|key| active.contains(&key))
                {
                    let sha = digests
                        .optional(i)?
                        .filter(|v| hash(v, 64))
                        .ok_or(Error::Invalid)?;
                    result = ImportMap::Present(sha.to_owned());
                }
            }
            Ok(())
        })?;
        Ok(result)
    })
}
