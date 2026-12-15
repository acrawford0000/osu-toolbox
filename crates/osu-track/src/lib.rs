//! Blocking access to the [osu!track API](https://github.com/Ameobea/osutrack-api).
//!
//! Run calls on a worker thread. This third-party service takes a public
//! player ID and ruleset. The client has no access to osu! credentials.

mod history;
#[cfg(test)]
mod tests;

use chart_data::Snapshot;
use osu_scores::Ruleset;
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    header::{ACCEPT, CONTENT_TYPE, RETRY_AFTER},
};
use serde::Deserialize;
use std::{
    collections::VecDeque,
    io::{self, Read},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

const ORIGIN: &str = "https://osutrack-api.ameo.dev";
const TIMEOUT: Duration = Duration::from_secs(20);
const HISTORY_LIMIT: u64 = 32 << 20;
const UPDATE_LIMIT: u64 = 1 << 20;

/// Safe to display without disclosing request URLs, player IDs or response data.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The player ID must be positive.
    #[error("Enter a positive osu! player ID.")]
    InvalidRequest,
    /// The service could not find the requested player.
    #[error("osu!track could not find this player. Check the player ID.")]
    NotFound,
    /// An HTTP client or connection error occurred.
    #[error("Could not reach osu!track. Check your connection and try again.")]
    Network,
    /// The request timed out, including while reading the response.
    #[error("The osu!track request timed out. Try again later.")]
    Timeout,
    /// Wait this many seconds before retrying the same class of operation.
    #[error("osu!track rate limit reached. Retry in {0} seconds.")]
    RateLimited(u64),
    /// The response exceeded a limit or could not be decoded.
    #[error("osu!track returned invalid or oversized data.")]
    Response,
    /// An unexpected HTTP status, including redirects.
    #[error("osu!track request failed (HTTP {0}).")]
    Http(u16),
}

/// A reusable connection with independent read and update quotas.
///
/// Clones share the connection pool and rate limits. Reuse one client per
/// application. Other applications on the same IP can also consume quota.
///
/// # Examples
///
/// ```no_run
/// # fn main() -> Result<(), osu_track::Error> {
/// let client = osu_track::TrackClient::new()?;
/// let history = client.history(42, osu_scores::Ruleset::Mania)?;
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct TrackClient(Arc<Connection>);

struct Connection {
    http: Client,
    origin: String,
    timeout: Duration,
    reads: Mutex<Budget>,
    updates: Mutex<Budget>,
}

impl TrackClient {
    /// Prepare a client for the fixed osu!track origin without sending a request.
    ///
    /// # Errors
    /// Returns [`Error::Network`] if the HTTP client cannot be initialized.
    pub fn new() -> Result<Self, Error> {
        Self::build(ORIGIN.to_owned(), TIMEOUT)
    }

    /// Create an isolated test client restricted to the given loopback port.
    ///
    /// # Panics
    /// Panics if the test process cannot initialize the HTTP client.
    #[cfg(any(test, feature = "test-helpers"))]
    pub fn fixture(port: u16) -> Self {
        Self::build(format!("http://127.0.0.1:{port}"), TIMEOUT)
            .expect("loopback test client should initialize")
    }

    fn build(origin: String, timeout: Duration) -> Result<Self, Error> {
        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("osu-toolbox/", env!("CARGO_PKG_VERSION")));
        if origin == ORIGIN {
            builder = builder.https_only(true);
        } else {
            // Only loopback fixtures use another origin.
            builder = builder.no_proxy();
        }
        Ok(Self(Arc::new(Connection {
            http: builder.build().map_err(|_| Error::Network)?,
            origin,
            timeout,
            reads: Mutex::new(Budget::new(600)),
            updates: Mutex::new(Budget::new(5)),
        })))
    }

    /// Read existing history without initiating an update.
    ///
    /// Snapshots are stably sorted by UTC millisecond. Missing, null or invalid
    /// metrics remain unavailable individually. RFC 3339 offsets are honored.
    /// Legacy dates and space-separated date-times are interpreted as UTC.
    /// Undated rows are skipped and still count toward the 100,000-row limit.
    /// An empty array or a top-level null means no recorded history.
    ///
    /// # Errors
    /// Returns [`Error::Response`] for malformed history, a nonempty history
    /// with no valid timestamps, or a byte or row limit violation. Can also
    /// return [`Error::InvalidRequest`], [`Error::RateLimited`], [`Error::Http`],
    /// [`Error::Timeout`] or [`Error::Network`].
    pub fn history(&self, id: u32, mode: Ruleset) -> Result<Vec<Snapshot>, Error> {
        let request = self.0.http.get(format!("{}/stats_history", self.0.origin));
        let body = self.send(request, id, mode, &self.0.reads, HISTORY_LIMIT)?;
        history::decode(&body)
    }

    /// Ask osu!track to record an update only on explicit user request.
    ///
    /// This may write a new observation at osu!track. It never retries or
    /// automatically fetches history.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] if the player does not exist and
    /// [`Error::Response`] for an invalid or oversized acknowledgement.
    /// Can also return [`Error::InvalidRequest`], [`Error::RateLimited`],
    /// [`Error::Http`], [`Error::Timeout`] or [`Error::Network`].
    pub fn update(&self, id: u32, mode: Ruleset) -> Result<(), Error> {
        let request = self
            .0
            .http
            .post(format!("{}/update", self.0.origin))
            .header(CONTENT_TYPE, "application/json");
        let body = self.send(request, id, mode, &self.0.updates, UPDATE_LIMIT)?;
        if body.is_empty() {
            return Ok(());
        }
        // Serde also accepts a positional array when decoding a struct.
        if !body.trim_ascii_start().starts_with(b"{") {
            return Err(Error::Response);
        }
        check_depth(&body)?;
        #[derive(Deserialize)]
        struct Update {
            exists: Option<bool>,
        }
        let reply: Update = serde_json::from_slice(&body).map_err(|_| Error::Response)?;
        if reply.exists == Some(false) {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    fn send(
        &self,
        request: RequestBuilder,
        id: u32,
        mode: Ruleset,
        budget: &Mutex<Budget>,
        limit: u64,
    ) -> Result<Vec<u8>, Error> {
        if id == 0 {
            return Err(Error::InvalidRequest);
        }
        budget
            .lock()
            .map_err(|_| Error::Network)?
            .reserve(Instant::now())?;
        let response = request
            .query(&[("user", id), ("mode", u32::from(u8::from(mode)))])
            .header(ACCEPT, "application/json")
            .timeout(self.0.timeout)
            .send()
            .map_err(|err| {
                if err.is_timeout() {
                    Error::Timeout
                } else {
                    Error::Network
                }
            })?;
        match response.status().as_u16() {
            200..=299 => read_limited(response, limit),
            404 => Err(Error::NotFound),
            429 => {
                let header = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok());
                let wait = retry_seconds(header, SystemTime::now());
                let mut budget = budget.lock().map_err(|_| Error::Network)?;
                Err(budget.backoff(Instant::now(), wait))
            }
            status => Err(Error::Http(status)),
        }
    }
}

// Serde's RawValue and skipped fields can grow a heap stack independently
// of the JSON deserializer's recursion limit. Bound that work first and
// leave all grammar and field validation to serde_json.
fn check_depth(bytes: &[u8]) -> Result<(), Error> {
    const MAX_DEPTH: usize = 64;
    let mut depth = 0usize;
    let mut quoted = false;
    let mut input = bytes.iter();
    while let Some(&byte) = input.next() {
        match byte {
            b'"' => quoted = !quoted,
            b'\\' if quoted => {
                input.next();
            }
            b'[' | b'{' if !quoted => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Error::Response);
                }
            }
            b']' | b'}' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

fn read_limited(response: Response, limit: u64) -> Result<Vec<u8>, Error> {
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(Error::Response);
    }
    let mut body = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut body)
        .map_err(|err| {
            if err.kind() == io::ErrorKind::TimedOut
                || err
                    .get_ref()
                    .and_then(|e| e.downcast_ref::<reqwest::Error>())
                    .is_some_and(reqwest::Error::is_timeout)
            {
                Error::Timeout
            } else {
                Error::Network
            }
        })?;
    if body.len() as u64 > limit {
        return Err(Error::Response);
    }
    Ok(body)
}

// Each class has a rolling minute budget across players, modes and clones.
// A reservation is charged before sending, even if the outcome is uncertain.
struct Budget {
    limit: usize,
    starts: VecDeque<Instant>,
    retry_at: Option<Instant>,
}

impl Budget {
    const MINUTE: Duration = Duration::from_secs(60);

    fn new(limit: usize) -> Self {
        Self {
            limit,
            starts: VecDeque::new(),
            retry_at: None,
        }
    }

    fn reserve(&mut self, now: Instant) -> Result<(), Error> {
        while self
            .starts
            .front()
            .is_some_and(|t| *t + Self::MINUTE <= now)
        {
            self.starts.pop_front();
        }
        let until = self.next_request(now);
        if until > now {
            return Err(Error::RateLimited(ceil_seconds(until - now)));
        }
        self.starts.push_back(now);
        Ok(())
    }

    fn backoff(&mut self, now: Instant, seconds: u64) -> Error {
        let until = now + Duration::from_secs(seconds);
        self.retry_at = self.retry_at.max(Some(until));
        Error::RateLimited(ceil_seconds(self.next_request(now) - now))
    }

    fn next_request(&self, now: Instant) -> Instant {
        let local = self
            .starts
            .front()
            .filter(|_| self.starts.len() >= self.limit)
            .map(|t| *t + Self::MINUTE);
        local.max(self.retry_at).unwrap_or(now)
    }
}

fn ceil_seconds(wait: Duration) -> u64 {
    wait.as_secs() + u64::from(wait.subsec_nanos() != 0)
}

fn retry_seconds(header: Option<&str>, now: SystemTime) -> u64 {
    header
        .and_then(|value| {
            value.parse().ok().or_else(|| {
                let when = httpdate::parse_http_date(value).ok()?;
                Some(ceil_seconds(when.duration_since(now).ok()?))
            })
        })
        .unwrap_or(60)
        .clamp(1, 86_400)
}
