//! Local evidence for Playstyle Analyzer. No picker, URL, path or writes.
use super::{Reply, STORAGE, ScoreId, blocking, library, viewer};
use std::sync::atomic::Ordering;
use tauri::{Manager, Window, ipc::Response};

/// Cancel only the analyzer's pending reads, independent of viewer playback.
#[tauri::command]
pub fn playstyle_cancel(state: tauri::State<'_, super::Managed>) {
    state.aim_cancel.fetch_add(1, Ordering::Relaxed);
}

/// Read only absolute areas in the default Windows configuration.
/// # Errors
/// Returns a fixed message for unsupported or unreadable settings.
#[tauri::command]
pub async fn playstyle_area(window: Window) -> Reply<Vec<Option<score_engine::tablet::Area>>> {
    const MISSING: &str = "Enter the area manually.";
    blocking(window, |_, window| {
        if !cfg!(windows) {
            return Err(MISSING);
        }
        let root = window.path().local_data_dir().map_err(|_| MISSING)?;
        score_engine::tablet::areas(&root).ok_or(MISSING)
    })
    .await
}

#[derive(serde::Serialize)]
struct Pair {
    replay: osu_replay::Replay,
    beatmap: osu_replay::Beatmap,
}

/// Read a single linked local recording and the installed revision it identifies.
/// # Errors
/// Fails closed on missing, oversized, converted or invalid inputs.
#[tauri::command]
pub async fn playstyle_pair(window: Window, id: ScoreId, client: String) -> Reply<Response> {
    const MISSING: &str = "No matching standard recording and difficulty.";
    if !matches!(client.as_str(), "stable" | "lazer") {
        return Err(MISSING);
    }
    let generation = window
        .state::<super::Managed>()
        .aim_cancel
        .load(Ordering::Relaxed);
    library(window, move |profile, state, _| {
        let cancelled = || state.aim_cancel.load(Ordering::Relaxed) != generation;
        let _read = state.aim_reader.lock().map_err(|_| STORAGE)?;
        if cancelled() {
            return Err(MISSING);
        }
        let bytes = profile
            .open_replay_result(&id.0, Some(&client))
            .map_err(|_| MISSING)?
            .ok_or(MISSING)?;
        let replay = osu_replay::decode_with_cancel(&bytes, cancelled).map_err(|_| MISSING)?;
        drop(bytes);
        if cancelled() || replay.mode != 0 || replay.frames.len() > 300_000 {
            return Err(MISSING);
        }
        let chart = profile
            .beatmap_bytes(&replay.hash)
            .map_err(|_| MISSING)?
            .ok_or(MISSING)?;
        let beatmap = osu_replay::beatmap_with_cancel(&chart, cancelled).map_err(|_| MISSING)?;
        if cancelled() || beatmap.mode != 0 || beatmap.objects.len() > 30_000 {
            return Err(MISSING);
        }
        viewer::json(&Pair { replay, beatmap })
    })
    .await
}
