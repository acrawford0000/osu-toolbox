//! Lossless skin copy and export for Studio. Preview normalization is separate.

use super::{Files, assets, installed, is_archive};
use crate::managed::viewer::drops::{SkinInput, check_parent, studio_input};
use crate::managed::{
    LOCAL_ONLY, PICKER_BUSY, Reply, STORAGE, archive, blocking, folders, safe_error,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Seek, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};
use tauri::{Manager, Window};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub(super) const BAD: &str =
    "Could not read all skin files. Check that the skin is available and contains no links.";
const UNSAFE: &str =
    "Use portable relative file names. This skin contains an unsafe or conflicting file name.";
pub(super) const LARGE: &str = "This skin exceeds 128 MiB total, 4,096 files or 16 MiB per file.";
const OUTPUT: &str =
    "Could not export the skin. Choose a writable destination outside your game folders.";

const MAX: usize = 128 << 20;
// Stored .osk entries also need room for both ZIP headers and file names.
// Keep this allowance separate from the expanded skin budget.
pub(super) const MAX_ARCHIVE: u64 = MAX as u64 + (16 << 20);
const MEMBER: usize = 16 << 20;
const ENTRIES: usize = assets::ENTRIES;
pub(in crate::managed) const MAX_SELECTION: usize = 128;
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "wav", "mp3", "ogg"];
static READING: Mutex<()> = Mutex::new(());

pub(super) fn asset_name(name: &str) -> Reply<String> {
    if name.len() > 1024 || name.chars().any(char::is_control) {
        return Err(UNSAFE);
    }
    let name = name.replace('\\', "/");
    for part in name.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let reserved = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
        if part.is_empty()
            || part.len() > 255
            || part.ends_with([' ', '.'])
            || part.contains(['<', '>', ':', '"', '|', '?', '*'])
            || reserved
        {
            return Err(UNSAFE);
        }
    }
    Ok(name)
}

#[derive(Default)]
pub(super) struct Names {
    nodes: BTreeMap<String, (String, bool)>,
}

impl Names {
    pub(super) fn file(&mut self, raw: &str) -> Reply<String> {
        let name = asset_name(raw)?;
        for (index, _) in name.match_indices('/') {
            let parent = &name[..index];
            match self.nodes.entry(parent.to_lowercase()) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert((parent.to_owned(), true));
                }
                std::collections::btree_map::Entry::Occupied(entry)
                    if entry.get().0 == parent && entry.get().1 => {}
                _ => return Err(UNSAFE),
            }
        }
        if self
            .nodes
            .insert(name.to_lowercase(), (name.clone(), false))
            .is_some()
        {
            return Err(UNSAFE);
        }
        Ok(name)
    }
}

#[derive(Default)]
pub(super) struct Bundle {
    names: Names,
    pub(super) files: Files,
    used: usize,
}

impl Bundle {
    pub(super) fn push(
        &mut self,
        raw: &str,
        read: impl FnOnce(usize) -> Reply<Vec<u8>>,
    ) -> Reply<()> {
        if self.files.len() == ENTRIES {
            return Err(LARGE);
        }
        let name = self.names.file(raw)?;
        let remaining = (MAX - self.used).min(MEMBER);
        let bytes = read(remaining)?;
        if bytes.len() > remaining {
            return Err(LARGE);
        }
        self.used += bytes.len();
        self.files.insert(name, STANDARD.encode(bytes));
        Ok(())
    }

    fn finish(self) -> Reply<Files> {
        if self.files.is_empty() {
            Err("No skin files were found.")
        } else {
            Ok(self.files)
        }
    }
}

pub(super) fn read_file(path: &Path, limit: usize) -> Reply<Vec<u8>> {
    osu_media::read_file(path, limit).map_err(|error| {
        if error.kind() == ErrorKind::FileTooLarge {
            LARGE
        } else {
            BAD
        }
    })
}

pub(super) fn load_folder(root: &Path) -> Reply<Files> {
    let mut bundle = Bundle::default();
    walk_folder(root, |name, path| {
        bundle.push(name, |limit| read_file(path, limit))
    })?;
    bundle.finish()
}

pub(super) fn walk_folder(
    root: &Path,
    mut visit: impl FnMut(&str, &Path) -> Reply<()>,
) -> Reply<()> {
    let mut stack = vec![(root.to_path_buf(), String::new())];
    let mut visited = 0;
    while let Some((directory, prefix)) = stack.pop() {
        if !osu_media::pinned_directory(&directory) {
            return Err(BAD);
        }
        for file in fs::read_dir(directory).map_err(|_| BAD)? {
            let file = file.map_err(|_| BAD)?;
            visited += 1;
            if visited > ENTRIES {
                return Err(LARGE);
            }
            let kind = file.file_type().map_err(|_| BAD)?;
            let filename = file.file_name();
            let name = asset_name(&format!("{prefix}{}", filename.to_str().ok_or(UNSAFE)?))?;
            if kind.is_dir() {
                stack.push((file.path(), format!("{name}/")));
            } else if kind.is_file() {
                let path = osu_media::safe_file(root, &file.path()).ok_or(BAD)?;
                visit(&name, &path)?;
            } else {
                return Err(BAD);
            }
        }
    }
    Ok(())
}

fn load_archive(path: &Path) -> Reply<Files> {
    let mut archive = archive::open_skin(path, MAX_ARCHIVE, ENTRIES)?;
    let mut bundle = Bundle::default();
    let mut compressed_work = 0_u64;
    for i in 0..archive.len() {
        let item = archive.by_index_raw(i).map_err(|_| BAD)?;
        let name = archive::skin_name(&item)?;
        if name.ends_with(['/', '\\']) {
            asset_name(name.trim_end_matches(['/', '\\']))?;
            continue;
        }
        // An archive can point several entries at the same compressed
        // range. Bound the total read work as well as the physical file.
        compressed_work = compressed_work
            .checked_add(item.compressed_size())
            .filter(|work| *work <= MAX_ARCHIVE)
            .ok_or(LARGE)?;
        let name = name.into_owned();
        drop(item);
        bundle.push(&name, |limit| archive::read_skin(&mut archive, i, limit))?;
    }
    bundle.finish()
}

// Only an explicit native folder selection may resolve a linked root. Stored
// installation paths are already canonical and checked by the installed resolver.
pub(super) fn load(path: &Path, folder: bool) -> Reply<Files> {
    if folder {
        let root = osu_media::selected_directory(path).map_err(|_| BAD)?;
        load_folder(&root)
    } else if is_archive(path) {
        load_archive(path)
    } else {
        Err(BAD)
    }
}

pub(super) fn load_lazer(root: &Path, manifest: Vec<osu_lazer::NamedFile>) -> Reply<Files> {
    if manifest.len() > ENTRIES {
        return Err(LARGE);
    }
    let mut bundle = Bundle::default();
    for file in manifest {
        let hash = file.hash.ok_or(BAD)?;
        let path = osu_lazer::store_file(root, &hash).ok_or(BAD)?;
        bundle.push(&file.name, |limit| read_verified(&path, &hash, limit))?;
    }
    bundle.finish()
}

pub(super) fn read_verified(path: &Path, hash: &str, limit: usize) -> Reply<Vec<u8>> {
    let bytes = read_file(path, limit)?;
    if !hash.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(&bytes))) {
        return Err("An installed skin asset has changed or is damaged.");
    }
    Ok(bytes)
}

/// Copy original files from an installed skin or a native .osk or folder selection.
///
/// # Errors
/// Rejects unreadable files, links, ambiguous file names and over-limit skins.
#[tauri::command]
pub async fn studio_import(
    window: Window,
    id: Option<String>,
    folder: bool,
) -> Reply<Option<Files>> {
    if let Some(id) = id {
        return installed::load_studio_id(window, id).await.map(Some);
    }
    blocking(window, move |state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let picker = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Import an osu! skin");
        let selection = if folder {
            picker.blocking_pick_folder()
        } else {
            picker
                .add_filter("osu! skin", &["osk"])
                .blocking_pick_file()
        };
        let Some(selection) = selection else {
            return Ok(None);
        };
        let _reading = READING.try_lock().map_err(|_| PICKER_BUSY)?;
        load(&selection.into_path().map_err(|_| LOCAL_ONLY)?, folder).map(Some)
    })
    .await
}

fn extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    EXTENSIONS.contains(&ext.as_str()).then_some(ext)
}

fn loose(paths: Vec<PathBuf>, dropped: bool) -> Reply<Files> {
    let _reading = READING.try_lock().map_err(|_| PICKER_BUSY)?;
    if paths.is_empty() || paths.len() > MAX_SELECTION {
        return Err("Select up to 128 images or sounds at a time.");
    }
    let mut bundle = Bundle::default();
    for path in paths {
        if dropped {
            check_parent(&path)?;
        }
        let ext = extension(&path).ok_or("Choose still images or WAV, OGG and MP3 sounds.")?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(UNSAFE)?;
        bundle.push(name, |limit| {
            let bytes = read_file(&path, limit)?;
            let valid = match ext.as_str() {
                "png" | "jpg" | "jpeg" | "webp" => {
                    assets::still_image(&ext, &bytes)
                        && imagesize::blob_size(&bytes).is_ok_and(|size| {
                            (1..=8192).contains(&size.width) && (1..=8192).contains(&size.height)
                        })
                }
                "wav" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"),
                "ogg" => bytes.starts_with(b"OggS"),
                "mp3" => {
                    bytes.starts_with(b"ID3")
                        || bytes.starts_with(&[0xff])
                            && bytes.get(1).is_some_and(|b| b & 0xe0 == 0xe0)
                }
                _ => false,
            };
            if valid {
                Ok(bytes)
            } else {
                Err("Choose a valid still image or sound file.")
            }
        })?;
    }
    bundle.finish()
}

/// Choose original still images or sound files using the native multi-file picker.
///
/// # Errors
/// Rejects unreadable files, unsupported types, animation and over-limit selections.
#[tauri::command]
pub async fn studio_assets(window: Window) -> Reply<Option<Files>> {
    blocking(window, |state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let Some(paths) = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Choose skin assets")
            .add_filter("Skin assets", EXTENSIONS)
            .blocking_pick_files()
        else {
            return Ok(None);
        };
        paths
            .into_iter()
            .map(|path| path.into_path().map_err(|_| LOCAL_ONLY))
            .collect::<Reply<Vec<_>>>()
            .and_then(|paths| loose(paths, false))
            .map(Some)
    })
    .await
}

pub(in crate::managed) fn asset_drop_names(paths: &[PathBuf]) -> Option<Vec<String>> {
    let mut names = Names::default();
    paths
        .iter()
        .map(|path| {
            extension(path)?;
            if path.is_dir() {
                return None;
            }
            names.file(path.file_name()?.to_str()?).ok()
        })
        .collect()
}

// A skin folder is a lossless import, including unrelated files alongside
// skin assets. Avoid copying arbitrary dropped directories into a working copy.
fn dropped_folder(path: &Path) -> Reply<Files> {
    if !osu_media::pinned_directory(path) {
        return Err(BAD);
    }
    for entry in fs::read_dir(path).map_err(|_| BAD)?.take(ENTRIES) {
        let entry = entry.map_err(|_| BAD)?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if (assets::config(&name).is_some() || assets::gameplay(&name).is_some())
            && entry.file_type().map_err(|_| BAD)?.is_file()
        {
            return load_folder(path);
        }
    }
    Err(
        "Drop a folder containing skin.ini, skininfo.json or gameplay assets. For other skins, use Open folder.",
    )
}

/// Consume a confirmed Studio skin or loose file selection without exposing paths.
///
/// # Errors
/// Rejects expired grants, unsupported assets and unreadable files.
#[tauri::command]
pub async fn studio_drop(window: Window, token: u32) -> Reply<Files> {
    blocking(window, move |state, _| match studio_input(state, token)? {
        SkinInput::Assets(paths) => loose(paths, true),
        SkinInput::Archive(path) => {
            let _reading = READING.try_lock().map_err(|_| PICKER_BUSY)?;
            check_parent(&path)?;
            load(&path, false)
        }
        SkinInput::Folder(path) => {
            let _reading = READING.try_lock().map_err(|_| PICKER_BUSY)?;
            dropped_folder(&path)
        }
    })
    .await
}

fn encode_archive(writer: impl Write + Seek, files: &Files) -> Reply<()> {
    if files.is_empty() || files.len() > ENTRIES {
        return Err(LARGE);
    }
    let mut remaining = MAX;
    let mut names = Names::default();
    let mut archive = zip::ZipWriter::new(writer);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (raw, encoded) in files {
        let name = names.file(raw)?;
        let limit = remaining.min(MEMBER);
        if encoded.len() > base64::encoded_len(limit, true).ok_or(LARGE)? {
            return Err(LARGE);
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| "The draft contains damaged asset data.")?;
        if bytes.len() > limit {
            return Err(LARGE);
        }
        remaining -= bytes.len();
        archive.start_file(&name, options).map_err(|_| OUTPUT)?;
        archive.write_all(&bytes).map_err(|_| OUTPUT)?;
    }
    archive.finish().map_err(|_| OUTPUT)?;
    Ok(())
}

fn within(dir: &Path, root: &Path) -> bool {
    dir.starts_with(root)
        || root
            .canonicalize()
            .is_ok_and(|resolved| dir.starts_with(resolved))
        || same_file::Handle::from_path(root).is_ok_and(|protected| {
            dir.ancestors().any(|parent| {
                osu_media::matches_directory(root, parent)
                    || same_file::Handle::from_path(parent).is_ok_and(|actual| actual == protected)
            })
        })
}

#[derive(PartialEq, Eq)]
struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
}

fn existing(path: &Path) -> Reply<Option<Stamp>> {
    match path.symlink_metadata() {
        Ok(_) => {
            let file = osu_media::open_file(path).map_err(|_| OUTPUT)?;
            let metadata = file.metadata().map_err(|_| OUTPUT)?;
            Ok(Some(Stamp {
                length: metadata.len(),
                modified: metadata.modified().ok(),
                created: metadata.created().ok(),
            }))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(OUTPUT),
    }
}

fn save(window: &Window, mut path: PathBuf, files: &Files, protected: &[PathBuf]) -> Reply<bool> {
    if path.extension().is_none() {
        path.set_extension("osk");
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(UNSAFE)?;
    asset_name(name)?;
    if !is_archive(&path) {
        return Err("Choose a filename ending in .osk.");
    }
    let directory = path.parent().ok_or(LOCAL_ONLY)?;
    let directory = osu_media::selected_directory(directory).map_err(|_| OUTPUT)?;
    if protected.iter().any(|root| within(&directory, root))
        || directory.ancestors().any(|path| {
            ["osu!.db", "scores.db", "client.realm"]
                .iter()
                .any(|name| path.join(name).is_file())
        })
    {
        return Err(OUTPUT);
    }
    let destination = directory.join(name);
    let before = existing(&destination)?;
    if before.is_some()
        && !window
            .dialog()
            .message(format!("Replace {name} with the exported skin?"))
            .title("Replace skin archive?")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNo)
            .parent(window)
            .blocking_show()
    {
        return Ok(false);
    }

    persist_verified(&directory, &destination, files, before).map(|()| true)
}

fn persist_verified(
    directory: &Path,
    destination: &Path,
    files: &Files,
    before: Option<Stamp>,
) -> Reply<()> {
    let mut pending = tempfile::NamedTempFile::new_in(directory).map_err(|_| OUTPUT)?;
    encode_archive(pending.as_file_mut(), files)?;
    pending.as_file().sync_all().map_err(|_| OUTPUT)?;
    let copy = pending.as_file().try_clone().map_err(|_| OUTPUT)?;
    archive::open_skin_file(copy, MAX_ARCHIVE, ENTRIES).map_err(|_| OUTPUT)?;
    if !osu_media::pinned_directory(directory) || existing(destination)? != before {
        return Err("The destination changed during export. Choose it again.");
    }
    if before.is_some() {
        pending.persist(destination).map_err(|_| OUTPUT)?;
    } else {
        pending.persist_noclobber(destination).map_err(|_| OUTPUT)?;
    }
    Ok(())
}

/// Save a portable .osk to a native destination after any overwrite confirmation.
///
/// # Errors
/// Rejects invalid draft assets, unsafe destinations, and failed or concurrent writes.
#[tauri::command]
pub async fn studio_export(window: Window, name: String, files: Files) -> Reply<bool> {
    if files.is_empty() || files.len() > ENTRIES {
        return Err(LARGE);
    }
    let name = if name.len() <= 128 && !name.contains(['/', '\\']) && asset_name(&name).is_ok() {
        format!("{name}.osk")
    } else {
        "Skin.osk".into()
    };
    folders(window, move |registry, state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let Some(selection) = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Export a copy of the skin")
            .add_filter("osu! skin", &["osk"])
            .set_file_name(name)
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let mut protected = Vec::new();
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        protected.push(toolbox_storage::shared_home(&home));
        protected.push(home);
        for source in registry.sources().map_err(safe_error(STORAGE))? {
            protected.push(source.root.into());
            protected.extend(source.songs.into_iter().map(PathBuf::from));
        }
        save(
            window,
            selection.into_path().map_err(|_| LOCAL_ONLY)?,
            &files,
            &protected,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_skin_budget_accepts_128_mib_and_stops_at_the_next_byte() {
        let mut skin = Bundle {
            used: (128 << 20) - 1,
            ..Bundle::default()
        };
        assert_eq!(
            skin.push("last.png", |limit| {
                assert_eq!(limit, 1);
                Ok(vec![1])
            }),
            Ok(())
        );
        assert_eq!(skin.push("extra.png", |_| Ok(vec![1])), Err(LARGE));
    }

    #[test]
    fn export_replaces_only_the_confirmed_archive() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let directory = osu_media::selected_directory(temp.path())?;
        let path = directory.join("saved.osk");
        let previous = b"previous contents";
        fs::write(&path, previous)?;
        let broken = Files::from([("skin.ini".into(), "invalid base64".into())]);
        assert!(persist_verified(&directory, &path, &broken, existing(&path)?).is_err());
        assert_eq!(fs::read(&path)?, previous);

        let valid = Files::from([("skin.ini".into(), STANDARD.encode("Name: Example"))]);
        let approved = existing(&path)?;
        let updated = b"an external edit changed the destination";
        fs::write(&path, updated)?;
        assert!(persist_verified(&directory, &path, &valid, approved).is_err());
        assert_eq!(fs::read(&path)?, updated);

        persist_verified(&directory, &path, &valid, existing(&path)?)?;
        assert_eq!(load_archive(&path)?, valid);
        Ok(())
    }

    #[test]
    fn dropped_folder_requires_a_skin_and_retains_unknown_members()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = osu_media::selected_directory(temp.path())?;
        fs::write(path.join("notes.txt"), "example")?;
        assert!(dropped_folder(&path).is_err());
        fs::write(path.join("Skin.INI"), "[General]\nName: Example")?;
        assert_eq!(
            dropped_folder(&path)?["notes.txt"],
            STANDARD.encode("example")
        );
        Ok(())
    }

    #[test]
    fn lossless_folder_to_zip_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let skin = tmp.path().join("input");
        fs::create_dir_all(skin.join("Sub"))?;
        let ini = b"\xef\xbb\xbf[Mania]\r\nKeys: 4\r\n// comment\r\n[Mania]\nKeys: 7\n";
        fs::write(skin.join("Skin.ini"), ini)?;
        fs::write(skin.join("Sub/file.png"), b"original bytes")?;
        fs::write(skin.join("Sub/file@2x.png"), b"HD bytes")?;
        fs::write(skin.join("Sub/unknown"), [])?;
        fs::write(
            skin.join("Sub/embedded"),
            b"Raw bytes PK\x05\x06 from another format",
        )?;
        fs::write(skin.join("MainHUDComponents.json"), b"{\"unknown\":[1,2]}")?;
        let files = load(&skin, true)?;
        assert_eq!(STANDARD.decode(&files["Skin.ini"])?, ini);
        assert_eq!(files["Sub/unknown"], "");
        let destination = tmp.path().join("draft.osk");
        encode_archive(fs::File::create(&destination)?, &files)?;
        assert_eq!(load(&destination, false)?, files);
        assert!(!files.contains_key("Sub"));
        Ok(())
    }

    #[test]
    fn imports_stable_legacy_names_and_explicit_utf8_names()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Cursor;

        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("old.osk");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("ab.png", options)?;
        writer.write_all(b"image bytes")?;
        writer.start_file("cd", options)?;
        writer.write_all(b"extensionless")?;
        writer.start_file("同じ.png", options)?;
        writer.write_all(b"Unicode")?;
        let mut bytes = writer.finish()?.into_inner();
        let name_locations =
            |needle: &[u8]| memchr::memmem::find_iter(&bytes, needle).collect::<Vec<_>>();
        let names = name_locations(b"ab.png");
        let no_extension = name_locations(b"cd");
        assert_eq!(names.len(), 2);
        assert_eq!(no_extension.len(), 2);
        for offset in names.into_iter().chain(no_extension) {
            // 表 ends with a 0x5c code unit. It is part of the name, not a
            // ZIP path separator when interpreted using Windows-932.
            bytes[offset..offset + 2].copy_from_slice(b"\x95\x5c");
        }
        fs::write(&path, bytes)?;
        let files = load_archive(&path)?;
        assert_eq!(STANDARD.decode(&files["表.png"])?, b"image bytes");
        assert_eq!(STANDARD.decode(&files["表"])?, b"extensionless");
        assert_eq!(STANDARD.decode(&files["同じ.png"])?, b"Unicode");
        encode_archive(fs::File::create(&path)?, &files)?;
        assert_eq!(load_archive(&path)?, files);
        Ok(())
    }

    #[test]
    fn registered_game_directories_and_aliases_are_protected()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("RegisteredRoot");
        let nested = root.join("Skins");
        fs::create_dir_all(&nested)?;
        let nested = nested.canonicalize()?;
        assert!(within(&nested, &root));
        assert!(!within(&temp.path().canonicalize()?, &root));
        let lower = temp.path().join("registeredroot");
        if lower.is_dir() {
            assert!(within(&nested, &lower));
        }
        Ok(())
    }

    #[test]
    fn validates_lazer_members_and_keeps_their_original_paths()
    -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let bytes = b"{\"Legacy\":{}}";
        let digest = format!("{:x}", Sha256::digest(bytes));
        let store = root.join("files").join(&digest[..1]).join(&digest[..2]);
        fs::create_dir_all(&store)?;
        let stored = store.join(&digest);
        fs::write(&stored, bytes)?;
        let rows = vec![osu_lazer::NamedFile {
            name: "Sub/SkinInfo.json".into(),
            hash: Some(digest),
        }];
        assert_eq!(
            load_lazer(&root, rows.clone())?["Sub/SkinInfo.json"],
            STANDARD.encode(bytes)
        );
        fs::write(stored, b"changed")?;
        assert!(load_lazer(&root, rows).is_err());
        Ok(())
    }

    #[test]
    fn rejects_unsafe_windows_and_posix_names_before_export() {
        for path in [
            "",
            ".",
            "../x.png",
            "nested/../../x",
            "/x",
            "c:x",
            "NUL.txt",
            "COM¹.jpg",
            "aub.",
            "folder /a",
            "dir//skin.ini",
            "\\?\\X",
            "x.png:stream",
        ] {
            assert_eq!(asset_name(path), Err(UNSAFE), "accepted {path:?}");
        }
        for conflict in [["Skin.ini", "skin.ini"], ["foo", "foo/bar"], ["A/a", "a/b"]] {
            let files = conflict
                .map(|k| (k.into(), String::new()))
                .into_iter()
                .collect();
            assert_eq!(
                encode_archive(std::io::Cursor::new(Vec::new()), &files),
                Err(UNSAFE)
            );
        }
    }
}
