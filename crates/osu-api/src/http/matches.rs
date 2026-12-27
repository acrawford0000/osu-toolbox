//! Public tournament data. Match events describe history, not current lobby membership.
use super::{Error, OsuApi, ScoreResponse};
use serde::{Deserialize, Serialize};

/// Minimal public identity for naming a spectator tile.
#[derive(Deserialize, Serialize)]
pub struct Player {
    /// Account ID.
    pub id: u32,
    /// Public display name.
    pub username: String,
}

/// Occupied physical slot in the most recent completed game.
#[derive(Serialize)]
pub struct Seat {
    /// Zero-based slot, preserving gaps.
    pub slot: u8,
    /// Player name or public ID if the user is unavailable.
    pub name: String,
}

/// Sanitized match history for operator review.
#[derive(Serialize)]
pub struct History {
    /// Official match name.
    pub name: String,
    /// Whether the match has ended.
    pub ended: bool,
    /// Last finished game's players, if present in the event page.
    pub seats: Vec<Seat>,
}

#[derive(Deserialize)]
struct Users {
    users: Vec<Player>,
}

fn response<T: serde::de::DeserializeOwned>(r: &ScoreResponse) -> Result<T, Error> {
    if r.status != 200 {
        return Err(Error::Http(r.status));
    }
    serde_json::from_slice(&r.body).map_err(|_| Error::Response)
}

fn history(r: &ScoreResponse, room: u32) -> Result<History, Error> {
    #[derive(Deserialize)]
    struct Page {
        #[serde(rename = "match")]
        info: Info,
        users: Vec<Player>,
        events: Vec<Event>,
    }
    #[derive(Deserialize)]
    struct Info {
        id: u32,
        name: String,
        end_time: Option<String>,
    }
    #[derive(Deserialize)]
    struct Event {
        game: Option<Game>,
    }
    #[derive(Deserialize)]
    struct Game {
        end_time: Option<String>,
        scores: Vec<Score>,
    }
    #[derive(Deserialize)]
    struct Score {
        user_id: u32,
        #[serde(rename = "match")]
        seat: Slot,
    }
    #[derive(Deserialize)]
    struct Slot {
        slot: u8,
    }
    let page: Page = response(r)?;
    if page.info.id != room || page.info.name.len() > 1024 {
        return Err(Error::Response);
    }
    let mut seats = Vec::<Seat>::new();
    if let Some(game) = page
        .events
        .into_iter()
        .rev()
        .filter_map(|e| e.game)
        .find(|g| g.end_time.is_some() && !g.scores.is_empty())
    {
        for score in game.scores {
            let slot = score.seat.slot;
            if slot >= 16 || score.user_id == 0 || seats.iter().any(|s| s.slot == slot) {
                return Err(Error::Response);
            }
            let name = page
                .users
                .iter()
                .find(|u| u.id == score.user_id && u.username.len() <= 40)
                .map_or_else(|| format!("#{}", score.user_id), |u| u.username.clone());
            seats.push(Seat { slot, name });
        }
    }
    Ok(History {
        name: page.info.name,
        ended: page.info.end_time.is_some(),
        seats,
    })
}

impl OsuApi {
    /// Fetch one bounded public event page for a stable match.
    ///
    /// # Errors
    /// Returns validation, connection or response errors without exposing the body.
    pub fn stable_match(&self, room: u32) -> Result<History, Error> {
        if room == 0 {
            return Err(Error::InvalidRequest);
        }
        history(
            &self.get(["matches", &room.to_string()], &[], false, || false)?,
            room,
        )
    }

    /// Resolve a single batch of public account names.
    ///
    /// # Errors
    /// Rejects invalid IDs, oversized requests and unexpected results.
    pub fn tournament_players(&self, ids: &[u32]) -> Result<Vec<Player>, Error> {
        if ids.is_empty() || ids.len() > 50 || ids.contains(&0) {
            return Err(Error::InvalidRequest);
        }
        let values: Vec<_> = ids.iter().map(u32::to_string).collect();
        let query: Vec<_> = values.iter().map(|id| ("ids[]", id.as_str())).collect();
        let result: Users = response(&self.get(["users"], &query, false, || false)?)?;
        if result.users.len() > ids.len()
            || result
                .users
                .iter()
                .any(|p| !ids.contains(&p.id) || p.username.len() > 40)
        {
            return Err(Error::Response);
        }
        Ok(result.users)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_current_game_and_preserves_slots() {
        let page = ScoreResponse {status:200, body:br#"{"match":{"id":7,"name":"Cup"},"users":[{"id":12,"username":"Blue"}],"events":[{},{"game":{"end_time":"done","scores":[{"user_id":12,"match":{"slot":3}}]}},{"game":{"end_time":null,"scores":[]}}]}"#.to_vec()};
        let h = history(&page, 7).unwrap();
        assert_eq!(h.seats.len(), 1);
        assert_eq!(h.seats[0].slot, 3);
        assert_eq!(h.seats[0].name, "Blue");
        assert!(!h.ended);
        assert!(history(&page, 8).is_err());
    }

    #[test]
    fn rejects_invalid_lookups_before_authentication() {
        let api = OsuApi::default();
        assert!(api.stable_match(0).is_err());
        assert!(api.tournament_players(&[0]).is_err());
        assert!(api.tournament_players(&[1; 51]).is_err());
    }
}
