//! Reusable difficulty for an unmodified beatmap in its native lazer ruleset.
//! Only the revision and calculation inputs identify a row. No reports, plays,
//! filenames, installation grants or player data belong here.

use crate::Profile;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::time::Duration;

// Keep the full revision pinned in the workspace. Bump the policy when the
// calculation inputs change. Hosts on different versions can safely coexist.
pub(crate) const CALCULATOR: &str =
    "parsecore@1.0.1+rosu-pp-gemini@ba1741510d798c35f86b8aec6e026d5cb5399571";
const POLICY: &str = "native-lazer-nomod-v3";
const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS catalog_ratings (
        sha256 TEXT NOT NULL CHECK(length(sha256) = 64),
        mode INTEGER NOT NULL CHECK(mode BETWEEN 0 AND 3),
        calculator TEXT NOT NULL,
        policy TEXT NOT NULL,
        stars REAL NOT NULL CHECK(stars >= 0),
        max_combo INTEGER NOT NULL CHECK(max_combo BETWEEN 0 AND 4294967295),
        PRIMARY KEY(sha256, mode, calculator, policy)
    ) STRICT, WITHOUT ROWID";

/// One operation's connection to the shared difficulty cache.
///
/// A default or unavailable cache always runs the supplied calculation.
#[derive(Default)]
pub struct Cache {
    db: Option<Connection>,
    hits: usize,
}

pub(crate) struct Entry {
    sha256: String,
    mode: u8,
    stars: f64,
    max_combo: u32,
}

impl Entry {
    pub(crate) fn from_bytes(bytes: &[u8], mode: u8, stars: f64, max_combo: u32) -> Self {
        Self {
            sha256: digest(bytes),
            mode,
            stars,
            max_combo,
        }
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Cache {
    /// Open the profile's optional cache for use on a blocking worker.
    #[must_use]
    pub fn open(profile: &Profile) -> Self {
        Self::from_connection(profile.catalog_connection().ok())
    }

    pub(crate) fn from_connection(db: Option<Connection>) -> Self {
        // A contended or damaged cache must never delay every map in the job.
        let db = db.filter(|c| {
            c.busy_timeout(Duration::from_millis(25))
                .and_then(|()| c.execute_batch(SCHEMA))
                .is_ok()
        });
        Self { db, hits: 0 }
    }

    /// Number of calculations skipped by [`Self::resolve`] in this operation.
    #[must_use]
    pub fn hits(&self) -> usize {
        self.hits
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.db.is_some()
    }

    /// Reuse the exact bytes' no-mod lazer stars and maximum combo, or compute them.
    ///
    /// Supply the entire validated map, its native mode and the pinned
    /// `lazer-pp` default difficulty calculation. Run all safety checks first.
    ///
    /// # Examples
    ///
    /// ```
    /// # fn read(profile: &score_engine::Profile, bytes: &[u8], mode: u8,
    /// #         calculate: impl FnOnce() -> (f64, u32)) -> (f64, u32) {
    /// let mut cache = score_engine::ratings::Cache::open(profile);
    /// cache.resolve(bytes, mode, calculate)
    /// # }
    /// ```
    #[must_use]
    pub fn resolve(
        &mut self,
        bytes: &[u8],
        mode: u8,
        calculate: impl FnOnce() -> (f64, u32),
    ) -> (f64, u32) {
        let Some(db) = &self.db else {
            return calculate();
        };
        if mode > 3 || bytes.is_empty() || bytes.len() > osu_media::MAX_MAP_BYTES {
            return calculate();
        }
        let sha256 = digest(bytes);
        match lookup(db, &sha256, mode) {
            Ok(Some((stars, combo))) if stars.is_finite() && stars >= 0.0 => {
                self.hits += 1;
                return (stars, combo);
            }
            Err(_) => {
                self.db = None;
                return calculate();
            }
            _ => {}
        }
        let (stars, max_combo) = calculate();
        self.store(&[Entry {
            sha256,
            mode,
            stars,
            max_combo,
        }]);
        (stars, max_combo)
    }

    pub(crate) fn store(&mut self, entries: &[Entry]) {
        if !entries.is_empty()
            && let Some(db) = &mut self.db
            && save(db, entries).is_err()
        {
            // The current operation can finish offline. Retry on the next open.
            self.db = None;
        }
    }
}

fn lookup(db: &Connection, sha256: &str, mode: u8) -> rusqlite::Result<Option<(f64, u32)>> {
    db.prepare_cached(
        "SELECT stars,max_combo FROM catalog_ratings
         WHERE sha256=?1 AND mode=?2 AND calculator=?3 AND policy=?4",
    )?
    .query_row(params![sha256, mode, CALCULATOR, POLICY], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })
    .optional()
}

fn save(db: &mut Connection, entries: &[Entry]) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    {
        let mut insert = tx.prepare_cached(
            "INSERT INTO catalog_ratings(sha256, mode, calculator, policy, stars, max_combo)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(sha256, mode, calculator, policy) DO UPDATE
             SET stars=excluded.stars, max_combo=excluded.max_combo
             WHERE stars<>excluded.stars OR max_combo<>excluded.max_combo",
        )?;
        for entry in entries {
            if entry.stars.is_finite() && entry.stars >= 0.0 {
                insert.execute(params![
                    entry.sha256,
                    entry.mode,
                    CALCULATOR,
                    POLICY,
                    entry.stars,
                    entry.max_combo
                ])?;
            }
        }
    }
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator_identity_tracks_the_workspace_pin() {
        let (primary, fallback) = CALCULATOR.split_once('+').unwrap();
        let (name, version) = primary.split_once('@').unwrap();
        assert!(include_str!("../../../Cargo.toml").contains(&format!("{name} = \"={version}\"")));
        let (package, rev) = fallback.split_once('@').unwrap();
        let dep = include_str!("../../../Cargo.toml")
            .lines()
            .find(|line| line.starts_with("lazer-pp ="))
            .unwrap();
        assert!(dep.contains(&format!("package = \"{package}\"")));
        assert!(dep.contains(&format!("rev = \"{rev}\"")));
    }

    #[test]
    fn shared_batches_require_same_bytes_mode_calculator_and_policy() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("shared");
        let first = Profile::open_shared(&dir.path().join("one"), &shared).unwrap();
        let second = Profile::open_shared(&dir.path().join("two"), &shared).unwrap();
        Cache::open(&first).store(&[
            Entry::from_bytes(b"abc", 0, 4.125, 654),
            Entry::from_bytes(b"abc", 3, 2.375, 456),
        ]);
        let mut cache = Cache::open(&second);
        assert_eq!(cache.resolve(b"abc", 0, || unreachable!()), (4.125, 654));
        assert_eq!(cache.resolve(b"abc", 3, || unreachable!()), (2.375, 456));
        assert_eq!(cache.resolve(b"abc", 2, || (3.75, 45)), (3.75, 45));
        assert_eq!(cache.resolve(b"abd", 0, || (3.25, 56)), (3.25, 56));
        let db = first.catalog_connection().unwrap();
        db.execute_batch(
            "UPDATE catalog_ratings SET calculator='prior' WHERE mode=0;
             UPDATE catalog_ratings SET policy='prior' WHERE mode=3;",
        )
        .unwrap();
        assert_eq!(cache.resolve(b"abc", 0, || (4.25, 654)), (4.25, 654));
        assert_eq!(cache.resolve(b"abc", 3, || (2.5, 456)), (2.5, 456));
        assert_eq!(cache.resolve(b"abc", 0, || unreachable!()), (4.25, 654));
        assert_eq!(cache.hits(), 3);
    }

    #[test]
    fn bad_values_and_database_errors_fall_back_to_calculating() {
        let mut cache = Cache::from_connection(Some(Connection::open_in_memory().unwrap()));
        assert!(cache.resolve(b"x", 1, || (f64::NAN, 2)).0.is_nan());
        assert_eq!(cache.resolve(b"x", 1, || (3., 42)), (3., 42));
        cache
            .db
            .as_ref()
            .unwrap()
            .execute_batch("UPDATE catalog_ratings SET stars=1e999; PRAGMA query_only=ON;")
            .unwrap();
        assert_eq!(cache.resolve(b"x", 1, || (2., 40)), (2., 40));
        assert!(!cache.is_enabled());
        assert_eq!(cache.resolve(b"x", 1, || (1., 20)), (1., 20));
        assert_eq!(cache.hits(), 0);
    }
}
