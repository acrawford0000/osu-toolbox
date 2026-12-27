//! The small, password-free projection used by the operator window.
use super::{Error, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const PLAYER_LIMIT: usize = 256;

/// Multiplayer side as defined by the referee hub.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Team {
    /// Left side in the default desk.
    Red,
    /// Right side in the default desk.
    Blue,
}

/// One room participant, identified by their official ID.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Player {
    /// Positive osu! user ID.
    pub user_id: i32,
    /// Team in a team-versus room.
    pub team: Option<Team>,
    /// Last server-reported player state.
    pub status: String,
}

/// Current private desk view. No password, connection identifier or grant.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    /// Verified room ID.
    pub room_id: u64,
    /// Room name.
    pub name: String,
    /// Whether the server has locked slot changes.
    pub locked: bool,
    /// Next unplayed beatmap when known.
    pub beatmap_id: Option<i32>,
    /// Current roster, excluding referees.
    pub players: Vec<Player>,
}

#[derive(Deserialize)]
struct Item {
    id: u64,
    beatmap_id: i32,
    order: i32,
    was_played: bool,
}

pub(super) struct Roster {
    pub room: Room,
    referees: std::collections::HashSet<i32>,
    playlist: Vec<Item>,
    current: Option<u64>,
}

fn id(value: &Value) -> Result<i32, Error> {
    value
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(Error::Response)
}

fn label(value: &Value, max: usize) -> Result<String, Error> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= max && !s.contains(char::is_control))
        .map(str::to_owned)
        .ok_or(Error::Response)
}

impl Roster {
    pub fn join(room_id: u64, mut reply: Value) -> Result<Self, Error> {
        if reply["room_id"] != room_id {
            return Err(Error::Response);
        }
        let referees = reply["referees"].as_array().ok_or(Error::Response)?;
        if referees.len() > PLAYER_LIMIT {
            return Err(Error::Response);
        }
        let referees = referees
            .iter()
            .map(|referee| id(&referee["user_id"]))
            .collect::<Result<std::collections::HashSet<_>, _>>()?;
        let players =
            serde_json::from_value(reply["players"].take()).map_err(|_| Error::Response)?;
        let playlist =
            serde_json::from_value(reply["playlist"].take()).map_err(|_| Error::Response)?;
        let room = Room {
            room_id,
            name: label(&reply["name"], 512)?,
            locked: reply["state"]["locked"].as_bool().ok_or(Error::Response)?,
            beatmap_id: None,
            players,
        };
        let mut roster = Self {
            room,
            referees,
            playlist,
            current: None,
        };
        roster.verify()?;
        Ok(roster)
    }

    pub fn verify(&mut self) -> Result<(), Error> {
        if self.room.players.len() > PLAYER_LIMIT || self.playlist.len() > 1024 {
            return Err(Error::Response);
        }
        let mut ids = std::collections::HashSet::new();
        self.room
            .players
            .retain(|p| !self.referees.contains(&p.user_id));
        for player in &self.room.players {
            if player.user_id <= 0
                || !ids.insert(player.user_id)
                || player.status.is_empty()
                || player.status.len() > 48
                || player.status.contains(char::is_control)
            {
                return Err(Error::Response);
            }
        }
        let mut items = std::collections::HashSet::new();
        for item in &self.playlist {
            if !valid_id(item.id) || !items.insert(item.id) || item.beatmap_id <= 0 {
                return Err(Error::Response);
            }
        }
        self.room.beatmap_id = self
            .playlist
            .iter()
            .filter(|item| !item.was_played && self.current.is_none_or(|id| id == item.id))
            .min_by_key(|item| item.order)
            .map(|item| item.beatmap_id);
        Ok(())
    }

    pub fn event(&mut self, target: &str, data: &Value) -> Result<(), Error> {
        if data["room_id"] != self.room.room_id {
            return Ok(());
        }
        match target {
            "RefereeAdded" => {
                let user_id = id(&data["user_id"])?;
                if self.referees.len() >= PLAYER_LIMIT && !self.referees.contains(&user_id) {
                    return Err(Error::Response);
                }
                self.referees.insert(user_id);
                self.room.players.retain(|p| p.user_id != user_id);
            }
            "RefereeRemoved" => {
                self.referees.remove(&id(&data["user_id"])?);
            }
            "UserJoined" | "UserStatusChanged" | "UserTeamChanged" => {
                let user_id = id(&data["user_id"])?;
                if self.referees.contains(&user_id) {
                    return Ok(());
                }
                let players = &mut self.room.players;
                if !players.iter().any(|p| p.user_id == user_id) {
                    if players.len() >= PLAYER_LIMIT {
                        return Err(Error::Response);
                    }
                    players.push(Player {
                        user_id,
                        team: None,
                        status: "idle".into(),
                    });
                }
                let player = players
                    .iter_mut()
                    .find(|p| p.user_id == user_id)
                    .ok_or(Error::Response)?;
                if target == "UserStatusChanged" {
                    player.status = label(&data["status"], 48)?;
                }
                if target == "UserTeamChanged" {
                    player.team = serde_json::from_value(data["team"].clone())
                        .map_err(|_| Error::Response)?;
                }
            }
            "UserLeft" | "UserKicked" | "UserBanned" => {
                let key = match target {
                    "UserKicked" => "kicked_user_id",
                    "UserBanned" => "banned_user_id",
                    _ => "user_id",
                };
                let user = id(&data[key])?;
                self.room.players.retain(|p| p.user_id != user);
            }
            "MatchStateChanged" => {
                self.room.locked = data["state"]["locked"].as_bool().ok_or(Error::Response)?;
            }
            "RoomSettingsChanged" => {
                self.room.name = label(&data["name"], 512)?;
                self.current = data["playlist_item_id"].as_u64().filter(|id| valid_id(*id));
            }
            "PlaylistItemAdded" | "PlaylistItemChanged" => {
                let update: Item = serde_json::from_value(data["playlist_item"].clone())
                    .map_err(|_| Error::Response)?;
                self.playlist.retain(|item| item.id != update.id);
                if self.playlist.len() >= 1024 {
                    return Err(Error::Response);
                }
                self.playlist.push(update);
            }
            "PlaylistItemRemoved" => {
                let id = data["playlist_item_id"].as_u64().ok_or(Error::Response)?;
                self.playlist.retain(|item| item.id != id);
            }
            _ => {}
        }
        Ok(())
    }
}
