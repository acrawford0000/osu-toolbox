//! Bundled gameplay labels and optional newer local osu!lazer online snapshots.
//! The game database is never attached to a writable connection.
use super::{PatternSource, Revisions};
use crate::{Error, library, sources};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags, config::DbConfig, limits::Limit};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
    sync::LazyLock,
    time::{Duration, Instant},
};

// 2026-12-13 snapshot. Compare data watermarks, not package or file timestamps.
pub(super) const DATE: &str = "2026-12-13";
pub(super) const UPDATED: i64 = 1_797_022_728; // max(osu_beatmaps.last_update) in UTC

static BUNDLED: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    include_str!("../community.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});
static NAMES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    BUNDLED
        .iter()
        .flat_map(|(_, names)| names.split(','))
        .collect()
});

pub(super) fn known(name: &str) -> bool {
    NAMES.contains(name)
}

pub(super) fn bundled(hash: &str) -> Option<Vec<String>> {
    let i = BUNDLED.binary_search_by_key(&hash, |(key, _)| key).ok()?;
    Some(BUNDLED[i].1.split(',').map(str::to_owned).collect())
}

pub(super) fn latest() -> i64 {
    Utc::now().timestamp().max(UPDATED)
}

pub(super) fn date(updated: i64) -> String {
    DateTime::from_timestamp(updated, 0)
        .map(|utc| utc.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
        .max(DATE.to_owned())
}

// Replacements, unsupported schemas and incomplete snapshots leave the last
// accepted labels intact. A newer snapshot can add or replace labels only for
// its own exact checksums, never by online ID or song title.
pub(super) fn refresh(
    files: &Connection,
    revisions: &mut Revisions,
    mut cancel: impl FnMut() -> bool,
) -> Result<bool, Error> {
    let mut remaining = 4_u64 << 30;
    let deadline = Instant::now() + Duration::from_secs(10);
    for source in sources::list(files)?
        .into_iter()
        .filter(|s| s.kind == "lazer" && s.available())
    {
        if cancel() {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            break;
        }
        let mut cancelled = false;
        let next = snapshot(
            Path::new(&source.root),
            revisions,
            &mut remaining,
            deadline,
            &mut || {
                cancelled = cancel();
                cancelled
            },
        );
        if cancelled {
            return Ok(true);
        }
        if let Some((updated, matches)) = next {
            for (hash, tags) in matches {
                if let Some(record) = revisions.get_mut(&hash)
                    && record
                        .community
                        .as_ref()
                        .is_none_or(|(stamp, _)| *stamp < updated)
                {
                    record.community = Some((updated, tags.into_iter().collect()));
                    record.changed = Some(PatternSource::Community);
                }
            }
        }
    }
    Ok(cancel())
}

type Snapshot = (i64, BTreeMap<String, BTreeSet<String>>);

fn isolated(root: &Path) -> bool {
    ["-wal", "-shm", "-journal"].iter().all(|suffix| {
        root.join(format!("online.db{suffix}"))
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    })
}

fn snapshot(
    root: &Path,
    revisions: &Revisions,
    remaining: &mut u64,
    deadline: Instant,
    cancel: &mut impl FnMut() -> bool,
) -> Option<Snapshot> {
    if !osu_media::pinned_directory(root) || !isolated(root) {
        return None;
    }
    let path = root.join("online.db");
    let handle = osu_media::open_file(&path).ok()?;
    let len = handle.metadata().ok()?.len();
    if !(512..=2 << 30).contains(&len) {
        return None;
    }
    *remaining = remaining.checked_sub(len)?;
    let before = library::stamp(&path).ok()?;
    // SQLite may otherwise create a WAL sidecar even in read-only mode. Only
    // accept closed, independent files under the registered installation.
    let mut uri = reqwest::Url::from_file_path(&path).ok()?;
    uri.set_query(Some("mode=ro&immutable=1"));
    let mut db = Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
        .ok()?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)
        .ok()?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
        .ok()?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 65536).ok()?;
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0).ok()?;
    let mut steps = 0;
    db.progress_handler(
        10_000,
        Some(move || {
            steps += 1;
            steps > 10_000 || Instant::now() >= deadline
        }),
    )
    .ok()?;
    let version = db
        .query_row(
            "SELECT max(number) FROM schema_version HAVING count(*)=1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok()?;
    if !matches!(version, 3 | 4) {
        return None;
    }
    let updated = db
        .query_row(
            "SELECT unixepoch(max(last_update)) FROM osu_beatmaps",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok()?;
    if updated <= UPDATED || updated > latest() || cancel() {
        return None;
    }
    // Start from the exact checksum so a confirmed map with no tag rows is
    // distinguishable from a map omitted from this snapshot. Keep the same
    // work limits and publish only after the entire cursor finishes cleanly.
    let mut query = db
        .prepare(
            "SELECT lower(b.checksum),trim(t.name),t.id,x.beatmap_id
         FROM osu_beatmaps b LEFT JOIN beatmap_tags x ON x.beatmap_id=b.beatmap_id
         LEFT JOIN tags t ON t.id=x.tag_id
         WHERE b.approved IN (1,2,4) AND b.beatmapset_id>0",
        )
        .ok()?;
    let mut rows = query.query([]).ok()?;
    let mut matches = BTreeMap::<String, BTreeSet<String>>::new();
    let mut count = 0_usize;
    while let Some(row) = rows.next().ok()? {
        count += 1;
        if count > 1_000_000 || (count.is_multiple_of(1024) && cancel()) {
            return None;
        }
        let hash = row.get_ref(0).ok()?.as_str().ok()?;
        if !revisions.contains_key(hash) {
            continue;
        }
        let tags = matches.entry(hash.to_owned()).or_default();
        if row.get::<_, Option<i64>>(3).ok()?.is_none() {
            continue;
        }
        // A dangling link or malformed label cannot confirm a deletion.
        let name = row.get_ref(1).ok()?.as_str().ok()?;
        let id = row.get::<_, i64>(2).ok()?;
        if id <= 0
            || name.len() > 256
            || name.chars().any(char::is_control)
            || !name
                .split_once('/')
                .is_some_and(|(group, tag)| !group.is_empty() && !tag.is_empty())
        {
            return None;
        }
        if known(name) && (!name.starts_with("style/") || id >= 72) {
            tags.insert(name.to_owned());
        }
    }
    if !isolated(root)
        || !osu_media::pinned_directory(root)
        || library::stamp(&path).ok()? != before
    {
        return None;
    }
    // On Windows the original handle denies replacements. On Unix verify
    // the same open file is still present, even if a timestamp was preserved.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let initial = handle.metadata().ok()?;
        let current = osu_media::open_file(&path).ok()?.metadata().ok()?;
        if (initial.dev(), initial.ino()) != (current.dev(), current.ino()) {
            return None;
        }
    }
    Some((updated, matches))
}
