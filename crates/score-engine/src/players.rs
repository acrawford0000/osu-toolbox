//! Account identity for filtering; original names and score records stay intact.
use crate::library::Score;
#[cfg(test)]
#[path = "players_tests.rs"]
mod tests;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub id: u64,
    pub name: String,
    pub aliases: Vec<String>,
}
pub(crate) fn norm(name: &str) -> String {
    name.trim().to_lowercase()
}
pub fn saved(c: &Connection) -> Vec<Account> {
    manual_links(c).unwrap_or_default()
}
/// Read the account links created in Settings, independently of imported IDs and profiles.
pub fn manual_links(c: &Connection) -> Result<Vec<Account>, String> {
    let data = c
        .query_row(
            "SELECT data FROM metadata WHERE key='player_accounts'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("Could not read manual account links: {error}"))?;
    data.map_or_else(
        || Ok(Vec::new()),
        |data| {
            serde_json::from_str(&data)
                .map_err(|error| format!("Could not decode manual account links: {error}"))
        },
    )
}
// A single imported ID can have thousands of names. Bound the total expanded
// strings before cloning them into every associated play, including aliases
// collected from duplicate stable/lazer rows.
#[derive(Default)]
pub(crate) struct AliasBudget {
    used: usize,
}

impl AliasBudget {
    const LIMIT: usize = 128 << 20;

    pub(crate) fn copy<'a>(
        &mut self,
        names: impl Iterator<Item = &'a String>,
    ) -> Result<Vec<String>, String> {
        names
            .map(|name| {
                let bytes = size_of::<String>().saturating_add(name.len());
                if bytes > Self::LIMIT - self.used {
                    return Err("Expanded player aliases exceed 128 MiB".into());
                }
                self.used += bytes;
                Ok(name.clone())
            })
            .collect()
    }
}

pub fn resolve(c: &Connection, scores: &mut [Score]) -> Result<Vec<Account>, String> {
    resolve_accounts(c, scores, true)
}
pub(crate) fn resolve_accounts(
    c: &Connection,
    scores: &mut [Score],
    include_score_aliases: bool,
) -> Result<Vec<Account>, String> {
    let index = AccountIndex::new(c, scores.iter().map(PlayerRecord::from));
    let mut budget = AliasBudget::default();
    for score in scores {
        score.player_id = index.resolve(PlayerRecord::from(&*score));
        if !include_score_aliases {
            score.player_aliases = Vec::new();
            continue;
        }
        score.player_aliases = match score.player_id.and_then(|id| index.accounts.get(&id)) {
            Some(account) => budget.copy(account.aliases.iter())?,
            None => budget.copy(std::iter::once(&score.player))?,
        };
    }
    Ok(index.accounts.into_values().collect())
}

// A compact projection keeps replay search independent of artwork, calculator
// results and the cost of loading a full Score for every play.
#[derive(Clone, Copy)]
pub(crate) struct PlayerRecord<'a> {
    pub name: &'a str,
    pub date: &'a str,
    pub id: Option<u64>,
    pub confirmed: bool,
    pub aliases: &'a [String],
}

impl<'a> From<&'a Score> for PlayerRecord<'a> {
    fn from(score: &'a Score) -> Self {
        Self {
            name: &score.player,
            date: &score.date,
            id: score.player_id,
            confirmed: score.gameplay_lazer || score.solo_online_id.is_some(),
            aliases: &score.player_aliases,
        }
    }
}

impl PlayerRecord<'_> {
    // Legacy lazer imports could assign a reused name to its current holder.
    fn valid_id(&self, profiles: &HashMap<u64, crate::player_profiles::Profile>) -> Option<u64> {
        self.id.filter(|id| *id > 1).filter(|id| {
            self.confirmed
                || profiles
                    .get(id)
                    .is_none_or(|p| self.date >= p.joined.as_str())
        })
    }
}

pub(crate) struct AccountIndex {
    pub accounts: BTreeMap<u64, Account>,
    profiles: HashMap<u64, crate::player_profiles::Profile>,
    owners: HashMap<String, HashSet<u64>>,
}

impl AccountIndex {
    pub fn new<'a>(c: &Connection, scores: impl Iterator<Item = PlayerRecord<'a>>) -> Self {
        let profiles = crate::player_profiles::cached(c);
        let mut accounts: BTreeMap<u64, Account> = BTreeMap::new();
        let mut dates: HashMap<u64, String> = HashMap::new();
        // The same set of aliases can appear on every play in a library. Keep the
        // first spelling in encounter order without cloning it thousands of times.
        let mut seen = HashSet::new();
        for score in scores {
            if let Some(id) = score.valid_id(&profiles) {
                let a = accounts.entry(id).or_insert_with(|| Account {
                    id,
                    name: score.name.to_owned(),
                    aliases: vec![],
                });
                for name in score.aliases.iter().map(String::as_str).chain([score.name]) {
                    if seen.insert((id, name)) {
                        a.aliases.push(name.to_owned());
                    }
                }
                if dates.get(&id).is_none_or(|date| date.as_str() < score.date) {
                    a.name = score.name.to_owned();
                    dates.insert(id, score.date.to_owned());
                }
            }
        }
        drop(seen);
        for profile in profiles.values() {
            let a = accounts.entry(profile.id).or_insert_with(|| Account {
                id: profile.id,
                name: profile.name.clone(),
                aliases: vec![],
            });
            a.aliases.extend(profile.aliases.iter().cloned());
            a.aliases.push(profile.name.clone());
            a.name = profile.name.clone();
        }
        for manual in saved(c) {
            let a = accounts.entry(manual.id).or_insert_with(|| manual.clone());
            a.aliases.extend(manual.aliases);
            a.aliases.push(manual.name.clone());
            a.name = manual.name;
        }
        let mut owners: HashMap<String, HashSet<u64>> = HashMap::new();
        for a in accounts.values_mut() {
            a.aliases.push(a.name.clone());
            a.aliases.sort_by_key(|s| norm(s));
            a.aliases.dedup_by(|a, b| norm(a) == norm(b));
            a.aliases.retain(|s| !s.trim().is_empty());
            for name in &a.aliases {
                owners.entry(norm(name)).or_default().insert(a.id);
            }
        }

        Self {
            accounts,
            profiles,
            owners,
        }
    }

    pub fn resolve(&self, score: PlayerRecord<'_>) -> Option<u64> {
        score
            .valid_id(&self.profiles)
            .or_else(|| self.owner(score.name, Some(score.date)))
    }

    pub fn owner(&self, name: &str, date: Option<&str>) -> Option<u64> {
        let mut ids = self.owners.get(&norm(name))?.iter().filter(|id| {
            date.is_none_or(|date| {
                self.profiles
                    .get(id)
                    .is_none_or(|p| date >= p.joined.as_str())
            })
        });
        let first = *ids.next()?;
        ids.next().is_none().then_some(first)
    }
}
pub fn save(c: &Connection, mut account: Account) -> Result<(), String> {
    if account.id <= 1 || account.name.trim().is_empty() || account.aliases.len() > 64 {
        return Err(
            "Enter an account ID greater than 1, a username, and up to 64 historical names".into(),
        );
    }
    account.name = account.name.trim().into();
    let mut seen = HashSet::from([norm(&account.name)]);
    account.aliases = account
        .aliases
        .into_iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && seen.insert(norm(v)))
        .collect();
    if account.name.len() > 128 || account.aliases.iter().any(|v| v.len() > 128) {
        return Err("A player name is too long".into());
    }
    let tx = begin_edit(c)?;
    let mut list = manual_links(&tx)?;
    list.retain(|a| a.id != account.id);
    list.push(account);
    write_manual_links(&tx, &list)?;
    tx.commit()
        .map_err(|error| format!("Could not save manual account links: {error}"))
}
/// Remove an account's manual link. Imported and profile-derived identity remains available.
pub fn remove(c: &Connection, id: u64) -> Result<(), String> {
    let tx = begin_edit(c)?;
    let mut list = manual_links(&tx)?;
    list.retain(|account| account.id != id);
    write_manual_links(&tx, &list)?;
    tx.commit()
        .map_err(|error| format!("Could not remove manual account link: {error}"))
}
fn begin_edit(c: &Connection) -> Result<Transaction<'_>, String> {
    Transaction::new_unchecked(c, TransactionBehavior::Immediate)
        .map_err(|error| format!("Could not edit manual account links: {error}"))
}
fn write_manual_links(tx: &Transaction<'_>, list: &[Account]) -> Result<(), String> {
    let data = serde_json::to_string(list)
        .map_err(|error| format!("Could not encode manual account links: {error}"))?;
    tx.execute(
        "INSERT OR REPLACE INTO metadata VALUES('player_accounts',?1)",
        [data],
    )
    .map_err(|error| format!("Could not write manual account links: {error}"))?;
    Ok(())
}
pub fn matches(score: &Score, filter: &str) -> bool {
    if let Some(name) = filter.strip_prefix("name:") {
        return score.player_id.is_none() && norm(&score.player) == norm(name);
    }
    if let Some(id) = filter
        .strip_prefix("id:")
        .and_then(|v| v.parse::<u64>().ok())
    {
        return score.player_id == Some(id);
    }
    norm(&score.player) == norm(filter)
        || score.player_aliases.iter().any(|v| norm(v) == norm(filter))
}
