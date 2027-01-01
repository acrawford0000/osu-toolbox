//! Desktop entry point for the Toolbox shell.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod counter;
mod output;
mod signature;

fn main() -> tauri::Result<()> {
    let context = tauri::generate_context!();
    // The benchmark must never mount the launcher, even if debugging fails
    // to attach. Only allow this fixed local preview, never an external URL.
    #[cfg(windows)]
    let context = {
        let mut context = context;
        if std::env::var_os("OSU_TOOLBOX_GRID_BENCHMARK_V1").as_deref() == Some("1".as_ref())
            && let Some(window) = context.config_mut().app.windows.first_mut()
        {
            window.url = tauri::WebviewUrl::App(
                "index.html#preview-2-00000000-0000-4000-8000-000000000000".into(),
            );
        }
        context
    };
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .manage(score_bridge::managed::verifier::Session::default())
        .manage(chart_bridge::Session::default())
        .manage(std::sync::Mutex::new(pp_companion::Session::default()))
        .manage(counter::library::Library::default())
        .manage(counter::catalog::Catalog::default())
        .manage(output::Output::default())
        .on_window_event(|window, event| {
            output::cleanup(window, event);
            score_bridge::managed::copies::guard_close(window, event);
            score_bridge::managed::viewer::on_window_event(window, event);
            score_bridge::managed::preview::on_window_event(window, event);
            score_bridge::managed::obs::on_window_event(window, event);
        })
        .invoke_handler(output::restrict_counter_and_preview_commands(
            api_bridge::with_connection![
                counter::catalog::counter_catalog,
                counter::library::pp_library,
                counter::library::pp_preview,
                counter::pp_status,
                counter::pp_latest,
                counter::pp_open,
                counter::pp_companion_action,
                output::pp_window,
                signature::open_stats_signature,
                score_bridge::managed::pool::tournament_details,
                score_bridge::managed::pool::tournament_check,
                score_bridge::managed::pool::tournament_export,
                score_bridge::managed::pool::host::tournament_stable_download,
                score_bridge::managed::pool::host::tournament_stable_launch,
                api_bridge::observer::open_lazer_room,
                api_bridge::observer::stable_match,
                api_bridge::observer::tournament_players,
                api_bridge::referee::lazer_referee_connect,
                api_bridge::referee::lazer_referee_poll,
                api_bridge::referee::lazer_referee_control,
                api_bridge::referee::lazer_referee_disconnect,
                api_bridge::medals::medal_catalog,
                api_bridge::medals::pictures::medal_picture,
                api_bridge::medals::open_medal_reference,
                api_bridge::medal_progress::medal_progress,
                score_bridge::managed::preview::open_preview_window,
                score_bridge::managed::preview::close_preview_window,
                score_bridge::managed::obs::obs_start,
                score_bridge::managed::obs::obs_frame,
                score_bridge::managed::obs::obs_clear,
                score_bridge::managed::obs::obs_stop,
                score_bridge::managed::spectator::spectator_cursor,
                score_bridge::managed::preview::studio_sample_color,
                score_bridge::managed::viewer::viewer_open,
                score_bridge::managed::recordings::replay_manager_inventory,
                score_bridge::managed::recordings::replay_manager_cancel,
                score_bridge::managed::recordings::replay_manager_favorite,
                score_bridge::managed::recordings::replay_manager_lists,
                score_bridge::managed::recordings::replay_manager_open,
                score_bridge::managed::viewer::viewer_search,
                score_bridge::managed::viewer_player_flag,
                score_bridge::managed::beatmap_mirrors,
                score_bridge::managed::test_beatmap_mirror,
                score_bridge::managed::viewer::viewer_beatmap,
                score_bridge::managed::viewer::viewer_drop_active,
                score_bridge::managed::viewer::viewer_discard,
                score_bridge::managed::viewer::viewer_skin_drop,
                score_bridge::managed::skins::viewer_installed_skins,
                score_bridge::managed::skins::viewer_installed_skin,
                score_bridge::managed::viewer::viewer_cancel,
                api_bridge::viewer_ranked_status,
                score_bridge::managed::viewer::viewer_performance,
                score_bridge::managed::viewer::viewer_difficulty,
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
                score_bridge::managed::skins::studio_import,
                score_bridge::managed::skins::studio_catalog,
                score_bridge::managed::skins::studio_members,
                score_bridge::managed::skins::studio_assets,
                score_bridge::managed::skins::studio_open_image,
                score_bridge::managed::skins::studio_export,
                score_bridge::managed::skins::studio_drop,
                score_bridge::managed::score_storage,
                score_bridge::managed::score_adopt,
                score_bridge::managed::verifier::verifier_search,
                score_bridge::managed::verifier::verifier_artwork,
                score_bridge::managed::verifier::verifier_run,
                score_bridge::managed::verifier::verifier_cancel,
                score_bridge::managed::verifier::verifier_jump,
                score_bridge::managed::verifier::verifier_criterion,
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
                score_bridge::managed::recommendations::pp_player,
                score_bridge::managed::recommendations::pp_pool,
                score_bridge::managed::recommendations::pp_cancel,
                score_bridge::managed::recommendations::pp_open_beatmap,
                score_bridge::managed::atlas::beatmap_atlas,
                score_bridge::managed::atlas::beatmap_matches,
                score_bridge::managed::atlas::beatmap_rows,
                score_bridge::managed::atlas::beatmap_set,
                score_bridge::managed::atlas::beatmap_cover,
                score_bridge::managed::atlas::beatmap_details,
                score_bridge::managed::atlas::beatmap_card_details,
                score_bridge::managed::atlas::beatmap_analyze,
                score_bridge::managed::atlas::beatmap_refresh,
                score_bridge::managed::atlas::beatmap_progress,
                score_bridge::managed::atlas::beatmap_cancel,
                score_bridge::managed::downloader::downloader_authorize,
                score_bridge::managed::downloader::downloader_import,
                score_bridge::managed::downloader::downloader_scores,
                score_bridge::managed::downloader::downloader_leaderboard,
                score_bridge::managed::downloader::downloader_folder,
                score_bridge::managed::downloader::downloader_save,
                score_bridge::managed::downloader::downloader_map,
                score_bridge::managed::beatmap_sync::sync_state,
                score_bridge::managed::beatmap_sync::sync_compare,
                score_bridge::managed::beatmap_sync::sync_check,
                score_bridge::managed::beatmap_sync::sync_page,
                score_bridge::managed::beatmap_sync::sync_progress,
                score_bridge::managed::beatmap_sync::sync_cancel,
                score_bridge::managed::auditor::auditor_state,
                score_bridge::managed::auditor::auditor_check,
                score_bridge::managed::auditor::auditor_page,
                score_bridge::managed::auditor::auditor_cancel,
                score_bridge::managed::auditor::auditor_progress,
                score_bridge::managed::mapping::mapping_tools,
                score_bridge::managed::mapping::mapping_cancel,
                score_bridge::managed::storyboard::storyboard_save,
                score_bridge::managed::score_sources,
                score_bridge::managed::playstyle::playstyle_pair,
                score_bridge::managed::playstyle::playstyle_cancel,
                score_bridge::managed::playstyle::playstyle_area,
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
                score_bridge::managed::music_revision,
                score_bridge::managed::music_members,
                score_bridge::managed::beatmap_search,
                score_bridge::managed::copies::collection_manager,
                score_bridge::managed::music_songs,
                score_bridge::managed::music_track,
                score_bridge::managed::music_refresh,
                score_bridge::managed::music_refresh_collections,
                score_bridge::managed::score_track,
                score_bridge::managed::score_replays,
                score_bridge::managed::score_link,
                score_bridge::managed::score_online_replay,
                score_bridge::managed::score_export_replay
            ],
        ))
        .run(context)
}
