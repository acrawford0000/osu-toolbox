//! Desktop entry point for Chart.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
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
        ])
        .run(tauri::generate_context!())
}
