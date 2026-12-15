//! Shared desktop commands for osu! Chart and Toolbox.
//!
//! Each host manages one [Session]. The webview only supplies usernames,
//! rulesets, session keys, visibility and metric selections. The two service
//! clients, their origins and all credentials stay native.

mod commands;
#[cfg(test)]
mod tests;

pub use commands::{
    chart_add, chart_clear, chart_comparison, chart_mode, chart_players, chart_remove, chart_retry,
    chart_update, chart_visible,
};

use chart_engine::{Chart, Comparison, Error, Load, Metric, PlayerKey, Point};
use serde::Serialize;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use tauri::{async_runtime::spawn_blocking, ipc::Response};
use tokio::sync::{OnceCell, Semaphore};

type Reply<T> = Result<T, String>;
const STOPPED: &str = "The chart worker stopped. Try again.";
const BUSY: &str = "The chart is busy. Try again shortly.";
const MAX_RESPONSE: usize = 32 << 20;

/// One lazily initialized roster, with bounded network and indexing work.
pub struct Session {
    chart: OnceCell<Chart>,
    pending: Semaphore,
    workers: Arc<Semaphore>,
    comparisons: Arc<Semaphore>,
    revision: AtomicU64,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            chart: OnceCell::new(),
            // Room for the whole roster plus a few pending view changes.
            pending: Semaphore::new(40),
            workers: Arc::new(Semaphore::new(2)),
            comparisons: Arc::new(Semaphore::new(1)),
            revision: AtomicU64::new(0),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // reqwest's blocking client must also shut down outside async tasks.
        if let Some(chart) = self.chart.take() {
            drop(spawn_blocking(move || drop(chart)));
        }
    }
}

impl Session {
    async fn chart(&self) -> Reply<&Chart> {
        self.chart
            .get_or_try_init(|| async {
                spawn_blocking(Chart::new)
                    .await
                    .map_err(|_| STOPPED)?
                    .map_err(|error| error.to_string())
            })
            .await
    }

    // The engine owns the roster lock and validates the generation of each
    // Load. A view revision separately invalidates deferred metric indexes.
    fn changed(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    async fn edit<T>(&self, action: impl FnOnce(&Chart) -> Result<T, Error>) -> Reply<T> {
        let result = action(self.chart().await?).map_err(|error| error.to_string())?;
        self.changed();
        Ok(result)
    }

    async fn load(&self, reserve: impl FnOnce(&Chart) -> Result<Load, Error>) -> Reply<()> {
        let _pending = self.pending.try_acquire().map_err(|_| BUSY)?;
        // Reserve first so polling can see loading rows and a new mode,
        // removal or clear invalidates even work waiting for a free worker.
        let job = self.edit(reserve).await?;
        let permit = Arc::clone(&self.workers)
            .acquire_owned()
            .await
            .map_err(|_| STOPPED)?;
        let result = spawn_blocking(move || {
            let _permit = permit;
            job.execute()
        })
        .await
        .map_err(|_| STOPPED)?;
        self.changed();
        match result {
            Ok(()) | Err(Error::Superseded) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    async fn comparison(&self, metric: Metric) -> Reply<Response> {
        let _pending = self.pending.try_acquire().map_err(|_| BUSY)?;
        let chart = self.chart().await?;
        let permit = Arc::clone(&self.comparisons)
            .acquire_owned()
            .await
            .map_err(|_| STOPPED)?;
        // Retry once if a player finishes during a build. Never publish an
        // index for a superseded roster. The UI also checks metric changes.
        let permit = Arc::new(permit);
        for _ in 0..2 {
            let revision = self.revision.load(Ordering::Relaxed);
            let chart = chart.clone();
            let worker_permit = Arc::clone(&permit);
            let response = spawn_blocking(move || {
                let _permit = worker_permit;
                let data = chart
                    .comparison(metric)
                    .map_err(|error| error.to_string())?;
                snapshot(&data, MAX_RESPONSE)
            })
            .await
            .map_err(|_| STOPPED)??;
            if self.revision.load(Ordering::Relaxed) == revision {
                return Ok(response);
            }
        }
        Err(Error::Superseded.to_string())
    }
}

fn snapshot(data: &Comparison, max_bytes: usize) -> Reply<Response> {
    #[derive(Serialize)]
    struct Line<'a> {
        key: PlayerKey,
        points: &'a [Point],
    }

    // Borrow the engine's sorted observations, including exact score strings.
    // Its 400,000-point session cap and numeric point schema bound the JSON
    // to under 32 MiB. Keep an independent limit at the IPC boundary.
    let lines: Vec<_> = data
        .lines
        .iter()
        .map(|line| Line {
            key: line.key,
            points: line.series.points(),
        })
        .collect();
    let json = serde_json::to_string(&lines).map_err(|_| "Could not prepare chart data.")?;
    if json.len() > max_bytes {
        return Err("The chart exceeds the 32 MiB display limit.".into());
    }
    Ok(Response::new(json))
}
