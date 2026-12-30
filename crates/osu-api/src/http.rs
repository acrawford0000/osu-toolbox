//! OAuth and bounded, fixed-origin osu! v2 requests.
pub mod matches;
mod scores;
mod user;

use super::{Error, OsuApi, Saved};
use reqwest::blocking::{Client, Response};
pub use scores::{LeaderboardEntry, PublicScore, ScoreCategory, ScorePage};
use serde::Deserialize;
use std::{
    io::Read,
    time::{Duration, Instant, SystemTime},
};
pub use user::{Medal, PlayerMedals, UserProfile};
use zeroize::Zeroizing;

const JSON_LIMIT: u64 = 2 * 1024 * 1024;
const REPLAY_LIMIT: u64 = 64 * 1024 * 1024;
// Two independent desktop hosts together stay within the original 1.1s budget.
const INTERVAL: Duration = Duration::from_millis(2200);

/// An exact osu! beatmap revision returned by a checksum lookup.
#[derive(Debug, PartialEq, Eq)]
pub struct Beatmap {
    /// Positive beatmap ID.
    pub id: u32,
    /// Positive beatmapset ID.
    pub set_id: u32,
}

/// An osu! score lookup or replay download with bounded body size.
pub struct ScoreResponse {
    /// HTTP status, including API-specific unavailability and rate limits.
    pub status: u16,
    /// JSON or replay bytes for successful responses. Empty for errors.
    pub body: Vec<u8>,
}

pub(super) struct Token {
    pub(super) value: Zeroizing<String>,
    fingerprint: [u8; 32],
    expires: Instant,
    pub(super) client: Client,
}

impl Token {
    pub fn matches(&self, key: &Saved) -> bool {
        self.expires > Instant::now() && self.fingerprint == key.fingerprint()
    }
}

#[derive(Default)]
pub(super) struct Budget {
    next: Option<Instant>,
    cooldown: Option<Instant>,
    downloads: std::collections::VecDeque<Instant>,
}

impl Budget {
    // Both score namespaces share osu-web's scores_download bucket.
    fn reserve(&mut self, now: Instant, replay: bool) -> Duration {
        while self.downloads.front().is_some_and(|t| *t <= now) {
            self.downloads.pop_front();
        }
        let mut wait = self
            .next
            .map_or(Duration::ZERO, |t| t.saturating_duration_since(now));
        if replay && self.downloads.len() >= 10 {
            wait = wait.max(self.downloads[0].saturating_duration_since(now));
        }
        if wait.is_zero() {
            self.next = Some(now + INTERVAL);
            if replay {
                self.downloads
                    .push_back(now + Duration::from_millis(60_100));
            }
        }
        wait
    }
}

pub(super) fn read_limited(response: Response, max: u64) -> Result<Vec<u8>, Error> {
    if response.content_length().is_some_and(|n| n > max) {
        return Err(Error::Response);
    }
    let mut bytes = Vec::new();
    response
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Network)?;
    if bytes.len() as u64 > max {
        return Err(Error::Response);
    }
    Ok(bytes)
}

fn valid_score(key: &str) -> bool {
    if key.len() > 64 {
        return false;
    }
    let Some((prefix, id)) = key.rsplit_once('/') else {
        return false;
    };
    matches!(
        prefix,
        "scores" | "scores/osu" | "scores/taiko" | "scores/fruits" | "scores/mania"
    ) && id.bytes().all(|b| b.is_ascii_digit())
        && id.parse::<i64>().is_ok_and(|id| id > 0)
}

fn retry_seconds(header: Option<&str>) -> u64 {
    header
        .and_then(|value| {
            value.parse::<u64>().ok().or_else(|| {
                httpdate::parse_http_date(value)
                    .ok()?
                    .duration_since(SystemTime::now())
                    .ok()
                    .map(|wait| wait.as_secs() + 1)
            })
        })
        .unwrap_or(60)
        .clamp(1, 86400)
}

impl OsuApi {
    /// Seconds left in the current process's shared API cooldown, if any.
    pub fn retry_after(&self) -> Option<u64> {
        let until = self.0.budget.lock().ok()?.cooldown?;
        until
            .checked_duration_since(Instant::now())
            .map(|wait| wait.as_secs() + 1)
    }

    pub(super) fn observe(&self, response: &Response) -> Result<(), Error> {
        if response.status().as_u16() == 429 {
            let wait = retry_seconds(
                response
                    .headers()
                    .get("retry-after")
                    .and_then(|value| value.to_str().ok()),
            );
            let until = Instant::now() + Duration::from_secs(wait);
            let mut budget = self.0.budget.lock().map_err(|_| Error::Network)?;
            budget.cooldown = Some(budget.cooldown.map_or(until, |old| old.max(until)));
        }
        Ok(())
    }

    fn pace(&self, replay: bool, cancel: &impl Fn() -> bool) -> Result<(), Error> {
        loop {
            if cancel() {
                return Err(Error::Paused);
            }
            let wait = {
                let mut budget = self.0.budget.lock().map_err(|_| Error::Network)?;
                let now = Instant::now();
                if let Some(delay) = budget
                    .cooldown
                    .and_then(|until| until.checked_duration_since(now))
                {
                    return Err(Error::RateLimited(delay.as_secs() + 1));
                }
                if !self.0.origin.starts_with("https://") {
                    return Ok(());
                }
                let delay = budget.reserve(now, replay);
                if delay.is_zero() {
                    return Ok(());
                }
                delay
            };
            std::thread::sleep(wait.min(Duration::from_millis(100)));
        }
    }

    pub(super) fn authorize(
        &self,
        key: &Saved,
        expected: Option<&Saved>,
        cancel: impl Fn() -> bool,
    ) -> Result<Token, Error> {
        self.grant(key, expected, "public", cancel)
    }

    pub(super) fn referee_grant(&self, key: &Saved) -> Result<Token, Error> {
        self.grant(key, Some(key), "delegate multiplayer.write_manage", || {
            false
        })
    }

    fn grant(
        &self,
        key: &Saved,
        expected: Option<&Saved>,
        scope: &str,
        cancel: impl Fn() -> bool,
    ) -> Result<Token, Error> {
        #[derive(Deserialize)]
        struct Grant {
            access_token: String,
            expires_in: u64,
        }
        self.pace(false, &cancel)?;
        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(25))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("osu-toolbox/", env!("CARGO_PKG_VERSION")));
        if self.0.origin.starts_with("https://") {
            builder = builder.https_only(true);
        } else {
            // The only other origin is the in-memory loopback test fixture.
            builder = builder.no_proxy();
        }
        let client = builder.build().map_err(|_| Error::Network)?;
        // A user can disconnect or forget the shared entry during pacing.
        // Do not send a saved secret that is no longer current.
        if self.0.vault.load()?.as_ref() != expected {
            return Err(Error::Changed);
        }
        if cancel() {
            return Err(Error::Paused);
        }
        let response = client
            .post(format!("{}/oauth/token", self.0.origin))
            .form(&[
                ("client_id", key.id.as_str()),
                ("client_secret", key.secret.as_str()),
                ("grant_type", "client_credentials"),
                ("scope", scope),
            ])
            .send()
            .map_err(|_| Error::Network)?;
        self.observe(&response)?;
        match response.status().as_u16() {
            200..=299 => {}
            400 | 401 | 403 | 422 => return Err(Error::Rejected),
            429 => return Err(Error::RateLimited(self.retry_after().unwrap_or(60))),
            code => return Err(Error::Http(code)),
        }
        let body = Zeroizing::new(read_limited(response, 64 * 1024)?);
        let grant: Grant = serde_json::from_slice(&body).map_err(|_| Error::Response)?;
        let value = Zeroizing::new(grant.access_token);
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_graphic()) || grant.expires_in == 0
        {
            return Err(Error::Response);
        }
        let seconds = grant.expires_in.min(86400).saturating_sub(30).max(1);
        Ok(Token {
            value,
            fingerprint: key.fingerprint(),
            expires: Instant::now() + Duration::from_secs(seconds),
            client,
        })
    }

    pub(super) fn ensure_token(
        &self,
        verify: bool,
        cancel: impl Fn() -> bool,
    ) -> Result<(), Error> {
        // Serialize lazy token grants. Other callers recheck the resulting
        // token and the shared entry before spending another grant request.
        let _grant = self.0.token_refresh.lock().map_err(|_| Error::Network)?;
        if cancel() {
            return Err(Error::Paused);
        }
        let key = {
            let mut session = self.session()?;
            let Some(key) = self
                .0
                .vault
                .load()?
                .filter(|key| key.enabled && !session.suspended)
            else {
                session.token = None;
                return Err(Error::Disconnected);
            };
            if !verify && session.token.as_ref().is_some_and(|t| t.matches(&key)) {
                return Ok(());
            }
            session.token = None;
            key
        };
        let token = self.authorize(&key, Some(&key), cancel)?;
        let mut session = self.session()?;
        if session.suspended || self.0.vault.load()?.as_ref() != Some(&key) {
            return Err(Error::Changed);
        }
        session.token = Some(token);
        Ok(())
    }

    fn get<'a>(
        &self,
        path: impl IntoIterator<Item = &'a str>,
        query: &[(&str, &str)],
        download: bool,
        cancel: impl Fn() -> bool,
    ) -> Result<ScoreResponse, Error> {
        // Escape each segment once, including any user-supplied path delimiters.
        let mut url = reqwest::Url::parse(&self.0.origin).map_err(|_| Error::InvalidRequest)?;
        url.path_segments_mut()
            .map_err(|_| Error::InvalidRequest)?
            .extend(["api", "v2"])
            .extend(path);
        self.ensure_token(false, &cancel)?;
        self.pace(download, &cancel)?;
        // Check the current entry again after waiting. A different window may
        // have forgotten, rotated or disabled the key during the cooldown.
        let (request, fingerprint) = {
            let session = self.session()?;
            let key = self
                .0
                .vault
                .load()?
                .filter(|key| key.enabled && !session.suspended)
                .ok_or(Error::Disconnected)?;
            let token = session
                .token
                .as_ref()
                .filter(|token| token.matches(&key))
                .ok_or(Error::Changed)?;
            let request = token
                .client
                .get(url)
                .query(query)
                .timeout(Duration::from_secs(if download { 120 } else { 25 }))
                .bearer_auth(token.value.as_str())
                .header("x-api-version", "20220705")
                .header(
                    "Accept",
                    if download {
                        "application/x-osu-replay"
                    } else {
                        "application/json"
                    },
                );
            (request, token.fingerprint)
        };
        if cancel() {
            return Err(Error::Paused);
        }
        let response = request.send().map_err(|_| Error::Network)?;
        self.observe(&response)?;
        let status = response.status().as_u16();
        if status == 401 {
            let mut session = self.session()?;
            if session
                .token
                .as_ref()
                .is_some_and(|token| token.fingerprint == fingerprint)
            {
                session.token = None;
            }
        }
        let body = if response.status().is_success() {
            read_limited(response, if download { REPLAY_LIMIT } else { JSON_LIMIT })?
        } else {
            Vec::new()
        };
        Ok(ScoreResponse { status, body })
    }

    /// Fetch a score by its canonical v2 key, for example `scores/osu/42`.
    ///
    /// # Errors
    /// Returns validation, authentication, transport or response errors.
    pub fn score(&self, key: &str) -> Result<ScoreResponse, Error> {
        if !valid_score(key) {
            return Err(Error::InvalidRequest);
        }
        self.get(key.split('/'), &[], false, || false)
    }

    /// Download a score's public replay. Verify it against local data before export.
    ///
    /// # Errors
    /// Returns validation, authentication, transport or response errors.
    pub fn replay(&self, key: &str) -> Result<ScoreResponse, Error> {
        if !valid_score(key) {
            return Err(Error::InvalidRequest);
        }
        self.get(key.split('/').chain(["download"]), &[], true, || false)
    }

    /// Resolve an exact beatmap checksum. Unknown and mismatched revisions return `None`.
    ///
    /// # Errors
    /// Returns validation, authentication, cancellation, transport or response errors.
    pub fn beatmap(
        &self,
        checksum: &str,
        cancel: impl Fn() -> bool,
    ) -> Result<Option<Beatmap>, Error> {
        Ok(self.lookup(checksum, cancel)?.map(|(map, _)| map))
    }

    /// Ranked status of an exact online revision, if known.
    ///
    /// # Errors
    /// Returns a lookup error for invalid checksums or failed API requests.
    pub fn ranked_status(&self, checksum: &str) -> Result<Option<String>, Error> {
        Ok(self
            .lookup(checksum, || false)?
            .and_then(|(_, status)| status))
    }

    fn lookup(
        &self,
        checksum: &str,
        cancel: impl Fn() -> bool,
    ) -> Result<Option<(Beatmap, Option<String>)>, Error> {
        if checksum.len() != 32 || !checksum.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidRequest);
        }
        let response = self.get(
            ["beatmaps", "lookup"],
            &[("checksum", checksum)],
            false,
            cancel,
        )?;
        match response.status {
            404 => return Ok(None),
            429 => return Err(Error::RateLimited(self.retry_after().unwrap_or(60))),
            200..=299 => {}
            code => return Err(Error::Http(code)),
        }
        #[derive(Deserialize)]
        struct Lookup {
            status: Option<String>,
            checksum: String,
            id: u32,
            beatmapset_id: u32,
        }
        let map: Lookup = serde_json::from_slice(&response.body).map_err(|_| Error::Response)?;
        Ok(
            (map.checksum.eq_ignore_ascii_case(checksum) && map.id > 0 && map.beatmapset_id > 0)
                .then_some((
                    Beatmap {
                        id: map.id,
                        set_id: map.beatmapset_id,
                    },
                    map.status.filter(|status| {
                        matches!(
                            status.as_str(),
                            "graveyard"
                                | "wip"
                                | "pending"
                                | "ranked"
                                | "approved"
                                | "qualified"
                                | "loved"
                        )
                    }),
                )),
        )
    }
}

#[test]
fn replay_window_is_shared_and_does_not_block_lookup_slots() {
    let mut budget = Budget::default();
    let start = Instant::now();
    for n in 0..10 {
        assert_eq!(budget.reserve(start + INTERVAL * n, true), Duration::ZERO);
    }
    assert_eq!(
        budget.reserve(start + INTERVAL * 10, true),
        Duration::from_millis(38_100)
    );
    assert!(budget.reserve(start + INTERVAL * 10, false).is_zero());
    assert!(!budget.reserve(start + INTERVAL * 10, false).is_zero());
    assert!(
        budget
            .reserve(start + Duration::from_millis(60_100), true)
            .is_zero()
    );
}
