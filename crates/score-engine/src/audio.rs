//! Read-only track lookup from indexed beatmaps and per-client fallback catalogs.

use crate::{maps, sources};
use osu_media::{relative_asset, safe_file};
use rusqlite::{Connection, OpenFlags, params};
use std::path::{Path, PathBuf};

/// Maximum compressed track size accepted for native song playback.
pub const MAX_TRACK_BYTES: usize = 32 << 20;

/// Check a candidate song's size and file signature, including extensionless lazer media.
#[must_use]
pub fn is_track(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_TRACK_BYTES
        && (bytes.starts_with(b"ID3")
            || bytes.starts_with(b"OggS")
            || bytes.starts_with(b"fLaC")
            || matches!(bytes, [0xff, sync, ..] if sync & 0xe0 == 0xe0)
            || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"))
            || bytes.get(4..12) == Some(b"ftypM4A "))
}

impl crate::Profile {
    /// Read a selected play's local track without disclosing its storage path.
    ///
    /// A missing track returns `None`. The playback client decodes the media.
    ///
    /// # Errors
    /// Rejects unknown plays, changed or oversized files and unrecognized media.
    pub fn track_bytes(&self, id: &str) -> Result<Option<Vec<u8>>, crate::Error> {
        self.check_folders()?;
        let Some(track) = track_details(&self.path, id)? else {
            return Ok(None);
        };
        Self::read_audio(&track.path)
    }

    /// Read one local audio file by its exact difficulty revision, even without any play.
    ///
    /// # Errors
    /// Rejects invalid IDs, missing permissions, oversized files or unknown media.
    pub fn song_bytes(&self, id: &str) -> Result<Option<Vec<u8>>, crate::Error> {
        if osu_source::revision_md5(id).is_none() {
            return Err("Invalid song reference".to_string().into());
        }
        self.check_folders()?;
        let db = self.read_published(false)?;
        if let Some(path) = indexed_path(&db, id)? {
            return Self::read_audio(&path);
        }
        // A recovered track may only exist in this host's private index.
        let local = self.music_reader()?;
        if crate::catalog::has_private_roots(&local)?
            && let Some(path) = indexed_path(&local, id)?
        {
            return Self::read_audio(&path);
        }
        Ok(None)
    }

    fn read_audio(path: &Path) -> Result<Option<Vec<u8>>, crate::Error> {
        let bytes = osu_media::read_file(path, MAX_TRACK_BYTES)?;
        // Lazer stores files by hash without an extension. An untrusted map's
        // audio reference alone must not turn a file into a media response.
        if is_track(&bytes) {
            Ok(Some(bytes))
        } else {
            Err(crate::Error::Operation("Unrecognized audio file".into()))
        }
    }
}

fn indexed_path(db: &Connection, hash: &str) -> Result<Option<PathBuf>, String> {
    let roots = maps::media_roots(db)?;
    maps::find_cached(db, &hash.to_ascii_lowercase(), |map| {
        maps::resolve_cached(&roots, Some(&map.root), Path::new(map.audio.as_ref()?))
    })
}

#[cfg(test)]
pub fn track(path: &Path, id: &str) -> Result<Option<PathBuf>, String> {
    track_details(path, id).map(|track| track.map(|track| track.path))
}

/// Verified file location and display name for an installed song.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct Track {
    /// Canonical path within a configured song folder or lazer file store.
    pub path: PathBuf,
    /// Artist and song name taken from the matching score.
    pub title: String,
}

/// Resolve one track with a read-only connection and without scanning audio files.
pub fn track_details(path: &Path, id: &str) -> Result<Option<Track>, String> {
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    c.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|e| e.to_string())?;
    crate::catalog::overlay::attach(&c, path)?;
    let (hash, artist, name): (String, Option<String>, Option<String>) = c
        .query_row(
            "SELECT json_extract(data,'$.mapHash'), json_extract(data,'$.artist'), json_extract(data,'$.title') FROM scores WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "This score is no longer in the library".to_string())?;
    let name = name
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Beatmap audio".into());
    let title = match artist.filter(|artist| !artist.is_empty()) {
        Some(artist) => format!("{artist} – {name}"),
        None => name,
    };
    let track = |path| Ok(Some(Track { path, title }));
    if let Some(file) = indexed_path(&c, &hash)? {
        return track(file);
    }
    let indexed: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM beatmap_files WHERE present=1 LIMIT 1)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    for source in sources::list(&c)?.into_iter().filter(|s| s.available()) {
        if source.kind == "stable" {
            if indexed {
                continue;
            }
            let root = PathBuf::from(&source.root);
            let songs = source
                .songs
                .as_ref()
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("Songs"));
            let Some(catalog) = safe_file(&root, Path::new("osu!.db")) else {
                continue;
            };
            let Ok(list) = osu_stable::catalog(&catalog) else {
                continue;
            };
            for map in list.beatmaps.iter().filter(|m| {
                m.hash
                    .as_deref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(&hash))
            }) {
                if let Some(folder) = map.folder_name.as_deref().and_then(relative_asset)
                    && let Some(audio) = map.audio.as_deref().and_then(relative_asset)
                    && let Some(file) = safe_file(&songs, &folder.join(audio))
                {
                    return track(file);
                }
            }
        } else if source.kind == "lazer"
            && let Ok(mut q) =
                c.prepare("SELECT path FROM audio_files WHERE hash=?1 AND source_key=?2")
        {
            let install = sources::key("lazer", Path::new(&source.root));
            if let Ok(rows) = q.query_map(params![hash, install], |r| r.get::<_, String>(0)) {
                for file in rows.flatten() {
                    if let Some(file) =
                        safe_file(&PathBuf::from(&source.root).join("files"), Path::new(&file))
                    {
                        return track(file);
                    }
                }
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;

    #[test]
    fn falls_back_to_checked_stable_catalog_without_building_an_index() {
        let fixture = tempfile::tempdir().expect("temporary audio library");
        let root = fixture.path();
        let cache = root.join("library.sqlite");
        let songs = root.join("custom");
        let file = songs.join("set").join("audio.mp3");
        std::fs::create_dir_all(songs.join("set")).unwrap();
        std::fs::write(&file, b"fixture song").unwrap();
        let c = library::db(&cache).unwrap();
        sources::remember(&c, "stable", root, Some(&songs)).unwrap();
        let hash = "fd504c8ed931e77a3dcfce8330f23a40";
        let score = serde_json::json!({"mapHash":hash,"artist":"Artist","title":"Song"});
        c.execute(
            "INSERT INTO scores VALUES('one',?1,NULL)",
            [score.to_string()],
        )
        .unwrap();

        // One osu!.db entry with zero timing points, star ratings and objects.
        let mut catalog = 20191106_u32.to_le_bytes().to_vec();
        catalog.extend([0; 14]);
        catalog.extend(1_u32.to_le_bytes());
        catalog.extend([0; 6]);
        catalog.extend(b"\x0b\x09audio.mp3\x0b\x20");
        catalog.extend(hash.bytes());
        catalog.extend([0; 1 + 1 + 6 + 8 + 24 + 16 + 12 + 4 + 12]);
        catalog.extend([9; 4]); // grades
        catalog.extend([0; 6 + 1 + 2 + 2 + 1 + 1 + 8 + 1]);
        catalog.extend(b"\x0b\x03set");
        catalog.extend([0; 8 + 5 + 5 + 4]); // date, settings, permissions
        let db = root.join("osu!.db");
        std::fs::write(&db, &catalog).unwrap();
        let track = track_details(&cache, "one")
            .unwrap()
            .expect("catalog match");
        assert_eq!(track.title, "Artist – Song");
        assert_eq!(track.path, file.canonicalize().unwrap());

        catalog.pop();
        std::fs::write(&db, &catalog).unwrap();
        assert!(track_details(&cache, "one").unwrap().is_none());
    }

    #[test]
    fn resolves_audio_from_the_second_install_and_rejects_escaped_paths() {
        let fixture = tempfile::tempdir().expect("temporary music library");
        let root = fixture.path();
        let first = root.join("first");
        let second = root.join("second");
        std::fs::create_dir_all(first.join("files")).unwrap();
        std::fs::create_dir_all(second.join("files")).unwrap();
        let file = second.join("files/audio");
        std::fs::write(&file, b"fixture audio").unwrap();
        let profile = crate::Profile::open(root).unwrap();
        let path = profile.database().to_owned();
        let c = library::db(&path).unwrap();
        sources::save(
            &c,
            vec![
                sources::GameSource {
                    kind: "lazer".into(),
                    root: first.to_string_lossy().into(),
                    songs: None,
                },
                sources::GameSource {
                    kind: "lazer".into(),
                    root: second.to_string_lossy().into(),
                    songs: None,
                },
            ],
        )
        .unwrap();
        c.execute_batch("CREATE TABLE audio_files(hash TEXT,source_key TEXT,path TEXT)")
            .unwrap();
        c.execute(
            "INSERT INTO scores VALUES('fixture','{\"mapHash\":\"map\"}',NULL)",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO audio_files VALUES('map',?1,?2)",
            params![sources::key("lazer", &second), file.to_string_lossy()],
        )
        .unwrap();
        assert_eq!(
            track(&path, "fixture").unwrap(),
            Some(file.canonicalize().unwrap())
        );
        assert!(profile.track_bytes("fixture").is_err());
        std::fs::write(&file, b"OggS example").unwrap();
        assert_eq!(
            profile.track_bytes("fixture").unwrap().as_deref(),
            Some(b"OggS example".as_slice())
        );
        std::fs::File::create(&file)
            .unwrap()
            .set_len((MAX_TRACK_BYTES + 1) as u64)
            .unwrap();
        assert!(matches!(
            profile.track_bytes("fixture"),
            Err(crate::Error::Storage(e)) if e.kind() == std::io::ErrorKind::FileTooLarge
        ));
        let outside = root.join("outside");
        std::fs::write(&outside, b"private file").unwrap();
        c.execute(
            "UPDATE audio_files SET path=?1",
            [outside.to_string_lossy()],
        )
        .unwrap();
        assert!(track(&path, "fixture").unwrap().is_none());
        assert!(profile.track_bytes("fixture").unwrap().is_none());
        assert!(track(&path, "missing").is_err());
        drop(c);
    }
}
