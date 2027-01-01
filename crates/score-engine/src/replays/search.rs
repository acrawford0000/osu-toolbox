//! Query the committed score history before checking recording availability.
use super::{
    ReadBudget, ReplayAttempt, ReplayPlayer, files_for_score, loose, media_stamp, metadata,
    playback_records,
};
use crate::{Error, Profile, collections::sql, sources};
use rusqlite::{Connection, functions::FunctionFlags, params};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

mod comparison;
pub use comparison::ReplayComparison;
mod mods;
pub use mods::ReplayModFilter;
mod order;
mod players;
pub(crate) use order::RankCache;
use order::{Candidate, Item};
pub use order::{ReplayOrder, ReplaySort};
pub(crate) use players::PlayerCache;

#[cfg(test)]
mod tests;

const PAGE: usize = 24;
const CANDIDATES: usize = 256;
const SEARCH_PROBE_BYTES: usize = 32 << 20;

// Use the canonical play for grouping and results even when a linked
// installation is the one holding the recording.
const HISTORY_CLIENT: &str = "
    (?1 IS NULL OR json_extract(s.data,'$.source')=?1 OR EXISTS (
        SELECT 1 FROM score_links a JOIN scores other ON other.id=a.alias_id
        WHERE a.canonical_id=s.id AND json_extract(other.data,'$.source')=?1))
    AND NOT EXISTS (SELECT 1 FROM score_links WHERE alias_id=s.id)";

/// Playable recordings selected from a bounded portion of the matching history.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaySearchPage {
    /// Exact local score IDs or session-discovered loose export IDs.
    pub rows: Vec<ReplayAttempt>,
    /// Player groups for this client and origin, independent of the current page and query.
    /// Includes indexed scores before file verification, up to 8,192 distinct choices.
    pub players: Vec<String>,
    /// Current picker label, including after a name change or a new account link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_player: Option<String>,
    /// Continue at this position, even after an empty page if candidates failed verification.
    pub next: Option<usize>,
    /// An installation is unavailable, its score index needs refreshing, or an export scan was incomplete.
    pub unavailable: bool,
    /// Loose exports are still being inspected. Repeat the current query from the first page.
    pub indexing: bool,
    /// Database and export inventory versions that determine page boundaries.
    pub revision: String,
}

/// An explicit Score Explorer display link between two imported player keys.
#[derive(Clone, Eq, PartialEq, serde::Deserialize, Serialize)]
pub struct ReplayNameLink {
    /// Historical key, either `name:<normalized name>` or `id:<number>`.
    pub from: String,
    /// Preferred key from the same imported library.
    pub to: String,
}

/// Optional revision constraints, intersected before page boundaries.
#[derive(Default)]
pub struct ReplayScope<'a> {
    /// All of these comparisons must match before ranking across both sources.
    pub comparisons: &'a [ReplayComparison],
    /// Match the recorded mods before applying candidate limits.
    pub mods: Option<&'a ReplayModFilter>,
    /// Optional check against verified play values before filling a page.
    /// Keep this pure and cheap. The scan budget and continuation cursor
    /// still count candidates, including rejected recordings.
    pub accepts: Option<&'a dyn Fn(&ReplayAttempt) -> bool>,
    /// Picker label or exact case-insensitive name belonging to one player group.
    pub player: Option<&'a str>,
    /// Local display groups applied after resolving imported accounts.
    pub name_links: &'a [ReplayNameLink],
    /// Exact replay beatmap MD5.
    pub hash: Option<&'a str>,
    /// Installed revision anchoring a mapset search, mutually exclusive with `hash`.
    pub mapset: Option<&'a str>,
    /// Shared collection ID and its expected revision.
    pub collection: Option<(&'a str, &'a str)>,
    /// Rank all matching recordings before probing the current page.
    pub order: ReplayOrder,
}

fn contains(members: &[u8], hash: &str) -> bool {
    osu_source::revision_md5(hash)
        .is_some_and(|id| members.as_chunks::<16>().0.binary_search(&id).is_ok())
}

struct Filter<'a> {
    query: Vec<String>,
    comparisons: &'a [ReplayComparison],
    mods: Option<&'a ReplayModFilter>,
    player: Option<players::Selection>,
    kind: Option<&'a str>,
    mode: Option<u8>,
    hash: Option<&'a str>,
}

impl<'a> Filter<'a> {
    fn new(
        query: &str,
        kind: Option<&'a str>,
        mode: Option<u8>,
        hash: Option<&'a str>,
        player: Option<&'a str>,
    ) -> Result<Self, Error> {
        if query.len() > 256
            || player.is_some_and(|name| !players::selectable(name))
            || kind.is_some_and(|s| !matches!(s, "stable" | "lazer"))
            || mode.is_some_and(|m| m > 3)
            || hash.is_some_and(|h| osu_source::revision_md5(h).is_none())
        {
            return Err(filter_error());
        }
        Ok(Self {
            comparisons: &[],
            mods: None,
            query: fold(query).split_whitespace().map(str::to_owned).collect(),
            player: None,
            kind,
            mode,
            hash,
        })
    }

    fn matches(&self, export: &loose::Export) -> bool {
        let row = &export.attempt;
        self.kind.is_none_or(|kind| row.source == kind)
            && self
                .player
                .as_ref()
                .is_none_or(|selection| selection.matches(&row.player, &row.date, None, false))
            && self.mode.is_none_or(|mode| row.mode == mode)
            && self
                .hash
                .is_none_or(|hash| hash.eq_ignore_ascii_case(&row.hash))
            && self
                .query
                .iter()
                .all(|term| export.search_text.contains(term))
    }
}

// The observer revision brackets the read transaction, so rowids are only
// meaningful within one database snapshot. Grow on demand as SQL encounters
// candidate rows. Even a partial index must leave every other row searchable.
#[derive(Default)]
pub(crate) struct TextIndex {
    revision: i64,
    rows: HashMap<i64, String>,
    bytes: usize,
}
type SharedText = std::sync::Arc<std::sync::Mutex<TextIndex>>;
fn matches_terms(terms: &[String], fields: &str) -> bool {
    terms.iter().all(|word| fields.contains(word.as_str()))
}
fn searchable(fields: &str, legacy_mods: Option<u32>, aliases_json: &str) -> String {
    let mut fields = fold(fields);
    if let Some(bits) = legacy_mods {
        fields.push(' ');
        fields.push_str(&super::legacy_mod_text(bits).to_ascii_lowercase());
    }
    if !aliases_json.is_empty()
        && aliases_json != "[]"
        && let Ok(aliases) = serde_json::from_str::<Vec<String>>(aliases_json)
    {
        fields.push(' ');
        fields.push_str(&fold(&aliases.join(" ")));
    }
    fields
}

pub(super) fn fold(text: &str) -> String {
    let mut folded = text.to_lowercase();
    if folded.contains(['\u{27}', '\u{2019}']) {
        folded.retain(|ch| !matches!(ch, '\u{27}' | '\u{2019}'));
    }
    folded
}

impl Profile {
    /// Search installed stable and lazer recordings offline.
    ///
    /// Loose exports are searched by filename, player and available catalog metadata.
    /// The origin filter accepts `history` and `exports`, or omit it for both.
    /// Shared score history is filtered before the availability checks. Continue at
    /// the returned offset until it is absent. Begin again at zero after a rescan,
    /// installation change or change to the filters.
    ///
    /// # Errors
    /// Rejects invalid filters or offsets, changed grants and unavailable profile storage.
    pub fn search_replays(
        &self,
        query: &str,
        kind: Option<&str>,
        mode: Option<u8>,
        hash: Option<&str>,
        origin: Option<&str>,
        offset: usize,
    ) -> Result<ReplaySearchPage, Error> {
        self.search_scoped_replays(
            query,
            kind,
            mode,
            ReplayScope {
                hash,
                ..ReplayScope::default()
            },
            origin,
            offset,
        )
    }

    /// Search recordings in a published collection, mapset, or exact revision.
    /// Both exported files and imported scores use the same packed membership.
    ///
    /// # Errors
    /// As for [Self::search_replays], also rejects a changed collection.
    pub fn search_scoped_replays(
        &self,
        query: &str,
        kind: Option<&str>,
        mode: Option<u8>,
        scope: ReplayScope<'_>,
        origin: Option<&str>,
        offset: usize,
    ) -> Result<ReplaySearchPage, Error> {
        let mut filter = Filter::new(query, kind, mode, scope.hash, scope.player)?;
        if scope.comparisons.len() > 64 || scope.comparisons.iter().any(|term| !term.valid()) {
            return Err(filter_error());
        }
        filter.comparisons = scope.comparisons;
        if scope.mods.is_some_and(|mods| !mods.valid()) {
            return Err(filter_error());
        }
        filter.mods = scope.mods;
        if scope.name_links.len() > 8192
            || scope
                .name_links
                .iter()
                .any(|link| link.from.len() > 261 || link.to.len() > 261)
        {
            return Err(filter_error());
        }
        if scope.mapset.is_some_and(|anchor| {
            scope.hash.is_some() || osu_source::revision_md5(anchor).is_none()
        }) {
            return Err(filter_error());
        }
        if origin.is_some_and(|s| !matches!(s, "history" | "exports")) {
            return Err(Error::Operation("Invalid replay search origin".into()));
        }
        let _ = i64::try_from(
            offset
                .checked_add(CANDIDATES + PAGE)
                .ok_or_else(offset_error)?,
        )
        .map_err(|_| offset_error())?;
        self.check_folders()?;
        let mut members = scope
            .collection
            .map(|(id, version)| self.collection_members(id, version))
            .transpose()?;
        if let Some(anchor) = scope.mapset {
            let catalog = self.read_published(false)?;
            let mut set = crate::catalog::set_members(&catalog, anchor)?;
            if let Some(collection) = &members {
                let ids = collection.as_chunks::<16>().0;
                set.retain(|id| ids.binary_search(id).is_ok());
            }
            members = Some(set.into_flattened());
        }
        // Capture the observer version before pinning the read transaction.
        // A concurrent commit can invalidate this page, never re-label it as newer.
        let history_revision = self.revision()?;
        let mut reader = self.music_reader()?;
        let db = reader.transaction().map_err(sql)?;
        let sources = sources::list(&db)?;
        let exports = if origin == Some("history") {
            loose::ExportSnapshot::default()
        } else {
            self.replay_exports(&sources)?
        };
        // Only stable snapshots can share rowids. If the commit happened while
        // pinning the read, this page has a transitional, uncacheable revision.
        let observed = self.revision()?;
        let stable = observed == history_revision;
        let roster = self.player_choices(
            &db,
            stable.then_some(history_revision),
            &exports,
            scope.name_links,
        )?;
        filter.player = scope.player.map(|name| roster.select(name));
        let selected_player = filter.player.as_ref().map(|p| p.label.clone());
        let mut revision = format!("{history_revision}:{observed}:{}", exports.revision);
        if !scope.name_links.is_empty() {
            use sha2::{Digest, Sha256};
            let links = serde_json::to_vec(scope.name_links).map_err(|_| filter_error())?;
            revision.push_str(&format!(":players-{:x}", Sha256::digest(links)));
        }
        if let Some(membership) = &members {
            use sha2::{Digest, Sha256};
            revision.push_str(&format!(":{:x}", Sha256::digest(membership)));
        }
        let indexing = exports.indexing;
        let unavailable = exports.unavailable
            || origin != Some("exports")
                && sources
                    .iter()
                    .filter(|s| kind.is_none_or(|k| s.kind == k))
                    .any(|s| stale_source(&db, s));
        let lazer = crate::calculators::selected(&db) == "lazer";
        let order = scope.order;
        let key = order::RankKey::new(&revision, order, &filter, origin);
        let cached = self
            .replay_rank
            .lock()
            .map_err(|_| Error::Busy)?
            .as_ref()
            .filter(|entry| stable && entry.key == key)
            .map(|entry| entry.items.clone());
        let ranked = if let Some(items) = cached {
            items
        } else {
            let mut candidates = Vec::new();
            let mut seen = HashSet::new();
            for (index, export) in exports.rows.iter().enumerate() {
                if !filter.matches(export)
                    || members
                        .as_ref()
                        .is_some_and(|m| !contains(m, &export.attempt.hash))
                    || !seen.insert((&export.attempt.source, export.identity))
                {
                    continue;
                }
                let projected;
                let row = if !filter.comparisons.is_empty()
                    || filter.mods.is_some()
                    || matches!(
                        order.by,
                        ReplaySort::Pp | ReplaySort::Stars | ReplaySort::Accuracy
                    ) {
                    projected = project_export(&db, &export.attempt, lazer)?;
                    &projected
                } else {
                    &export.attempt
                };
                if filter
                    .mods
                    .is_some_and(|mods| !mods.matches(&row.mods_display, row.mode))
                    || !filter
                        .comparisons
                        .iter()
                        .all(|term| term.matches(row.stars, row.played))
                {
                    continue;
                }
                candidates.push(Candidate::export(index, row, order.by));
            }
            if origin != Some("exports") {
                let index = stable.then(|| (history_revision, self.replay_text.clone()));
                rank_history(
                    &db,
                    lazer,
                    filter,
                    members,
                    order,
                    offset,
                    &mut candidates,
                    index,
                )?;
            }
            let items = order.rank(candidates);
            // Date uses the existing index and reads only the needed prefix.
            if stable && order.by != ReplaySort::Date && items.len() <= 250_000 {
                *self.replay_rank.lock().map_err(|_| Error::Busy)? = Some(RankCache {
                    key,
                    items: items.clone(),
                });
            }
            items
        };
        let (rows, next) = verified_page(
            &db,
            &sources,
            &exports,
            lazer,
            kind,
            offset,
            &ranked,
            scope.accepts,
        )?;
        Ok(ReplaySearchPage {
            rows,
            players: roster.names(kind, origin),
            selected_player,
            next,
            unavailable,
            indexing,
            revision,
        })
    }

    /// Open a score or loose export found by [Self::search_replays].
    ///
    /// # Errors
    /// Rejects invalid export IDs, changed grants and unavailable profile storage.
    pub fn open_replay_result(
        &self,
        id: &str,
        kind: Option<&str>,
    ) -> Result<Option<Vec<u8>>, Error> {
        if kind.is_some_and(|s| !matches!(s, "stable" | "lazer")) {
            return Err(Error::Operation("Invalid replay source".into()));
        }
        let Some(key) = id.strip_prefix("export:") else {
            let Some(kind) = kind else {
                return self.replay_bytes(id);
            };
            self.check_folders()?;
            let mut reader = self.music_reader()?;
            let db = reader.transaction().map_err(sql)?;
            let mut rows = playback_records(&db, id)?;
            rows.retain(|score| score.source == kind);
            return Ok(super::local_bytes(
                &db,
                id,
                &rows,
                &mut ReadBudget::default(),
            )?);
        };
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(Error::Operation("Invalid replay export ID".into()));
        }
        self.check_folders()?;
        let reader = self.music_reader()?;
        let exports = self.replay_exports(&sources::list(&reader)?)?;
        Ok(exports
            .rows
            .iter()
            .find(|e| e.attempt.id == id && kind.is_none_or(|source| source == e.attempt.source))
            .and_then(loose::Export::open))
    }
}

fn offset_error() -> Error {
    Error::Operation("Invalid replay search offset".into())
}

fn filter_error() -> Error {
    Error::Operation("Invalid replay search filter".into())
}

pub(super) fn stale_source(db: &Connection, source: &sources::GameSource) -> bool {
    if !source.is_readable() {
        return true;
    }
    let root = Path::new(&source.root);
    let install = sources::key(&source.kind, root);
    if source.kind == "lazer" {
        let indexed = metadata(db, &format!("replay_stamp:{install}"));
        return !media_stamp(root).is_ok_and(|value| indexed.as_ref() == Some(&value));
    }
    osu_media::safe_file(root, Path::new("scores.db")).is_some_and(|db_path| {
        let indexed = metadata(db, &format!("stable_stamp:{install}"));
        !crate::library::stamp(&db_path)
            .is_ok_and(|stamp| indexed.is_some_and(|v| v.contains(&format!("|{stamp}|catalog:"))))
    })
}

/// Export IDs identify files. Attribute stats only to a single matching play,
/// keeping its recording ID, client and file availability independent.
pub(super) fn project_export(
    db: &Connection,
    attempt: &ReplayAttempt,
    lazer: bool,
) -> Result<ReplayAttempt, Error> {
    let mut row = attempt.clone();
    if let Some(mut play) = exported_play(db, attempt)? {
        crate::calculators::project_play(db, &mut play, lazer)?;
        if !play.mods_display.trim().is_empty() {
            row.mods_display.clone_from(&play.mods_display);
        } else if row.mods_display == "Unknown" && !play.gameplay_lazer {
            row.mods_display = super::legacy_mod_text(play.mods);
        }
        row.pp = play.pp;
        row.stars = play.stars;
        row.played = play.played_difficulty();
        row.accuracy = play.accuracy.or(row.accuracy);
        let (rate, adjust) = super::score_settings(&play);
        row.rate = row.rate.or(rate);
        row.difficulty_adjust = adjust;
        if row.mapper.is_empty() {
            row.mapper = play.mapper;
        }
    }
    Ok(row)
}

fn exported_play(
    db: &Connection,
    replay: &ReplayAttempt,
) -> Result<Option<crate::library::Score>, Error> {
    Ok(matching_play(db, ReplayIdentity::from(replay), false)?.canonical)
}

struct ReplayIdentity<'a> {
    hash: &'a str,
    mode: u8,
    player: &'a str,
    date: &'a str,
    mods: u32,
    raw_score: u64,
    combo: u32,
    hits: osu_scores::Hits,
}

impl<'a> From<&'a ReplayAttempt> for ReplayIdentity<'a> {
    fn from(replay: &'a ReplayAttempt) -> Self {
        Self {
            hash: &replay.hash,
            mode: replay.mode,
            player: &replay.player,
            date: &replay.date,
            mods: replay.mods,
            raw_score: replay.raw_score.into(),
            combo: replay.combo,
            hits: osu_scores::Hits {
                n300: replay.n300,
                n100: replay.n100,
                n50: replay.n50,
                n_geki: replay.n_geki,
                n_katu: replay.n_katu,
                misses: replay.misses,
            },
        }
    }
}

impl<'a> From<&'a osu_replay::Replay> for ReplayIdentity<'a> {
    fn from(replay: &'a osu_replay::Replay) -> Self {
        Self {
            hash: &replay.hash,
            mode: replay.mode,
            player: &replay.player,
            date: &replay.date,
            mods: replay.mods,
            raw_score: replay.score,
            combo: replay.combo,
            hits: replay.hits,
        }
    }
}

#[derive(Default)]
struct MatchingPlay {
    canonical: Option<crate::library::Score>,
    confirmed_account: AccountEvidence,
    inferred_account: AccountEvidence,
}

#[derive(Default)]
enum AccountEvidence {
    #[default]
    Absent,
    Match(u64),
    Conflict,
}

impl AccountEvidence {
    fn add(&mut self, id: u64) {
        match *self {
            Self::Absent => *self = Self::Match(id),
            Self::Match(previous) if id != previous => *self = Self::Conflict,
            _ => {}
        }
    }
}

fn matching_play(
    db: &Connection,
    replay: ReplayIdentity<'_>,
    include_account: bool,
) -> Result<MatchingPlay, Error> {
    use chrono::{DateTime, TimeDelta};
    const LIMIT: u32 = 32;
    let Ok(time) = DateTime::parse_from_rfc3339(replay.date) else {
        return Ok(MatchingPlay::default());
    };
    // Both importers store UTC, with either Z or +00:00 and varying precision.
    // Use the existing date index, including both sides of a second boundary.
    let prefix = |seconds| {
        time.checked_add_signed(TimeDelta::seconds(seconds))
            .map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string())
    };
    let (Some(start), Some(end)) = (prefix(-1), prefix(2)) else {
        return Ok(MatchingPlay::default());
    };
    let mut query = db
        .prepare_cached(
            "SELECT s.id,s.data,link.canonical_id FROM scores s
         LEFT JOIN score_links link ON link.alias_id=s.id
         WHERE json_extract(s.data,'$.date')>=?1 AND json_extract(s.data,'$.date')<?2
         LIMIT ?3",
        )
        .map_err(sql)?;
    let mut candidates = query.query(params![start, end, LIMIT + 1]).map_err(sql)?;
    let mut canonical_id = None;
    let mut multiple_groups = false;
    let mut matched = MatchingPlay::default();
    for i in 0..=LIMIT {
        let Some(row) = candidates.next().map_err(sql)? else {
            break;
        };
        if i == LIMIT {
            return Ok(MatchingPlay::default());
        }
        let data: String = row.get(1).map_err(sql)?;
        let Ok(mut play) = serde_json::from_str::<crate::library::Score>(&data) else {
            return Ok(MatchingPlay::default());
        };
        if play.map_hash.len() == 64 {
            Profile::project_revisions(db, std::slice::from_mut(&mut play))?;
        }
        if !replay.hash.eq_ignore_ascii_case(&play.map_hash)
            || replay.mode != play.mode
            || replay.player.is_empty()
            || replay.player != play.player
            || replay.mods != play.mods
            || replay.raw_score != u64::from(play.raw_score)
            || replay.combo != play.combo
            || replay.hits.n300 != play.n300
            || replay.hits.n100 != play.n100
            || replay.hits.n50 != play.n50
            || replay.hits.misses != play.misses
            || (play.mode == 3 && replay.hits.n_geki != play.n_geki)
            || (matches!(play.mode, 2 | 3) && replay.hits.n_katu != play.n_katu)
            || !DateTime::parse_from_rfc3339(&play.date)
                .is_ok_and(|date| date.timestamp_millis().abs_diff(time.timestamp_millis()) <= 1)
        {
            continue;
        }
        let id: String = row.get(0).map_err(sql)?;
        let linked: Option<String> = row.get(2).map_err(sql)?;
        if play.id != id {
            return Ok(MatchingPlay::default());
        }
        let target = linked.as_deref().unwrap_or(&id);
        multiple_groups |= canonical_id.as_deref().is_some_and(|prior| prior != target);
        if canonical_id.is_none() {
            canonical_id = Some(target.to_owned());
        }
        if include_account && let Some(account) = recorded_account(db, &play, time) {
            if account.inferred {
                matched.inferred_account.add(account.id);
            } else {
                matched.confirmed_account.add(account.id);
            }
        }
        // A dangling or mismatched alias cannot supply stats for its target.
        if linked.is_none() {
            matched.canonical = Some(play);
        }
    }
    if multiple_groups {
        matched.canonical = None;
    }
    Ok(matched)
}

fn recorded_account(
    db: &Connection,
    play: &crate::library::Score,
    time: chrono::DateTime<chrono::FixedOffset>,
) -> Option<ReplayPlayer> {
    let id = play
        .player_id
        .filter(|id| (2..=i32::MAX as u64).contains(id))?;
    let inferred = !play.gameplay_lazer && play.solo_online_id.is_none();
    if inferred {
        // Older lazer imports could have assigned the current owner of a
        // username. Honor evidence that the account did not exist then.
        let joined = metadata(db, &format!("player_profile:{id}"))
            .and_then(|json| serde_json::from_str::<crate::player_profiles::Profile>(&json).ok())
            .filter(|profile| profile.id == id)
            .and_then(|profile| chrono::DateTime::parse_from_rfc3339(&profile.joined).ok());
        if joined.is_some_and(|joined| time < joined) {
            return None;
        }
    }
    Some(ReplayPlayer { id, inferred })
}

impl Profile {
    /// Identify the player of a decoded recording from its lazer details or
    /// the exact matching play in an existing shared history. This never looks
    /// up a username, consults manual grouping or writes the score library.
    ///
    /// # Errors
    /// Returns an error if the shared history exists but cannot be read safely.
    pub fn replay_player(
        shared: &Path,
        replay: &osu_replay::Replay,
    ) -> Result<Option<ReplayPlayer>, Error> {
        Self::replay_context(shared, replay).map(|(player, _)| player)
    }

    /// Resolve account evidence and the unique play's selected star rating in one snapshot.
    /// Unavailable calculator results never change account attribution.
    ///
    /// # Errors
    /// Returns an error if the shared history cannot be read safely.
    pub fn replay_context(
        shared: &Path,
        replay: &osu_replay::Replay,
    ) -> Result<(Option<ReplayPlayer>, Option<f64>), Error> {
        let recorded = replay.recorded_player_id().map(|id| ReplayPlayer {
            id,
            inferred: false,
        });
        let Some(mut reader) = Self::suite_reader(shared)? else {
            return Ok((recorded, None));
        };
        let db = reader.transaction().map_err(sql)?;
        let matched = matching_play(&db, replay.into(), true)?;
        let stars = matched.canonical.as_ref().and_then(|play| {
            let mut play = play.clone();
            crate::calculators::project_play(
                &db,
                &mut play,
                crate::calculators::selected(&db) == "lazer",
            )
            .ok()?;
            play.stars.filter(|s| s.is_finite())
        });
        Ok((matched.player(recorded), stars))
    }
}

impl MatchingPlay {
    fn player(&self, recorded: Option<ReplayPlayer>) -> Option<ReplayPlayer> {
        // The replay's own account and the exact independently identified play
        // are stronger evidence than a legacy Realm username association.
        let confirmed = match self.confirmed_account {
            AccountEvidence::Conflict => return None,
            AccountEvidence::Match(id) if recorded.is_some_and(|file| file.id != id) => {
                return None;
            }
            AccountEvidence::Match(id) => Some(ReplayPlayer {
                id,
                inferred: false,
            }),
            AccountEvidence::Absent => None,
        };
        if recorded.is_some() || self.canonical.is_none() {
            return recorded;
        }
        confirmed.or(match self.inferred_account {
            AccountEvidence::Match(id) => Some(ReplayPlayer { id, inferred: true }),
            AccountEvidence::Conflict | AccountEvidence::Absent => None,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn rank_history(
    db: &Connection,
    lazer: bool,
    filter: Filter<'_>,
    members: Option<Vec<u8>>,
    order: ReplayOrder,
    offset: usize,
    candidates: &mut Vec<Candidate>,
    index: Option<(i64, SharedText)>,
) -> Result<(), Error> {
    let scope = if filter.hash.is_some() {
        "lower(json_extract(s.data,'$.mapHash')) IN (
            SELECT lower(?3) UNION ALL SELECT sha FROM verified_revisions WHERE md5=lower(?3))"
    } else {
        "?3 IS NULL"
    };
    let membership = if let Some(members) = members {
        db.create_scalar_function(
            "in_replay_membership",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            move |ctx| {
                Ok(ctx
                    .get_raw(0)
                    .as_str_or_null()?
                    .is_some_and(|hash| contains(&members, hash)))
            },
        )
        .map_err(sql)?;
        "in_replay_membership(CASE length(json_extract(s.data,'$.mapHash'))
          WHEN 64 THEN (SELECT md5 FROM verified_revisions WHERE sha=lower(json_extract(s.data,'$.mapHash')))
          ELSE json_extract(s.data,'$.mapHash') END)"
    } else {
        "1"
    };
    let matches = if filter.query.is_empty() {
        "1"
    } else {
        crate::readings::register(db)?;
        let terms = filter.query;
        if let Some((version, cache)) = &index
            && let Ok(mut state) = cache.lock()
            && state.revision != *version
        {
            *state = TextIndex {
                revision: *version,
                ..Default::default()
            };
        }
        let reads = index.clone();
        let query = terms.clone();
        db.create_scalar_function(
            "replay_text_hit",
            1,
            FunctionFlags::SQLITE_UTF8,
            move |ctx| {
                let id = ctx.get::<i64>(0)?;
                Ok(reads.as_ref().and_then(|(version, cache)| {
                    let state = cache.lock().ok()?;
                    if state.revision != *version {
                        return None;
                    }
                    state.rows.get(&id).map(|s| matches_terms(&query, s))
                }))
            },
        )
        .map_err(sql)?;
        db.create_scalar_function(
            "matches_replay",
            4,
            FunctionFlags::SQLITE_UTF8,
            move |ctx| {
                let fields = searchable(
                    ctx.get_raw(0).as_str()?,
                    ctx.get(1)?,
                    ctx.get_raw(2).as_str_or_null()?.unwrap_or_default(),
                );
                let found = matches_terms(&terms, &fields);
                if let Some((version, cache)) = &index
                    && let Ok(mut state) = cache.lock()
                    && state.revision == *version
                    && state.rows.len() < 200_000
                    && state.bytes + fields.capacity() <= 32 << 20
                {
                    let id = ctx.get::<i64>(3)?;
                    if !state.rows.contains_key(&id) {
                        state.bytes += fields.capacity();
                        state.rows.insert(id, fields);
                    }
                }
                Ok(found)
            },
        )
        .map_err(sql)?;
        "coalesce(replay_text_hit(s.rowid),matches_replay(concat_ws(' ',
            json_extract(s.data,'$.title'), json_extract(s.data,'$.titleRomanized'),
            title_alias(json_extract(s.data,'$.title')),
            json_extract(s.data,'$.artist'), json_extract(s.data,'$.artistRomanized'),
            json_extract(s.data,'$.difficulty'), json_extract(s.data,'$.mapper'), json_extract(s.data,'$.player'),
            json_extract(s.data,'$.modsDisplay'), json_extract(s.data,'$.date')),
            CASE WHEN trim(coalesce(json_extract(s.data,'$.modsDisplay'),''))=''
                THEN json_extract(s.data,'$.mods') END,
            json_extract(s.data,'$.playerAliases'),s.rowid))"
    };

    let comparisons = filter.comparisons;
    let rating = matches!(order.by, ReplaySort::Pp | ReplaySort::Stars)
        || comparisons.iter().any(ReplayComparison::needs_rating);
    let (projection, join) = if comparisons.is_empty() && filter.mods.is_none() {
        order.by.projection(lazer)
    } else if rating {
        ReplaySort::Stars.projection(lazer)
    } else {
        ("s.data", "")
    };
    let (player, spellings) = if let Some(selection) = filter.player {
        selection.history(db)?
    } else {
        ("?4 IS NULL".to_owned(), None)
    };
    let ordering = match (order.by, order.ascending) {
        (ReplaySort::Date, false) => {
            "ORDER BY json_extract(s.data,'$.date') COLLATE BINARY DESC,s.id"
        }
        (ReplaySort::Date, true) => {
            "ORDER BY json_extract(s.data,'$.date') COLLATE BINARY ASC,s.id DESC"
        }
        _ => "",
    };
    let mut statements = db
        .prepare(&format!(
            "SELECT s.rowid,json_extract(s.data,'$.date'),{projection} FROM scores s {join} WHERE {scope} AND {membership}
         AND (?2 IS NULL OR json_extract(s.data,'$.mode')=?2)
         AND {player}
         AND {HISTORY_CLIENT}
         AND {matches} {ordering}"
        ))
        .map_err(sql)?;
    let mut ids = if join.is_empty() {
        statements.query(params![filter.kind, filter.mode, filter.hash, spellings])
    } else {
        statements.query(params![
            filter.kind,
            filter.mode,
            filter.hash,
            spellings,
            crate::calculators::ENGINE
        ])
    }
    .map_err(sql)?;
    // Imported timestamps are UTC. Read through the last full second because
    // fractional timestamps, Z and +00:00 may sort differently as text.
    let mut remaining = offset + CANDIDATES + 1;
    let mut last_second = None;
    while let Some(row) = ids.next().map_err(sql)? {
        let Some(candidate) =
            Candidate::history(row, order.by, lazer, comparisons, filter.mods, rating)?
        else {
            continue;
        };
        if order.by == ReplaySort::Date
            && let Some(date) = candidate.date
        {
            if last_second.is_some_and(|end| end != date.timestamp()) {
                break;
            }
            remaining = remaining.saturating_sub(1);
            if remaining == 0 {
                last_second = Some(date.timestamp());
            }
        }
        candidates.push(candidate);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn verified_page(
    db: &Connection,
    sources: &[sources::GameSource],
    exports: &loose::ExportSnapshot,
    lazer: bool,
    kind: Option<&str>,
    offset: usize,
    ranked: &[Item],
    accepts: Option<&dyn Fn(&ReplayAttempt) -> bool>,
) -> Result<(Vec<ReplayAttempt>, Option<usize>), Error> {
    let mut output = Vec::with_capacity(PAGE);
    let mut lookup = db
        .prepare_cached("SELECT id FROM scores WHERE rowid=?1")
        .map_err(sql)?;
    let available: Vec<&sources::GameSource> = sources.iter().filter(|s| s.available()).collect();
    let mut cursor = offset;
    let mut budget = ReadBudget::default();
    let mut probe_bytes = SEARCH_PROBE_BYTES;
    for item in ranked.iter().skip(offset) {
        if cursor - offset == CANDIDATES || output.len() == PAGE {
            return Ok((output, Some(cursor)));
        }
        cursor += 1;
        let id: String = match item {
            Item::Export(index) => {
                let export = exports.rows.get(*index).ok_or(Error::Unmanaged)?;
                let row = project_export(db, &export.attempt, lazer)?;
                if accepts.is_none_or(|test| test(&row)) {
                    output.push(row);
                }
                continue;
            }
            Item::History(rowid) => lookup.query_row([rowid], |row| row.get(0)).map_err(sql)?,
        };
        let mut records = playback_records(db, &id)?;
        if records.is_empty() {
            continue;
        }
        if let Some(source) = matched_source(
            db,
            &records,
            &available,
            kind,
            &mut budget,
            &mut probe_bytes,
        )? {
            let mut entry = ReplayAttempt::from_score(db, records.swap_remove(0), lazer)?;
            entry.source = source;
            if accepts.is_none_or(|test| test(&entry)) {
                output.push(entry);
            }
        } else if budget.exhausted() || probe_bytes == 0 {
            // Retry the candidate with a fresh budget on the next page, except
            // when one pathological score exhausted the page all by itself.
            return Ok((
                output,
                Some(if cursor - offset == 1 {
                    cursor
                } else {
                    cursor - 1
                }),
            ));
        }
    }
    Ok((output, None))
}

fn matched_source(
    db: &Connection,
    records: &[crate::library::Score],
    sources: &[&sources::GameSource],
    kind: Option<&str>,
    budget: &mut ReadBudget,
    probe_bytes: &mut usize,
) -> Result<Option<String>, Error> {
    for score in records
        .iter()
        .filter(|s| kind.is_none_or(|k| s.source == k))
    {
        for file in files_for_score(db, score, sources.iter().copied()) {
            if loose::inspect(&file, probe_bytes, |header, _| {
                matches_header(header, score).then_some(())
            })
            .is_some()
            {
                return Ok(Some(score.source.clone()));
            }
        }
    }
    let Some(first) = records.first() else {
        return Ok(None);
    };
    if kind.is_some_and(|kind| kind != first.source) {
        return Ok(None);
    }
    let available = crate::online_replays::saved_bytes(db, &first.id, records, budget)?.is_some();
    Ok(available.then(|| first.source.clone()))
}

pub(super) fn matches_header(
    header: osu_replay::wire::Header<'_>,
    score: &crate::library::Score,
) -> bool {
    let ticks = i128::from(header.ticks);
    let Some(parsed) = chrono::DateTime::parse_from_rfc3339(&score.date).ok() else {
        return false;
    };
    let date = i128::from(parsed.timestamp()) * 10_000_000
        + i128::from(parsed.timestamp_subsec_nanos() / 100)
        + 621_355_968_000_000_000;
    u8::from(header.mode) == score.mode
        && ticks.div_euclid(10_000).abs_diff(date.div_euclid(10_000)) <= 1
        && header
            .hash
            .is_some_and(|h| h.eq_ignore_ascii_case(&score.map_hash))
        && score.combo == u32::from(header.combo)
        && score.n300 == header.hits.n300
        && score.n100 == header.hits.n100
        && score.n50 == header.hits.n50
        && score.misses == header.hits.misses
        && (score.mode != 3 || score.n_geki == header.hits.n_geki)
        && (!matches!(score.mode, 2 | 3) || score.n_katu == header.hits.n_katu)
        && (score.source != "stable"
            || (header.player == Some(&score.player) && header.score == score.raw_score))
}
