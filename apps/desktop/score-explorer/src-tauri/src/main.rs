//! Desktop entry point for Score Explorer.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .invoke_handler(api_bridge::with_connection![
            score_bridge::managed::score_storage,
            score_bridge::managed::score_adopt,
            score_bridge::managed::score_save_csv,
            score_bridge::managed::score_sources,
            score_bridge::managed::score_add_source,
            score_bridge::managed::score_detect_sources,
            score_bridge::managed::score_add_detected,
            score_bridge::managed::score_remove_source,
            score_bridge::managed::score_snapshot,
            score_bridge::managed::score_patterns,
            score_bridge::managed::score_cancel_patterns,
            score_bridge::managed::score_scan,
            score_bridge::managed::score_update,
            score_bridge::managed::score_import_file,
            score_bridge::managed::score_scan_control,
            score_bridge::managed::score_progress,
            score_bridge::managed::score_calculator,
            score_bridge::managed::score_calculator_control,
            score_bridge::managed::score_prioritize,
            score_bridge::managed::score_artwork,
            score_bridge::managed::music_collections,
            score_bridge::managed::copies::collection_manager,
            score_bridge::managed::music_members,
            score_bridge::managed::beatmap_search,
            score_bridge::managed::atlas::beatmap_details,
            score_bridge::managed::atlas::beatmap_card_details,
            score_bridge::managed::music_songs,
            score_bridge::managed::music_track,
            score_bridge::managed::music_refresh,
            score_bridge::managed::music_refresh_collections,
            score_bridge::managed::score_track,
            score_bridge::managed::score_replays,
            score_bridge::managed::score_link,
            score_bridge::managed::score_online_replay,
            score_bridge::managed::score_export_replay
        ])
        .run(tauri::generate_context!())
}
