//! Bounded local working copies. Never extract members to disk.
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
    rc::Rc,
};
use zip::{ZipWriter, write::SimpleFileOptions};

pub(super) type Files = BTreeMap<String, Rc<[u8]>>;
pub(super) type Result<T> = std::result::Result<T, &'static str>;
pub(super) const MEMBER: usize = 16 << 20;
const TOTAL: usize = 128 << 20;
const COUNT: usize = 4096;
const BAD: &str =
    "Cannot read this skin. Check for links, damaged files or unsupported compression.";
const LARGE: &str = "Skin limit reached (128 MiB total, 16 MiB per file, 4,096 entries).";
const NAME: &str = "Unsafe or conflicting skin file names.";
const WRITE: &str = "Choose a new .osk file outside game and source folders.";

// Refuse network/device paths, aliases and traversal before any filesystem access.
fn local(path: &Path) -> bool {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return false;
        }
        if path
            .components()
            .any(|c| matches!(c,Component::Normal(s) if s.as_encoded_bytes().contains(&b':')))
        {
            return false;
        }
    }
    true
}

pub(super) fn selected_asset(path: &Path) -> Result<Vec<u8>> {
    if !local(path) || !path.parent().is_some_and(osu_media::pinned_directory) {
        return Err(BAD);
    }
    osu_media::read_file(path, MEMBER).map_err(|_| "Choose a regular file up to 16 MiB.")
}

pub(super) fn valid(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
        return Err(NAME);
    }
    for part in name.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_uppercase();
        if part.is_empty()
            || part.len() > 255
            || part.ends_with([' ', '.'])
            || part.contains(['\\', '<', '>', ':', '"', '|', '?', '*'])
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || ["COM", "LPT"].iter().any(|p| {
                stem.strip_prefix(p)
                    .is_some_and(|s| s.chars().count() == 1 && s.chars().all(char::is_numeric))
            })
        {
            return Err(NAME);
        }
    }
    Ok(())
}

pub(super) fn check(files: &Files) -> Result<()> {
    if files.is_empty() {
        return Err("Choose a skin with at least one file.");
    }
    let mut paths = BTreeMap::new();
    let mut size = 0;
    for (name, data) in files {
        valid(name)?;
        size += data.len();
        if files.len() > COUNT || size > TOTAL || data.len() > MEMBER {
            return Err(LARGE);
        }
        for (i, _) in name.match_indices('/') {
            let parent = &name[..i];
            if paths
                .insert(parent.to_lowercase(), (parent, true))
                .is_some_and(|old| old != (parent, true))
            {
                return Err(NAME);
            }
        }
        if paths
            .insert(name.to_lowercase(), (name.as_str(), false))
            .is_some()
        {
            return Err(NAME);
        }
    }
    Ok(())
}

fn folder(
    root: &Path,
    dir: &Path,
    files: &mut Files,
    left: &mut usize,
    budget: &mut usize,
) -> Result<()> {
    for item in dir.read_dir().map_err(|_| BAD)? {
        *left = left.checked_sub(1).ok_or(LARGE)?;
        let path = item.map_err(|_| BAD)?.path();
        let rel = path.strip_prefix(root).map_err(|_| BAD)?;
        let name = rel
            .to_str()
            .ok_or(NAME)?
            .replace(std::path::MAIN_SEPARATOR, "/");
        valid(&name)?;
        if name.matches('/').count() > 32 {
            return Err(LARGE);
        }
        if osu_media::directory(&path).is_some() && osu_media::pinned_directory(&path) {
            folder(root, &path, files, left, budget)?;
        } else {
            let safe = osu_media::safe_file(root, rel).ok_or(BAD)?;
            let data = osu_media::read_file(&safe, MEMBER.min(*budget)).map_err(|_| BAD)?;
            *budget = budget.checked_sub(data.len()).ok_or(LARGE)?;
            files.insert(name, data.into());
        }
    }
    Ok(())
}

pub(super) fn load(path: &Path, is_folder: bool) -> Result<Files> {
    if !local(path) {
        return Err(BAD);
    }
    let mut files = Files::new();
    let mut budget = TOTAL;
    if is_folder {
        if !osu_media::pinned_directory(path) {
            return Err(BAD);
        }
        let root = osu_media::selected_directory(path).map_err(|_| BAD)?;
        let mut left = COUNT;
        folder(&root, &root, &mut files, &mut left, &mut budget)?;
    } else {
        if !path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("osk"))
            || !path.parent().is_some_and(osu_media::pinned_directory)
        {
            return Err(BAD);
        }
        let file = osu_media::open_file(path).map_err(|_| BAD)?;
        return unpack(score_engine::archive::open(file, 144 << 20, COUNT)?);
    }
    check(&files)?;
    Ok(files)
}

pub(super) fn unpack(mut archive: score_engine::archive::Archive) -> Result<Files> {
    let mut files = Files::new();
    let mut budget = TOTAL;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|_| BAD)?;
        let name = entry.name().replace('\\', "/");
        if entry.is_symlink() {
            return Err(NAME);
        }
        if entry.is_dir() {
            valid(name.trim_end_matches('/'))?;
            continue;
        }
        valid(&name)?;
        let size = usize::try_from(entry.size()).map_err(|_| LARGE)?;
        if size > MEMBER {
            return Err(LARGE);
        }
        budget = budget.checked_sub(size).ok_or(LARGE)?;
        let mut bytes = Vec::with_capacity(size);
        entry
            .take(size as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD)?;
        if bytes.len() != size || files.insert(name, bytes.into()).is_some() {
            return Err(BAD);
        }
    }
    check(&files)?;
    Ok(files)
}

pub(super) fn export(path: &Path, files: &Files, sources: &[std::path::PathBuf]) -> Result<()> {
    check(files)?;
    if !local(path) || !path.parent().is_some_and(osu_media::pinned_directory) {
        return Err(WRITE);
    }
    let leaf = path.file_name().and_then(|s| s.to_str()).ok_or(WRITE)?;
    valid(leaf)?;
    if !leaf.to_ascii_lowercase().ends_with(".osk") {
        return Err(WRITE);
    }
    let dir = osu_media::selected_directory(path.parent().ok_or(WRITE)?).map_err(|_| WRITE)?;
    if sources.iter().any(|source| {
        dir.ancestors()
            .any(|p| p == source || osu_media::matches_directory(source, p))
    }) || dir.ancestors().any(|p| {
        p.file_name().is_some_and(|s| {
            matches!(
                s.to_string_lossy().to_ascii_lowercase().as_str(),
                "osu!" | "osu" | "osu!lazer" | "osu!stable" | "skins" | "songs" | "replays"
            )
        }) || [
            "osu!.exe",
            "osu!.db",
            "scores.db",
            "collection.db",
            "client.realm",
            "osu!.app",
        ]
        .iter()
        .any(|n| p.join(n).try_exists().unwrap_or(true))
    }) {
        return Err(WRITE);
    }
    if path.try_exists().unwrap_or(true) {
        return Err(WRITE);
    }
    let guard = crate::destination::Guard::new(&dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|_| WRITE)?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    for (name, bytes) in files {
        zip.start_file(
            name.as_str(),
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(|_| WRITE)?;
        zip.write_all(bytes).map_err(|_| WRITE)?;
    }
    zip.finish()
        .map_err(|_| WRITE)?
        .sync_all()
        .map_err(|_| WRITE)?;
    score_engine::archive::open(
        temp.as_file().try_clone().map_err(|_| WRITE)?,
        144 << 20,
        COUNT,
    )?;
    if !osu_media::pinned_directory(&dir) {
        return Err(WRITE);
    }
    guard.check(&dir)?;
    temp.persist_noclobber(dir.join(leaf)).map_err(|_| WRITE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_names_and_aliases() {
        for name in [
            "../a",
            "AUX.png",
            "x/CON.txt",
            "foo:stream",
            "img//a",
            "LPT²",
            "a.",
        ] {
            assert!(valid(name).is_err());
        }
        let mut files = Files::new();
        files.insert("a".into(), Rc::from([1u8]));
        files.insert("A/b".into(), Rc::from([2u8]));
        assert!(check(&files).is_err());
    }
    #[test]
    fn refuse_game_and_source_paths() {
        let dir = tempfile::tempdir().expect("sandbox");
        let root = osu_media::selected_directory(dir.path()).expect("root");
        let out = root.join("skin.osk");
        let mut files = Files::new();
        files.insert("skin.ini".into(), Rc::from([42]));
        assert!(export(&out, &files, std::slice::from_ref(&root)).is_err());
        std::fs::write(root.join("scores.db"), []).expect("synthetic marker");
        assert!(export(&out, &files, &[]).is_err());
        assert!(!out.exists());
        assert!(!local(&root.join("..").join("skin.osk")));
        assert!(!local(Path::new("relative.osk")));
    }
    #[test]
    fn round_trip_and_no_clobber() {
        let dir = tempfile::tempdir().expect("temp");
        let out = dir.path().join("test.osk");
        let mut files = Files::new();
        files.insert("skin.ini".into(), Rc::from(b"[General]".as_slice()));
        files.insert("extra/file.bin".into(), Rc::from([0, 255]));
        export(&out, &files, &[]).expect("export");
        assert_eq!(load(&out, false).expect("read"), files);
        assert!(export(&out, &files, &[]).is_err());
    }
}
