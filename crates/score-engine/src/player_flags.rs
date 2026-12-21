//! Country preferences shared by installed apps, independent of score imports.
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

/// An account, one unidentified recording, or the editor's Auto preview.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlagTarget {
    /// Numeric osu! user ID. Never a score ID or display name.
    Account(u32),
    /// A recording fingerprint. Only the digest is retained on disk.
    Recording(String),
    /// The shared fictitious player for Auto previews.
    Preview,
}

/// Only refresh may contact osu!. A manual choice survives refresh.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlagAction {
    /// Read locally saved choices.
    Read,
    /// Ask the public profile for its current country.
    Refresh,
    /// Set an ISO country code, "hidden", or null to use the saved profile.
    Set(Option<String>),
    /// Confirm or remove an account association for this unidentified replay only.
    Link(Option<u32>),
}

/// The saved public code and optional local display override.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct PlayerFlag {
    /// Most recent verified country.
    pub cached: Option<String>,
    /// Local country or "hidden".
    pub manual: Option<String>,
    /// Explicit local flag association. Does not modify score identities.
    pub linked: Option<u32>,
}

const STORAGE: &str = "Could not access saved player flags.";
const FILE: &str = "player-flags-v1.sqlite";
const INVALID: &str = "Choose an account or a valid country.";

/// Read or edit a single flag in the shared app directory. No history scan is needed.
///
/// # Errors
/// Rejects invalid targets, unverified countries and unavailable storage.
/// A failed lookup leaves both saved choices untouched.
pub fn player_flag(
    home: &Path,
    target: FlagTarget,
    action: FlagAction,
) -> Result<PlayerFlag, &'static str> {
    static REFRESH: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = if matches!(action, FlagAction::Refresh) {
        Some(
            REFRESH
                .try_lock()
                .map_err(|_| "Another flag is updating. Try again shortly.")?,
        )
    } else {
        None
    };
    resolve(home, target, action, crate::player_profiles::lookup_country)
}

fn resolve(
    home: &Path,
    target: FlagTarget,
    action: FlagAction,
    lookup: impl FnOnce(u32) -> Option<String>,
) -> Result<PlayerFlag, &'static str> {
    let key = match &target {
        FlagTarget::Account(id) if (2..=i32::MAX as u32).contains(id) => format!("account-{id}"),
        FlagTarget::Recording(value) if (1..=4096).contains(&value.len()) => {
            format!("play-{:x}", Sha256::digest(value.as_bytes()))
        }
        FlagTarget::Preview => "auto".to_owned(),
        _ => return Err(INVALID),
    };
    let valid = |code: &str| {
        code.len() == 2 && code != "XX" && code.bytes().all(|b| b.is_ascii_uppercase())
    };
    // Never hold a database handle while waiting for the network.
    let edit = match action {
        FlagAction::Read => None,
        FlagAction::Link(value) => {
            if !matches!(target, FlagTarget::Recording(_))
                || value.is_some_and(|n| n <= 1 || n > i32::MAX as u32)
            {
                return Err(INVALID);
            }
            Some((
                "INSERT INTO flags(id,linked) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET linked=excluded.linked",
                value.map(|id| id.to_string()),
            ))
        }
        FlagAction::Set(value) => {
            if value.as_deref().is_some_and(|v| v != "hidden" && !valid(v)) {
                return Err(INVALID);
            }
            Some((
                "INSERT INTO flags(id,manual) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET manual=excluded.manual",
                value,
            ))
        }
        FlagAction::Refresh => {
            let FlagTarget::Account(id) = target else {
                return Err(INVALID);
            };
            let country = lookup(id).filter(|v| valid(v)).ok_or(
                "Could not verify this player’s country on osu!. Your saved flag is unchanged.",
            )?;
            Some((
                "INSERT INTO flags(id,cached) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET cached=excluded.cached",
                Some(country),
            ))
        }
    };
    if edit.is_none() && !home.join(FILE).try_exists().map_err(|_| STORAGE)? {
        return Ok(PlayerFlag::default());
    }
    if edit.is_some() {
        std::fs::create_dir_all(home).map_err(|_| STORAGE)?;
    }
    let path = crate::catalog::database_path(home, FILE).map_err(|_| STORAGE)?;
    let access = if edit.is_some() {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let db = Connection::open_with_flags(path, access | OpenFlags::SQLITE_OPEN_NOFOLLOW)
        .map_err(|_| STORAGE)?;
    db.busy_timeout(Duration::from_secs(2))
        .map_err(|_| STORAGE)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")
        .map_err(|_| STORAGE)?;
    if let Some((sql, value)) = edit {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS flags(
                id TEXT PRIMARY KEY, cached TEXT, manual TEXT, linked INTEGER
            ) WITHOUT ROWID;",
        )
        .map_err(|_| STORAGE)?;
        db.execute(sql, params![key, value]).map_err(|_| STORAGE)?;
    }
    let record = db
        .query_row(
            "SELECT cached,manual,linked FROM flags WHERE id=?1",
            [key],
            |row| {
                Ok(PlayerFlag {
                    cached: row.get(0)?,
                    manual: row.get(1)?,
                    linked: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(|_| STORAGE)?
        .unwrap_or_default();
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_redirected_flag_journal() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other");
        std::fs::write(&other, b"unrelated").unwrap();
        std::fs::hard_link(&other, dir.path().join(format!("{FILE}-journal"))).unwrap();
        let result = player_flag(
            dir.path(),
            FlagTarget::Preview,
            FlagAction::Set(Some("JP".into())),
        );
        assert_eq!(result, Err(STORAGE));
        assert_eq!(std::fs::read(other).unwrap(), b"unrelated");
    }

    #[test]
    fn saved_country_survives_offline_reopen_override_and_refresh_failure() {
        let dir = tempfile::tempdir().unwrap();
        let account = || FlagTarget::Account(42);
        let read = |target, action| {
            resolve(dir.path(), target, action, |_| panic!("unexpected network")).unwrap()
        };
        assert_eq!(read(account(), FlagAction::Read), PlayerFlag::default());
        resolve(dir.path(), account(), FlagAction::Refresh, |id| {
            assert_eq!(id, 42);
            Some("GB".into())
        })
        .unwrap();
        read(account(), FlagAction::Set(Some("JP".into())));
        assert!(resolve(dir.path(), account(), FlagAction::Refresh, |_| None).is_err());
        let saved = read(account(), FlagAction::Read);
        assert_eq!(saved.cached.as_deref(), Some("GB"));
        assert_eq!(saved.manual.as_deref(), Some("JP"));
        assert_eq!(
            read(FlagTarget::Account(43), FlagAction::Read),
            PlayerFlag::default()
        );
        resolve(dir.path(), account(), FlagAction::Refresh, |_| {
            Some("AU".into())
        })
        .unwrap();
        assert_eq!(
            read(account(), FlagAction::Read).manual.as_deref(),
            Some("JP")
        );
        assert_eq!(
            read(account(), FlagAction::Set(None)),
            PlayerFlag {
                cached: Some("AU".into()),
                manual: None,
                linked: None
            }
        );
        let old = || FlagTarget::Recording("old".into());
        read(old(), FlagAction::Link(Some(42)));
        assert_eq!(read(old(), FlagAction::Read).linked, Some(42));
        assert_eq!(read(old(), FlagAction::Link(None)).linked, None);
        read(FlagTarget::Preview, FlagAction::Set(Some("hidden".into())));
        assert_eq!(
            read(FlagTarget::Recording("one".into()), FlagAction::Read),
            PlayerFlag::default()
        );
        for target in [
            FlagTarget::Preview,
            FlagTarget::Account(1),
            FlagTarget::Account(u32::MAX),
            FlagTarget::Recording("one".into()),
        ] {
            assert!(
                resolve(dir.path(), target, FlagAction::Refresh, |_| panic!(
                    "unexpected network"
                ))
                .is_err()
            );
        }
    }
}
