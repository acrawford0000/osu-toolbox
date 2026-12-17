//! Typed desktop entry points shared by both hosts.
use super::{Metric, PlayerKey, Reply, Response, Session};
use chart_engine::{Chart, Error, Player, Ruleset};
use tauri::State;

/// List player state without copying or serializing any history.
///
/// # Errors
/// Reports an unavailable session.
#[tauri::command]
pub async fn chart_players(state: State<'_, Session>) -> Reply<Vec<Player>> {
    let _activity = toolbox_storage::work()?;
    state
        .chart()
        .await?
        .players()
        .map_err(|error| error.to_string())
}

/// Add a username. Only an explicit opt-in requests a public update first.
///
/// # Errors
/// Rejects invalid, duplicate or excess players and reports load failures.
#[tauri::command]
pub async fn chart_add(
    state: State<'_, Session>,
    name: String,
    mode: Ruleset,
    update: Option<bool>,
) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    if name.len() > 64 {
        return Err(Error::InvalidName.to_string());
    }
    state
        .load(|chart| {
            if update == Some(true) {
                chart.add_with_update(&name, mode)
            } else {
                chart.add(&name, mode)
            }
        })
        .await
}

/// Select one player's ruleset, reusing saved history when possible.
///
/// # Errors
/// Reports missing or busy players and load failures.
#[tauri::command]
pub async fn chart_mode(state: State<'_, Session>, key: PlayerKey, mode: Ruleset) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    state.load(|chart| chart.select_mode(key, mode)).await
}

/// Read saved history again without requesting a public update.
///
/// # Errors
/// Reports missing or busy players and load failures.
#[tauri::command]
pub async fn chart_retry(state: State<'_, Session>, key: PlayerKey) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    state.load(|chart| chart.retry(key)).await
}

/// Request a public osu!track snapshot after explicit user confirmation.
///
/// # Errors
/// Reports missing or busy players and load failures. Update warnings
/// accompany saved data in the roster if the read succeeds.
#[tauri::command]
pub async fn chart_update(state: State<'_, Session>, key: PlayerKey) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    state.load(|chart| chart.update(key)).await
}

/// Remove a player and invalidate all of their queued work.
///
/// # Errors
/// Reports a missing player or unavailable session.
#[tauri::command]
pub async fn chart_remove(state: State<'_, Session>, key: PlayerKey) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    state.edit(|chart| chart.remove(key)).await
}

/// Hide or restore a line without discarding data or contacting a service.
///
/// # Errors
/// Reports a missing player or unavailable session.
#[tauri::command]
pub async fn chart_visible(state: State<'_, Session>, key: PlayerKey, visible: bool) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    state.edit(|chart| chart.set_visible(key, visible)).await
}

/// Clear the session and invalidate queued work.
///
/// # Errors
/// Reports an unavailable session.
#[tauri::command]
pub async fn chart_clear(state: State<'_, Session>) -> Reply<()> {
    let _activity = toolbox_storage::work()?;
    state.edit(Chart::clear).await
}

/// Transfer the visible series for one metric as a full-resolution JSON array.
///
/// # Errors
/// Reports an unavailable, busy, changing or oversized comparison.
#[tauri::command]
pub async fn chart_comparison(state: State<'_, Session>, metric: Metric) -> Reply<Response> {
    let _activity = toolbox_storage::work()?;
    state.comparison(metric).await
}
