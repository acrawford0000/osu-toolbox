//! Desktop entry point for Replay Manager.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .on_window_event(|window, event| {
            score_bridge::managed::viewer::on_window_event(window, event);
            score_bridge::managed::preview::on_window_event(window, event);
        })
        .invoke_handler(score_bridge::managed::preview::restrict_preview_commands(
            api_bridge::with_connection![
                score_bridge::managed::preview::open_preview_window,
                score_bridge::managed::preview::close_preview_window,
                score_bridge::managed::copies::collection_manager,
                score_bridge::managed::viewer::viewer_open,
                score_bridge::managed::recordings::replay_manager_inventory,
                score_bridge::managed::recordings::replay_manager_cancel,
                score_bridge::managed::recordings::replay_manager_favorite,
                score_bridge::managed::recordings::replay_manager_lists,
                score_bridge::managed::recordings::replay_manager_open,
                score_bridge::managed::viewer::viewer_search,
                score_bridge::managed::viewer_player_flag,
                score_bridge::managed::viewer::viewer_beatmap,
                score_bridge::managed::atlas::beatmap_cover,
                score_bridge::managed::atlas::beatmap_refresh,
                score_bridge::managed::atlas::beatmap_progress,
                score_bridge::managed::atlas::beatmap_cancel,
                score_bridge::managed::beatmap_search,
                score_bridge::managed::atlas::beatmap_details,
                score_bridge::managed::atlas::beatmap_card_details,
                score_bridge::managed::viewer::viewer_drop_active,
                score_bridge::managed::viewer::viewer_discard,
                score_bridge::managed::viewer::viewer_skin_drop,
                score_bridge::managed::skins::viewer_installed_skins,
                score_bridge::managed::skins::viewer_installed_skin,
                score_bridge::managed::viewer::viewer_cancel,
                api_bridge::viewer_ranked_status,
                score_bridge::managed::viewer::viewer_performance,
                score_bridge::managed::viewer::viewer_score_curve,
                score_bridge::managed::viewer::viewer_health_curve,
                score_bridge::managed::viewer::viewer_online,
                score_bridge::managed::viewer::viewer_locate,
                score_bridge::managed::viewer::viewer_attempts,
                score_bridge::managed::viewer::viewer_media,
                score_bridge::managed::viewer::viewer_same_audio,
                score_bridge::managed::viewer::viewer_waveform,
                score_bridge::managed::viewer::viewer_drop,
                score_bridge::managed::skins::viewer_skin,
                score_bridge::managed::skins::viewer_skin_sound,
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
