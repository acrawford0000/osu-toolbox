//! Safe map and skin selections for the native desktop host.
use super::Reply;
pub(super) use score_engine::archive::{Archive, ArchiveReader};
use std::{borrow::Cow, fs::File, io::Read, path::Path};
use zip::{HasZipMetadata, read::ZipFile};
const INVALID: &str = "This archive is damaged, encrypted or unsupported.";
const LARGE: &str = "This archive has too many files or exceeds the size limit.";

pub(super) fn open(path: &Path, limit: u64, entries: usize) -> Reply<Archive> {
    let file = osu_media::open_file(path).map_err(|_| "Could not open the selected archive.")?;
    open_file(file, limit, entries, false)
}

pub(super) fn open_skin(path: &Path, limit: u64, entries: usize) -> Reply<Archive> {
    let file = osu_media::open_file(path).map_err(|_| "Could not open the selected archive.")?;
    open_skin_file(file, limit, entries)
}

pub(super) fn open_skin_file(file: File, limit: u64, entries: usize) -> Reply<Archive> {
    open_file(file, limit, entries, true)
}

/// Stable .osk exports can use Windows-932 for filenames without the ZIP
/// UTF-8 flag. Respect explicit Unicode names before trying that fallback.
pub(super) fn skin_name<'a>(file: &'a ZipFile<'_, ArchiveReader>) -> Reply<Cow<'a, str>> {
    if file.get_metadata().is_utf8 {
        return std::str::from_utf8(file.name_raw())
            .map(Cow::Borrowed)
            .map_err(|_| INVALID);
    }
    if file.name_raw().is_ascii() {
        return Ok(Cow::Borrowed(file.name()));
    }
    Ok(encoding_rs::SHIFT_JIS
        .decode_without_bom_handling_and_without_replacement(file.name_raw())
        .unwrap_or_else(|| Cow::Borrowed(file.name())))
}

fn open_file(file: File, limit: u64, entries: usize, skin: bool) -> Reply<Archive> {
    let mut archive = score_engine::archive::open(file, limit, entries)?;
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|_| INVALID)?;
        let logical = if skin {
            skin_name(&entry)?
        } else {
            Cow::Borrowed(entry.name())
        };
        let name = logical.trim_end_matches(['/', '\\']);
        let enclosed = if skin {
            !name
                .split(['/', '\\'])
                .any(|part| matches!(part, "." | ".."))
        } else {
            entry.enclosed_name().is_some()
        };
        if entry.is_symlink() || !enclosed || osu_media::relative_asset(name).is_none() {
            return Err("This archive contains an unsafe path or link.");
        }
    }
    Ok(archive)
}

// Callers also bound aggregate expansion across their selected entries.
pub(super) fn read(archive: &mut Archive, index: usize, limit: usize) -> Reply<Vec<u8>> {
    read_member(archive, index, limit, false)
}

pub(super) fn read_skin(archive: &mut Archive, index: usize, limit: usize) -> Reply<Vec<u8>> {
    read_member(archive, index, limit, true)
}

fn read_member(archive: &mut Archive, index: usize, limit: usize, skin: bool) -> Reply<Vec<u8>> {
    let file = archive.by_index(index).map_err(|_| INVALID)?;
    let regular = if skin {
        !skin_name(&file)?.ends_with(['/', '\\']) && !file.is_symlink()
    } else {
        file.is_file()
    };
    if !regular || file.size() > limit as u64 || file.compressed_size() > 64 << 20 {
        return Err(LARGE);
    }
    let declared = usize::try_from(file.size()).map_err(|_| LARGE)?;
    let mut bytes = Vec::with_capacity(declared);
    file.take(declared as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() != declared {
        return Err(INVALID);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn limits_directory_and_member_sizes_and_rejects_unsafe_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("map.osz");
        for name in ["map.osu", "../hidden.osu", "C:\\private.osu"] {
            let mut writer = zip::ZipWriter::new(File::create(&path)?);
            writer.start_file(name, zip::write::SimpleFileOptions::default())?;
            writer.write_all(b"abcde")?;
            drop(writer.finish()?);
            assert!(open(&path, 1, 10).is_err());
            assert!(open(&path, 1000, 0).is_err());
            if name == "map.osu" {
                let mut archive = open(&path, 1000, 1)?;
                assert!(read(&mut archive, 0, 4).is_err());
                assert_eq!(read(&mut archive, 0, 5)?, b"abcde");
            } else {
                assert!(open(&path, 1000, 1).is_err());
            }
        }
        Ok(())
    }
}
