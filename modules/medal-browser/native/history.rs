//! An explicitly opened, local award history. Neither names nor credentials are needed.
use super::Reply;
use chrono::{DateTime, Local, Utc};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const INVALID: &str = "Choose a saved Medal Browser progress JSON with valid award dates.";
const INCOMPLETE: &str = "This history is older or missing previous awards. Kept the open history.";

#[derive(Deserialize)]
struct Snapshot {
    id: std::num::NonZeroU32,
    updated: i64,
    awards: Vec<Award>,
}

#[derive(Deserialize)]
struct Award {
    id: std::num::NonZeroU32,
    earned: String,
}

#[derive(Clone)]
pub(super) struct History {
    pub(super) account: u32,
    pub(super) updated: i64,
    pub awards: HashMap<u32, DateTime<Utc>>,
    pub added: HashSet<u32>,
}

pub(super) fn saved(timestamp: i64) -> String {
    DateTime::from_timestamp(timestamp, 0)
        .map(|time| {
            time.with_timezone(&Local)
                .format("%b %-d, %Y, %-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

impl History {
    pub fn saved(&self) -> String {
        saved(self.updated)
    }

    pub fn open(path: &Path, previous: Option<&Self>) -> Reply<Self> {
        let bytes = osu_media::read_file(path, 384 * 1024)
            .map_err(|_| "Could not read this history. Choose a local JSON file up to 384 KiB.")?;
        Self::decode(&bytes, previous)
    }

    pub(super) fn decode(bytes: &[u8], previous: Option<&Self>) -> Reply<Self> {
        let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if snapshot.awards.len() > 4096
            || !(1_167_609_600..=Utc::now().timestamp() + 300).contains(&snapshot.updated)
        {
            return Err(INVALID);
        }
        let mut awards = HashMap::with_capacity(snapshot.awards.len());
        for award in snapshot.awards {
            let earned = DateTime::parse_from_rfc3339(&award.earned)
                .map_err(|_| INVALID)?
                .to_utc();
            if !(1_167_609_600..=snapshot.updated + 300).contains(&earned.timestamp())
                || awards.insert(award.id.get(), earned).is_some()
            {
                return Err(INVALID);
            }
        }
        let account = snapshot.id.get();
        let mut added = HashSet::new();
        if let Some(old) = previous.filter(|old| old.account == account) {
            if snapshot.updated < old.updated
                || old.awards.keys().any(|id| !awards.contains_key(id))
            {
                return Err(INCOMPLETE);
            }
            if snapshot.updated == old.updated && old.awards == awards {
                added.clone_from(&old.added);
            } else {
                added.extend(
                    awards
                        .keys()
                        .filter(|id| !old.awards.contains_key(*id))
                        .copied(),
                );
            }
        }
        Ok(Self {
            account,
            updated: snapshot.updated,
            awards,
            added,
        })
    }

    pub fn includes(&self, status: i32, id: u32) -> bool {
        match status {
            1 => self.awards.contains_key(&id),
            2 => !self.awards.contains_key(&id),
            3 => self.added.contains(&id),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &[u8] = br#"{"id":2,"updated":1700000000,"awards":[]}"#;
    const ONE: &[u8] = br#"{"id":2,"updated":1700000001,"awards":[{"id":5,"earned":"2020-05-03T01:00:00+02:00"}]}"#;

    #[test]
    fn additions_require_an_existing_baseline_and_stale_updates_fail() -> Reply<()> {
        let empty = History::decode(EMPTY, None)?;
        assert!(empty.includes(2, 5));
        let first = History::decode(ONE, None)?;
        assert!(!first.includes(3, 5));
        let next = History::decode(ONE, Some(&empty))?;
        assert!(next.includes(3, 5));
        assert!(next.includes(1, 5));
        assert!(!next.includes(2, 5));
        assert_eq!(
            next.awards[&5].format("%F %R").to_string(),
            "2020-05-02 23:00"
        );
        assert!(History::decode(EMPTY, Some(&next)).is_err());
        Ok(())
    }

    #[test]
    fn different_account_starts_clean_and_missing_list_is_unknown() -> Reply<()> {
        let empty = History::decode(br#"{"id":1,"updated":1700000000,"awards":[]}"#, None)?;
        assert!(History::decode(ONE, Some(&empty))?.added.is_empty());
        assert!(History::decode(br#"{"id":1,"updated":1700000000}"#, None).is_err());
        Ok(())
    }
}
