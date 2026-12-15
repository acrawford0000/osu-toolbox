//! Desktop entry point for the Toolbox shell.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .manage(chart_bridge::Session::default())
        .invoke_handler(api_bridge::with_connection![
            chart_bridge::chart_players,
            chart_bridge::chart_add,
            chart_bridge::chart_mode,
            chart_bridge::chart_retry,
            chart_bridge::chart_update,
            chart_bridge::chart_remove,
            chart_bridge::chart_visible,
            chart_bridge::chart_clear,
            chart_bridge::chart_comparison,
            score_bridge::managed::score_save_csv,
            score_bridge::managed::score_sources,
            score_bridge::managed::score_add_source,
            score_bridge::managed::score_detect_sources,
            score_bridge::managed::score_add_detected,
            score_bridge::managed::score_remove_source,
            score_bridge::managed::score_snapshot,
            score_bridge::managed::score_scan,
            score_bridge::managed::score_scan_control,
            score_bridge::managed::score_progress,
            score_bridge::managed::score_calculator,
            score_bridge::managed::score_calculator_control,
            score_bridge::managed::score_prioritize,
            score_bridge::managed::score_artwork,
            score_bridge::managed::music_collections,
            score_bridge::managed::music_members,
            score_bridge::managed::music_songs,
            score_bridge::managed::music_track,
            score_bridge::managed::music_refresh,
            score_bridge::managed::music_refresh_collections,
            score_bridge::managed::score_track,
            score_bridge::managed::score_replays,
            score_bridge::managed::score_online_replay,
            score_bridge::managed::score_export_replay,
            score_bridge::commands::choose_scores,
            score_bridge::commands::cancel_scores
        ])
        .run(tauri::generate_context!())
}
