//! Desktop entry point for the Toolbox shell.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            score_bridge::commands::choose_scores,
            score_bridge::commands::cancel_scores
        ])
        .run(tauri::generate_context!())
}
