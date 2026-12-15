//! Native, in-memory comparison sessions for both desktop hosts.
//!
//! Queue changes on the caller thread. Move each [Load] onto a blocking worker.
//! Only [Chart::add_with_update] and [Chart::update] ask osu!track to
//! record a public snapshot. Both require an explicit user request.
//! Build one [Comparison] after a data or visibility change, then reuse its
//! full-resolution indexes for cursor movement without any further network work.
//! Adapted from osu-chart v1.1.2 playerState and chartData (GPL-3.0).
//!
//! ```no_run
//! use chart_engine::{Chart, Metric, Ruleset};
//! # fn main() -> Result<(), chart_engine::Error> {
//! let chart = Chart::new()?;
//! // Run on a blocking worker after the user chooses a player.
//! chart.add("Example Player", Ruleset::Osu)?.execute()?;
//! let graph = chart.comparison(Metric::default())?;
//! let hover: Vec<_> = graph.nearest(1_732_536_000_000).collect();
//! assert_eq!(hover.len(), 1);
//! # Ok(()) }
//! ```

mod limit;
mod roster;

pub use chart_data::{Metric, Point, Series};
pub use osu_api::UserProfile;
pub use osu_scores::Ruleset;
pub use roster::{Player, PlayerKey, Status};

use osu_api::OsuApi;
use osu_track::TrackClient;
use roster::{Intent, Roster, Ticket};
use serde::Serialize;
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

/// Failures are limited to the affected player. No profile or response body is logged.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Invalid input before reserving a roster entry.
    #[error("Enter a valid osu! username.")]
    InvalidName,
    /// Duplicate name or canonical account.
    #[error("This player is already in the comparison.")]
    Duplicate,
    /// The session or retained history budget has been reached.
    #[error("Remove another player to make room in this comparison.")]
    Full,
    /// Same request already queued or running.
    #[error("This player is already loading.")]
    Busy,
    /// A newer selection, removal or clear invalidated this request.
    #[error("This comparison has changed.")]
    Superseded,
    /// Official profile lookup failed.
    #[error(transparent)]
    Profile(#[from] osu_api::Error),
    /// History could not be read.
    #[error(transparent)]
    History(#[from] osu_track::Error),
    /// A panic occurred during an earlier state change.
    #[error("Reopen the chart to start a new comparison.")]
    Unavailable,
}

/// One app session. All handles see the same roster and five-minute history cache.
#[derive(Clone)]
pub struct Chart {
    official: OsuApi,
    track: TrackClient,
    state: Arc<Mutex<Roster>>,
    workers: Arc<limit::Workers>,
}

impl Chart {
    /// Start a local chart with no players, sharing the Toolbox connection.
    ///
    /// # Errors
    /// Returns a transport error if the osu!track client cannot be initialized.
    pub fn new() -> Result<Self, Error> {
        Ok(Self::with_clients(OsuApi::default(), TrackClient::new()?))
    }

    /// Supply shared native clients. This does not contact either service.
    pub fn with_clients(official: OsuApi, track: TrackClient) -> Self {
        Self {
            official,
            track,
            state: Arc::default(),
            workers: Arc::default(),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, Roster>, Error> {
        self.state.lock().map_err(|_| Error::Unavailable)
    }

    /// Reserve a player row and queue public profile and saved history reads.
    ///
    /// # Errors
    /// Rejects empty, invalid, duplicate or over-capacity entries.
    pub fn add(&self, username: &str, mode: Ruleset) -> Result<Load, Error> {
        let ticket = self.lock()?.add(username, mode, Intent::Read)?;
        Ok(self.job(ticket))
    }

    /// Add one player with an explicit request to record a public snapshot.
    ///
    /// After resolving the profile and excluding duplicates, [Load::execute]
    /// requests an osu!track update before reading history. The request applies
    /// only to this add. Retries and mode changes still read saved data.
    ///
    /// # Errors
    /// As for [Self::add]. If the update fails but the history read succeeds,
    /// [Player::message] contains a warning.
    pub fn add_with_update(&self, username: &str, mode: Ruleset) -> Result<Load, Error> {
        let ticket = self.lock()?.add(username, mode, Intent::Update)?;
        Ok(self.job(ticket))
    }

    /// Choose a ruleset independently. Return to a cached mode without a request.
    ///
    /// # Errors
    /// Rejects missing players and repeated in-flight requests for the same mode.
    pub fn select_mode(&self, key: PlayerKey, mode: Ruleset) -> Result<Load, Error> {
        self.queue(key, Some(mode), Intent::Read)
    }

    /// Retry the current selection, bypassing the read cache. Never writes a snapshot.
    ///
    /// # Errors
    /// Rejects missing or busy players.
    pub fn retry(&self, key: PlayerKey) -> Result<Load, Error> {
        self.queue(key, None, Intent::Retry)
    }

    /// Queue a user-requested osu!track update and history read.
    /// This can record a public snapshot when executed. Never invoke automatically.
    ///
    /// # Errors
    /// Rejects missing or busy players.
    pub fn update(&self, key: PlayerKey) -> Result<Load, Error> {
        self.queue(key, None, Intent::Update)
    }

    fn queue(&self, key: PlayerKey, mode: Option<Ruleset>, intent: Intent) -> Result<Load, Error> {
        let ticket = self.lock()?.queue(key, mode, intent)?;
        Ok(self.job(ticket))
    }

    fn job(&self, ticket: Ticket) -> Load {
        Load {
            chart: self.clone(),
            ticket,
        }
    }

    /// Current roster in add order, without copying the history arrays.
    ///
    /// # Errors
    /// Returns an error if the session lock has been poisoned.
    pub fn players(&self) -> Result<Vec<Player>, Error> {
        Ok(self.lock()?.players())
    }

    /// Hide or restore one series without evicting its observations.
    ///
    /// # Errors
    /// Rejects a removed player or unavailable session.
    pub fn set_visible(&self, key: PlayerKey, visible: bool) -> Result<(), Error> {
        self.lock()?.set_visible(key, visible)
    }

    /// Remove a player and every cached ruleset for that player.
    ///
    /// # Errors
    /// Rejects a removed player or unavailable session.
    pub fn remove(&self, key: PlayerKey) -> Result<(), Error> {
        self.lock()?.remove(key)
    }

    /// Drop all histories and invalidate queued results, including delayed profile lookups.
    ///
    /// # Errors
    /// Returns an error if the session lock has been poisoned.
    pub fn clear(&self) -> Result<(), Error> {
        self.lock()?.clear();
        Ok(())
    }

    /// Index the visible histories outside the session lock. Do this on a worker.
    ///
    /// # Errors
    /// Returns an error if the session lock has been poisoned.
    pub fn comparison(&self, metric: Metric) -> Result<Comparison, Error> {
        let histories = self.lock()?.visible();
        let lines = histories
            .into_iter()
            .map(|(key, history)| Line {
                key,
                series: Series::new(&history, metric),
            })
            .collect();
        Ok(Comparison { metric, lines })
    }
}

/// A pending worker operation. Dropping it cancels the reservation.
/// Resolve on a blocking worker and refresh the roster on completion.
#[must_use = "move the operation to a blocking worker and call execute"]
pub struct Load {
    chart: Chart,
    ticket: Ticket,
}

impl Load {
    /// Stable per-session identity. Removing and adding again assigns a new key.
    pub const fn key(&self) -> PlayerKey {
        self.ticket.key
    }

    /// Resolve the profile if necessary and obtain the selected history.
    /// No network operation holds the roster lock. An update error becomes
    /// a warning if the player can still read saved observations.
    ///
    /// # Errors
    /// Returns a profile, history, capacity or stale work error. Existing data
    /// survives a failed retry and a late reply cannot restore a removed player.
    pub fn execute(self) -> Result<(), Error> {
        match self.run() {
            Err(e @ (Error::Superseded | Error::Duplicate)) => Err(e),
            Err(e) => {
                self.chart.lock()?.failed(self.ticket, &e)?;
                Err(e)
            }
            Ok(()) => Ok(()),
        }
    }

    fn run(&self) -> Result<(), Error> {
        let chart = &self.chart;
        let ticket = self.ticket;
        let Some((name, known)) = chart.lock()?.start(ticket, Instant::now())? else {
            return Ok(());
        };
        // Do not queue cache hits or hold the roster lock while waiting for I/O.
        let _permit = chart.workers.enter()?;
        chart.lock()?.check(ticket)?;
        let id = if let Some(id) = known {
            id
        } else {
            let profile = chart.official.user_until(&name, ticket.mode, || {
                chart
                    .lock()
                    .and_then(|mut state| state.check(ticket))
                    .is_err()
            })?;
            chart.lock()?.identify(ticket, profile)?
        };
        let warning = if ticket.intent == Intent::Update {
            let failure = chart.track.update(id, ticket.mode).err();
            chart.lock()?.check(ticket)?;
            failure
        } else {
            None
        };
        let history = chart.track.history(id, ticket.mode)?;
        chart
            .lock()?
            .complete(ticket, history, warning, Instant::now())
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        if let Ok(mut state) = self.chart.lock() {
            state.cancel(self.ticket);
        }
    }
}

/// One full-resolution series belonging to a visible player.
pub struct Line {
    /// Stable row identifier for matching names and colors.
    pub key: PlayerKey,
    /// Sorted values for the selected metric.
    pub series: Series,
}

/// Immutable index for a single metric at a particular roster revision.
pub struct Comparison {
    /// Selected metric. Use its metadata for axis direction and formatting.
    pub metric: Metric,
    /// Visible histories in roster order. A series may lack the selected metric.
    pub lines: Vec<Line>,
}

/// The actual observation timestamp accompanies the exact stored value.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Reading {
    /// Roster key at the time this comparison was built.
    pub key: PlayerKey,
    /// Missing when this player has no value for the metric.
    pub point: Option<Point>,
}

impl Comparison {
    /// One independent binary search per visible player, with earlier ties.
    /// The caller converts the cursor to UTC milliseconds using the current zoom.
    pub fn nearest(&self, timestamp: i64) -> impl ExactSizeIterator<Item = Reading> + '_ {
        self.lines.iter().map(move |line| Reading {
            key: line.key,
            point: line.series.nearest(timestamp).copied(),
        })
    }
}

#[cfg(test)]
mod tests;
