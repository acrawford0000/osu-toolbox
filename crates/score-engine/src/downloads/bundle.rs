//! Complete, validated mapset handoff for explicit game imports. The original
//! mirror archive is never launched or installed directly.
use super::{Controller, Install, MAX_ARCHIVE, chart, publish, queue, safe_entry};
use std::{
    collections::HashSet,
    io::{Read, Write},
    path::Path,
};
use tempfile::TempPath;
const INVALID: &str = "Mapset is incomplete or unsafe. No replay was sent.";
const STORAGE: &str = "Cannot prepare the mapset. Check disk space and permissions.";

pub(crate) fn installed_chart(
    db: &rusqlite::Connection,
    songs: &Path,
    hash: &str,
) -> Result<Option<Vec<u8>>, String> {
    crate::maps::find_cached(db, hash, |map| {
        let path = osu_media::safe_file(songs, Path::new(&map.path))?;
        let data = osu_media::read_map(&path).ok()?;
        let metadata = osu_media::parse(&data).ok()?;
        if metadata.hash != hash {
            return None;
        }
        let audio = osu_media::safe_file(songs, &path.parent()?.join(metadata.audio?))?;
        (audio.metadata().ok()?.len() > 0).then_some(data)
    })
    .map_err(|_| STORAGE.into())
}

pub(crate) struct Bundle {
    archive: TempPath,
    pub(crate) chart: Vec<u8>,
    set: u32,
    hash: String,
}

impl Bundle {
    pub(crate) fn fetch(
        set: u32,
        hash: &str,
        mirrors: Vec<osu_downloader::Mirror>,
    ) -> Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|_| STORAGE)?;
        let path = queue::one_set_with(set, temp.path(), mirrors)?;
        Self::validate(&path, set, hash)
    }

    fn validate(path: &Path, set: u32, hash: &str) -> Result<Self, String> {
        Self::matching(path, set, &[hash], || false).map(|(bundle, _)| bundle)
    }

    // Validate the archive once for every requested exact revision in a set.
    pub(super) fn matching(
        path: &Path,
        set: u32,
        hashes: &[&str],
        cancelled: impl Fn() -> bool,
    ) -> Result<(Self, HashSet<String>), String> {
        let file = osu_media::open_file(path).map_err(|_| INVALID)?;
        if set == 0 || file.metadata().map_err(|_| INVALID)?.len() > MAX_ARCHIVE {
            return Err(INVALID.into());
        }
        let mut source = crate::archive::open(file, MAX_ARCHIVE, 10000)?;
        let mut output = tempfile::Builder::new()
            .suffix(".osz")
            .tempfile()
            .map_err(|_| STORAGE)?;
        let mut zip = crate::osz::Encoder::new(output.as_file_mut()).map_err(|_| STORAGE)?;
        let mut names = HashSet::new();
        let mut audio = Vec::new();
        let mut target = None;
        let mut matched = HashSet::new();
        let mut remaining = MAX_ARCHIVE;
        for index in 0..source.len() {
            if cancelled() {
                return Err("Cancelled".into());
            }
            let mut entry = source.by_index(index).map_err(|_| INVALID)?;
            let path = safe_entry(entry.name())?;
            if entry.is_symlink() {
                return Err(INVALID.into());
            }
            if entry.is_dir() {
                continue;
            }
            let name = path.to_str().ok_or(INVALID)?.replace('\\', "/");
            chart::asset(&name)?;
            let extension = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !matches!(
                extension.as_str(),
                "osu"
                    | "osb"
                    | "jpg"
                    | "jpeg"
                    | "png"
                    | "gif"
                    | "mp3"
                    | "wav"
                    | "ogg"
                    | "flac"
                    | "webp"
            ) {
                continue;
            }
            let size = entry.size();
            if size == 0 || size > 200 << 20 || !names.insert(name.to_lowercase()) {
                return Err(INVALID.into());
            }
            remaining = remaining.checked_sub(size).ok_or(INVALID)?;
            let member = zip.start(&name).map_err(|_| STORAGE)?;
            let mut input = entry.by_ref().take(size + 1);
            if matches!(extension.as_str(), "osu" | "osb") {
                if size > osu_media::MAX_MAP_BYTES as u64 {
                    return Err(INVALID.into());
                }
                let mut bytes = Vec::new();
                input.read_to_end(&mut bytes).map_err(|_| INVALID)?;
                if bytes.len() as u64 != size {
                    return Err(INVALID.into());
                }
                chart::references(&bytes)?;
                member.write_all(&bytes).map_err(|_| STORAGE)?;
                if extension == "osu" {
                    let meta = osu_media::parse(&bytes).map_err(|_| INVALID)?;
                    let id = osu_replay::beatmap(&bytes)
                        .map_err(|_| INVALID)?
                        .beatmap_set_id;
                    if id.map(std::num::NonZeroU32::get) != Some(set) {
                        return Err(chart::MISMATCH.into());
                    }
                    audio.push(
                        path.parent()
                            .ok_or(INVALID)?
                            .join(meta.audio.ok_or(INVALID)?),
                    );
                    if hashes.contains(&meta.hash.as_str()) {
                        if target.is_none() {
                            target = Some((bytes, meta.hash.clone()));
                        }
                        matched.insert(meta.hash);
                    }
                }
            } else if std::io::copy(&mut input, member).map_err(|_| INVALID)? != size {
                return Err(INVALID.into());
            }
        }
        let (chart, hash) = target.ok_or(
            "This mapset lacks the exact replay revision. Locate the original difficulty.",
        )?;
        if audio
            .iter()
            .any(|file| !names.contains(&file.to_string_lossy().replace('\\', "/").to_lowercase()))
        {
            return Err(INVALID.into());
        }
        let file = zip.finish().map_err(|_| STORAGE)?;
        file.sync_all().map_err(|_| STORAGE)?;
        if file.metadata().map_err(|_| STORAGE)?.len() > MAX_ARCHIVE {
            return Err(INVALID.into());
        }
        Ok((
            Self {
                archive: output.into_temp_path(),
                chart,
                set,
                hash,
            },
            matched,
        ))
    }

    pub(super) fn size(&self) -> Option<u64> {
        self.archive.metadata().ok().map(|m| m.len())
    }

    pub(crate) fn install(&self, db: &Path, songs: &Path) -> Result<(), String> {
        let (mut library, root) = chart::registered_library(db, songs)?;
        if installed_chart(&library, &root, &self.hash)?.is_none() {
            publish(
                &mut library,
                &root,
                i64::from(self.set),
                Install::ReplaySet {
                    archive: &self.archive,
                    hash: &self.hash,
                },
                &Controller::default(),
            )
            .map_err(|_| STORAGE)?;
        }
        if installed_chart(&library, &root, &self.hash)?.is_none() {
            return Err(INVALID.into());
        }
        Ok(())
    }

    pub(crate) fn stage(&self, inbox: &Path) -> Result<TempPath, String> {
        let mut source = osu_media::open_file(&self.archive).map_err(|_| STORAGE)?;
        let mut copy = tempfile::Builder::new()
            .suffix(".osz")
            .tempfile_in(inbox)
            .map_err(|_| STORAGE)?;
        std::io::copy(&mut source, &mut copy).map_err(|_| STORAGE)?;
        copy.as_file().sync_all().map_err(|_| STORAGE)?;
        Ok(copy.into_temp_path())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{archive, map};
    use super::*;
    use std::fs;
    #[test]
    fn stable_import_preserves_other_difficulties_checks_audio_and_skips_duplicates() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("stable");
        let songs = root.join("Songs");
        fs::create_dir_all(&songs).unwrap();
        let path = home.path().join("input.osz");
        let chart = map("Requested");
        let hash = format!("{:x}", md5::compute(&chart));
        fs::write(
            &path,
            archive(&[
                ("other.osu", &map("Other")),
                ("audio.mp3", b"dummy"),
                ("requested.osu", &chart),
                ("untrusted.exe", b"ignored"),
            ]),
        )
        .unwrap();
        let bundle = Bundle::validate(&path, 5, &hash).unwrap();
        assert_eq!(bundle.chart, chart);
        let db = home.path().join("history.sqlite");
        let conn = crate::library::db(&db).unwrap();
        assert!(bundle.install(&db, &songs).is_err());
        crate::sources::remember(&conn, "stable", &root, None).unwrap();
        bundle.install(&db, &songs).unwrap();
        bundle.install(&db, &songs).unwrap();
        assert_eq!(fs::read_dir(&songs).unwrap().count(), 1);
        let folder = songs.join("5 Score Explorer");
        assert!(folder.join("other.osu").is_file());
        assert!(!folder.join("untrusted.exe").exists());
        assert_eq!(installed_chart(&conn, &songs, &hash).unwrap(), Some(chart));
        fs::remove_file(folder.join("audio.mp3")).unwrap();
        assert!(installed_chart(&conn, &songs, &hash).unwrap().is_none());
    }

    #[test]
    fn rejects_wrong_revision_set_and_unsafe_or_partial_packages() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("input.osz");
        let chart = map("Requested");
        let hash = format!("{:x}", md5::compute(&chart));
        for bytes in [
            archive(&[("chart.osu", &chart)]),
            archive(&[("chart.osu", &chart), ("../audio.mp3", b"dummy")]),
            archive(&[("chart.osu", &map("Different")), ("audio.mp3", b"dummy")]),
        ] {
            fs::write(&file, bytes).unwrap();
            assert!(Bundle::validate(&file, 5, &hash).is_err());
        }
        fs::write(
            &file,
            archive(&[("chart.osu", &chart), ("audio.mp3", b"dummy")]),
        )
        .unwrap();
        assert!(Bundle::validate(&file, 6, &hash).is_err());
    }
}
