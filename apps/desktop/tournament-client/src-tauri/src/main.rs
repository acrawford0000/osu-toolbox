//! Desktop entry point for Tournament Client.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .on_window_event(score_bridge::managed::preview::on_window_event)
        .invoke_handler(score_bridge::managed::preview::restrict_preview_commands(
            api_bridge::with_connection![
                score_bridge::managed::preview::open_preview_window,
                score_bridge::managed::preview::close_preview_window,
                score_bridge::managed::music_collections,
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
            ],
        ))
        .run(tauri::generate_context!())
}
