//! Worker-side skin discovery for the native viewer. Only labels and list IDs reach Slint.

use replay_renderer::skin::{self, Skin};
use score_engine::FolderRegistry;
use std::{
    ffi::OsString,
    fs,
    path::Path,
    time::{Duration, Instant},
};

const LIMIT: usize = 4096;
const SETTINGS: &str = "Could not read game folders. Check Settings and try again.";
const STALE: &str = "This skin is no longer available. Refresh the skin list.";
const UNAVAILABLE: &str = "Could not read installed skins. Check your game folders and try again.";

enum Key {
    Stable(OsString),
    Lazer { guid: String, name: String },
}

struct Entry {
    installation: String,
    key: Key,
    label: String,
    folded: String,
}

impl Entry {
    fn lazer(installation: &str, row: osu_lazer::SkinInfo) -> Self {
        let name = if row.name.is_empty() {
            "Unnamed skin".into()
        } else {
            row.name
        };
        let label = if row.author.is_empty() {
            format!("{name} · lazer")
        } else {
            format!("{name} · {} · lazer", row.author)
        };
        Self::new(installation, Key::Lazer { guid: row.id, name }, label)
    }

    fn new(installation: &str, key: Key, label: String) -> Self {
        Self {
            installation: installation.into(),
            key,
            folded: label.to_lowercase(),
            label,
        }
    }
}

/// A bounded snapshot of installed skin names and their selection keys.
pub struct Skins {
    registry: FolderRegistry,
    entries: Vec<Entry>,
}

impl Skins {
    /// List skins in the same game folders approved in Settings.
    ///
    /// # Errors
    /// Returns a displayable error if settings or all configured sources are inaccessible.
    pub fn scan(stop: &std::sync::atomic::AtomicBool) -> Result<Self, &'static str> {
        let base = crate::data_root().ok_or(SETTINGS)?;
        if !osu_media::pinned_directory(&base) {
            return Err(SETTINGS);
        }
        let shared = toolbox_storage::shared_home(&base);
        Self::registered(FolderRegistry::open(&shared).map_err(|_| SETTINGS)?, stop)
    }

    fn registered(
        registry: FolderRegistry,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<Self, &'static str> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut entries = Vec::new();
        let mut unavailable = false;
        for source in registry.sources().map_err(|_| SETTINGS)? {
            if entries.len() == LIMIT
                || stop.load(std::sync::atomic::Ordering::Relaxed)
                || Instant::now() >= deadline
            {
                break;
            }
            let root = Path::new(&source.root);
            if !osu_media::pinned_directory(root) {
                unavailable = true;
                continue;
            }
            let id = source.id();
            let result = match source.kind.as_str() {
                "stable" => stable(root, &id, &mut entries, deadline, stop),
                "lazer" => osu_lazer::skins(root, || {
                    stop.load(std::sync::atomic::Ordering::Relaxed) || Instant::now() >= deadline
                })
                .map(|rows| {
                    let remaining = LIMIT - entries.len();
                    entries.extend(
                        rows.into_iter()
                            .take(remaining)
                            .map(|row| Entry::lazer(&id, row)),
                    );
                })
                .map_err(|_| UNAVAILABLE),
                _ => Err(UNAVAILABLE),
            };
            // An offline installation should not hide the other client's skins.
            unavailable |= result.is_err();
        }
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Skin scan cancelled.");
        }
        if entries.is_empty() && unavailable {
            return Err(UNAVAILABLE);
        }
        entries.sort_by(|a, b| a.folded.cmp(&b.folded));
        Ok(Self { registry, entries })
    }

    /// Return up to 100 matches with IDs scoped to this scan, independent of filtering.
    #[must_use]
    #[cfg(test)]
    pub fn search(&self, q: &str) -> Vec<(usize, String)> {
        self.page(q, 0).into_iter().take(100).collect()
    }
    pub fn page(&self, q: &str, offset: usize) -> Vec<(usize, String)> {
        let query = q.trim().to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.folded.contains(&query))
            .skip(offset)
            .take(101)
            .map(|(id, entry)| (id, entry.label.clone()))
            .collect()
    }

    /// Resolve the selected skin against current installation grants before decoding.
    ///
    /// # Errors
    /// Rejects invalid IDs, revoked grants, redirected folders and unreadable skins.
    pub fn load(&self, id: usize) -> Result<Skin, &'static str> {
        let entry = self.entries.get(id).ok_or(STALE)?;
        let source = self
            .registry
            .sources()
            .map_err(|_| SETTINGS)?
            .into_iter()
            .find(|source| source.id() == entry.installation)
            .ok_or(STALE)?;
        let root = Path::new(&source.root);
        if !osu_media::pinned_directory(root) {
            return Err(STALE);
        }
        match (&entry.key, source.kind.as_str()) {
            (Key::Stable(name), "stable") => {
                let base = root.join("Skins");
                if !osu_media::pinned_directory(&base) {
                    return Err(STALE);
                }
                // Only an original directory entry, never a search string or display label.
                skin::stable(&base.join(name))
            }
            (Key::Lazer { guid, name }, "lazer") => {
                let mut skin = skin::lazer(root, guid)?;
                skin.name.clone_from(name);
                Ok(skin)
            }
            _ => Err(STALE),
        }
    }
}

fn stable(
    root: &Path,
    id: &str,
    entries: &mut Vec<Entry>,
    deadline: Instant,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<(), &'static str> {
    let base = root.join("Skins");
    if !osu_media::pinned_directory(&base) {
        return Err(UNAVAILABLE);
    }
    let folders = fs::read_dir(&base).map_err(|_| UNAVAILABLE)?;
    for folder in folders.take(LIMIT) {
        if entries.len() == LIMIT
            || stop.load(std::sync::atomic::Ordering::Relaxed)
            || Instant::now() >= deadline
        {
            break;
        }
        let folder = folder.map_err(|_| UNAVAILABLE)?;
        if !osu_media::pinned_directory(&folder.path()) {
            continue;
        }
        let key = folder.file_name();
        let name: String = key
            .to_string_lossy()
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        entries.push(Entry::new(id, Key::Stable(key), format!("{name} · stable")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_engine::Installation;

    #[test]
    fn filtered_ids_load_only_while_the_installation_is_registered()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let registry = FolderRegistry::open(&temp.path().join("settings"))?;
        let game = temp.path().join("private-installation");
        let folder = game.join("Skins/Étoile");
        fs::create_dir_all(&folder)?;
        fs::write(game.join("scores.db"), b"fixture")?;
        fs::write(folder.join("skin.ini"), b"[General]\nName: Test")?;
        fs::create_dir(game.join("Skins/Another"))?;
        fs::write(game.join("Skins/ignored.txt"), b"fixture")?;
        registry.add(Installation::Stable(&game, None), true)?;
        let grant = registry.sources()?.first().ok_or("missing grant")?.id();

        let skins = Skins::registered(registry, &std::sync::atomic::AtomicBool::default())?;
        assert_eq!(skins.search("").len(), 2);
        assert_eq!(skins.search(" ÉTOI "), vec![(1, "Étoile · stable".into())]);
        assert_eq!(skins.load(1)?.name, "Test");
        assert!(skins.load(usize::MAX).is_err());
        fs::rename(&folder, folder.with_file_name("Moved"))?;
        assert!(skins.load(1).is_err());
        fs::rename(folder.with_file_name("Moved"), &folder)?;
        skins.registry.remove_source(&grant)?;
        assert_eq!(skins.load(1).err(), Some(STALE));
        Ok(())
    }

    #[test]
    fn author_search_reaches_beyond_the_first_hundred() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let skins = Skins {
            registry: FolderRegistry::open(temp.path())?,
            entries: (0..120)
                .map(|n| {
                    Entry::lazer(
                        "fixture",
                        osu_lazer::SkinInfo {
                            id: format!("private-key-{n}"),
                            name: format!("Skin {n}"),
                            author: format!("Creator {n}"),
                        },
                    )
                })
                .collect(),
        };
        assert_eq!(skins.search("").len(), 100);
        assert_eq!(
            skins.search("creator 119"),
            vec![(119, "Skin 119 · Creator 119 · lazer".into())]
        );
        Ok(())
    }
}
