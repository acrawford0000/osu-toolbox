//! Player names come from the same pinned snapshots as the recording picker.
use super::{Connection, Error, Profile, ReplayNameLink, loose, sql};
use crate::players::{AccountIndex, PlayerRecord, norm};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

// A linked copy can carry the only imported account ID. Keep display and
// membership based on the canonical play, as in Score Explorer.
// Legacy guest IDs must not shadow a real ID on a linked copy or inhibit
// ordinary name resolution. The score library drops them before merging.
const IMPORTED: &str = "coalesce(
    CASE WHEN json_extract(s.data,'$.playerId')>1 THEN json_extract(s.data,'$.playerId') END,(
    SELECT json_extract(other.data,'$.playerId') FROM score_links a
    JOIN scores other ON other.id=a.alias_id WHERE a.canonical_id=s.id
    AND json_extract(other.data,'$.playerId')>1 ORDER BY a.alias_id LIMIT 1))";
const CONFIRMED: &str = "(coalesce(json_extract(s.data,'$.gameplayLazer'),0)
    OR json_extract(s.data,'$.soloOnlineId') IS NOT NULL)";

// Collect only distinct ID-bearing names, even for an exports-only search.
// An account can be identified by an import from a different installation.
fn accounts(db: &Connection) -> Result<AccountIndex, Error> {
    let mut stmt = db
        .prepare(&format!(
            "SELECT json_extract(s.data,'$.player'),{IMPORTED},{CONFIRMED},
                CASE WHEN json_extract(s.data,'$.playerId')>1 THEN json_extract(s.data,'$.playerAliases') END,
                CASE WHEN json_extract(linked.data,'$.playerId')={IMPORTED} THEN json_extract(linked.data,'$.player') END,
                max(json_extract(s.data,'$.date'))
         FROM scores s LEFT JOIN score_links a ON a.canonical_id=s.id
         LEFT JOIN scores linked ON linked.id=a.alias_id
         WHERE (json_extract(s.data,'$.playerId')>1 OR json_extract(linked.data,'$.playerId')>1)
           AND NOT EXISTS (SELECT 1 FROM score_links WHERE alias_id=s.id)
         GROUP BY 1,2,3,4,5 ORDER BY 1"
        ))
        .map_err(sql)?;
    let records = stmt
        .query_map([], |row| {
            let mut aliases = row
                .get::<_, Option<String>>(3)?
                .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
                .unwrap_or_default();
            aliases.extend(row.get::<_, Option<String>>(4)?);
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?
                    .and_then(|id| u64::try_from(id).ok()),
                row.get::<_, bool>(2)?,
                aliases,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(sql)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sql)?;
    Ok(AccountIndex::new(
        db,
        records
            .iter()
            .map(|(name, id, confirmed, aliases, date)| PlayerRecord {
                name,
                id: *id,
                confirmed: *confirmed,
                aliases,
                date,
            }),
    ))
}

#[derive(Clone, Eq, Hash, PartialEq)]
enum Group {
    Account(u64),
    Name(String),
}

impl Group {
    fn from_key(key: &str) -> Option<Self> {
        if let Some(name) = key.strip_prefix("name:").filter(|s| selectable(s)) {
            return Some(Self::Name(name.to_owned()));
        }
        let value = key.strip_prefix("id:")?;
        let id = value.parse::<u64>().ok()?;
        (id > 1 && id.to_string() == value).then_some(Self::Account(id))
    }

    fn for_play(index: &AccountIndex, record: PlayerRecord<'_>) -> Self {
        let name = record.name;
        match index.resolve(record).filter(|id| *id > 1) {
            Some(id) => Self::Account(id),
            None => Self::Name(norm(name)),
        }
    }

    fn disambiguated(key: &str) -> Option<Self> {
        if let Some(name) = key.strip_suffix(" (unlinked)") {
            return Some(Self::Name(name.to_owned()));
        }
        let (_, id) = key.strip_suffix(')')?.rsplit_once(" (id ")?;
        let id = id.parse::<u64>().ok()?;
        (id > 1).then_some(Self::Account(id))
    }
}

const STABLE: u8 = 1;
const LAZER: u8 = 2;

fn clients(kind: Option<&str>) -> u8 {
    match kind {
        Some("stable") => STABLE,
        Some("lazer") => LAZER,
        _ => STABLE | LAZER,
    }
}

#[derive(Default)]
struct Choice {
    label: String,
    date: String,
    spellings: HashSet<String>,
    history: u8,
    exports: u8,
}

#[derive(Default)]
struct Choices(HashMap<Group, Choice>);

impl Choices {
    fn add(
        &mut self,
        index: &AccountIndex,
        group: Group,
        record: PlayerRecord<'_>,
        history: u8,
        exports: u8,
    ) {
        if !selectable(record.name) {
            return;
        }
        let name = record.name;
        let date = record.date;
        if self.0.len() >= MAX_CHOICES && !self.0.contains_key(&group) {
            return;
        }
        let choice = self.0.entry(group.clone()).or_default();
        choice.history |= history;
        choice.exports |= exports;
        if history != 0 && !choice.spellings.contains(name) {
            choice.spellings.insert(name.to_owned());
        }
        if choice.label.is_empty()
            || date > choice.date.as_str()
            || (date == choice.date && name.trim() < choice.label.as_str())
        {
            let label = match group {
                Group::Account(id) => index
                    .accounts
                    .get(&id)
                    .map(|a| a.name.as_str())
                    .filter(|n| selectable(n))
                    .unwrap_or(name),
                Group::Name(_) => name,
            };
            choice.label = label.trim().to_owned();
            choice.date = date.to_owned();
        }
    }

    // Match groupPlayers in score-queries. A name link is explicit, never
    // transitive, and both keys must still exist in the imported scores.
    fn finish(mut self, index: AccountIndex, requested: &[ReplayNameLink]) -> Roster {
        let mut seen = HashSet::new();
        let mut destinations = HashSet::new();
        let mut links = HashMap::new();
        for link in requested {
            let (Some(from), Some(to)) = (Group::from_key(&link.from), Group::from_key(&link.to))
            else {
                continue;
            };
            if from == to
                || !seen.insert(from.clone())
                || self.0.get(&from).is_none_or(|c| c.history == 0)
                || destinations.contains(&from)
                || links.contains_key(&to)
            {
                continue;
            }
            if self.0.get(&to).is_none_or(|c| c.history == 0) {
                continue;
            }
            if let Some(older) = self.0.remove(&from)
                && let Some(target) = self.0.get_mut(&to)
            {
                target.spellings.extend(older.spellings);
                target.history |= older.history;
                target.exports |= older.exports;
            }
            destinations.insert(to.clone());
            links.insert(from, to);
        }

        let mut labels = HashMap::new();
        for c in self.0.values() {
            *labels.entry(norm(&c.label)).or_insert(0) += 1;
        }
        for account in index.accounts.values() {
            let key = Group::Account(account.id);
            if !links.contains_key(&key) && !self.0.contains_key(&key) {
                *labels.entry(norm(&account.name)).or_insert(0) += 1;
            }
        }
        // Distinguish conflicting IDs and recordings made before an account existed.
        for (group, c) in &mut self.0 {
            if labels[&norm(&c.label)] > 1 {
                match group {
                    Group::Account(id) => c.label.push_str(&format!(" (ID {id})")),
                    Group::Name(_) => c.label.push_str(" (unlinked)"),
                }
            }
        }
        let mut sorted: Vec<_> = self.0.keys().cloned().collect();
        sorted.sort_by_cached_key(|key| norm(&self.0[key].label));
        Roster {
            sorted,
            choices: self.0,
            index,
            links,
        }
    }
}

pub(super) struct Roster {
    sorted: Vec<Group>,
    choices: HashMap<Group, Choice>,
    index: AccountIndex,
    links: HashMap<Group, Group>,
}

impl Roster {
    // A client or origin change only affects menu visibility. Identity,
    // spelling and disambiguation all belong to the shared snapshot.
    pub fn names(&self, kind: Option<&str>, origin: Option<&str>) -> Vec<String> {
        let mask = clients(kind);
        self.sorted
            .iter()
            .map(|key| &self.choices[key])
            .filter(|choice| {
                origin != Some("exports") && choice.history & mask != 0
                    || origin != Some("history") && choice.exports & mask != 0
            })
            .map(|choice| choice.label.clone())
            .collect()
    }

    pub fn select(self: &Arc<Self>, name: &str) -> Selection {
        let key = norm(name);
        let suffix = Group::disambiguated(&key);
        let group = suffix
            .clone()
            .or_else(|| {
                self.choices
                    .iter()
                    .find(|(_, c)| norm(&c.label) == key)
                    .map(|(g, _)| g.clone())
            })
            .or_else(|| self.index.owner(name, None).map(Group::Account))
            .unwrap_or(Group::Name(key));
        let group = self.links.get(&group).cloned().unwrap_or(group);
        let label = self
            .choices
            .get(&group)
            .map(|c| c.label.as_str())
            .or_else(|| match &group {
                Group::Account(id) if suffix.is_none() => self
                    .index
                    .accounts
                    .get(id)
                    .map(|a| a.name.as_str())
                    .filter(|n| selectable(n)),
                Group::Account(_) | Group::Name(_) => None,
            })
            .unwrap_or(name.trim())
            .to_owned();
        Selection {
            label,
            group,
            roster: Arc::clone(self),
        }
    }
}

pub(super) struct Selection {
    pub label: String,
    group: Group,
    roster: Arc<Roster>,
}

impl Selection {
    pub fn matches(&self, name: &str, date: &str, id: Option<u64>, confirmed: bool) -> bool {
        let group = Group::for_play(
            &self.roster.index,
            PlayerRecord {
                name,
                date,
                id,
                confirmed,
                aliases: &[],
            },
        );
        self.roster.links.get(&group).unwrap_or(&group) == &self.group
    }

    pub fn history(self, db: &Connection) -> Result<(String, Option<String>), Error> {
        // Use the original player index. Only reused names require a second
        // check of each record's ID and date. A stale or omitted menu item
        // can still be filtered without restricting its original spellings.
        let mut predicate = "?4 IS NULL".to_owned();
        let mut spellings = None;
        if let Some(choice) = self.roster.choices.get(&self.group) {
            predicate =
                "json_extract(s.data,'$.player') IN (SELECT value FROM json_each(?4))".into();
            spellings =
                Some(serde_json::to_string(&choice.spellings).map_err(|_| Error::Unmanaged)?);
            if self.roster.choices.len() < MAX_CHOICES
                && self.roster.choices.iter().all(|(key, other)| {
                    *key == self.group || other.spellings.is_disjoint(&choice.spellings)
                })
            {
                return Ok((predicate, spellings));
            }
        }
        db.create_scalar_function(
            "in_replay_player",
            4,
            super::FunctionFlags::SQLITE_UTF8 | super::FunctionFlags::SQLITE_DETERMINISTIC,
            move |ctx| {
                Ok(self.matches(
                    ctx.get_raw(0).as_str()?,
                    ctx.get_raw(1).as_str()?,
                    ctx.get::<Option<i64>>(2)?
                        .and_then(|id| u64::try_from(id).ok()),
                    ctx.get(3)?,
                ))
            },
        )
        .map_err(sql)?;
        Ok((
            format!(
                "{predicate} AND in_replay_player(json_extract(s.data,'$.player'),
            json_extract(s.data,'$.date'),{IMPORTED},{CONFIRMED})"
            ),
            spellings,
        ))
    }
}

const MAX_CHOICES: usize = 8192;

pub(super) fn selectable(name: &str) -> bool {
    name.len() <= 256 && !name.trim().is_empty() && !name.contains(char::is_control)
}

// Cache separately from the sorted results. Typing or paging should never
// require another scan of the history just to populate the same menu.
pub(crate) struct PlayerCache {
    revision: i64,
    exports: u32,
    roster: Arc<Roster>,
    links: Vec<ReplayNameLink>,
}

impl Profile {
    pub(super) fn player_choices(
        &self,
        db: &Connection,
        revision: Option<i64>,
        exports: &loose::ExportSnapshot,
        links: &[ReplayNameLink],
    ) -> Result<Arc<Roster>, Error> {
        if let Some(cache) = self
            .replay_players
            .lock()
            .map_err(|_| Error::Busy)?
            .as_ref()
            && Some(cache.revision) == revision
            && cache.exports == exports.revision
            && cache.links == links
        {
            return Ok(Arc::clone(&cache.roster));
        }

        let index = accounts(db)?;
        let mut choices = Choices::default();
        let mut scores = db.prepare(&format!(
            "SELECT json_extract(s.data,'$.player'),json_extract(s.data,'$.date'),{IMPORTED},{CONFIRMED},
                    json_extract(s.data,'$.source'), EXISTS(
                        SELECT 1 FROM score_links a JOIN scores other ON other.id=a.alias_id
                        WHERE a.canonical_id=s.id AND json_extract(other.data,'$.source')!=json_extract(s.data,'$.source'))
             FROM scores s WHERE NOT EXISTS (SELECT 1 FROM score_links WHERE alias_id=s.id)
             ORDER BY 1"
        )).map_err(sql)?;
        let mut rows = scores.query([]).map_err(sql)?;
        while let Some(row) = rows.next().map_err(sql)? {
            let Ok(name) = row.get_ref(0).map_err(sql)?.as_str() else {
                continue;
            };
            let record = PlayerRecord {
                name,
                date: row.get_ref(1).map_err(sql)?.as_str().unwrap_or_default(),
                id: row
                    .get::<_, Option<i64>>(2)
                    .map_err(sql)?
                    .and_then(|id| u64::try_from(id).ok()),
                confirmed: row.get(3).map_err(sql)?,
                aliases: &[],
            };
            let sources = if row.get::<_, bool>(5).map_err(sql)? {
                STABLE | LAZER
            } else {
                clients(row.get_ref(4).map_err(sql)?.as_str().ok())
            };
            choices.add(&index, Group::for_play(&index, record), record, sources, 0);
        }
        for export in &*exports.rows {
            let play = &export.attempt;
            let record = PlayerRecord {
                name: &play.player,
                date: &play.date,
                id: None,
                confirmed: false,
                aliases: &[],
            };
            choices.add(
                &index,
                Group::for_play(&index, record),
                record,
                0,
                clients(Some(&play.source)),
            );
        }
        let roster = Arc::new(choices.finish(index, links));
        if let Some(revision) = revision {
            *self.replay_players.lock().map_err(|_| Error::Busy)? = Some(PlayerCache {
                revision,
                exports: exports.revision,
                roster: Arc::clone(&roster),
                links: links.to_vec(),
            });
        }
        Ok(roster)
    }
}
