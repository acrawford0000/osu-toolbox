use super::{Managed, Reply, Revision, STORAGE, blocking, playback_chart};
use serde::Deserialize;
use tauri::{Manager, Window};

/// A path-free map revision and bounded judgement checkpoints from the viewer.
#[derive(Deserialize)]
pub struct PerformanceRequest {
    hash: Revision,
    progress: osu_replay::Progress,
}

/// Compute a replay's sampled PP curve away from the rendering thread.
///
/// # Errors
/// Rejects missing or changed revisions, invalid states and superseded requests.
#[tauri::command]
pub async fn viewer_performance(
    window: Window,
    request: PerformanceRequest,
    studio: Option<bool>,
) -> Reply<Vec<f64>> {
    let generation = window
        .state::<Managed>()
        .viewer
        .current(studio.unwrap_or_default());
    blocking(window, move |state, window| {
        let cancelled = || state.viewer.stale(generation);
        let _guard = state
            .viewer
            .requests(generation.studio)
            .performance
            .try_lock()
            .map_err(|_| STORAGE)?;
        let hash = &request.hash.0;
        let home = window.path().app_local_data_dir().ok();
        let bytes = playback_chart(state, home.as_deref(), hash)?.ok_or(STORAGE)?;
        osu_replay::live_performance(&bytes, &request.progress, cancelled)
            .map_err(super::decode_error)
    })
    .await
}

/// Native chart settings only. Performance checkpoints are independent.
#[derive(Deserialize)]
pub struct DifficultyRequest {
    hash: Revision,
    settings: osu_replay::DifficultySettings,
    duration: f64,
}

/// Calculate the solo seek rail from an exact local chart revision.
///
/// # Errors
/// Rejects missing, incompatible or superseded charts and excessive work.
#[tauri::command]
pub async fn viewer_difficulty(window: Window, request: DifficultyRequest) -> Reply<Vec<f64>> {
    let generation = window.state::<Managed>().viewer.current(false);
    blocking(window, move |state, window| {
        let cancelled = || state.viewer.stale(generation);
        let _guard = state
            .viewer
            .requests(false)
            .difficulty
            .try_lock()
            .map_err(|_| STORAGE)?;
        let home = window.path().app_local_data_dir().ok();
        let bytes = playback_chart(state, home.as_deref(), &request.hash.0)?.ok_or(STORAGE)?;
        osu_replay::difficulty_timeline(&bytes, &request.settings, request.duration, cancelled)
            .map_err(super::decode_error)
    })
    .await
}

/// Build a seekable gauge from chart and judgement events only.
///
/// # Errors
/// Rejects malformed, oversized or inconsistent timelines.
#[tauri::command]
pub async fn viewer_health_curve(
    window: Window,
    input: osu_replay::HealthInput,
) -> Reply<osu_replay::HealthCurve> {
    blocking(window, move |_, _| {
        osu_replay::health_curve(&input).map_err(super::decode_error)
    })
    .await
}

/// Simulate score progress from local judgements, without stored score totals.
/// # Errors
/// Rejects inconsistent or unsupported timelines.
#[tauri::command]
pub async fn viewer_score_curve(window: Window, input: osu_replay::ScoreInput) -> Reply<Vec<u32>> {
    blocking(window, move |_, _| {
        osu_replay::score_curve(&input).map_err(super::decode_error)
    })
    .await
}
