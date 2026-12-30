//! Public profile lookup through the shared authenticated v2 client.
use super::{Error, OsuApi};
use osu_scores::Ruleset;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU32, time::SystemTime};

const AWARD_LIMIT: usize = 4096;

/// One medal and the official RFC 3339 time it was earned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Medal {
    /// Achievement ID. New IDs can precede catalog updates.
    pub id: NonZeroU32,
    /// Award time, including the source time zone.
    pub earned: String,
}

/// Only the identity and achievement fields of an official public profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerMedals {
    /// Stable account ID.
    pub id: NonZeroU32,
    /// Requested name, preserving its spelling in settings.
    pub username: String,
    /// The complete reported list. An empty list means zero earned medals.
    #[serde(deserialize_with = "bounded_awards")]
    pub awards: Vec<Medal>,
}

impl PlayerMedals {
    /// Check both fresh and saved data against the selected name and fetch time.
    ///
    /// # Errors
    /// Returns [Error::Response] for mismatched names, duplicate IDs or invalid dates.
    pub fn validate(&self, username: &str, updated: u64) -> Result<(), Error> {
        if !is_valid_username(username)
            || self.username != username
            || self.awards.len() > AWARD_LIMIT
        {
            return Err(Error::Response);
        }
        let mut seen = HashSet::with_capacity(self.awards.len());
        for award in &self.awards {
            if !seen.insert(award.id) || award.earned.len() > 40 {
                return Err(Error::Response);
            }
            let earned = chrono::DateTime::parse_from_rfc3339(&award.earned)
                .map_err(|_| Error::Response)?
                .timestamp();
            // Allow a small clock skew, but reject dates before osu! existed.
            if earned < 1_167_609_600 || earned as u64 > updated.saturating_add(300) {
                return Err(Error::Response);
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Achievements {
    id: NonZeroU32,
    username: String,
    #[serde(deserialize_with = "bounded_awards")]
    user_achievements: Vec<Achievement>,
}

#[derive(Deserialize)]
struct Achievement {
    achievement_id: NonZeroU32,
    achieved_at: String,
}

// Parse at most one extra entry. The client also caps the entire response at 2 MiB.
fn bounded_awards<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Awards<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Awards<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a bounded array of medal awards")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut awards = Vec::new();
            while let Some(award) = seq.next_element()? {
                if awards.len() == AWARD_LIMIT {
                    return Err(serde::de::Error::custom("too many awards"));
                }
                awards.push(award);
            }
            Ok(awards)
        }
    }
    deserializer.deserialize_seq(Awards(std::marker::PhantomData))
}

const USERNAME_BYTES: usize = 64;
const ASSET_URL_BYTES: usize = 2048;

/// Public identity and artwork references returned by [`OsuApi::user`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    /// Positive account ID, stable across username changes.
    pub id: u32,
    /// Current display name, even when the lookup used a previous name.
    pub username: String,
    /// Two-letter country code, empty if unavailable.
    pub country_code: String,
    /// Country display name, empty if unavailable.
    pub country: String,
    /// HTTPS avatar on an osu! asset host, if available.
    pub avatar_url: Option<String>,
    /// HTTPS profile cover on an osu! asset host, if available.
    pub cover_url: Option<String>,
}

// Ignore all unrelated fields of UserExtended, including the profile page.
#[derive(Deserialize)]
struct User {
    id: NonZeroU32,
    username: String,
    country_code: Option<String>,
    country: Option<Country>,
    avatar_url: Option<String>,
    cover: Option<Cover>,
    cover_url: Option<String>,
}

#[derive(Deserialize)]
struct Country {
    code: Option<String>,
    name: String,
}

#[derive(Deserialize)]
struct Cover {
    url: Option<String>,
}

fn asset_url(raw: String) -> Option<String> {
    if raw.len() > ASSET_URL_BYTES || raw.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(&raw).ok()?;
    (url.scheme() == "https"
        && matches!(url.host_str(), Some("a.ppy.sh" | "assets.ppy.sh"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
        && url.as_str().len() <= ASSET_URL_BYTES)
        .then(|| url.into())
}

pub(super) fn is_valid_username(value: &str) -> bool {
    value.len() <= USERNAME_BYTES
        && !value.trim().is_empty()
        && !value.chars().any(char::is_control)
}

impl TryFrom<User> for UserProfile {
    type Error = Error;

    fn try_from(user: User) -> Result<Self, Error> {
        let (code, country) = user.country.map(|c| (c.code, c.name)).unwrap_or_default();
        if !is_valid_username(&user.username)
            || country.len() > 128
            || country.chars().any(char::is_control)
            || matches!((&user.country_code, &code), (Some(a), Some(b)) if a != b)
        {
            return Err(Error::Response);
        }
        let country_code = user.country_code.or(code).unwrap_or_default();
        if !country_code.is_empty()
            && (country_code.len() != 2 || !country_code.bytes().all(|b| b.is_ascii_uppercase()))
        {
            return Err(Error::Response);
        }
        Ok(Self {
            id: user.id.get(),
            username: user.username,
            country_code,
            country,
            avatar_url: user.avatar_url.and_then(asset_url),
            // Old API responses only supplied the flat cover_url.
            cover_url: user
                .cover
                .and_then(|c| c.url)
                .or(user.cover_url)
                .and_then(asset_url),
        })
    }
}

impl OsuApi {
    /// Look up a username in one ruleset, treating numeric names as names.
    ///
    /// # Examples
    /// ```no_run
    /// # fn main() -> Result<(), osu_api::Error> {
    /// let api = osu_api::OsuApi::default();
    /// let player = api.user("Example Player", osu_scores::Ruleset::Catch)?;
    /// assert!(player.id > 0);
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Returns [`Error::InvalidRequest`] for blank, oversized or control-containing
    /// names, [`Error::Http`] with status 404 for unavailable profiles and
    /// [`Error::Response`] for invalid or oversized data. Shared connection,
    /// transport, status and rate-limit errors propagate.
    pub fn user(&self, username: &str, mode: Ruleset) -> Result<UserProfile, Error> {
        self.user_until(username, mode, || false)
    }

    /// Look up a profile unless the caller has abandoned its queued work.
    /// The predicate runs while waiting for the shared API budget and must
    /// not call back into the API client. It cannot stop an in-flight request.
    ///
    /// # Errors
    /// As for [Self::user], plus [Error::Paused] when cancelled.
    pub fn user_until(
        &self,
        username: &str,
        mode: Ruleset,
        cancelled: impl Fn() -> bool,
    ) -> Result<UserProfile, Error> {
        let body = self.profile_body(username, mode, cancelled)?;
        let user: User = serde_json::from_slice(&body).map_err(|_| Error::Response)?;
        user.try_into()
    }

    /// Fetch public account-wide medals, refusing matches via old aliases.
    /// As with [Self::user_until], cancellation stops queued work only.
    ///
    /// # Examples
    /// ```no_run
    /// # fn main() -> Result<(), osu_api::Error> {
    /// let api = osu_api::OsuApi::default();
    /// let medals = api.user_medals("Example Player", || false)?;
    /// assert_eq!(medals.username, "Example Player");
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// As for [Self::user_until], including [Error::Response] for absent or
    /// malformed achievements or an unexpected player.
    pub fn user_medals(
        &self,
        username: &str,
        cancelled: impl Fn() -> bool,
    ) -> Result<PlayerMedals, Error> {
        let body = self.profile_body(username, Ruleset::Osu, cancelled)?;
        let user: Achievements = serde_json::from_slice(&body).map_err(|_| Error::Response)?;
        if !user.username.eq_ignore_ascii_case(username) {
            return Err(Error::Response);
        }
        let medals = PlayerMedals {
            id: user.id,
            username: username.into(),
            awards: user
                .user_achievements
                .into_iter()
                .map(|award| Medal {
                    id: award.achievement_id,
                    earned: award.achieved_at,
                })
                .collect(),
        };
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|_| Error::Response)?;
        medals.validate(username, now.as_secs())?;
        Ok(medals)
    }

    fn profile_body(
        &self,
        username: &str,
        mode: Ruleset,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        if !is_valid_username(username) {
            return Err(Error::InvalidRequest);
        }
        let username = username.trim();
        let name = username.strip_prefix('@').unwrap_or(username);
        if name.trim().is_empty() {
            return Err(Error::InvalidRequest);
        }
        let mode = mode_name(mode);
        // The v2 Get User endpoint now prefers @name over the deprecated key query.
        let response = self.get(["users", &format!("@{name}"), mode], &[], false, cancelled)?;
        match response.status {
            200 => {}
            429 => return Err(Error::RateLimited(self.retry_after().unwrap_or(60))),
            code => return Err(Error::Http(code)),
        }
        if !response.body.trim_ascii_start().starts_with(b"{") {
            return Err(Error::Response);
        }
        Ok(response.body)
    }
}

pub(super) fn mode_name(mode: Ruleset) -> &'static str {
    match mode {
        Ruleset::Osu => "osu",
        Ruleset::Taiko => "taiko",
        Ruleset::Catch => "fruits",
        Ruleset::Mania => "mania",
    }
}
