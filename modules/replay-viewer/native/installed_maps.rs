//! Worker-side access to installed stable and lazer revisions. Only the shared
//! catalog resolves installation grants and media paths.

use score_engine::{Profile, catalog::Query};

type Result<T> = std::result::Result<T, &'static str>;
type Page = (Vec<(String, String)>, Option<usize>);

const STORAGE: &str = "Could not open the shared beatmap library. Check storage and try again.";
const REFRESH: &str = "Check your game folders and refresh the library in Beatmap Explorer.";
const UNAVAILABLE: &str =
    "This beatmap revision is unavailable. Check your folders or choose the matching .osu file.";

/// Read the published library without opening the user's score history.
pub struct Maps {
    profile: Profile,
    _scratch: tempfile::TempDir,
}

/// Exact chart bytes and optional compressed media for this revision.
pub struct Media {
    /// Original .osu file, verified by the catalog at read time.
    pub chart: Vec<u8>,
    /// Encoded cover, subject to the viewer's image decode limits.
    pub background: Option<Vec<u8>>,
    /// Encoded song, if present and recognized.
    pub audio: Option<Vec<u8>>,
}

impl Maps {
    /// Open a private reader of the common folder registry and published catalog.
    ///
    /// # Errors
    /// Fails during an update or if storage or the folder registry is unavailable.
    pub fn open() -> Result<Self> {
        let _work = toolbox_storage::work()?;
        let scratch = tempfile::tempdir().map_err(|_| STORAGE)?;
        #[cfg(not(test))]
        let home = toolbox_storage::shared_home(&crate::data_root().ok_or(STORAGE)?);
        #[cfg(test)]
        let home = scratch.path().join("shared");
        let profile = Profile::open_shared(scratch.path(), &home).map_err(|_| STORAGE)?;
        Ok(Self {
            profile,
            _scratch: scratch,
        })
    }

    pub(super) fn add_to_copy(&self, revision: &str, target: &str, name: &str) -> Result<String> {
        let _work = toolbox_storage::work()?;
        if revision.len() != 32 || !revision.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Choose a valid difficulty revision.");
        }
        let hash = revision.to_ascii_lowercase();
        let stale = "Copy changed. Reopen Add to copy and choose the latest version.";
        let saved = if target.is_empty() {
            let name = name.trim();
            if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
                return Err("Choose a name of up to 256 UTF-8 bytes without control characters.");
            }
            self.profile
                .create_collection_from_hashes(name, &[hash])
                .map_err(|_| "Cannot create copy. Check its name and storage.")?
        } else {
            let (id, number) = target
                .strip_prefix("copy:")
                .and_then(|s| s.split_once(':'))
                .ok_or(stale)?;
            let version = number.parse().map_err(|_| stale)?;
            let mut draft = self
                .profile
                .collection_copy(id, version)
                .map_err(|_| stale)?;
            if draft.hashes.len() >= 100_000 {
                return Err("This copy has reached its entry limit.");
            }
            draft.hashes.push(hash);
            self.profile
                .save_collection_copy(id, version, &draft.version.name, &draft.hashes)
                .map_err(|_| stale)?
        };
        Ok(format!(
            "Added to {} · v{} ({} entries)",
            saved.version.name, saved.version.version, saved.version.count
        ))
    }

    pub(super) fn choices(&self) -> Result<Vec<super::Choice>> {
        let _work = toolbox_storage::work()?;
        let mut choices = vec![super::Choice {
            label: "All collections".into(),
            ..Default::default()
        }];
        for c in self.profile.collections().map_err(|_| STORAGE)? {
            choices.push(super::Choice {
                label: format!("{} · {}", c.name, c.source),
                id: c.id,
                revision: c.revision,
            });
        }
        for c in self.profile.collection_copies().map_err(|_| STORAGE)? {
            choices.push(super::Choice {
                label: format!("Toolbox · {} · v{} ({})", c.name, c.version, c.count),
                id: format!("copy:{}:{}", c.id, c.version),
                revision: c.version.to_string(),
            });
        }
        Ok(choices)
    }

    pub(super) fn stats(
        &self,
        hashes: &[String],
    ) -> Result<Vec<Option<score_engine::catalog::BeatmapDetails>>> {
        let _work = toolbox_storage::work()?;
        self.profile
            .beatmap_card_details(hashes)
            .map_err(|_| REFRESH)
    }

    pub(super) fn refresh(&self, job: &score_engine::BeatmapRefresh) -> Result<()> {
        let _work = toolbox_storage::work()?;
        self.profile
            .refresh_beatmaps_with(job)
            .map_err(|_| REFRESH)?;
        Ok(())
    }
    /// Return up to 100 distinct revisions with labels and the next offset.
    ///
    /// # Errors
    /// Rejects oversized requests, updates in progress and stale or missing catalogs.
    #[cfg(test)]
    pub fn search(&self, q: &str, offset: usize) -> Result<Page> {
        self.filtered(q, offset, &Default::default())
    }

    pub(super) fn filtered(
        &self,
        q: &str,
        offset: usize,
        filters: &crate::play_filters::ReplaySearch,
    ) -> Result<Page> {
        const INVALID: &str = "Use a shorter search or narrow the results.";
        const MAX_OFFSET: usize = 1_000_000;
        let _work = toolbox_storage::work()?;
        if q.len() > 1024 || q.split_whitespace().count() > 32 || offset > MAX_OFFSET {
            return Err(INVALID);
        }
        let page = self
            .profile
            .beatmaps(&Query {
                search: q.to_owned(),
                collection: filters
                    .collection
                    .as_ref()
                    .map(|p| p.0.clone())
                    .unwrap_or_default(),
                collection_revision: filters.collection.as_ref().map(|p| p.1.clone()),
                mode: u8::try_from(filters.mode - 1).ok(),
                kind: match filters.client {
                    1 => Some("stable".into()),
                    2 => Some("lazer".into()),
                    _ => None,
                },
                offset: offset as u32,
                limit: 100,
                ..Query::default()
            })
            .map_err(|_| REFRESH)?;
        let end = offset + page.items.len();
        let next = (end < page.total as usize && end <= MAX_OFFSET).then_some(end);
        let rows = page
            .items
            .into_iter()
            .map(|map| {
                let label = format!(
                    "{} – {} [{}] · {}",
                    map.artist, map.title, map.difficulty, map.mapper
                );
                (map.revision, label)
            })
            .collect();
        Ok((rows, next))
    }

    /// Resolve an exact recording hash or picker choice, even before a search.
    ///
    /// # Errors
    /// Fails during an update or if no authorized copy still matches the hash.
    pub fn load(&self, hash: &str) -> Result<Media> {
        let _work = toolbox_storage::work()?;
        if hash.len() != 32 {
            return Err(UNAVAILABLE);
        }
        let revision = hash.to_ascii_lowercase();
        let chart = self
            .profile
            .beatmap_bytes(&revision)
            .map_err(|_| UNAVAILABLE)?
            .ok_or(UNAVAILABLE)?;
        // Each lookup rechecks current folder grants. A missing or damaged
        // optional asset must still allow silent playback on a plain field.
        Ok(Media {
            chart,
            background: self.profile.beatmap_cover(&revision).ok().flatten(),
            audio: self.profile.song_bytes(&revision).ok().flatten(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_engine::Installation;
    use std::fs;

    type Test = std::result::Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn viewer_copy_keeps_order_and_rejects_a_stale_destination() -> Test {
        let maps = Maps::open()?;
        let revision = "123456789abcdef0123456789abcdef0";
        assert!(maps.add_to_copy("bogus", "", "Name").is_err());
        assert!(maps.add_to_copy(revision, "", " ").is_err());
        maps.add_to_copy(revision, "", "Test copy")?;
        let first = maps.profile.collection_copies()?.remove(0);
        let pin = format!("copy:{}:{}", first.id, first.version);
        maps.add_to_copy(revision, &pin, "")?;
        assert!(maps.add_to_copy(revision, &pin, "").is_err());
        let copy = maps.profile.collection_copy(&first.id, first.version + 1)?;
        assert_eq!(copy.hashes, vec![revision, revision]);
        Ok(())
    }

    #[test]
    fn replay_lookup_checks_live_revision_media_and_grants() -> Test {
        let tmp = tempfile::tempdir()?;
        let stable = tmp.path().join("stable");
        let songs = stable.join("Songs/Set");
        fs::create_dir_all(&songs)?;
        let path = songs.join("map.osu");
        let bytes = b"osu file format v14\n[General]\nAudioFilename: music.ogg\n\
                      [Metadata]\nArtist:Example\nTitle:Song\nCreator:Mapper\nVersion:Hard\n\
                      [Events]\n0,0,\"cover.png\",0,0\n";
        let hash = osu_media::parse(bytes)?.hash;
        fs::write(&path, bytes)?;
        fs::write(songs.join("music.ogg"), b"OggSfixture")?;
        let cover = b"\x89PNG\r\n\x1a\nfixture";
        fs::write(songs.join("cover.png"), cover)?;
        let maps = Maps::open()?;
        let shared = maps._scratch.path().join("shared");
        let publisher = Profile::open_shared(&tmp.path().join("publisher"), &shared)?;
        publisher.add(Installation::Stable(&stable, None))?;
        publisher.refresh_beatmaps()?;

        let media = maps.load(&hash.to_ascii_uppercase())?;
        assert_eq!(media.chart, bytes);
        assert_eq!(media.background.as_deref(), Some(cover.as_slice()));
        assert_eq!(media.audio.as_deref(), Some(b"OggSfixture".as_slice()));
        assert!(maps.load("../map.osu").is_err());
        assert!(maps.load(&"0".repeat(32)).is_err());

        fs::remove_file(songs.join("cover.png"))?;
        fs::write(songs.join("music.ogg"), b"unknown")?;
        let silent = maps.load(&hash)?;
        assert!(silent.background.is_none() && silent.audio.is_none());
        fs::write(&path, b"changed")?;
        assert!(maps.load(&hash).is_err());
        fs::write(&path, bytes)?;
        publisher.remove(0)?;
        assert!(maps.load(&hash).is_err());
        assert!(maps.search("", 0).is_err());
        Ok(())
    }

    #[test]
    fn search_pages_published_revisions_without_rescanning() -> Test {
        let maps = Maps::open()?;
        let game = tempfile::tempdir()?;
        let stable = game.path().join("stable");
        let songs = stable.join("Songs");
        fs::create_dir_all(&songs)?;
        for n in 0..101 {
            let chart = format!(
                "osu file format v14\n[Metadata]\nArtist:Example\nTitle:Song {n:03}\nCreator:Mapper\nVersion:Hard\n"
            );
            fs::write(songs.join(format!("{n}.osu")), chart)?;
        }
        maps.profile.add(Installation::Stable(&stable, None))?;
        assert!(maps.search("", 0).is_err());
        maps.profile.refresh_beatmaps()?;

        let (first, next) = maps.search("mapper HARD", 0)?;
        assert_eq!(first.len(), 100);
        assert_eq!(next, Some(100));
        let (last, end) = maps.search("mapper HARD", 100)?;
        assert_eq!(last.len(), 1);
        assert_eq!(end, None);
        assert!(last[0].1.contains("Song 100 [Hard]"));
        assert_eq!(maps.search(&last[0].0, 0)?.0, last);
        assert!(maps.search("unmatched", 0)?.0.is_empty());
        assert!(maps.search("", usize::MAX).is_err());
        Ok(())
    }
}
