//! CollectionManager v8 interchange and osu!stable collection.db import. See docs/collection-manager.md
//! for the pinned wire reference and deliberately excluded metadata.
use super::MAX_ENTRIES;
use crate::{FolderRegistry, Profile, ReplayDestination};
use flate2::{Compression, bufread::GzDecoder, write::GzEncoder};
use std::{
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_FILE: usize = 16 << 20;
const MAX_BODY: usize = 32 << 20;
const MAX_COLLECTIONS: usize = 1000;
const INVALID: &str = "Damaged .osdb file. Check the original backup.";
const LIMIT: &str =
    "Backup exceeds 16 MiB on disk, 32 MiB expanded, 1,000 collections or 100,000 entries.";
const WRITE: &str = "Could not save the backup. Check free space and folder permissions.";
const FOLDER: &str = "Choose an available folder outside your game installations.";
const MINIMAL: &str = "o!dm8min";
const FOOTER: &str = "By Piotrekol";
type Result<T> = std::result::Result<T, &'static str>;

/// Ordered membership only. No paths, player identifiers or comments.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub struct Preview {
    /// Name as stored, before editing.
    pub name: String,
    /// Exact revisions, including repetitions and uninstalled maps.
    pub hashes: Vec<String>,
}

fn check(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        return Err("Exchange canceled. No backup or copy was created.");
    }
    Ok(())
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        self.0.split_off(..n).ok_or(INVALID)
    }
    fn int(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| INVALID)?,
        ))
    }
    fn number(&mut self) -> Result<f64> {
        let n = f64::from_le_bytes(self.take(8)?.try_into().map_err(|_| INVALID)?);
        n.is_finite().then_some(n).ok_or(INVALID)
    }
    fn count(&mut self, remaining: &mut usize) -> Result<usize> {
        let n = usize::try_from(self.int()?).map_err(|_| INVALID)?;
        *remaining = remaining.checked_sub(n).ok_or(LIMIT)?;
        Ok(n)
    }
    // BinaryWriter strings use a 7-bit encoded UTF-8 byte count.
    fn text(&mut self) -> Result<&'a str> {
        let mut len = 0;
        for shift in [0, 7, 14] {
            let b = self.take(1)?[0];
            len |= usize::from(b & 127) << shift;
            if b < 128 {
                if len > 65536 || (shift > 0 && b == 0) {
                    return Err(INVALID);
                }
                return std::str::from_utf8(self.take(len)?).map_err(|_| INVALID);
            }
        }
        Err(INVALID)
    }
    fn hash(&mut self) -> Result<String> {
        let hash = self.text()?;
        osu_source::revision_md5(hash)
            .ok_or("A beatmap has no valid MD5. Nothing was imported.")?;
        Ok(hash.to_ascii_lowercase())
    }
}

/// Read one native selection without extracting files or consulting game data.
///
/// # Errors
/// Rejects changed files, unsupported versions, invalid records and oversized archives.
pub fn preview(path: &Path, stop: &AtomicBool) -> Result<Vec<Preview>> {
    check(stop)?;
    let stable = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("db"));
    if !path.is_absolute()
        || !(stable
            || path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("osdb")))
    {
        return Err("Select a local .osdb or osu!stable collection.db backup.");
    }
    let bytes = osu_media::read_file(path, MAX_FILE).map_err(|e| {
        if e.kind() == std::io::ErrorKind::FileTooLarge {
            LIMIT
        } else {
            "Could not read the selected collection backup."
        }
    })?;
    if stable {
        decode_stable(&bytes, stop)
    } else {
        decode(&bytes, stop)
    }
}

fn check_name(name: &str) -> Result<()> {
    if name.len() > 1024 || name.contains(char::is_control) {
        return Err("Invalid collection name in backup.");
    }
    Ok(())
}

fn decode_stable(bytes: &[u8], stop: &AtomicBool) -> Result<Vec<Preview>> {
    check(stop)?;
    let lists = osu_stable::collections_bytes(bytes)
        .map_err(|_| "Choose a valid osu!stable collection.db backup.")?
        .collections;
    check(stop)?;
    if lists.is_empty() {
        return Err("This backup contains no collections.");
    }
    if lists.len() > MAX_COLLECTIONS {
        return Err(LIMIT);
    }
    // Apply the tighter exchange budget before allocating any display strings.
    let mut remaining = MAX_ENTRIES as usize;
    for list in &lists {
        check_name(&list.name)?;
        if list.empty_slots != 0 {
            return Err("A collection contains an entry without an MD5. Nothing was imported.");
        }
        remaining = remaining.checked_sub(list.hashes.len()).ok_or(LIMIT)?;
    }
    let mut out = Vec::with_capacity(lists.len());
    for list in lists {
        let mut hashes = Vec::with_capacity(list.hashes.len());
        for hash in list.hashes {
            check(stop)?;
            hashes.push(format!("{:032x}", u128::from_be_bytes(hash)));
        }
        out.push(Preview {
            name: list.name,
            hashes,
        });
    }
    check(stop)?;
    Ok(out)
}

fn decode(bytes: &[u8], stop: &AtomicBool) -> Result<Vec<Preview>> {
    check(stop)?;
    let mut header = Reader(bytes);
    let version = header.text()?;
    if !matches!(version, "o!dm8" | MINIMAL) {
        return Err("Choose a CollectionManager v8 full or minimal .osdb backup.");
    }
    let mut gzip = GzDecoder::new(header.0);
    let mut body = Vec::new();
    let mut buffer = [0u8; 16384];
    loop {
        check(stop)?;
        let n = gzip.read(&mut buffer).map_err(|_| INVALID)?;
        if n == 0 {
            break;
        }
        if body.len() + n > MAX_BODY {
            return Err(LIMIT);
        }
        body.extend_from_slice(&buffer[..n]);
    }
    let mut r = Reader(&body);
    if !gzip.into_inner().is_empty()
        || r.text()? != version
        || !(-657435.0..2958466.0).contains(&r.number()?)
    {
        return Err(INVALID);
    }
    r.text()?;
    let mut available = MAX_COLLECTIONS;
    let count = r.count(&mut available)?;
    if count == 0 {
        return Err("This backup contains no collections.");
    }
    let mut remaining = MAX_ENTRIES as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        check(stop)?;
        let name = r.text()?;
        check_name(name)?;
        r.int()?;
        let mut hashes = Vec::new();
        for _ in 0..r.count(&mut remaining)? {
            check(stop)?;
            r.take(8)?;
            if version != MINIMAL {
                r.text()?;
                r.text()?;
                r.text()?;
            }
            hashes.push(r.hash()?);
            r.text()?;
            r.take(1)?;
            r.number()?;
        }
        for _ in 0..r.count(&mut remaining)? {
            check(stop)?;
            hashes.push(r.hash()?);
        }
        out.push(Preview {
            name: name.into(),
            hashes,
        });
    }
    if r.text()? != FOOTER || !r.0.is_empty() {
        return Err(INVALID);
    }
    check(stop)?;
    Ok(out)
}

fn text(out: &mut Vec<u8>, value: &str) {
    let mut len = value.len();
    while len >= 128 {
        out.push((len as u8 & 127) | 128);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(value.as_bytes());
}

fn encode(copy: &super::Copy, stop: &AtomicBool) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    text(&mut body, MINIMAL);
    let date = copy.version.saved_at as f64 / 86_400_000.0 + 25569.0;
    body.extend(date.to_le_bytes());
    text(&mut body, "osu! Toolbox");
    body.extend(1i32.to_le_bytes());
    text(&mut body, &copy.version.name);
    body.extend((-1i32).to_le_bytes());
    body.extend(0i32.to_le_bytes());
    body.extend(copy.version.count.to_le_bytes());
    for hash in &copy.hashes {
        check(stop)?;
        text(&mut body, hash);
    }
    text(&mut body, FOOTER);
    let mut out = Vec::new();
    text(&mut out, MINIMAL);
    let mut gzip = GzEncoder::new(out, Compression::fast());
    for chunk in body.chunks(16384) {
        check(stop)?;
        gzip.write_all(chunk).map_err(|_| WRITE)?;
    }
    gzip.finish().map_err(|_| WRITE)
}

impl Profile {
    /// Export a verified immutable version into a native-selected folder.
    ///
    /// # Errors
    /// Refuses unsafe folders, collisions, failed verification, cancellation and I/O errors.
    pub fn export_osdb(
        &self,
        registry: &FolderRegistry,
        folder: &Path,
        id: &str,
        version: u32,
        stop: &AtomicBool,
    ) -> Result<String> {
        let dest = ReplayDestination::select(registry, folder).map_err(|_| FOLDER)?;
        check(stop)?;
        let copy = self
            .collection_copy(id, version)
            .map_err(|_| "Could not verify the saved version.")?;
        let bytes = encode(&copy, stop)?;
        let name = format!("collection-{}-v{version}.osdb", &copy.version.id[..8]);
        check(stop)?;
        dest.check(registry).map_err(|_| FOLDER)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dest.path).map_err(|_| WRITE)?;
        tmp.write_all(&bytes)
            .and_then(|()| tmp.as_file().sync_all())
            .map_err(|_| WRITE)?;
        dest.check(registry).map_err(|_| FOLDER)?;
        check(stop)?;
        tmp.persist_noclobber(dest.path.join(&name)).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "Backup already exists. Choose another folder."
            } else {
                WRITE
            }
        })?;
        Ok(name)
    }
}
