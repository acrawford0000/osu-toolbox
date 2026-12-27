//! Private, explicit osu!(lazer) referee connection for an assigned operator.
//! Uses the public referee hub only. No gameplay or chat subscriptions.
mod roster;
mod transport;

use super::{Error, OsuApi, Token};
use roster::Roster;
pub use roster::{Player, Room, Team};
use serde::Deserialize;
use serde_json::{Value, json};
use transport::Hub;

fn valid_id(id: u64) -> bool {
    (1..=9_007_199_254_740_991).contains(&id)
}

/// Explicit operator actions. An IPC caller cannot select arbitrary hub methods.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    /// Start a general-purpose room timer.
    Timer {
        /// Duration from one second to ten minutes.
        seconds: u16,
    },
    /// Cancel the general-purpose timer.
    StopTimer,
    /// Start gameplay, optionally after a countdown.
    Start {
        /// Delay up to ten minutes. Zero requests an immediate start.
        seconds: u16,
    },
    /// Cancel a pending start.
    StopCountdown,
    /// Abort ongoing gameplay.
    Abort,
    /// Change the current playlist item without replacing the mod choices.
    Beatmap {
        /// Positive online difficulty ID.
        beatmap_id: i32,
        /// Native mode or conversion target from 0 to 3.
        ruleset_id: u8,
    },
    /// Toggle player slot and team changes.
    Lock {
        /// True to prevent moves by players.
        locked: bool,
    },
    /// Move a seated user to a team.
    Move {
        /// Current room player ID.
        user_id: i32,
        /// Desired side.
        team: Team,
    },
    /// Invite a player to the room.
    Invite {
        /// Positive osu! account ID.
        user_id: i32,
    },
    /// Appoint an additional referee, subject to server owner checks.
    AddReferee {
        /// Positive osu! account ID.
        user_id: i32,
    },
}

impl Action {
    fn command(self, room: &Room) -> Result<(&'static str, Value), Error> {
        let id = room.room_id;
        Ok(match self {
            Self::Timer {
                seconds: seconds @ 1..=600,
            } => ("StartTimer", json!([id, {"duration":seconds}])),
            Self::StopTimer => ("StopTimer", json!([id])),
            Self::Start { seconds: 0 } => ("StartMatch", json!([id, {"countdown":null}])),
            Self::Start {
                seconds: seconds @ 1..=600,
            } => ("StartMatch", json!([id, {"countdown":seconds}])),
            Self::StopCountdown => ("StopMatchCountdown", json!([id])),
            Self::Abort => ("AbortMatch", json!([id])),
            Self::Beatmap {
                beatmap_id,
                ruleset_id,
            } if beatmap_id > 0 && ruleset_id <= 3 => (
                "EditCurrentPlaylistItem",
                json!([id, {"beatmap_id":beatmap_id,"ruleset_id":ruleset_id}]),
            ),
            Self::Lock { locked } => ("SetLockState", json!([id, {"locked":locked}])),
            Self::Move { user_id, team }
                if room.players.iter().any(|player| player.user_id == user_id) =>
            {
                ("MoveUser", json!([id, {"user_id":user_id,"team":team}]))
            }
            Self::Invite { user_id } if user_id > 0 => ("InvitePlayer", json!([id, user_id])),
            Self::AddReferee { user_id } if user_id > 0 => ("AddReferee", json!([id, user_id])),
            _ => return Err(Error::RefereeInput),
        })
    }
}

/// A single assigned room and its separate, process-local, scoped grant.
pub struct Referee {
    hub: Hub,
    roster: Roster,
}

impl OsuApi {
    /// Explicitly request delegated multiplayer access and join an assigned room.
    /// The shared public token is never overwritten or used on the spectator host.
    ///
    /// # Errors
    /// Rejects invalid room IDs, missing or changed credentials, unsupported
    /// transports, denied assignments, and malformed or excessive replies.
    pub fn join_referee(&self, room_id: u64) -> Result<Referee, Error> {
        if !valid_id(room_id) {
            return Err(Error::RefereeInput);
        }
        let key = self
            .0
            .vault
            .load()?
            .filter(|key| key.enabled)
            .ok_or(Error::Disconnected)?;
        if self.session()?.suspended {
            return Err(Error::Disconnected);
        }
        let scoped = self.referee_grant(&key)?;
        drop(key);
        let mut hub = Hub::open(self.clone(), scoped)?;
        let mut pending = Vec::new();
        let joined = hub.invoke("JoinRoom", json!([room_id]), |name, info| {
            if pending.len() >= 256 {
                return Err(Error::Response);
            }
            if info["room_id"] == room_id {
                pending.push((name.to_owned(), info.clone()));
            }
            Ok(())
        })?;
        let mut roster = Roster::join(room_id, joined)?;
        for (name, info) in pending {
            roster.event(&name, &info)?;
        }
        roster.verify()?;
        Ok(Referee { hub, roster })
    }
}

impl Referee {
    /// Last acknowledged state without network activity.
    pub fn room(&self) -> &Room {
        &self.roster.room
    }

    /// Drain pending events and check the operator still referees this room.
    ///
    /// # Errors
    /// A lost assignment, changed credentials, or transport error requires rejoining.
    pub fn poll(&mut self) -> Result<(), Error> {
        let rooms = self.hub.invoke("ListRooms", json!([]), |name, data| {
            self.roster.event(name, data)
        })?;
        let ids = rooms["room_ids"].as_array().ok_or(Error::Response)?;
        if !ids.iter().any(|id| *id == self.room().room_id) {
            return Err(Error::RefereeAccess);
        }
        self.roster.verify()
    }

    /// Recheck access immediately before sending a single typed room command.
    ///
    /// # Errors
    /// Reports a stale session, rejected operation or unconfirmed outcome.
    /// A transport failure must never cause an automatic retry.
    pub fn control(&mut self, action: Action) -> Result<(), Error> {
        action.command(self.room())?;
        self.poll()?;
        let (target, args) = action.command(self.room())?;
        self.hub
            .invoke(target, args, |name, data| self.roster.event(name, data))?;
        self.roster.verify()
    }

    /// End the SignalR transport without closing the room or removing a referee.
    ///
    /// # Errors
    /// Reports an unconfirmed shutdown. The in-memory grant is dropped either way.
    pub fn disconnect(self) -> Result<(), Error> {
        self.hub.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_validated_actions_can_name_management_calls() {
        let room = Room {
            room_id: 42,
            name: "Fixture".into(),
            locked: true,
            beatmap_id: None,
            players: vec![Player {
                user_id: 23,
                team: None,
                status: "ready".into(),
            }],
        };
        for (action, name, args) in [
            (
                json!({"type":"start","seconds":0}),
                "StartMatch",
                json!([42,{"countdown":null}]),
            ),
            (
                json!({"type":"stopCountdown"}),
                "StopMatchCountdown",
                json!([42]),
            ),
            (json!({"type":"stopTimer"}), "StopTimer", json!([42])),
            (
                json!({"type":"lock","locked":true}),
                "SetLockState",
                json!([42,{"locked":true}]),
            ),
            (json!({"type":"abort"}), "AbortMatch", json!([42])),
            (
                json!({"type":"beatmap","beatmapId":555,"rulesetId":3}),
                "EditCurrentPlaylistItem",
                json!([42,{"beatmap_id":555,"ruleset_id":3}]),
            ),
            (
                json!({"type":"invite","userId":34}),
                "InvitePlayer",
                json!([42, 34]),
            ),
            (
                json!({"type":"addReferee","userId":34}),
                "AddReferee",
                json!([42, 34]),
            ),
            (
                json!({"type":"move","userId":23,"team":"red"}),
                "MoveUser",
                json!([42,{"user_id":23,"team":"red"}]),
            ),
        ] {
            let command = serde_json::from_value::<Action>(action)
                .unwrap()
                .command(&room);
            assert_eq!(command, Ok((name, args)));
        }
        for action in [
            Action::Invite { user_id: 0 },
            Action::Move {
                user_id: 29,
                team: Team::Red,
            },
            Action::AddReferee { user_id: -2 },
            Action::Beatmap {
                beatmap_id: 0,
                ruleset_id: 0,
            },
            Action::Beatmap {
                beatmap_id: 25,
                ruleset_id: 4,
            },
            Action::Start { seconds: 601 },
        ] {
            assert_eq!(action.command(&room), Err(Error::RefereeInput));
        }
    }
}
