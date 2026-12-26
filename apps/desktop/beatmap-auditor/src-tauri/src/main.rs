//! Desktop entry point for Beatmap Auditor.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .invoke_handler(api_bridge::with_connection![
            score_bridge::managed::auditor::auditor_state,
            score_bridge::managed::auditor::auditor_check,
            score_bridge::managed::auditor::auditor_page,
            score_bridge::managed::auditor::auditor_cancel,
            score_bridge::managed::auditor::auditor_progress,
            score_bridge::managed::atlas::beatmap_refresh,
            score_bridge::managed::atlas::beatmap_cancel,
            score_bridge::managed::atlas::beatmap_progress,
            score_bridge::managed::music_collections,
            score_bridge::managed::copies::collection_manager,
            score_bridge::managed::music_members,
            score_bridge::managed::music_songs,
            score_bridge::managed::music_track,
            score_bridge::managed::music_refresh,
            score_bridge::managed::music_refresh_collections,
            score_bridge::managed::score_sources,
            score_bridge::managed::score_add_source,
            score_bridge::managed::score_detect_sources,
            score_bridge::managed::score_add_detected,
            score_bridge::managed::score_remove_source,
        ])
        .run(tauri::generate_context!())
}
