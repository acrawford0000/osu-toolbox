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
pub struct MapsetPreview {
    /// Identity and display label.
    pub set: Mapset,
    /// Saved song title for a report-style heading.
    pub title: String,
    /// Saved artist, independent of punctuation in the title.
    pub artist: String,
    /// Username of the linked author of the representative difficulty.
    pub mapper: String,
    /// SHA-256 of the background in this set's own file list, if unambiguous.
    pub background: Option<String>,
}

struct Listing {
    set: Mapset,
    key: u64,
    metadata: Option<u64>,
}

struct DisplayMetadata {
    title: String,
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
                    key,
                    metadata,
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
    fn previews(&mut self, rows: &[Listing], result: &mut [MapsetPreview]) -> Result<(), Error> {
        let metadata = self
            .catalog
            .linked(&mut self.reader, &self.maps, "Metadata", false)?;
        let users = self
            .catalog
            .linked(&mut self.reader, &metadata, "Author", false)?;
        let wanted: HashSet<_> = rows.iter().filter_map(|row| row.metadata).collect();
        let mut details = HashMap::new();
        let mut authors = HashMap::new();
        metadata.scan(&mut self.reader, MAX_MAPS, |p| {
            if !p.leaf.keys.iter().any(|key| wanted.contains(key)) {
                return Ok(());
            }
            let author = p.link("Author")?;
            let background = p.text("BackgroundFile")?;
            let titles = p.text("Title")?;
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
                    details.insert(
                        key,
                        DisplayMetadata {
                            title: titles.optional(i)?.unwrap_or_default().trim().to_owned(),
                            artist: artists.optional(i)?.unwrap_or_default().trim().to_owned(),
                            author: user,
                            background: name.replace('\\', "/").to_lowercase(),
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
                        *author = name.trim().to_owned();
                    }
                }
            }
            Ok(())
        })?;
        let mut backgrounds = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            if let Some(meta) = row.metadata.and_then(|key| details.get(&key)) {
                result[i].title.clone_from(&meta.title);
                result[i].artist.clone_from(&meta.artist);
                if let Some(username) = meta.author.and_then(|key| authors.get(&key)) {
                    result[i].mapper.clone_from(username);
                }
                if !meta.background.is_empty() {
                    backgrounds.insert(row.key, (i, &meta.background));
                }
            }
        }
        if backgrounds.is_empty() {
            return Ok(());
        }
        let mut keys = Vec::new();
        let mut ranges = Vec::new();
        self.sets.scan(&mut self.reader, MAX_MAPS, |p| {
            if !p.leaf.keys.iter().any(|key| backgrounds.contains_key(key)) {
                return Ok(());
            }
            let lists = p.lists("Files")?;
            for i in 0..p.leaf.len() {
                if let Some(&(index, name)) = backgrounds.get(&p.leaf.keys[i]) {
                    let usages = p.file_keys(&lists, i)?;
                    if usages.len() <= 16_384 && keys.len() + usages.len() <= 65_536 {
                        let start = keys.len();
                        keys.extend(usages);
                        ranges.push((index, name, start..keys.len()));
                    }
                }
            }
            Ok(())
        })?;
        let files = self.files(&keys)?;
        for (index, name, range) in ranges {
            let mut matches = files[range]
                .iter()
                .filter(|f| f.name.replace('\\', "/").to_lowercase() == *name);
            if let Some(file) = matches.next()
                && matches.next().is_none()
            {
                result[index].background.clone_from(&file.hash);
            }
        }
        Ok(())
    }

    fn selected(mut self, id: &str) -> Result<Option<Manifest>, Error> {
        let mut selected = None;
        self.sets.scan(&mut self.reader, MAX_MAPS, |p| {
            let ids = p.ids()?;
            let deleted = p.flag("DeletePending")?;
            for (i, &key) in p.leaf.keys.iter().enumerate() {
                if !deleted.flag(i)? && uuid(&ids.data, i)? == id {
                    if selected.is_some() {
                        return Err(Error::Invalid);
                    }
                    let lists = p.lists("Files")?;
                    let usages = p.file_keys(&lists, i)?;
                    if usages.len() > 16_384 {
                        return Err(Error::Limit);
                    }
                    selected = Some((key, usages));
                }
            }
            Ok(())
        })?;
        let Some((set, keys)) = selected else {
            return Ok(None);
        };
        let mut difficulties = Vec::new();
        let mut seen = HashSet::new();
        self.maps.scan(&mut self.reader, MAX_MAPS, |p| {
            let sets = p.link("BeatmapSet")?;
            let mut selected = Vec::new();
            for i in 0..p.leaf.len() {
                if sets.link(i)? == Some(set) {
                    selected.push(i);
                }
            }
            if selected.is_empty() {
                return Ok(());
            }
            let ids = p.ids()?;
            let names = p.text("DifficultyName")?;
            let hashes = p.text("Hash")?;
            for i in selected {
                let id = uuid(&ids.data, i)?;
                if !seen.insert(id.clone()) {
                    return Err(Error::Invalid);
                }
                let name = names.optional(i)?.unwrap_or_default();
                if name.len() > 4096 || difficulties.len() >= 1024 {
                    return Err(Error::Limit);
                }
                difficulties.push(Difficulty {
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
        let files = self.files(&keys)?;
        Ok(Some(Manifest {
            id: id.to_owned(),
            files,
            difficulties,
        }))
    }

    fn files(&mut self, keys: &[u64]) -> Result<Vec<NamedFile>, Error> {
        let usages = self
            .catalog
            .linked(&mut self.reader, &self.sets, "Files", true)?;
        let files = self
            .catalog
            .linked(&mut self.reader, &usages, "File", false)?;
        let wanted: HashSet<_> = keys.iter().copied().collect();
        let mut by_key = HashMap::new();
        let mut remaining = 8_usize << 20;
        let mut hashes = HashMap::new();
        usages.scan(&mut self.reader, MAX_FILES, |p| {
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
        files.scan(&mut self.reader, MAX_FILES, |p| {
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
    reader::snapshot(root, cancelled, |scratch, cancel| {
        let mut rows = Tables::open(reader::file(scratch)?, &mut *cancel)?.list()?;
        if !query.is_empty() {
            rows.retain(|row| row.set.title.to_lowercase().contains(&query));
        }
        let total = rows.len();
        rows.sort_unstable_by(|a, b| {
            a.set
                .title
                .cmp(&b.set.title)
                .then_with(|| a.set.id.cmp(&b.set.id))
        });
        let rows: Vec<_> = rows.into_iter().skip(offset).take(limit).collect();
        let mut result: Vec<_> = rows
            .iter()
            .map(|row| MapsetPreview {
                set: row.set.clone(),
                title: String::new(),
                artist: String::new(),
                mapper: String::new(),
                background: None,
            })
            .collect();
        if !rows.is_empty() {
            // A reader rejects revisiting nodes as possible cycles. Read the
            // selected columns with a fresh cursor on the same private copy.
            let mut tables = Tables::open(reader::file(scratch)?, cancel)?;
            match tables.previews(&rows, &mut result) {
                // A missing optional table or damaged media link does not
                // invalidate the already checked list of saved mapsets.
                Ok(()) | Err(Error::Schema | Error::Invalid | Error::Limit) => {}
                Err(error) => return Err(error),
            }
        }
        Ok((result, total))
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
    reader::snapshot(root, cancelled, |scratch, cancel| {
        Tables::open(reader::file(scratch)?, cancel)?.selected(id)
    })
}
