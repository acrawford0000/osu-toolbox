//! Public profile lookup through the shared authenticated v2 client.
use super::{Error, OsuApi};
use osu_scores::Ruleset;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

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

fn is_valid_username(value: &str) -> bool {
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
            200..=299 => {}
            429 => return Err(Error::RateLimited(self.retry_after().unwrap_or(60))),
            code => return Err(Error::Http(code)),
        }
        if !response.body.trim_ascii_start().starts_with(b"{") {
            return Err(Error::Response);
        }
        let user: User = serde_json::from_slice(&response.body).map_err(|_| Error::Response)?;
        user.try_into()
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
