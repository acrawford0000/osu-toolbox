//! The shared engine owns registered paths, scan limits and playback grants.
use super::catalog::{Location, Occurrence, Recording};
use score_engine::Profile;
use std::{
    io::Write,
    path::Path,
    sync::{Mutex, atomic::AtomicBool},
};

pub(super) struct Library {
    profile: Profile,
    _scratch: Option<tempfile::TempDir>,
    // The existing Viewer takes a path and reads it asynchronously. Keep only
    // the most recent verified file alive until another watch or refresh.
    playback: Mutex<Option<tempfile::TempPath>>,
}

impl Library {
    pub fn scan(root: &Path, stop: &AtomicBool) -> Option<(Self, Vec<Recording>, bool)> {
        let _work = toolbox_storage::work().ok()?;
        let shared = toolbox_storage::shared_home(root);
        let (profile, scratch) = if Profile::history_status(&shared, &[]).ok()?.ready {
            (Profile::open_suite(&shared, &[]).ok()?, None)
        } else {
            let scratch = tempfile::tempdir().ok()?;
            (
                Profile::open_shared(scratch.path(), &shared).ok()?,
                Some(scratch),
            )
        };
        let mut scan = profile.recording_inventory(stop).ok()?;
        let mut rows = Vec::new();
        let mut partial = false;
        loop {
            let page = scan.batch(&profile, stop).ok()?;
            partial |= page.partial || page.unavailable;
            rows.extend(page.rows.into_iter().map(project));
            if !page.indexing {
                break;
            }
        }
        scan.publish(&profile, stop).ok()?;
        Some((
            Self {
                profile,
                _scratch: scratch,
                playback: Mutex::default(),
            },
            rows,
            partial,
        ))
    }

    pub fn verified_file(&self, key: &str, id: &str) -> Option<std::path::PathBuf> {
        let _work = toolbox_storage::work().ok()?;
        let bytes = self.profile.open_recording(key, id).ok()??;
        let mut file = tempfile::Builder::new().suffix(".osr").tempfile().ok()?;
        file.write_all(&bytes).ok()?;
        let path = file.path().to_owned();
        *self.playback.lock().ok()? = Some(file.into_temp_path());
        Some(path)
    }
}

fn project(row: score_engine::Recording) -> Recording {
    let a = row.attempt;
    let copies: Vec<_> = row
        .copies
        .into_iter()
        .map(|copy| Occurrence {
            location: Location::Registered(copy.id),
            file: copy.filename.unwrap_or_else(|| "Recording".into()),
            installation: copy.installation,
            client: if copy.source == "lazer" {
                "lazer"
            } else {
                "stable"
            },
            origin: copy.origin,
        })
        .collect();
    let file = if a.title.is_empty() {
        copies.first().map(|c| c.file.clone()).unwrap_or_default()
    } else {
        format!("{} – {} [{}]", a.artist, a.title, a.difficulty)
    };
    let mode = ["osu!", "Taiko", "Catch", "Mania"]
        .get(usize::from(a.mode))
        .copied()
        .unwrap_or("Unknown");
    let player = format!(
        "{}   ·   {mode}   ·   {}   ·   {}",
        a.player, a.date, a.mods_display
    );
    let percent = a
        .accuracy
        .map_or_else(|| "—".to_owned(), |v| format!("{v:.2}%"));
    let stats = format!("{percent}   {}×", a.combo);
    let detail = format!(
        "{file}   ·   Score {}   ·   {} misses\nBeatmap {}",
        a.raw_score, a.misses, a.hash
    );
    let search = format!(
        "{player} {stats} {} {} {} {} {} {} {}",
        a.title, a.artist, a.difficulty, a.mapper, a.hash, a.raw_score, a.misses
    )
    .to_lowercase();
    let ticks = chrono::DateTime::parse_from_rfc3339(&a.date).map_or(0, |d| {
        ((d.timestamp() + 62_135_596_800).max(0) as u64)
            .saturating_mul(10_000_000)
            .saturating_add(u64::from(d.timestamp_subsec_nanos() / 100))
    });
    Recording {
        key: row.key,
        revision: a.hash.to_ascii_lowercase(),
        title: a.title,
        artist: a.artist,
        difficulty: a.difficulty,
        mods: a.mods_display,
        name: a.player,
        available: row.map_available,
        copies,
        chosen: None,
        file,
        player,
        stats,
        detail,
        search,
        ticks,
        mode: i32::from(a.mode) + 1,
        stars: a.stars,
        pp: a.pp,
        misses: a.misses,
        n100: a.n100,
        n50: a.n50,
        n_katu: a.n_katu,
        accuracy: a.accuracy,
        combo: a.combo,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lazer_exports_registered_by_tauri_without_score_history()
    -> Result<(), Box<dyn std::error::Error>> {
        use score_engine::{FolderRegistry, Installation};
        use std::fs;

        let temp = tempfile::tempdir()?;
        let home = osu_media::selected_directory(temp.path())?;
        let shared = toolbox_storage::shared_home(&home.join("dev.acrawford.osu-toolbox"));
        let native = home.join("dev.acrawford.osu-toolbox.slint");
        let game = home.join("lazer");
        fs::create_dir(&native)?;
        fs::create_dir_all(game.join("exports"))?;
        fs::write(game.join("client.realm"), b"folder marker")?;
        let bytes = crate::workflows::recording("synthetic chart")?;
        fs::write(game.join("exports/play.osr"), &bytes)?;
        FolderRegistry::open(&shared)?.add(Installation::Lazer(&game), false)?;

        let (library, rows, partial) =
            Library::scan(&native, &AtomicBool::new(false)).ok_or("registered scan failed")?;
        // No imported replay_stamp yet. History is stale, but verified exports
        // must still be searchable and playable from the registered folder.
        assert!(partial);
        assert_eq!(rows.len(), 1);
        let copy = &rows[0].copies[0];
        assert_eq!(copy.client, "lazer");
        let Location::Registered(id) = &copy.location else {
            return Err("expected registered copy".into());
        };
        let path = library
            .verified_file(&rows[0].key, id)
            .ok_or("missing recording")?;
        assert_eq!(fs::read(path)?, bytes);
        assert!(!Profile::history_status(&shared, &[])?.ready);
        Ok(())
    }

    #[test]
    fn empty_registered_sources_do_not_create_imported_history()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = osu_media::selected_directory(temp.path())?;
        let shared = toolbox_storage::shared_home(&root);
        let (library, rows, _) =
            Library::scan(&root, &AtomicBool::new(false)).ok_or("empty scan failed")?;
        assert!(rows.is_empty());
        assert!(!Profile::history_status(&shared, &[])?.ready);
        assert!(
            library
                .verified_file(&"0".repeat(64), &"1".repeat(64))
                .is_none()
        );
        assert!(Library::scan(&root, &AtomicBool::new(true)).is_none());
        Ok(())
    }
}
