//! Shared native osu! API access for Toolbox programs.
//!
//! All operations that touch storage or the network are blocking. Run them on
//! a worker thread. Host applications never receive a secret or a bearer token.
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod http;
pub mod referee;
mod vault;

pub use http::matches;
pub use http::{
    Beatmap, LeaderboardEntry, Medal, PlayerMedals, PublicScore, ScoreCategory, ScorePage,
    ScoreResponse, UserProfile,
};
use http::{Budget, Token};
use serde::Serialize;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use vault::{Native, Saved, Vault};
use zeroize::Zeroizing;

/// Redacted errors suitable for display by desktop hosts.
#[derive(Debug, thiserror::Error, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The application ID or secret is malformed.
    #[error("Enter a positive numeric osu! client ID and a valid client secret.")]
    InvalidDetails,
    /// A blank secret may only reuse a matching saved client.
    #[error("Enter the client secret for this client ID.")]
    MissingSecret,
    /// The OS credential store could not be read or updated.
    #[error(
        "Could not access secure storage. Unlock it and retry. Changes have not been confirmed for other programs."
    )]
    Storage,
    /// An existing entry cannot be safely decoded.
    #[error("Saved API details are invalid. Forget them and reconnect.")]
    InvalidEntry,
    /// Another client changed the saved entry during a request.
    #[error("The shared osu! connection changed. Check its status and try again.")]
    Changed,
    /// There is no enabled credential in the vault.
    #[error("Connect the osu! API in Toolbox settings first.")]
    Disconnected,
    /// OAuth validation was rejected.
    #[error("osu! rejected the client ID or secret. Check the details and try again.")]
    Rejected,
    /// The remote service is unavailable.
    #[error("Could not reach the osu! API. Try again when online.")]
    Network,
    /// A request was paused before being sent.
    #[error("Paused")]
    Paused,
    /// The server requested a cooldown.
    #[error("osu! rate limit reached. Retry in {0} seconds.")]
    RateLimited(u64),
    /// Input would create an invalid API path or query.
    #[error("Invalid osu! username, score ID or beatmap checksum.")]
    InvalidRequest,
    /// The server returned malformed or excessive data.
    #[error("The osu! API returned an invalid or oversized response.")]
    Response,
    /// The server returned an unexpected HTTP status.
    #[error("osu! API lookup failed (HTTP {0}).")]
    Http(u16),
    /// The system browser could not be launched.
    #[error("Could not open the osu! application registration page.")]
    Browser,
    /// The referee hub rejected the join or no longer lists this room.
    #[error("Check the lazer room ID and confirm the OAuth client owner is an assigned referee.")]
    RefereeAccess,
    /// The hub refused an explicit management command.
    #[error("The referee hub rejected this change. Check the room state and your permissions.")]
    RefereeAction,
    /// A referee command failed native input validation.
    #[error("Check the room, player, map and timer values before sending.")]
    RefereeInput,
}

/// Safe connection metadata. No credential field is serialized.
#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// A non-expired token exists in this process for the enabled key.
    pub connected: bool,
    /// Automatic authentication is enabled for this saved client.
    pub enabled: bool,
    /// A credential exists, including when manually disconnected.
    pub saved: bool,
    /// The public application ID, or an empty string when absent.
    pub client_id: String,
    /// Reconnection failure information. Never includes a network response body.
    pub message: String,
}

#[derive(Default)]
struct Session {
    token: Option<Token>,
    // If persisting a disconnect fails, still stop this process using the key.
    suspended: bool,
}

struct Host {
    vault: Arc<dyn Vault>,
    session: Mutex<Session>,
    budget: Mutex<Budget>,
    token_refresh: Mutex<()>,
    origin: String,
}

/// A handle to the OS user's Toolbox-wide public-scope API connection.
///
/// Constructing a handle never prompts for credentials or performs network I/O.
/// Handles in one process reuse tokens. All hosts recheck the OS store on use.
///
/// # Examples
/// ```no_run
/// # fn main() -> Result<(), osu_api::Error> {
/// let api = osu_api::OsuApi::default();
/// if api.restore()?.connected {
///     let map = api.beatmap("0123456789abcdef0123456789abcdef", || false)?;
///     // Inspect map.id and map.set_id if this exact revision is known.
/// }
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct OsuApi(Arc<Host>);

impl Default for OsuApi {
    fn default() -> Self {
        static NATIVE: LazyLock<OsuApi> =
            LazyLock::new(|| OsuApi::new(Arc::new(Native), "https://osu.ppy.sh".into()));
        NATIVE.clone()
    }
}

impl OsuApi {
    fn new(vault: Arc<dyn Vault>, origin: String) -> Self {
        Self(Arc::new(Host {
            vault,
            origin,
            session: Mutex::default(),
            budget: Mutex::default(),
            token_refresh: Mutex::default(),
        }))
    }

    /// Create an isolated in-memory fixture that can only contact a loopback port.
    #[cfg(feature = "test-helpers")]
    pub fn fixture(port: u16) -> Self {
        Self::new(
            Arc::new(vault::MockVault::default()),
            format!("http://127.0.0.1:{port}"),
        )
    }

    fn session(&self) -> Result<MutexGuard<'_, Session>, Error> {
        self.0.session.lock().map_err(|_| Error::Storage)
    }

    /// Check local connection state without contacting the server.
    ///
    /// # Errors
    /// Returns a storage error if the shared entry cannot be inspected.
    pub fn status(&self) -> Result<State, Error> {
        let mut session = self.session()?;
        let entry = self.0.vault.load()?;
        if !entry.as_ref().is_some_and(|key| {
            key.enabled && session.token.as_ref().is_some_and(|t| t.matches(key))
        }) {
            session.token = None;
        }
        Ok(State {
            saved: entry.is_some(),
            enabled: !session.suspended && entry.as_ref().is_some_and(|key| key.enabled),
            connected: session.token.is_some() && !session.suspended,
            client_id: entry.as_ref().map(|key| key.id.clone()).unwrap_or_default(),
            message: if session.suspended {
                "Only this program is offline. Retry the shared change or reconnect.".into()
            } else {
                String::new()
            },
        })
    }

    /// Validate an OAuth client, then replace the shared entry on success.
    /// A blank secret reconnects only the currently saved client ID.
    ///
    /// # Errors
    /// Invalid input, unavailable storage, a concurrent change or failed OAuth
    /// validation leaves the previous connection untouched.
    pub fn connect(&self, client_id: &str, client_secret: String) -> Result<State, Error> {
        let input = Zeroizing::new(client_secret);
        if client_id.len() > 64 || input.len() > 1024 {
            return Err(Error::InvalidDetails);
        }
        let id = client_id.trim();
        let before = self.0.vault.load()?;
        let secret = if input.trim().is_empty() {
            before
                .as_ref()
                .filter(|key| key.id == id)
                .ok_or(Error::MissingSecret)?
                .secret
                .clone()
        } else {
            input.trim().to_owned()
        };
        let entry = Saved {
            id: id.into(),
            secret,
            enabled: true,
        };
        entry.validate()?;
        let token = self.authorize(&entry, before.as_ref(), || false)?;
        let mut session = self.session()?;
        let _writer = self.0.vault.lock_updates()?;
        if self.0.vault.load()? != before {
            return Err(Error::Changed);
        }
        self.0.vault.save(&entry)?;
        session.token = Some(token);
        session.suspended = false;
        Ok(State {
            saved: true,
            connected: true,
            enabled: true,
            client_id: entry.id.clone(),
            ..State::default()
        })
    }

    /// Validate a saved, enabled credential with osu! on explicit user request.
    /// Ordinary API requests reuse an unexpired token automatically.
    ///
    /// # Errors
    /// Returns storage errors. Network failures leave the entry saved and
    /// report a disconnected state so offline work can continue.
    pub fn restore(&self) -> Result<State, Error> {
        match self.ensure_token(true, || false) {
            Ok(()) | Err(Error::Disconnected) => self.status(),
            Err(error) => {
                let mut state = self.status()?;
                state.message = error.to_string();
                Ok(state)
            }
        }
    }

    /// Disable automatic access across Toolbox while retaining the saved client.
    ///
    /// # Errors
    /// If secure storage is unavailable, only this process is suspended.
    pub fn disconnect(&self) -> Result<State, Error> {
        let mut session = self.session()?;
        session.token = None;
        session.suspended = true;
        let _writer = self.0.vault.lock_updates()?;
        let Some(mut entry) = self.0.vault.load()? else {
            session.suspended = false;
            return Ok(State::default());
        };
        entry.enabled = false;
        self.0.vault.save(&entry)?;
        session.suspended = false;
        Ok(State {
            saved: true,
            client_id: entry.id.clone(),
            ..State::default()
        })
    }

    /// Remove the shared credential. The application remains registered at osu!
    ///
    /// # Errors
    /// If secure storage is unavailable, only this process is suspended.
    pub fn forget(&self) -> Result<State, Error> {
        let mut session = self.session()?;
        session.token = None;
        session.suspended = true;
        let _writer = self.0.vault.lock_updates()?;
        self.0.vault.remove()?;
        session.suspended = false;
        Ok(State::default())
    }

    /// Open the fixed official OAuth application registration destination.
    ///
    /// # Errors
    /// Returns a browser error if the OS cannot launch the default browser.
    pub fn register() -> Result<(), Error> {
        opener::open_browser("https://osu.ppy.sh/home/account/edit#new-oauth-application")
            .map_err(|_| Error::Browser)
    }
}

#[cfg(test)]
mod tests;
