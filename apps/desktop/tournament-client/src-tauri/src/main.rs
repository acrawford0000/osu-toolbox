//! Desktop entry point for Tournament Client.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .on_window_event(|window, event| {
            score_bridge::managed::preview::on_window_event(window, event);
            score_bridge::managed::obs::on_window_event(window, event);
        })
        .invoke_handler(score_bridge::managed::preview::restrict_preview_commands(
            api_bridge::with_connection![
                score_bridge::managed::pool::tournament_details,
                score_bridge::managed::pool::tournament_check,
                score_bridge::managed::pool::tournament_export,
                score_bridge::managed::pool::host::tournament_stable_download,
                score_bridge::managed::pool::host::tournament_stable_launch,
                score_bridge::managed::atlas::beatmap_refresh,
                api_bridge::observer::open_lazer_room,
                api_bridge::observer::stable_match,
                api_bridge::observer::tournament_players,
                api_bridge::referee::lazer_referee_connect,
                api_bridge::referee::lazer_referee_poll,
                api_bridge::referee::lazer_referee_control,
                api_bridge::referee::lazer_referee_disconnect,
                score_bridge::managed::viewer::viewer_beatmap,
                score_bridge::managed::viewer::viewer_locate,
                score_bridge::managed::skins::viewer_installed_skins,
                score_bridge::managed::skins::viewer_installed_skin,
                score_bridge::managed::preview::open_preview_window,
                score_bridge::managed::preview::close_preview_window,
                score_bridge::managed::obs::obs_start,
                score_bridge::managed::obs::obs_frame,
                score_bridge::managed::obs::obs_clear,
                score_bridge::managed::obs::obs_stop,
                score_bridge::managed::spectator::spectator_cursor,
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
