//! Recover a single revision for a recording. Never request a set archive or
//! fetch referenced media. Preserve the exact bytes of the original difficulty.
use super::valid_hash;
#[cfg(test)]
use super::{Controller, Install, publish};
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};
use tempfile::TempPath;

const MAX_CHART: usize = 8 << 20;
#[cfg(test)]
const MAX_PACKAGE: usize = MAX_CHART + 1024;
const INVALID: &str = "The beatmap revision is invalid or unavailable.";
pub(super) const MISMATCH: &str = "This beatmap revision does not match the replay.";
pub(super) const STORAGE: &str =
    "Could not prepare the exact beatmap. Check disk space and permissions.";
const FORMAT: &str = "The exact beatmap package is invalid or too large.";
pub(super) const NAME: &str = "difficulty.osu";

fn revision(set: u32, hash: &str) -> Result<String, String> {
    if set == 0 || !valid_hash(hash) {
        return Err(INVALID.into());
    }
    Ok(hash.to_ascii_lowercase())
}

/// Resolve the requested revision through the shared authenticated API, then
/// request just its chart from the fixed public endpoint without credentials.
pub(crate) fn fetch_set(set: u32, hash: &str) -> Result<TempPath, String> {
    let hash = revision(set, hash)?;
    let map = super::default_api()
        .beatmap(&hash, || false)
        .map_err(|e| e.to_string())?
        .ok_or(INVALID)?;
    if map.set_id != set || map.id == 0 {
        return Err(MISMATCH.into());
    }
    let bytes = download(map.id)?;
    package(Some(set), &hash, &bytes)
}

/// Download an individual public tournament chart without its media.
///
/// # Errors
/// Rejects unknown IDs, malformed or oversized files and unsafe asset references.
pub fn pool_chart(id: u32) -> Result<Vec<u8>, String> {
    if id == 0 {
        return Err(INVALID.into());
    }
    checked_chart(id, download(id)?)
}

fn checked_chart(id: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let meta = osu_media::parse(&bytes).map_err(|_| FORMAT)?;
    if meta.beatmap_id != Some(id) {
        return Err(INVALID.into());
    }
    verify(None, &meta.hash, &bytes)?;
    Ok(bytes)
}

fn download(id: u32) -> Result<Vec<u8>, String> {
    let response = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(25))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("osu-score-downloader/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| INVALID)?
        .get(format!("https://osu.ppy.sh/osu/{id}"))
        .send()
        .map_err(|_| "Cannot reach the beatmap service. Retry when online.")?;
    if response.status().as_u16() != 200 {
        return Err(format!(
            "Beatmap unavailable (HTTP {}).",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_CHART as u64)
    {
        return Err(FORMAT.into());
    }
    limited(response)
}

fn limited(input: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(65536);
    input
        .take(MAX_CHART as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FORMAT)?;
    if bytes.is_empty() || bytes.len() > MAX_CHART {
        return Err(FORMAT.into());
    }
    Ok(bytes)
}

/// Package a verified installed difficulty for a client handoff without copying
/// artwork, video, storyboard, samples or music from the source installation.
#[cfg(test)]
pub(crate) fn pack_chart(bytes: &[u8], hash: &str) -> Result<TempPath, String> {
    if !valid_hash(hash) {
        return Err(INVALID.into());
    }
    package(None, &hash.to_ascii_lowercase(), bytes)
}

// Preserve the revision byte-for-byte. A path cannot be rewritten safely
// without changing the recording's revision, so reject unsafe asset references.
pub(crate) fn asset(name: &str) -> Result<(), String> {
    let relative = osu_media::relative_asset(name).ok_or(FORMAT)?;
    for component in relative.components() {
        let part = component.as_os_str().to_str().ok_or(FORMAT)?;
        let basename = part.split('.').next().unwrap_or_default().trim_end();
        let device = basename.to_ascii_uppercase();
        if part.contains(['*', '?', '<', '>', '|', '$'])
            || matches!(device.as_str(), "CON" | "AUX" | "NUL" | "PRN")
            || device
                .strip_prefix("COM")
                .or_else(|| device.strip_prefix("LPT"))
                .is_some_and(|index| {
                    index.len() == 1 && index.as_bytes()[0].is_ascii_digit()
                        || matches!(index, "¹" | "²" | "³")
                })
        {
            return Err(FORMAT.into());
        }
    }
    Ok(())
}

pub(super) fn references(bytes: &[u8]) -> Result<(), String> {
    visit_references(bytes, |_| Ok(()))
}

pub(crate) fn visit_references(
    bytes: &[u8],
    mut visit: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|_| FORMAT)?;
    let mut section = "";
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') {
            section = match line {
                v if v.eq_ignore_ascii_case("[General]") => "[General]",
                v if v.eq_ignore_ascii_case("[Events]") => "[Events]",
                v if v.eq_ignore_ascii_case("[HitObjects]") => "[HitObjects]",
                _ => "",
            };
            continue;
        }
        match section {
            "[General]" => {
                if let Some((key, path)) = line.split_once(':')
                    && key.trim().eq_ignore_ascii_case("AudioFilename")
                {
                    asset(path)?;
                }
            }
            "[Events]" => {
                // Paths can be quoted and contain commas. Non-file storyboard
                // commands have no asset reference and are handled by the client.
                let Some((kind, fields)) = line.split_once(',') else {
                    continue;
                };
                let index = match kind.trim() {
                    "0" | "Background" | "1" | "Video" => 1,
                    "4" | "Sprite" | "5" | "Sample" | "6" | "Animation" => 2,
                    _ => continue,
                };
                let value = fields
                    .splitn(index + 1, ',')
                    .nth(index)
                    .ok_or(FORMAT)?
                    .trim_start();
                let name = if let Some(quoted) = value.strip_prefix('"') {
                    let (name, tail) = quoted.split_once('"').ok_or(FORMAT)?;
                    if !tail.trim().is_empty() && !tail.trim_start().starts_with(',') {
                        return Err(FORMAT.into());
                    }
                    name
                } else {
                    value.split(',').next().ok_or(FORMAT)?
                };
                asset(name)?;
                visit(name)?;
            }
            "[HitObjects]" => {
                let samples = line.rsplit(',').next().unwrap_or_default();
                if let Some(name) = samples.splitn(5, ':').nth(4).filter(|s| !s.is_empty()) {
                    // Mania holds prefix an end time before the sample data.
                    let name = if line
                        .split(',')
                        .nth(3)
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .is_some_and(|m| m & 128 != 0)
                    {
                        name.split_once(':').map_or("", |(_, path)| path)
                    } else {
                        name
                    };
                    if !name.is_empty() {
                        asset(name)?;
                        visit(name)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn verify(set: Option<u32>, hash: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_CHART {
        return Err(FORMAT.into());
    }
    let meta = osu_media::parse(bytes).map_err(|_| FORMAT)?;
    if meta.hash != hash {
        return Err(MISMATCH.into());
    }
    let chart = osu_replay::beatmap(bytes).map_err(|_| FORMAT)?;
    if chart
        .beatmap_set_id
        .zip(set)
        .is_some_and(|(id, set)| id.get() != set)
    {
        return Err(MISMATCH.into());
    }
    references(bytes)
}

fn package(set: Option<u32>, hash: &str, bytes: &[u8]) -> Result<TempPath, String> {
    verify(set, hash, bytes)?;
    let mut output = tempfile::Builder::new()
        .prefix("score-chart-")
        .suffix(".osz")
        .tempfile()
        .map_err(|_| STORAGE)?;
    // Fixed filename and one stored member. No remote names or secondary assets.
    let mut zip = zip::ZipWriter::new(output.as_file_mut());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file(NAME, options).map_err(|_| STORAGE)?;
    zip.write_all(bytes).map_err(|_| STORAGE)?;
    zip.finish()
        .map_err(|_| STORAGE)?
        .sync_all()
        .map_err(|_| STORAGE)?;
    Ok(output.into_temp_path())
}

pub(super) fn registered_library(
    db: &Path,
    songs: &Path,
) -> Result<(rusqlite::Connection, std::path::PathBuf), String> {
    let destination = "Choose a registered stable Songs folder without links.";
    if !songs.is_absolute() || !osu_media::pinned_directory(songs) || songs.to_str().is_none() {
        return Err(destination.into());
    }
    let library =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|_| STORAGE)?;
    crate::catalog::overlay::attach(&library, db).map_err(|_| STORAGE)?;
    // Windows canonical paths may have a verbatim prefix while the stored
    // placement uses the ordinary spelling. Publish the registered spelling.
    let selected = same_file::Handle::from_path(songs).map_err(|_| destination)?;
    let registered = crate::sources::list(&library)
        .map_err(|_| STORAGE)?
        .into_iter()
        .filter(|s| s.kind == "stable" && s.available())
        .map(|s| {
            s.songs.map_or_else(
                || Path::new(&s.root).join("Songs"),
                std::path::PathBuf::from,
            )
        })
        .find(|p| {
            osu_media::pinned_directory(p)
                && same_file::Handle::from_path(p).is_ok_and(|seen| seen == selected)
        })
        .ok_or(destination)?;
    Ok((library, registered))
}

/// Install only a chart into the confirmed stable library under its writer lease.
/// Stage only the verified in-memory bytes, never reopen an untrusted archive.
#[cfg(test)]
pub(crate) fn install_set(
    db: &Path,
    archive: &Path,
    songs: &Path,
    set: u32,
    hash: &str,
) -> Result<(), String> {
    let hash = revision(set, hash)?;
    let (mut library, registered) = registered_library(db, songs)?;
    let songs = registered.as_path();
    let body = osu_media::read_file(archive, MAX_PACKAGE).map_err(|_| FORMAT)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(body)).map_err(|_| FORMAT)?;
    if zip.len() != 1 {
        return Err(FORMAT.into());
    }
    let chart = zip.by_index(0).map_err(|_| FORMAT)?;
    if chart.name() != NAME
        || !chart.is_file()
        || chart.compression() != zip::CompressionMethod::Stored
        || chart.size() > MAX_CHART as u64
    {
        return Err(FORMAT.into());
    }
    let declared = chart.size();
    let bytes = limited(chart)?;
    if bytes.len() as u64 != declared {
        return Err(FORMAT.into());
    }
    verify(Some(set), &hash, &bytes)?;
    // The suite snapshot can lag a prior successful install, especially when
    // retrying a recording whose replay or database publication failed.
    let existing = crate::maps::find_cached(&library, &hash, |map| {
        if Path::new(&map.root) != songs {
            return None;
        }
        let path = osu_media::safe_file(songs, Path::new(&map.path))?;
        let installed = osu_media::read_file(&path, MAX_CHART).ok()?;
        (installed == bytes).then_some(())
    })
    .map_err(|_| STORAGE)?;
    if existing.is_some() {
        return Ok(());
    }
    publish(
        &mut library,
        songs,
        i64::from(set),
        Install::Exact {
            hash: &hash,
            bytes: &bytes,
        },
        &Controller::default(),
    )
    .map_err(|_| "Could not install the verified beatmap. Check the selected Songs folder.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::map;
    use super::*;
    use crate::{library, sources};
    use std::fs;

    #[test]
    fn public_pool_charts_require_the_requested_id_and_a_safe_body() {
        let chart = map("Synthetic");
        assert_eq!(checked_chart(10, chart.clone()).unwrap(), chart);
        assert!(checked_chart(11, chart).is_err());
        assert!(checked_chart(10, b"not a map".to_vec()).is_err());
        assert!(pool_chart(0).is_err());
    }

    #[test]
    fn verifies_revision_and_set_while_preserving_only_the_exact_chart() {
        // Public maps frequently reference an audio filename containing spaces,
        // punctuation, or non-Latin text. Those references may stay unresolved.
        let bytes = String::from_utf8(map("Synthetic"))
            .unwrap()
            .replace("audio.mp3", "Artist - Track (試聴).mp3")
            .replace("bg.jpg", "art,work.jpg")
            .into_bytes();
        let hash = format!("{:x}", md5::compute(&bytes));
        let archive = pack_chart(&bytes, &hash.to_uppercase()).unwrap();
        assert_eq!(archive.extension().unwrap(), "osz");
        let mut z = zip::ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap();
        assert_eq!(z.len(), 1);
        assert_eq!(limited(z.by_name(NAME).unwrap()).unwrap(), bytes);
        assert!(package(Some(6), &hash, &bytes).is_err());
        assert!(pack_chart(&bytes, &"0".repeat(32)).is_err());
        assert!(limited(std::io::repeat(0)).is_err());
        assert!(limited(&[][..]).is_err());
        assert!(pack_chart(b"unrelated", &format!("{:x}", md5::compute(b"unrelated"))).is_err());
    }

    #[test]
    fn rejects_hostile_media_paths_without_rewriting_the_revision() {
        let fixture = String::from_utf8(map("Fixture")).unwrap();
        for (from, to) in [
            ("audio.mp3", "../../other.mp3"),
            ("audio.mp3", r"C:\external.mp3"),
            ("audio.mp3", "NUL.mp3"),
            ("bg.jpg", r"..\private.jpg"),
            ("video.mp4", "//host/movie.mp4"),
            ("0:0:0:0:", "0:0:0:0:../hit.wav"),
        ] {
            let chart = fixture.replace(from, to);
            assert!(pack_chart(chart.as_bytes(), &format!("{:x}", md5::compute(&chart))).is_err());
        }
    }

    #[test]
    fn installation_publishes_only_the_registered_revision_and_preserves_batch_history() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("fixture");
        let songs = root.join("Songs");
        fs::create_dir_all(&songs).unwrap();
        let db = home.path().join("synthetic.db");
        let c = library::db(&db).unwrap();
        let bytes = map("Proof");
        let hash = format!("{:x}", md5::compute(&bytes));
        let archive = package(Some(5), &hash, &bytes).unwrap();
        assert!(install_set(&db, &archive, &songs, 5, &hash).is_err());
        sources::remember(&c, "stable", &root, None).unwrap();
        assert!(install_set(&db, &archive, &songs, 6, &hash).is_err());
        assert!(install_set(&db, &archive, &songs, 5, &"a".repeat(32)).is_err());
        let unsafe_zip = tempfile::NamedTempFile::new().unwrap();
        {
            let mut z = zip::ZipWriter::new(unsafe_zip.reopen().unwrap());
            for entry in [NAME, "../extra.mp3"] {
                z.start_file(entry, zip::write::SimpleFileOptions::default())
                    .unwrap();
                z.write_all(&bytes).unwrap();
            }
            z.finish().unwrap();
        }
        let unsafe_zip = unsafe_zip.into_temp_path();
        assert!(install_set(&db, &unsafe_zip, &songs, 5, &hash).is_err());
        assert_eq!(fs::read_dir(&songs).unwrap().count(), 0);
        install_set(&db, &archive, &songs.canonicalize().unwrap(), 5, &hash).unwrap();
        install_set(&db, &archive, &songs, 5, &hash).unwrap();
        assert_eq!(fs::read_dir(&songs).unwrap().count(), 1);
        let path: String = c
            .query_row(
                "SELECT path FROM beatmap_files WHERE hash=?1 AND present=1",
                [&hash],
                |r| r.get(0),
            )
            .unwrap();
        let file = Path::new(&path);
        assert!(file.starts_with(&songs));
        assert_eq!(fs::read(file).unwrap(), bytes);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        assert_eq!(
            c.query_row("SELECT count(*) FROM download_installs", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
        // A stale database hit alone must not mask a changed file, and
        // restoring the exact revision must preserve the user's edit.
        fs::write(file, b"local edit").unwrap();
        install_set(&db, &archive, &songs, 5, &hash).unwrap();
        assert_eq!(fs::read(file).unwrap(), b"local edit");
        assert_eq!(fs::read_dir(&songs).unwrap().count(), 2);
        install_set(&db, &archive, &songs, 5, &hash).unwrap();
        assert_eq!(fs::read_dir(&songs).unwrap().count(), 2);
    }
}
