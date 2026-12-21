//! Bounded skin metadata and targeted donor reads. Only opaque IDs and logical
//! member names cross the bridge. All reads start with the current native grant.

use super::{
    Files, assets, installed,
    studio::{
        BAD, Bundle, LARGE, MAX_ARCHIVE, Names, asset_name, read_file, read_verified, walk_folder,
    },
};
use crate::managed::{PICKER_BUSY, Reply, STORAGE, archive, folders, safe_error};
use score_engine::GameSource;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::Window;

const MAX_DONORS: usize = 32;
const MAX_MEMBERS: usize = 128;
const MAX_CATALOG_FILES: usize = 32_768;
const META_BYTES: usize = 8 << 20;
const INI_BYTES: usize = 64 << 10;
const BUDGET: &str = "Narrow the skin selection. Compare up to 32 skins and 128 assets at a time.";
const STALE: &str = installed::STALE;

/// Original filename and stored byte size of one asset in a donor skin.
#[derive(Serialize)]
pub struct StudioCatalogFile {
    name: String,
    bytes: u64,
}

/// Lightweight inventory keyed by the installed skin's opaque ID.
#[derive(Serialize)]
pub struct StudioCatalogEntry {
    id: String,
    files: Vec<StudioCatalogFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fps: Option<f64>,
}

enum Location {
    Folder(PathBuf),
    Archive(PathBuf),
    Lazer {
        revision: Vec<u8>,
        manifest: Vec<osu_lazer::NamedFile>,
    },
}

#[derive(Default)]
struct Cache {
    locations: BTreeMap<String, Location>,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));

fn scoped_id(id: &str) -> Reply<(&str, &str)> {
    let (scope, key) = id.split_once('/').ok_or(STALE)?;
    if id.len() > 112 || scope.is_empty() || key.is_empty() || key.contains('/') {
        return Err(STALE);
    }
    Ok((scope, key))
}

impl Cache {
    fn resolve(
        &mut self,
        sources: &[GameSource],
        ids: &[String],
        allow_partial: bool,
    ) -> Reply<()> {
        let mut groups: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
        for id in ids {
            let (scope, key) = scoped_id(id)?;
            groups.entry(scope).or_default().insert(key, id);
        }
        // Keep the selected donors and a small number of previous results for
        // auditions between catalog requests. Scope and revision are always
        // checked again when a cached entry is used.
        if self.locations.len() + ids.len() > 64 {
            self.locations.retain(|id, _| ids.contains(id));
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        for source in sources {
            let scope = source.id();
            let Some(selected) = groups.remove(scope.as_str()) else {
                continue;
            };
            let root = Path::new(&source.root);
            if !osu_media::pinned_directory(root) {
                for id in selected.values() {
                    self.locations.remove(*id);
                }
                continue;
            }
            let result = match source.kind.as_str() {
                "stable" => self.stable(root, selected),
                "lazer" => self.lazer(root, selected, deadline),
                _ => Err(STALE),
            };
            if let Err(error) = result {
                self.locations
                    .retain(|id, _| !scoped_id(id).is_ok_and(|(owner, _)| owner == scope));
                if !allow_partial || error == BUDGET {
                    return Err(error);
                }
            }
        }
        // A grant may have been removed since the previous request.
        for selected in groups.into_values() {
            for id in selected.into_values() {
                self.locations.remove(id);
            }
        }
        Ok(())
    }

    fn stable(&mut self, root: &Path, mut selected: BTreeMap<&str, &str>) -> Reply<()> {
        let base = root.join("Skins");
        selected.retain(|_, id| {
            let still_available = match self.locations.get(*id) {
                Some(Location::Folder(path)) => {
                    path.parent() == Some(base.as_path()) && osu_media::pinned_directory(path)
                }
                Some(Location::Archive(path)) => osu_media::safe_file(&base, path).is_some(),
                _ => false,
            };
            if !still_available {
                self.locations.remove(*id);
            }
            !still_available
        });
        if selected.is_empty() {
            return Ok(());
        }
        // Inventory the registered Skins directory only once for this source.
        for entry in installed::stable(root)? {
            let id = selected.remove(installed::stable_key(&entry.path).as_str());
            if let Some(id) = id {
                let location = if entry.folder {
                    Location::Folder(entry.path)
                } else if let Some(path) = osu_media::safe_file(&base, &entry.path) {
                    Location::Archive(path)
                } else {
                    continue;
                };
                self.locations.insert(id.to_owned(), location);
            }
            if selected.is_empty() {
                break;
            }
        }
        Ok(())
    }

    fn lazer(
        &mut self,
        root: &Path,
        mut selected: BTreeMap<&str, &str>,
        deadline: Instant,
    ) -> Reply<()> {
        let revision = osu_lazer::revision(root).map_err(|_| installed::UNREADABLE)?;
        selected.retain(|_, id| {
            if matches!(self.locations.get(*id), Some(Location::Lazer {revision: known, ..}) if known == &revision) {
                return false;
            }
            self.locations.remove(*id);
            true
        });
        if selected.is_empty() {
            return Ok(());
        }
        let requested: Vec<_> = selected.keys().copied().collect();
        let manifests = osu_lazer::skin_manifests(root, &requested, || Instant::now() >= deadline)
            .map_err(|_| installed::UNREADABLE)?;
        if osu_lazer::revision(root).map_err(|_| installed::UNREADABLE)? != revision {
            return Err(installed::UNREADABLE);
        }
        for (key, manifest) in manifests {
            if let Some(&id) = selected.get(key.as_str()) {
                self.locations.insert(
                    id.to_owned(),
                    Location::Lazer {
                        revision: revision.clone(),
                        manifest,
                    },
                );
            }
        }
        let names = self
            .locations
            .values()
            .fold(0, |count, location| match location {
                Location::Lazer { manifest, .. } => {
                    count + manifest.iter().map(|m| m.name.len()).sum::<usize>()
                }
                _ => count,
            });
        if names > META_BYTES {
            self.locations.clear();
            return Err(BUDGET);
        }
        Ok(())
    }
}

fn fps(bytes: &[u8]) -> Option<f64> {
    let (encoding, skip) = encoding_rs::Encoding::for_bom(bytes).unwrap_or((encoding_rs::UTF_8, 0));
    let (ini, _) = encoding.decode_without_bom_handling(bytes.get(skip..)?);
    let mut mania = false;
    let mut rate = None;
    for line in ini.lines() {
        let line = line.trim();
        if let Some((section, _)) = line.strip_prefix('[').and_then(|text| text.split_once(']')) {
            mania = section.eq_ignore_ascii_case("mania");
        } else if !mania
            && let Some((key, value)) = line.split_once(':')
            && key.trim().eq_ignore_ascii_case("AnimationFramerate")
        {
            rate = value.split("//").next()?.trim().parse::<f64>().ok();
        }
    }
    rate.filter(|rate| *rate > 0. && *rate <= 240.)
}

fn is_ini(name: &str) -> bool {
    name.rsplit('/')
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case("skin.ini"))
}

fn is_better_ini<T>(candidate: &str, current: &Option<(String, T)>) -> bool {
    is_ini(candidate)
        && current.as_ref().is_none_or(|(known, _)| {
            (candidate.split('/').count(), candidate) < (known.split('/').count(), known.as_str())
        })
}

fn catalog(id: &str, root: &Path, location: &Location) -> Reply<StudioCatalogEntry> {
    let mut files = Vec::new();
    let mut names = Names::default();
    let info = |path: &Path| fs::metadata(path).map_err(|_| BAD).map(|meta| meta.len());
    let rate = match location {
        Location::Folder(folder) => {
            let mut ini = None;
            walk_folder(folder, |name, path| {
                let name = names.file(name)?;
                let bytes = info(path)?;
                if bytes <= INI_BYTES as u64 && is_better_ini(&name, &ini) {
                    ini = Some((name.clone(), path.to_path_buf()));
                }
                files.push(StudioCatalogFile { name, bytes });
                Ok(())
            })?;
            ini.and_then(|(_, path)| read_file(&path, INI_BYTES).ok())
                .and_then(|data| fps(&data))
        }
        Location::Archive(path) => {
            let mut zip = archive::open_skin(path, MAX_ARCHIVE, assets::ENTRIES)?;
            let mut ini = None;
            for index in 0..zip.len() {
                let item = zip.by_index_raw(index).map_err(|_| BAD)?;
                let raw = archive::skin_name(&item)?;
                if raw.ends_with(['/', '\\']) {
                    continue;
                }
                let name = names.file(&raw)?;
                let bytes = item.size();
                if bytes <= INI_BYTES as u64 && is_better_ini(&name, &ini) {
                    ini = Some((name.clone(), index));
                }
                files.push(StudioCatalogFile { name, bytes });
            }
            ini.and_then(|(_, index)| archive::read_skin(&mut zip, index, INI_BYTES).ok())
                .and_then(|data| fps(&data))
        }
        Location::Lazer { manifest, .. } => {
            let mut ini = None;
            for file in manifest {
                let Some(hash) = file.hash.as_deref() else {
                    continue;
                };
                let Some(path) = osu_lazer::store_file(root, hash) else {
                    continue;
                };
                let bytes = info(&path)?;
                let name = names.file(&file.name)?;
                if bytes <= INI_BYTES as u64 && is_better_ini(&name, &ini) {
                    ini = Some((name.clone(), (path, hash)));
                }
                files.push(StudioCatalogFile { name, bytes });
            }
            ini.and_then(|(_, (path, hash))| read_verified(&path, hash, INI_BYTES).ok())
                .and_then(|data| fps(&data))
        }
    };
    files.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    Ok(StudioCatalogEntry {
        id: id.into(),
        files,
        fps: rate,
    })
}

fn members(root: &Path, location: &Location, names: &BTreeSet<String>) -> Reply<Files> {
    let mut bundle = Bundle::default();
    match location {
        Location::Folder(folder) => {
            for name in names {
                let path = folder.join(name);
                if let Some(confined) = osu_media::safe_file(folder, &path) {
                    bundle.push(name, |limit| read_file(&confined, limit))?;
                }
            }
        }
        Location::Archive(path) => {
            let mut zip = archive::open_skin(path, MAX_ARCHIVE, assets::ENTRIES)?;
            let mut work = 0_u64;
            for index in 0..zip.len() {
                let entry = zip.by_index_raw(index).map_err(|_| BAD)?;
                let raw = archive::skin_name(&entry)?;
                if raw.ends_with(['/', '\\']) {
                    continue;
                }
                let name = asset_name(&raw)?;
                if !names.contains(&name) {
                    continue;
                }
                work = work
                    .checked_add(entry.compressed_size())
                    .filter(|size| *size <= MAX_ARCHIVE)
                    .ok_or(LARGE)?;
                drop(entry);
                bundle.push(&name, |limit| archive::read_skin(&mut zip, index, limit))?;
            }
        }
        Location::Lazer { manifest, .. } => {
            for file in manifest {
                let name = asset_name(&file.name)?;
                if !names.contains(&name) {
                    continue;
                }
                let Some(hash) = file.hash.as_deref() else {
                    continue;
                };
                let Some(path) = osu_lazer::store_file(root, hash) else {
                    continue;
                };
                bundle.push(&name, |limit| read_verified(&path, hash, limit))?;
            }
        }
    }
    Ok(bundle.files)
}

/// List donor filenames and sizes without decoding skin assets.
///
/// # Errors
/// Returns a safe error for an inaccessible registry or oversized selection.
/// Donors that cannot be read or no longer exist are omitted.
#[tauri::command]
pub async fn studio_catalog(window: Window, ids: Vec<String>) -> Reply<Vec<StudioCatalogEntry>> {
    if ids.len() > MAX_DONORS {
        return Err(BUDGET);
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    folders(window, move |registry, _, _| {
        let mut cache = CACHE.lock().map_err(|_| PICKER_BUSY)?;
        let sources = registry.sources().map_err(safe_error(STORAGE))?;
        cache.resolve(&sources, &ids, true)?;
        let roots: BTreeMap<_, _> = sources
            .iter()
            .map(|source| (source.id(), Path::new(&source.root)))
            .collect();
        let mut visited = BTreeSet::new();
        let mut result = Vec::new();
        let mut file_count = 0;
        let mut name_bytes = 0;
        for id in ids {
            if !visited.insert(id.clone()) {
                continue;
            }
            let (scope, _) = scoped_id(&id)?;
            if let Some(location) = cache.locations.get(&id)
                && let Some(root) = roots.get(scope)
            {
                let Ok(row) = catalog(&id, root, location) else {
                    continue;
                };
                file_count += row.files.len();
                name_bytes += row.files.iter().map(|file| file.name.len()).sum::<usize>();
                if file_count > MAX_CATALOG_FILES || name_bytes > META_BYTES {
                    return Err(BUDGET);
                }
                result.push(row);
            }
        }
        Ok(result)
    })
    .await
}

/// Load only the named assets from one still-registered donor.
///
/// # Errors
/// Rejects unsupported paths, stale grants, changed file contents and work that
/// exceeds the native skin limits. Missing assets are omitted.
#[tauri::command]
pub async fn studio_members(window: Window, id: String, names: Vec<String>) -> Reply<Files> {
    let (scope, _) = scoped_id(&id)?;
    let scope = scope.to_owned();
    if names.len() > MAX_MEMBERS {
        return Err(BUDGET);
    }
    let names = names
        .iter()
        .map(|name| asset_name(name))
        .collect::<Reply<BTreeSet<_>>>()?;
    if names.is_empty() {
        return Ok(Files::new());
    }
    folders(window, move |registry, _, _| {
        let mut cache = CACHE.lock().map_err(|_| PICKER_BUSY)?;
        let sources = registry.sources().map_err(safe_error(STORAGE))?;
        let source = sources
            .iter()
            .find(|source| source.id() == scope)
            .ok_or(STALE)?;
        cache.resolve(&sources, std::slice::from_ref(&id), false)?;
        members(
            Path::new(&source.root),
            cache.locations.get(&id).ok_or(STALE)?,
            &names,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn stable_catalog_and_named_reads_bound_work_without_loading_unselected_files()
    -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(tmp.path())?;
        let folder = root.join("Skins").join("Fixture");
        fs::create_dir_all(folder.join("Nested"))?;
        fs::write(
            folder.join("skin.ini"),
            b"[General]\r\nAnimationFramerate: 24\r\n",
        )?;
        let asset = [7, 8, 9];
        fs::write(folder.join("Nested/Asset.PNG"), asset)?;
        fs::File::create(folder.join("Additional.png"))?.set_len(17 << 20)?;

        let source = GameSource {
            kind: "stable".into(),
            root: root.to_str().ok_or("test folder is not Unicode")?.into(),
            songs: None,
        };
        let id = format!("{}/{}", source.id(), installed::stable_key(&folder));
        let mut cache = Cache::default();
        cache.resolve(
            std::slice::from_ref(&source),
            std::slice::from_ref(&id),
            false,
        )?;
        let location = cache.locations.get(&id).ok_or(STALE)?;
        let result = catalog(&id, &root, location)?;
        assert_eq!(result.fps, Some(24.));
        assert_eq!(result.files.len(), 3);
        assert_eq!(result.files[0].bytes, 17 << 20);
        assert_eq!(result.files[1].name, "Nested/Asset.PNG");
        let selected = BTreeSet::from(["Nested/Asset.PNG".into(), "Missing.png".into()]);
        let files = members(&root, location, &selected)?;
        assert_eq!(
            files,
            Files::from([("Nested/Asset.PNG".into(), "BwgJ".into())])
        );
        assert!(asset_name("../other.txt").is_err());

        // Remove the grant and make sure a previously catalogued donor cannot
        // still be read through its cached location.
        cache.resolve(&[], std::slice::from_ref(&id), true)?;
        assert!(!cache.locations.contains_key(&id));
        Ok(())
    }

    #[test]
    fn bundled_archives_expose_case_preserved_sizes_and_requested_member_bytes()
    -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("Source.osk");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("Wrapper/Skin.ini", options)?;
        zip.write_all(b"AnimationFramerate: 60")?;
        zip.start_file("Wrapper/Cursor.PNG", options)?;
        zip.write_all(b"pixels")?;
        zip.finish()?;
        let location = Location::Archive(path);
        let row = catalog("fixture", tmp.path(), &location)?;
        assert_eq!(row.fps, Some(60.));
        assert_eq!(row.files[0].name, "Wrapper/Cursor.PNG");
        assert_eq!(row.files[0].bytes, 6);
        let files = members(
            tmp.path(),
            &location,
            &BTreeSet::from(["Wrapper/Cursor.PNG".into()]),
        )?;
        assert_eq!(
            files,
            Files::from([("Wrapper/Cursor.PNG".into(), "cGl4ZWxz".into())])
        );
        Ok(())
    }

    #[test]
    fn fps_uses_last_global_value_and_handles_unicode_bom() {
        let encoded: Vec<_> = "AnimationFramerate: 40\n[Mania]\nAnimationFramerate: 95"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut bytes = vec![255, 254];
        bytes.extend(encoded);
        assert_eq!(fps(&bytes), Some(40.));
        assert_eq!(fps(b"AnimationFramerate: -1"), None);
        assert_eq!(fps(b"AnimationFramerate: inf"), None);
    }
}
