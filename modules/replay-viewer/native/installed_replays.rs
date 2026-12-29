//! Local Replay Viewer worker. The shared engine owns discovery, paths and verification.
use crate::play_filters::ReplaySearch;
use score_engine::{Profile, ReplayAttempt, ReplayOrder, ReplayScope, ReplaySort};
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const STORAGE: &str =
    "Could not read the replay library. Check your installed folders and refresh.";
const MISSING: &str = "This recording changed or is unavailable. Refresh the search and try again.";
const CANCELLED: &str = "Replay search cancelled.";

/// One bounded search response. Replace the previous page when displaying it.
pub struct Page {
    /// Player choices scoped to the active client, independent of pagination.
    pub players: Vec<String>,
    /// Canonical player returned by the engine after name resolution.
    pub selected: Option<String>,
    /// Session handle and display label for each playable attempt.
    pub rows: Vec<(usize, String)>,
    pub(super) details: Vec<super::ResultDetail>,
    /// Engine cursor, including after a page of unavailable candidates.
    pub next: Option<usize>,
    /// Some sources are offline, incomplete or need a refresh.
    pub unavailable: bool,
    /// A refresh can include more loose recordings once indexing finishes.
    pub indexing: bool,
}

#[derive(Default)]
struct Selection {
    // Advancing even across page replacements prevents a stale click opening a different play.
    first: usize,
    ids: Vec<(String, String)>,
    revision: String,
}

/// A worker session with only the current page's opaque recording IDs.
pub struct Replays {
    profile: Profile,
    _scratch: Option<tempfile::TempDir>,
    selection: Mutex<Selection>,
}

impl Replays {
    /// Open the shared score history or use a private reader for registered exports.
    ///
    /// # Errors
    /// Returns a displayable failure on cancellation or inaccessible Toolbox storage.
    pub fn scan(stop: &AtomicBool) -> Result<Self, &'static str> {
        if stop.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        let root = crate::data_root().ok_or(STORAGE)?;
        let library = Self::open(&toolbox_storage::shared_home(&root))?;
        if stop.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        Ok(library)
    }

    fn open(shared: &Path) -> Result<Self, &'static str> {
        let _work = toolbox_storage::work()?;
        let history = Profile::history_status(shared, &[]).map_err(|_| STORAGE)?;
        let (profile, scratch) = if history.ready {
            (Profile::open_suite(shared, &[]).map_err(|_| STORAGE)?, None)
        } else {
            // Searching before the first score import must not claim the suite history.
            let scratch = tempfile::tempdir().map_err(|_| STORAGE)?;
            let profile = Profile::open_shared(scratch.path(), shared).map_err(|_| STORAGE)?;
            (profile, Some(scratch))
        };
        Ok(Self {
            profile,
            _scratch: scratch,
            selection: Mutex::default(),
        })
    }

    pub(super) fn refresh(&self) -> Result<(), &'static str> {
        self.profile.refresh_replay_search().map_err(|_| STORAGE)
    }
    /// Search imported stable and lazer recordings plus registered loose exports.
    ///
    /// # Errors
    /// Rejects cancellation, oversized filters, stale offsets and inaccessible storage.
    pub fn search(
        &self,
        query: &str,
        search: &ReplaySearch,
        offset: usize,
        stop: &AtomicBool,
    ) -> Result<Page, &'static str> {
        let _work = toolbox_storage::work()?;
        let query = query.trim();
        if query.len() > 256 {
            return Err("Shorten the replay search to 256 bytes.");
        }
        let accepts = |row: &ReplayAttempt| search.matches(row);
        let mode = u8::try_from(search.mode - 1).ok();
        let order = ReplayOrder {
            by: match search.order {
                2 => ReplaySort::Accuracy,
                3 => ReplaySort::Combo,
                4 | 5 => ReplaySort::Stars,
                6 => ReplaySort::Pp,
                7 => ReplaySort::Score,
                8 => ReplaySort::Misses,
                _ => ReplaySort::Date,
            },
            ascending: matches!(search.order, 1 | 5) != search.reverse,
        };
        let read = || {
            if stop.load(Ordering::Relaxed) {
                return Err(CANCELLED);
            }
            self.profile
                .search_scoped_replays(
                    query,
                    match search.client {
                        1 => Some("stable"),
                        2 => Some("lazer"),
                        _ => None,
                    },
                    mode,
                    ReplayScope {
                        hash: search.comparison.as_deref(),
                        collection: search
                            .collection
                            .as_ref()
                            .map(|(key, revision)| (key.as_str(), revision.as_str())),
                        player: (!search.player.is_empty()).then_some(search.player.as_str()),
                        order,
                        accepts: Some(&accepts),
                        ..Default::default()
                    },
                    match search.origin {
                        1 => Some("history"),
                        2 => Some("exports"),
                        _ => None,
                    },
                    offset,
                )
                .map_err(|_| STORAGE)
        };
        let started = Instant::now();
        let mut page = read()?;
        // The first lookup schedules a bounded export scan. Avoid rerunning a large
        // history query on every poll while the background reader is still active.
        let mut polls = 1;
        while page.indexing && started.elapsed() < Duration::from_secs(2) {
            for _ in 0..polls {
                if stop.load(Ordering::Relaxed) {
                    return Err(CANCELLED);
                }
                if started.elapsed() >= Duration::from_secs(2) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            page = read()?;
            polls = (polls * 2).min(10);
        }
        if stop.load(Ordering::Relaxed) {
            return Err(CANCELLED);
        }
        let mut selected = self.selection.lock().map_err(|_| STORAGE)?;
        if offset != 0 && selected.revision != page.revision {
            return Err("Recordings changed. Refresh the search to start again.");
        }
        selected.revision = page.revision;
        selected.first = selected
            .first
            .checked_add(selected.ids.len())
            .ok_or(STORAGE)?;
        selected.ids.clear();
        let mut rows = Vec::with_capacity(page.rows.len());
        let mut details = Vec::with_capacity(page.rows.len());
        for attempt in page.rows {
            details.push(describe(&attempt));
            let handle = selected.first.checked_add(rows.len()).ok_or(STORAGE)?;
            rows.push((handle, label(&attempt)));
            selected.ids.push((attempt.id, attempt.source));
        }
        Ok(Page {
            players: page.players,
            details,
            selected: page.selected_player,
            rows,
            next: page.next,
            unavailable: page.unavailable,
            indexing: page.indexing,
        })
    }

    /// Read the chosen recording directly through the engine's current grants.
    ///
    /// # Errors
    /// Rejects expired handles, revoked folders and unreadable or changed recordings.
    pub fn load(&self, id: usize) -> Result<Vec<u8>, &'static str> {
        let _work = toolbox_storage::work()?;
        let (key, source) = {
            let selected = self.selection.lock().map_err(|_| STORAGE)?;
            let index = id.checked_sub(selected.first).ok_or(MISSING)?;
            selected.ids.get(index).ok_or(MISSING)?.clone()
        };
        self.profile
            .open_replay_result(&key, Some(&source))
            .map_err(|_| STORAGE)?
            .ok_or(MISSING)
    }
}

fn describe(play: &ReplayAttempt) -> super::ResultDetail {
    let accuracy = play
        .accuracy
        .filter(|v| v.is_finite())
        .map_or_else(|| "—".into(), |v| format!("{v:.2}%"));
    let date = play.date.get(..19).unwrap_or(&play.date).replace('T', " ");
    let mode = ["osu!", "Taiko", "Catch", "Mania"]
        .get(play.mode as usize)
        .copied()
        .unwrap_or("Unknown");
    let title = if play.title.is_empty() {
        play.filename
            .clone()
            .unwrap_or_else(|| "Unknown beatmap".into())
    } else {
        play.title.clone()
    };
    let song = if play.artist.is_empty() {
        title
    } else {
        format!("{} – {title}", play.artist)
    };
    let score = play.raw_score.to_string();
    let grouped: String = score
        .chars()
        .enumerate()
        .fold(String::new(), |mut text, (i, d)| {
            if i > 0 && (score.len() - i).is_multiple_of(3) {
                text.push(',');
            }
            text.push(d);
            text
        });
    super::ResultDetail {
        hash: play.hash.clone(),
        mode: i32::from(play.mode),
        title: song,
        difficulty: play.difficulty.clone(),
        byline: format!(
            "{} · {} · {date} · osu!{} · {} · {mode} · {}{}",
            play.player,
            play.mods_display,
            play.source,
            if play.filename.is_some() {
                "Exported file"
            } else {
                "Score history"
            },
            play.mapper,
            play.stars
                .map_or_else(String::new, |s| format!(" · {s:.2}★"))
        ),
        metrics: format!(
            "{}×300   {}×100   {}×50   {}× Miss",
            play.n300, play.n100, play.n50, play.misses
        ),
        score: grouped,
        accuracy,
        pp: play
            .pp
            .filter(|v| v.is_finite())
            .map_or_else(|| "Unavailable".into(), |v| format!("{v:.1} pp")),
        combo: format!("{}×", play.combo),
        supported: play.mods == 0 && play.rate.is_none_or(|r| r == 1.),
        ..Default::default()
    }
}

fn label(play: &ReplayAttempt) -> String {
    [
        &crate::play_filters::rating(play.stars, play.pp),
        play.player.as_str(),
        &play.artist,
        &play.title,
        &play.difficulty,
        &play.mods_display,
        &play.source,
        play.date.get(..19).unwrap_or(&play.date),
    ]
    .into_iter()
    .filter(|field| !field.is_empty())
    .map(|field| {
        field
            .chars()
            .take(80)
            .filter(|c| !c.is_control())
            .collect::<String>()
    })
    .collect::<Vec<_>>()
    .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewer::viewer_checks::recording;
    use score_engine::{FolderRegistry, Installation, Scan};
    use std::fs;

    type Test = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn opens_imported_stable_recording_without_an_export_and_rechecks_it() -> Test {
        let root = tempfile::tempdir()?;
        let game = tempfile::tempdir()?;
        let shared = osu_media::selected_directory(root.path())?;
        let bytes = fs::read(recording(&game, 0, 0, b"local score"))?;
        let mut input = osu_replay::wire::Input::new(&bytes, osu_replay::MAX_REPLAY_BYTES)?;
        let header = input.header(None)?;
        let hash = header.hash.ok_or("missing synthetic revision")?;

        // scores.db stores the same header, with no frames and an online ID.
        let mut db = header.version.to_le_bytes().to_vec();
        db.extend(1_u32.to_le_bytes());
        db.extend([11, 32]);
        db.extend(hash.as_bytes());
        db.extend(1_u32.to_le_bytes());
        db.extend(&bytes[..bytes.len() - input.left()]);
        db.extend(u32::MAX.to_le_bytes());
        db.extend(0_u64.to_le_bytes());
        fs::write(game.path().join("scores.db"), db)?;
        fs::create_dir(game.path().join("Songs"))?;
        let data = game.path().join("Data/r");
        fs::create_dir_all(&data)?;
        // The synthetic play is at Unix epoch. Stable filenames use FILETIME,
        // while the replay header uses ticks since January 1, year 1.
        let file = data.join(format!("{hash}-116444736000000000.osr"));
        fs::write(&file, &bytes)?;
        let profile = Profile::open_suite(&shared, &[])?;
        profile.add(Installation::Stable(game.path(), None))?;
        assert_eq!(profile.scan(Scan::Incremental)?.new_scores, 1);
        drop(profile);

        let library = Replays::open(&shared)?;
        let page = library.search("ABC", &Default::default(), 0, &AtomicBool::new(false))?;
        assert_eq!(page.rows.len(), 1);
        let (id, label) = &page.rows[0];
        assert!(label.contains("ABC") && label.contains("stable"));
        assert_eq!(library.load(*id)?, bytes);
        fs::write(file, b"corrupt")?;
        assert!(library.load(*id).is_err());
        Ok(())
    }

    #[test]
    fn exports_require_a_current_page_and_a_registered_folder() -> Test {
        let root = tempfile::tempdir()?;
        let game = tempfile::tempdir()?;
        let shared = osu_media::selected_directory(root.path())?;
        let registry = FolderRegistry::open(&shared)?;
        fs::create_dir(game.path().join("Songs"))?;
        let folder = game.path().join("Replays");
        fs::create_dir(&folder)?;
        let bytes = fs::read(recording(&game, 0, 0, b"loose export"))?;
        fs::write(folder.join("sample.osr"), &bytes)?;
        let installation = Installation::Stable(game.path(), None);
        registry.add(installation, false)?;

        let library = Replays::open(&shared)?;
        let stop = AtomicBool::new(false);
        let page = library.search("sample", &Default::default(), 0, &stop)?;
        assert_eq!(page.rows.len(), 1);
        let id = page.rows[0].0;
        assert_eq!(library.load(id)?, bytes);
        let player = page
            .players
            .iter()
            .find(|name| name.contains("ABC"))
            .expect("export player")
            .clone();
        let query = ReplaySearch {
            player: player.clone(),
            client: 1,
            ..Default::default()
        };
        let current = library.search("ABC", &query, 0, &stop)?;
        assert_eq!(current.selected, Some(player));
        assert_eq!(current.rows.len(), 1);
        assert!(library.load(id).is_err());
        assert!(library.load(usize::MAX).is_err());
        registry.remove_source(&installation.resolve()?.id())?;
        assert!(library.load(current.rows[0].0).is_err());
        assert!(!Profile::history_status(&shared, &[])?.ready);
        stop.store(true, Ordering::Relaxed);
        assert!(Replays::scan(&stop).is_err());
        assert!(library.search("", &Default::default(), 0, &stop).is_err());
        Ok(())
    }
}
