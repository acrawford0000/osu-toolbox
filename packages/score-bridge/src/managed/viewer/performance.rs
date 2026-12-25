use super::{Managed, Reply, Revision, STORAGE, blocking, safe_error};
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
        let bytes = if let Some(bytes) = state.viewer.located(hash)?.and_then(|m| m.read(None).ok())
        {
            bytes
        } else {
            let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
            state
                .open_media(&home)?
                .beatmap_bytes(hash)
                .map_err(safe_error(STORAGE))?
                .ok_or(STORAGE)?
        };
        osu_replay::live_performance(&bytes, &request.progress, cancelled)
            .map_err(super::decode_error)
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
