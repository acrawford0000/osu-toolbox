//! One ordered page of public plays. Never forward unfiltered API objects to a window.
use super::{Error, OsuApi, UserProfile, user::mode_name};
use osu_scores::Ruleset;
use serde::{Deserialize, Serialize};
use std::num::{NonZeroU32, NonZeroU64};

const LIMIT: u32 = 100;

/// Official public score lists, in server order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScoreCategory {
    /// Top performance plays, up to 200.
    Best,
    /// Plays ordered by the player's pins.
    Pinned,
    /// First-place plays.
    Firsts,
}

impl ScoreCategory {
    fn path(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::Pinned => "pinned",
            Self::Firsts => "firsts",
        }
    }
}

/// A page of one player's plays, preserving the server's order.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScorePage {
    /// Resolved username, stable account ID and public profile details.
    pub player: UserProfile,
    /// At most 100 scores.
    pub scores: Vec<PublicScore>,
    /// Pass this offset on the next request. None at the end of the list.
    pub next_offset: Option<u32>,
}

/// Public score summary with no arbitrary links, paths or raw API objects.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicScore {
    /// Unified online ID as decimal text, preserving all digits across IPC.
    pub id: String,
    /// Difficulty ID.
    pub beatmap_id: u32,
    /// Set ID for official artwork, when known.
    pub beatmapset_id: Option<u32>,
    /// Exact revision MD5, when supplied.
    pub checksum: Option<String>,
    /// Song artist.
    pub artist: String,
    /// Song title.
    pub title: String,
    /// Difficulty name.
    pub version: String,
    /// Native beatmap difficulty rating.
    pub stars: Option<f64>,
    /// Local calculator inputs. Never include arbitrary mod settings in IPC.
    #[serde(skip)]
    pub rating_mods: Option<String>,
    /// Whether the online play used lazer gameplay.
    #[serde(skip)]
    pub gameplay_lazer: bool,
    /// Mod acronyms in server order.
    pub mods: Vec<String>,
    /// Hit accuracy as a fraction.
    pub accuracy: f64,
    /// Performance points, if calculated.
    pub pp: Option<f64>,
    /// Letter grade.
    pub rank: String,
    /// Maximum combo reached.
    pub combo: u32,
    /// Miss count, if reported.
    pub misses: Option<u32>,
    /// Total score.
    pub score: u64,
    /// RFC 3339 completion timestamp.
    pub ended_at: String,
    /// Public replay availability as of this lookup.
    pub has_replay: bool,
}

#[derive(Deserialize)]
struct Play {
    id: NonZeroU64,
    user_id: u32,
    ruleset_id: u8,
    legacy_score_id: Option<u64>,
    beatmap: Option<Difficulty>,
    beatmapset: Option<Set>,
    mods: Vec<Mod>,
    accuracy: f64,
    pp: Option<f64>,
    rank: String,
    max_combo: u32,
    statistics: Statistics,
    total_score: u64,
    ended_at: String,
    has_replay: bool,
}

#[derive(Deserialize)]
struct Statistics {
    miss: Option<u32>,
}

#[derive(Clone, Deserialize)]
struct Difficulty {
    id: NonZeroU32,
    beatmapset_id: Option<NonZeroU32>,
    checksum: Option<String>,
    version: String,
    difficulty_rating: Option<f64>,
}

#[derive(Clone, Deserialize)]
struct Set {
    id: NonZeroU32,
    artist: String,
    title: String,
}

#[derive(Deserialize, Serialize)]
struct Mod {
    acronym: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings: Option<serde_json::Value>,
}

fn label(value: &str) -> bool {
    value.len() <= 512 && !value.chars().any(char::is_control)
}

impl Play {
    fn summary(self, player: u32, mode: Ruleset) -> Result<PublicScore, Error> {
        let map = self.beatmap.ok_or(Error::Response)?;
        if self.user_id != player
            || self.ruleset_id != u8::from(mode)
            || self.id.get() > i64::MAX as u64
            || self.total_score > (1 << 53) - 1
            || !(0.0..=1.0).contains(&self.accuracy)
            || self.pp.is_some_and(|pp| !(0.0..=1_000_000.0).contains(&pp))
            || map
                .difficulty_rating
                .is_some_and(|stars| !(0.0..=1000.0).contains(&stars))
            || map
                .checksum
                .as_ref()
                .is_some_and(|v| v.len() != 32 || !v.bytes().all(|b| b.is_ascii_hexdigit()))
            || !label(&map.version)
            || self.mods.len() > 64
            || self.mods.iter().any(|m| {
                m.acronym.is_empty()
                    || m.acronym.len() > 8
                    || !m.acronym.bytes().all(|b| b.is_ascii_alphanumeric())
            })
            || !matches!(
                self.rank.as_str(),
                "XH" | "X" | "SH" | "S" | "A" | "B" | "C" | "D" | "F"
            )
            || self.ended_at.len() > 64
            || chrono::DateTime::parse_from_rfc3339(&self.ended_at).is_err()
        {
            return Err(Error::Response);
        }
        let (beatmapset_id, artist, title) = if let Some(set) = self.beatmapset {
            if map.beatmapset_id.is_some_and(|id| id != set.id)
                || !label(&set.artist)
                || !label(&set.title)
            {
                return Err(Error::Response);
            }
            (Some(set.id.get()), set.artist, set.title)
        } else {
            (
                map.beatmapset_id.map(NonZeroU32::get),
                String::new(),
                format!("Beatmap {}", map.id),
            )
        };
        Ok(PublicScore {
            id: self.id.to_string(),
            beatmap_id: map.id.get(),
            beatmapset_id,
            checksum: map.checksum,
            artist,
            title,
            version: map.version,
            stars: map.difficulty_rating,
            gameplay_lazer: self.legacy_score_id.unwrap_or_default() == 0,
            rating_mods: serde_json::to_string(&self.mods)
                .ok()
                .filter(|s| s.len() <= 8192),
            mods: self.mods.into_iter().map(|m| m.acronym).collect(),
            accuracy: self.accuracy,
            pp: self.pp,
            rank: self.rank,
            combo: self.max_combo,
            // The API omits statistics with zero judgements.
            misses: Some(self.statistics.miss.unwrap_or_default()),
            score: self.total_score,
            ended_at: self.ended_at,
            has_replay: self.has_replay,
        })
    }
}

impl OsuApi {
    /// Look up a username and read one page of scores for the resolved account.
    ///
    /// # Examples
    /// ```no_run
    /// # fn main() -> Result<(), osu_api::Error> {
    /// let api = osu_api::OsuApi::default();
    /// let page = api.user_scores("Example", 2, osu_api::ScoreCategory::Best, 0, || false)?;
    /// assert!(page.scores.len() <= 100);
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Rejects unsupported rulesets, offsets outside page boundaries and invalid
    /// responses. Propagates user lookup, cancellation and shared connection errors.
    pub fn user_scores(
        &self,
        username: &str,
        mode: u8,
        category: ScoreCategory,
        offset: u32,
        cancelled: impl Fn() -> bool,
    ) -> Result<ScorePage, Error> {
        let mode = Ruleset::try_from(mode).map_err(|_| Error::InvalidRequest)?;
        if !offset.is_multiple_of(LIMIT)
            || (category == ScoreCategory::Best && offset >= 200)
            || offset > 1_000_000
        {
            return Err(Error::InvalidRequest);
        }
        let player = self.user_until(username, mode, &cancelled)?;
        let response = self.get(
            ["users", &player.id.to_string(), "scores", category.path()],
            &[
                ("mode", mode_name(mode)),
                ("limit", &LIMIT.to_string()),
                ("offset", &offset.to_string()),
            ],
            false,
            cancelled,
        )?;
        match response.status {
            200..=299 => {}
            429 => return Err(Error::RateLimited(self.retry_after().unwrap_or(60))),
            status => return Err(Error::Http(status)),
        }
        let plays: Vec<Play> =
            serde_json::from_slice(&response.body).map_err(|_| Error::Response)?;
        if plays.len() > LIMIT as usize {
            return Err(Error::Response);
        }
        let scores = plays
            .into_iter()
            .map(|play| play.summary(player.id, mode))
            .collect::<Result<Vec<_>, _>>()?;
        let next_offset = (scores.len() == LIMIT as usize
            && offset < 1_000_000
            && (category != ScoreCategory::Best || offset == 0))
            .then_some(offset + LIMIT);
        Ok(ScorePage {
            player,
            scores,
            next_offset,
        })
    }
}

/// One ranked play from a global difficulty leaderboard.
#[derive(Debug, Serialize)]
pub struct LeaderboardEntry {
    /// Public account display name.
    pub username: String,
    /// Verified score and difficulty, in the same format as a player search.
    #[serde(flatten)]
    pub play: PublicScore,
}

#[derive(Deserialize)]
struct MapInfo {
    #[serde(flatten)]
    map: Difficulty,
    beatmapset: Set,
}
#[derive(Deserialize)]
struct Board {
    scores: Vec<Row>,
}
#[derive(Deserialize)]
struct Row {
    #[serde(flatten)]
    play: Play,
    beatmap_id: u32,
    user: Identity,
}
#[derive(Deserialize)]
struct Identity {
    id: NonZeroU32,
    username: String,
}

fn leaderboard(
    id: u32,
    mode: Ruleset,
    map: MapInfo,
    board: Board,
) -> Result<Vec<LeaderboardEntry>, Error> {
    if map.map.id.get() != id || board.scores.len() > LIMIT as usize {
        return Err(Error::Response);
    }
    let mut seen = std::collections::HashSet::new();
    board
        .scores
        .into_iter()
        .map(|row| {
            let mut play = row.play;
            if row.beatmap_id != id
                || !seen.insert(play.id)
                || !super::user::is_valid_username(&row.user.username)
                || play.beatmap.as_ref().is_some_and(|m| m.id.get() != id)
                || play
                    .beatmapset
                    .as_ref()
                    .is_some_and(|s| s.id != map.beatmapset.id)
            {
                return Err(Error::Response);
            }
            play.beatmap = Some(map.map.clone());
            play.beatmapset = Some(map.beatmapset.clone());
            Ok(LeaderboardEntry {
                username: row.user.username,
                play: play.summary(row.user.id.get(), mode)?,
            })
        })
        .collect()
}

impl OsuApi {
    /// Fetch up to 100 global scores in server order for one difficulty and mode.
    ///
    /// # Errors
    /// Rejects invalid IDs, inconsistent scores, rate limits and inaccessible maps.
    pub fn beatmap_scores(&self, id: u32, mode: u8) -> Result<Vec<LeaderboardEntry>, Error> {
        let mode = Ruleset::try_from(mode).map_err(|_| Error::InvalidRequest)?;
        if id == 0 {
            return Err(Error::InvalidRequest);
        }
        let key = id.to_string();
        let read = |response: super::ScoreResponse| match response.status {
            200 => Ok(response.body),
            429 => Err(Error::RateLimited(self.retry_after().unwrap_or(60))),
            status => Err(Error::Http(status)),
        };
        let info = read(self.get(["beatmaps", &key], &[], false, || false)?)?;
        let map: MapInfo = serde_json::from_slice(&info).map_err(|_| Error::Response)?;
        if map.map.id.get() != id {
            return Err(Error::Response);
        }
        let rows = read(self.get(
            ["beatmaps", &key, "scores"],
            &[
                ("mode", mode_name(mode)),
                ("type", "global"),
                ("limit", "100"),
            ],
            false,
            || false,
        )?)?;
        leaderboard(
            id,
            mode,
            map,
            serde_json::from_slice(&rows).map_err(|_| Error::Response)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn leaderboard_joins_only_consistent_scores() {
        let row = json!({"id":9007199254740993_u64,"user_id":3,"user":{"id":3,"username":"Test"},"ruleset_id":0,"beatmap_id":2,
            "mods":[],"accuracy":0.98,"max_combo":12,"total_score":42,"rank":"S","ended_at":"2026-01-01T00:00:00Z","statistics":{},"has_replay":true});
        let read = |scores| {
            leaderboard(2,Ruleset::try_from(0u8).unwrap(),serde_json::from_value(json!({"id":2,"version":"Hard","beatmapset":{"id":4,"artist":"Artist","title":"Map"}})).unwrap(),serde_json::from_value(json!({"scores":scores})).unwrap())
        };
        let page = read(vec![row.clone()]).unwrap();
        assert_eq!(page[0].play.id, "9007199254740993");
        assert_eq!(page[0].play.title, "Map");
        assert_eq!(page[0].username, "Test");
        assert!(read(vec![]).unwrap().is_empty());
        for field in ["user_id", "beatmap_id", "ruleset_id"] {
            let mut bad = row.clone();
            bad[field] = json!(1);
            assert!(read(vec![bad]).is_err());
        }
        assert!(read(vec![row; 101]).is_err());
    }
}
