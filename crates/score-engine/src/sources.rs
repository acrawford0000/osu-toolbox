use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// One configured game installation, possibly on an offline drive.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameSource {
    /// Client identifier, stable or lazer.
    pub kind: String,
    /// Absolute installation directory.
    pub root: String,
    /// Custom stable Songs location, if selected.
    pub songs: Option<String>,
}
impl GameSource {
    /// Exclude known music-only roots from game import choices. Keep
    /// disconnected drives in their original position until they return.
    #[must_use]
    pub fn score_destination(&self) -> bool {
        self.kind != "stable"
            || !music_only(Path::new(&self.root), self.songs.as_deref().map(Path::new))
    }

    /// Check for a readable database or music-only stable installation.
    /// An unavailable installation remains configured for a future retry.
    #[must_use]
    pub fn is_readable(&self) -> bool {
        self.check().is_ok()
    }

    pub(crate) fn available(&self) -> bool {
        osu_media::pinned_directory(Path::new(&self.root))
            && self
                .songs
                .as_deref()
                .is_none_or(|path| osu_media::pinned_directory(Path::new(path)))
    }
}
pub(crate) fn music_only(root: &Path, songs: Option<&Path>) -> bool {
    osu_media::directory(root).is_some()
        && std::fs::symlink_metadata(root.join("scores.db"))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        && (songs.and_then(osu_media::directory).is_some()
            || osu_media::directory(&root.join("Songs")).is_some()
            || osu_media::safe_file(root, Path::new("osu!.db")).is_some())
}
pub fn key(kind: &str, root: &Path) -> String {
    let full = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    pinned_key(kind, &full)
}

// Settings identities must remain stable while a drive is offline or an alias changes.
pub(super) fn pinned_key(kind: &str, full: &Path) -> String {
    #[cfg(windows)]
    let name = full
        .to_string_lossy()
        .replace("\\\\?\\", "")
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase();
    // A backslash is an ordinary filename character on Unix.
    #[cfg(not(windows))]
    let name = full.as_os_str().as_encoded_bytes();
    #[cfg(not(windows))]
    let name = name.strip_suffix(b"/").unwrap_or(name);
    format!("{kind}-{:x}", md5::compute(name))
}
pub fn value(c: &Connection, key: &str) -> Option<String> {
    checked_value(c, key).ok().flatten()
}

pub(super) fn checked_value(c: &Connection, key: &str) -> Result<Option<String>, String> {
    c.query_row("SELECT data FROM metadata WHERE key=?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(|e| e.to_string())
}
pub fn list(c: &Connection) -> Result<Vec<GameSource>, String> {
    if let Some(json) = checked_value(c, "game_sources")? {
        return serde_json::from_str(&json).map_err(|e| e.to_string());
    }
    let mut sources = Vec::new();
    for kind in ["stable", "lazer"] {
        if let Some(root) = checked_value(c, &format!("{kind}_root"))? {
            let songs = if kind == "stable" {
                checked_value(c, "stable_configuration")?
                    .and_then(|s| {
                        s.split_once('|').map(|(_, path)| {
                            path.rsplit_once("|catalog:")
                                .map_or(path, |(path, _)| path)
                                .to_owned()
                        })
                    })
                    .filter(|path| !path.is_empty())
            } else {
                None
            };
            sources.push(GameSource {
                kind: kind.into(),
                root,
                songs,
            });
        }
    }
    Ok(sources)
}
pub fn save(c: &Connection, sources: Vec<GameSource>) -> Result<Vec<GameSource>, String> {
    let mut normalized: Vec<GameSource> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for mut s in sources {
        if !matches!(s.kind.as_str(), "stable" | "lazer") || !Path::new(&s.root).is_absolute() {
            return Err("Each game source needs a client type and an absolute folder path".into());
        }
        s.songs = s.songs.filter(|p| !p.trim().is_empty());
        if s.kind == "lazer" {
            s.songs = None;
        }
        if let Some(p) = &s.songs
            && !Path::new(p).is_absolute()
        {
            return Err("Songs folders must be absolute paths".into());
        }
        if seen.insert(s.id()) {
            normalized.push(s);
        }
    }
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('game_sources',?1)",
        [serde_json::to_string(&normalized).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    Ok(normalized)
}
pub fn remember(
    c: &Connection,
    kind: &str,
    root: &Path,
    songs: Option<&Path>,
) -> Result<(), String> {
    let mut sources = list(c)?;
    let source = GameSource {
        kind: kind.into(),
        root: root.to_string_lossy().to_string(),
        songs: songs.map(|p| p.to_string_lossy().to_string()),
    };
    if let Some(old) = sources.iter_mut().find(|s| s.id() == source.id()) {
        *old = source;
    } else {
        sources.push(source);
    }
    save(c, sources)?;
    Ok(())
}
// Migrate the previous single-install fingerprints, then keep one set per install.
pub fn scope(c: &Connection, kind: &str, root: &Path) -> Result<String, String> {
    let id = key(kind, root);
    if value(c, &format!("{kind}_root")).is_some_and(|p| key(kind, Path::new(&p)) == id) {
        for field in ["stamp", "configuration"] {
            let old = format!("{kind}_{field}");
            if let Some(data) = value(c, &old) {
                c.execute(
                    "INSERT OR IGNORE INTO metadata VALUES(?1,?2)",
                    params![format!("{old}:{id}"), data],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(unix)]
    fn unix_paths_do_not_use_windows_separator_rules() {
        assert_ne!(
            key("stable", Path::new(r"/one\two")),
            key("stable", Path::new("/one/two"))
        );
        assert_eq!(
            key("stable", Path::new("/one/two/")),
            key("stable", Path::new("/one/two"))
        );
    }

    #[test]
    fn migrates_old_folders_and_saves_multiple_distinct_installs() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE metadata(key TEXT PRIMARY KEY,data TEXT NOT NULL)")
            .unwrap();
        let a = std::env::temp_dir().join("fixture-stable");
        let b = std::env::temp_dir().join("fixture-lazer");
        let extra = std::env::temp_dir().join("fixture-stable-two");
        for (key, root) in [("stable_root", &a), ("lazer_root", &b)] {
            c.execute(
                "INSERT INTO metadata VALUES(?1,?2)",
                params![key, root.to_string_lossy()],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO metadata VALUES('stable_stamp','old-fingerprint')",
            [],
        )
        .unwrap();
        let id = scope(&c, "stable", &a).unwrap();
        assert_eq!(
            value(&c, &format!("stable_stamp:{id}")).as_deref(),
            Some("old-fingerprint")
        );
        assert_eq!(list(&c).unwrap().len(), 2);
        remember(&c, "stable", &extra, None).unwrap();
        remember(&c, "stable", &extra.join(""), None).unwrap();
        assert_eq!(list(&c).unwrap().len(), 3);
        assert_ne!(key("stable", &a), key("stable", &extra));
        assert_ne!(key("stable", &a), key("lazer", &a));
        assert!(
            save(
                &c,
                vec![GameSource {
                    kind: "stable".into(),
                    root: "relative/path".into(),
                    songs: None
                }]
            )
            .is_err()
        );
        assert_eq!(
            list(&c).unwrap().len(),
            3,
            "invalid edits must not overwrite the saved list"
        );
        save(&c, vec![]).unwrap();
        assert!(
            list(&c).unwrap().is_empty(),
            "removed paths must not reappear from old settings"
        );
    }
    #[test]
    fn invalid_database_edits_preserve_previous_folders() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT)")
            .unwrap();
        let root = std::env::current_dir()
            .unwrap()
            .join("missing-score-explorer-fixture");
        remember(&db, "stable", &root, None).unwrap();
        for (kind, expected) in [("stable", "scores.db"), ("lazer", "client.realm")] {
            let draft = GameSource {
                kind: kind.into(),
                root: root.join("new").display().to_string(),
                songs: None,
            };
            let error = draft.check().unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
            assert_eq!(list(&db).unwrap()[0].root, root.display().to_string());
        }
        assert!(save(&db, vec![]).unwrap().is_empty());
    }
}
