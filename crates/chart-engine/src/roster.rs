use super::{Error, Ruleset, UserProfile};
use chart_data::Snapshot;
use serde::Serialize;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_PLAYERS: usize = 32;
const MAX_OBSERVATIONS: usize = 400_000;

/// Session-local ID. Never use a user name to accept a delayed result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct PlayerKey(u32);

/// Each player loads independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// The caller has queued or started a worker.
    Loading,
    /// The selected ruleset has observations.
    Ready,
    /// The request succeeded and the history contains no observations.
    Empty,
    /// A lookup failed. Older observations may still be available.
    Failed,
    /// The queued job was dropped without completion.
    Cancelled,
}

/// Public roster projection. Data for other modes stays in the session.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// Stable row identity.
    pub key: PlayerKey,
    /// Submitted name, retained to permit retry after a failed lookup.
    pub name: String,
    /// Resolved public identity, once available.
    pub profile: Option<UserProfile>,
    /// This player's ruleset.
    pub mode: Ruleset,
    /// Whether to include this player in comparisons.
    pub visible: bool,
    /// Independent loading, empty and error states.
    pub status: Status,
    /// Count for the selected ruleset only.
    pub snapshots: usize,
    /// Safe error or warning for this player, if any.
    pub message: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Read,
    Retry,
    Update,
}

#[derive(Clone, Copy)]
pub(super) struct Ticket {
    pub key: PlayerKey,
    pub mode: Ruleset,
    pub intent: Intent,
    generation: u64,
}

struct Cached {
    mode: Ruleset,
    saved: Instant,
    history: Arc<[Snapshot]>,
}

struct Row {
    player: Player,
    generation: u64,
    cache: Vec<Cached>,
}

impl Row {
    fn active(&self) -> Option<&Cached> {
        self.cache.iter().find(|c| c.mode == self.player.mode)
    }
    fn ready(&mut self) {
        self.player.status = if self.player.snapshots == 0 {
            Status::Empty
        } else {
            Status::Ready
        };
    }
}

#[derive(Default)]
pub(super) struct Roster {
    next: u32,
    rows: Vec<Row>,
}

impl Roster {
    pub fn add(&mut self, username: &str, mode: Ruleset, intent: Intent) -> Result<Ticket, Error> {
        let name = username.trim();
        if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
            return Err(Error::InvalidName);
        }
        if self.rows.iter().any(|r| {
            r.player.name.eq_ignore_ascii_case(name)
                || r.player
                    .profile
                    .as_ref()
                    .is_some_and(|p| p.username.eq_ignore_ascii_case(name))
        }) {
            return Err(Error::Duplicate);
        }
        if self.rows.len() >= MAX_PLAYERS {
            return Err(Error::Full);
        }
        self.next = self.next.checked_add(1).ok_or(Error::Full)?;
        let key = PlayerKey(self.next);
        let player = Player {
            key,
            name: name.into(),
            mode,
            profile: None,
            visible: true,
            status: Status::Loading,
            snapshots: 0,
            message: None,
        };
        self.rows.push(Row {
            player,
            generation: 0,
            cache: Vec::new(),
        });
        Ok(Ticket {
            key,
            mode,
            generation: 0,
            intent,
        })
    }

    fn row(&mut self, key: PlayerKey) -> Result<&mut Row, Error> {
        self.rows
            .iter_mut()
            .find(|r| r.player.key == key)
            .ok_or(Error::Superseded)
    }

    fn current(&mut self, ticket: Ticket) -> Result<&mut Row, Error> {
        let row = self.row(ticket.key)?;
        if ticket.generation != row.generation || row.player.status != Status::Loading {
            return Err(Error::Superseded);
        }
        Ok(row)
    }

    pub fn check(&mut self, ticket: Ticket) -> Result<(), Error> {
        self.current(ticket).map(|_| ())
    }

    pub fn queue(
        &mut self,
        key: PlayerKey,
        mode: Option<Ruleset>,
        intent: Intent,
    ) -> Result<Ticket, Error> {
        let row = self.row(key)?;
        let mode = mode.unwrap_or(row.player.mode);
        if mode == row.player.mode && row.player.status == Status::Loading {
            return Err(Error::Busy);
        }
        row.generation = row.generation.checked_add(1).ok_or(Error::Full)?;
        row.player.mode = mode;
        row.player.status = Status::Loading;
        row.player.message = None;
        row.player.snapshots = row.active().map_or(0, |c| c.history.len());
        Ok(Ticket {
            key,
            mode,
            intent,
            generation: row.generation,
        })
    }

    pub fn start(
        &mut self,
        ticket: Ticket,
        now: Instant,
    ) -> Result<Option<(String, Option<u32>)>, Error> {
        let row = self.current(ticket)?;
        if ticket.intent == Intent::Read
            && row.active().is_some_and(|c| {
                now.checked_duration_since(c.saved)
                    .is_some_and(|age| age < CACHE_TTL)
            })
        {
            row.ready();
            return Ok(None);
        }
        Ok(Some((
            row.player.name.clone(),
            row.player.profile.as_ref().map(|p| p.id),
        )))
    }

    pub fn identify(&mut self, ticket: Ticket, profile: UserProfile) -> Result<u32, Error> {
        self.check(ticket)?;
        let id = profile.id;
        if self.rows.iter().any(|r| {
            r.player.key != ticket.key && r.player.profile.as_ref().is_some_and(|p| p.id == id)
        }) {
            self.remove(ticket.key)?;
            return Err(Error::Duplicate);
        }
        self.current(ticket)?.player.profile = Some(profile);
        Ok(id)
    }

    pub fn complete(
        &mut self,
        ticket: Ticket,
        history: Vec<Snapshot>,
        warning: Option<osu_track::Error>,
        now: Instant,
    ) -> Result<(), Error> {
        self.check(ticket)?;
        // The four modes share one budget. Never discard a player's visible
        // history to accommodate another player's refresh.
        let existing = self
            .row(ticket.key)?
            .active()
            .map_or(0, |c| c.history.len());
        let total: usize = self
            .rows
            .iter()
            .flat_map(|r| &r.cache)
            .map(|c| c.history.len())
            .sum();
        let mut excess = (total - existing + history.len()).saturating_sub(MAX_OBSERVATIONS);
        if excess > 0 {
            let mut candidates: Vec<_> = self
                .rows
                .iter()
                .flat_map(|r| {
                    r.cache
                        .iter()
                        .filter(|c| c.mode != r.player.mode)
                        .map(|c| (c.saved, r.player.key, c.mode, c.history.len()))
                })
                .collect();
            if candidates.iter().map(|c| c.3).sum::<usize>() < excess {
                return Err(Error::Full);
            }
            candidates.sort_unstable_by_key(|c| c.0);
            for (_, key, mode, len) in candidates {
                self.row(key)?.cache.retain(|c| c.mode != mode);
                excess = excess.saturating_sub(len);
                if excess == 0 {
                    break;
                }
            }
        }
        let row = self.current(ticket)?;
        row.cache.retain(|c| c.mode != ticket.mode);
        row.player.snapshots = history.len();
        row.cache.push(Cached {
            mode: ticket.mode,
            saved: now,
            history: history.into(),
        });
        row.player.message = warning.map(|e| format!("Showing saved history. Update failed. {e}"));
        row.ready();
        Ok(())
    }

    pub fn failed(&mut self, ticket: Ticket, error: &Error) -> Result<(), Error> {
        let row = self.current(ticket)?;
        row.player.status = Status::Failed;
        row.player.message = Some(error.to_string());
        Ok(())
    }

    pub fn cancel(&mut self, ticket: Ticket) {
        if let Ok(row) = self.current(ticket) {
            row.player.status = Status::Cancelled;
        }
    }

    pub fn players(&self) -> Vec<Player> {
        self.rows.iter().map(|r| r.player.clone()).collect()
    }
    pub fn visible(&self) -> Vec<(PlayerKey, Arc<[Snapshot]>)> {
        self.rows
            .iter()
            .filter(|r| r.player.visible)
            .filter_map(|r| Some((r.player.key, r.active()?.history.clone())))
            .collect()
    }
    pub fn set_visible(&mut self, key: PlayerKey, visible: bool) -> Result<(), Error> {
        self.row(key)?.player.visible = visible;
        Ok(())
    }
    pub fn remove(&mut self, key: PlayerKey) -> Result<(), Error> {
        let index = self
            .rows
            .iter()
            .position(|r| r.player.key == key)
            .ok_or(Error::Superseded)?;
        self.rows.remove(index);
        Ok(())
    }
    pub fn clear(&mut self) {
        self.rows.clear();
    }
}
