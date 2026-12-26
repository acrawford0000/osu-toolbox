//! Desktop entry point for Lyric Storyboard.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .invoke_handler(api_bridge::with_connection![
            score_bridge::managed::storyboard::storyboard_save,
            score_bridge::managed::score_sources,
            score_bridge::managed::score_add_source,
            score_bridge::managed::score_detect_sources,
            score_bridge::managed::score_add_detected,
            score_bridge::managed::score_remove_source,
        ])
        .run(tauri::generate_context!())
}
