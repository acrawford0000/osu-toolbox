//! Native Toolbox window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod account;
#[forbid(unsafe_code)]
mod account_ui;
#[path = "../../../packages/ui/native/artwork.rs"]
mod artwork;
#[forbid(unsafe_code)]
#[path = "../../../modules/replay-viewer/native/bookmarks.rs"]
mod bookmarks;
mod play_filters;
use replay_audio as audio;
#[forbid(unsafe_code)]
#[path = "../../../modules/chart/native/mod.rs"]
mod chart;
#[forbid(unsafe_code)]
mod destination;
#[forbid(unsafe_code)]
mod editor;
#[forbid(unsafe_code)]
#[path = "../../../modules/lyric-storyboard/native/export.rs"]
mod export;
#[forbid(unsafe_code)]
#[path = "../../../modules/lyric-storyboard/native/mod.rs"]
mod lyrics;
use bindings::ChartState;
#[forbid(unsafe_code)]
#[path = "../../../modules/beatmap-auditor/native/mod.rs"]
mod beatmap_auditor;
use bindings::BeatmapAuditorState;
#[path = "../../../modules/mapset-verifier/native/mod.rs"]
mod mapset_verifier;
use bindings::MapsetVerifierState;
#[forbid(unsafe_code)]
#[path = "../../../modules/tournament-client/native/mod.rs"]
mod tournament_client;
use bindings::TournamentClientState;
#[path = "../../../modules/medal-browser/native/mod.rs"]
mod medal_browser;
use bindings::MedalBrowserState;
#[path = "../../../modules/score-explorer/native/mod.rs"]
mod score_explorer;
use bindings::{ScoreExplorerRow, ScoreExplorerState};
#[path = "../../../modules/collection-manager/native/mod.rs"]
mod collection_manager;
use bindings::CollectionManagerState;
#[forbid(unsafe_code)]
#[path = "../../../modules/beatmap-explorer/native/mod.rs"]
mod beatmap_explorer;
use bindings::BeatmapExplorerState;
#[path = "../../../modules/score-downloader/native/mod.rs"]
mod score_downloader;
use bindings::ScoreDownloaderState;
#[path = "../../../modules/replay-manager/native/mod.rs"]
mod replay_manager;
use bindings::ReplayManagerState;
#[forbid(unsafe_code)]
#[path = "../../../modules/skin-studio/native/mod.rs"]
mod skin_studio;
use bindings::SkinStudioState;
#[path = "../../../modules/playstyle-analyzer/native/mod.rs"]
mod playstyle_analyzer;
use bindings::PlaystyleAnalyzerState;
use slint::ComponentHandle;
// Slint generates unwrap calls for its internal component tree.
#[allow(missing_docs, clippy::all, clippy::unwrap_used)]
mod bindings {
    slint::include_modules!();
}
use bindings::{Draft, Player, RosterState, Toolbox};
#[forbid(unsafe_code)]
#[path = "../../../modules/replay-viewer/native/options.rs"]
mod options;
#[forbid(unsafe_code)]
mod preferences;
#[forbid(unsafe_code)]
mod previews;
#[forbid(unsafe_code)]
#[path = "../../../modules/replay-viewer/native/roster.rs"]
mod roster;
#[forbid(unsafe_code)]
#[path = "../../../modules/replay-viewer/native/studio.rs"]
mod studio;
use toolbox_slint::{probe, replay_native};
#[forbid(unsafe_code)]
mod smoke;
#[forbid(unsafe_code)]
#[path = "../../../modules/replay-viewer/native/timeline.rs"]
mod timeline;
#[forbid(unsafe_code)]
mod trace;
#[forbid(unsafe_code)]
mod viewer;
use bindings::TimelineState;
#[forbid(unsafe_code)]
mod metrics;
mod music;
#[forbid(unsafe_code)]
mod navigation;
mod workflows;

static HOME: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn data_root() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    if HOME.get().is_none() {
        thread_local! { static SCRATCH: tempfile::TempDir = tempfile::tempdir().expect("test data root"); }
        return SCRATCH.with(|d| osu_media::selected_directory(d.path()).ok());
    }
    HOME.get().cloned()
}

fn storage_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    #[cfg(windows)]
    let base = absolute("LOCALAPPDATA").or_else(|| absolute("XDG_DATA_HOME"));
    #[cfg(target_os = "macos")]
    let base = absolute("HOME").map(|home| home.join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = absolute("XDG_DATA_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share")));
    Ok(base
        .ok_or("Local data folder unavailable")?
        .join("dev.acrawford.osu-toolbox.slint"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args
        .first()
        .is_some_and(|a| a == "--raster-probe" || a == "--gpu-probe")
    {
        return probe::run(args[0] == "--gpu-probe", &args[1..]);
    }
    use slint::wgpu_30::wgpu::Backends;
    let isolated = args.iter().any(|s| {
        matches!(
            s.to_str(),
            Some("--viewer-trace" | "--capture" | "--smoke" | "--workflows" | "--restore-check")
        )
    });
    let preferred = if isolated {
        0
    } else {
        options::startup_renderer(&storage_path()?)
    };
    let explicit = match (
        args.iter().any(|s| s == "--dx12"),
        args.iter().any(|s| s == "--vulkan"),
    ) {
        (true, true) => return Err("Select one GPU backend".into()),
        (true, false) => Some(Backends::DX12),
        (false, true) => Some(Backends::VULKAN),
        _ => None,
    };
    let config = if args.iter().any(|s| s == "--software") {
        None
    } else if let Some(api) = explicit {
        Some(viewer::device(Some(api))?)
    } else if preferred == 3 {
        None
    } else {
        let device = if cfg!(windows) {
            let (first, second) = if preferred == 2 {
                (Backends::DX12, Backends::VULKAN)
            } else {
                (Backends::VULKAN, Backends::DX12)
            };
            viewer::device(Some(first)).or_else(|error| {
                eprintln!("Preferred GPU initialization failed ({error}). Trying {second:?}.");
                viewer::device(Some(second))
            })
        } else {
            viewer::device(None)
        };
        match device {
            Ok(config) => Some(config),
            Err(error) if isolated => return Err(error),
            Err(error) => {
                eprintln!("GPU initialization failed ({error}). Using software rendering.");
                None
            }
        }
    };
    #[cfg(target_os = "windows")]
    {
        // Let Slint and Winit release their thread-local platform and surfaces
        // before the final device and Vulkan instance leave scope.
        let presentation = config.clone();
        let result = std::thread::Builder::new()
            .name("toolbox-ui".into())
            .stack_size(8 << 20)
            .spawn(move || desktop(args, presentation).map_err(|e| e.to_string()))?
            .join()
            .map_err(|_| "Native UI failed")?;
        drop(config);
        result.map_err(Into::into)
    }
    #[cfg(not(target_os = "windows"))]
    desktop(args, config)
}

fn desktop(
    args: Vec<std::ffi::OsString>,
    config: Option<slint::wgpu_30::WGPUConfiguration>,
) -> Result<(), Box<dyn std::error::Error>> {
    let experiment = args.iter().position(|a| a == "--viewer-trace");
    let restore_check = args.iter().any(|a| a == "--restore-check");
    let testing = restore_check
        || experiment.is_some()
        || args
            .iter()
            .any(|a| a == "--smoke" || a == "--capture" || a == "--workflows");
    let sandbox = testing.then(tempfile::tempdir).transpose()?;
    let root = if let Some(dir) = &sandbox {
        dir.path().to_owned()
    } else {
        storage_path()?
    };
    std::fs::create_dir_all(&root)?;
    if !osu_media::pinned_directory(&root) {
        return Err("The native data directory must not be redirected.".into());
    }
    HOME.set(osu_media::selected_directory(&root)?)
        .map_err(|_| "Data home already assigned")?;
    let mut gpu = None;
    let mut renderer = String::from("Software");
    let selector = slint::BackendSelector::new();
    #[cfg(target_os = "windows")]
    let selector = {
        use slint::winit_030::{
            SlintEvent,
            winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows},
        };
        let mut builder = EventLoop::<SlintEvent>::with_user_event();
        builder.with_any_thread(true);
        selector.with_winit_event_loop_builder(builder)
    };
    if let Some(config) = config {
        if let slint::wgpu_30::WGPUConfiguration::Manual {
            adapter, device, ..
        } = &config
        {
            renderer = format!("wgpu · {:?}", adapter.get_info().backend);
            gpu = Some(device.clone());
        }
        selector.require_wgpu_30(config).select()?;
    } else {
        selector
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?;
    }
    if restore_check {
        use std::io::Read;
        let snapshot: [Vec<u8>; 3] =
            serde_json::from_reader(std::io::stdin().lock().take(1024 * 1024))?;
        for (name, bytes) in PREFERENCE_FILES.into_iter().zip(snapshot) {
            let mut file = std::fs::File::create_new(root.join(name))?;
            std::io::Write::write_all(&mut file, &bytes)?;
        }
        let restored = Toolbox::new()?;
        let general = preferences::connect(&restored)?;
        let playback = options::connect(&restored);
        let overlay = metrics::connect(&restored);
        let state = restored.global::<bindings::ViewerOptions>();
        if restored.global::<bindings::ThemeState>().get_choice() != 2
            || restored.global::<bindings::MetricsState>().get_corner() != 2
            || (restored.global::<bindings::MusicState>().get_volume() - 0.37).abs() > 0.001
            || !state.get_muted()
            || !state.get_unlimited()
            || state.get_flying_notes()
            || (state.get_cursor_size() - 1.5).abs() > 0.001
            || state.get_quality() != 1.0
        {
            return Err("Saved preferences not restored in new process".into());
        }
        drop(overlay);
        drop(playback);
        general.finish(&restored)?;
        return Ok(());
    }
    let ui = Toolbox::new()?;
    ui.global::<bindings::ViewerOptions>()
        .set_windows(cfg!(windows));
    ui.global::<bindings::MetricsState>()
        .set_render_api(renderer.into());
    ui.global::<bindings::Catalog>()
        .on_match_words(|text, query| query.split_whitespace().all(|word| text.contains(word)));
    for route in [
        "playstyle-analyzer",
        "collection-manager",
        "beatmap-explorer",
        "score-downloader",
        "replay-manager",
        "skin-studio",
        "medal-browser",
        "score-explorer",
        "mapset-verifier",
        "tournament-client",
        "chart",
        "beatmap-auditor",
        "lyric-storyboard",
        "replay-viewer",
    ] {
        if args
            .iter()
            .any(|a| a.to_str() == Some(&format!("--{route}")))
        {
            ui.set_standalone(true);
            ui.set_route(route.into());
            break;
        }
    }
    if args.iter().any(|a| a == "--capture") {
        let sz = args.iter().find_map(|s| {
            let (w, h) = s.to_str()?.strip_prefix("--size=")?.split_once('x')?;
            let w = w.parse::<u32>().ok()?;
            let h = h.parse::<u32>().ok()?;
            ((480..=3840).contains(&w) && (420..=2160).contains(&h))
                .then_some(slint::LogicalSize::new(w as f32, h as f32))
        });
        if let Some(sz) = sz {
            ui.window().set_size(sz);
        }
    }
    let options = preferences::connect(&ui)?;
    let _account_timer = account_ui::connect(&ui);
    let _art = previews::connect(&ui);
    chart::connect(&ui);
    let auditor = beatmap_auditor::connect(&ui);
    mapset_verifier::connect(&ui);
    tournament_client::connect(&ui);
    medal_browser::connect(&ui);
    score_explorer::connect(&ui);
    score_explorer::connect_nearby(&ui);
    collection_manager::connect(&ui);
    beatmap_explorer::connect(&ui);
    score_downloader::connect(&ui);
    replay_manager::connect(&ui);
    skin_studio::connect(&ui);
    playstyle_analyzer::connect(&ui);
    let trace = trace::Trace::new(experiment.is_some());
    studio::connect(&ui);
    roster::connect(&ui);
    let viewer_preferences = options::connect(&ui);
    let metrics_preferences = metrics::connect(&ui);
    music::connect(&ui);
    let _viewer = viewer::connect(&ui, trace.clone())?;
    let _playback = editor::connect(&ui);
    navigation::connect(&ui);
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            let state = ui.global::<CollectionManagerState>();
            let studio=ui.global::<SkinStudioState>();
            if state.get_busy() || studio.get_busy() || ui.global::<Draft>().get_busy() {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            let confirm_loss=|title:&str,detail:&str| rfd::MessageDialog::new().set_title(title).set_description(detail).set_buttons(rfd::MessageButtons::OkCancel).show()==rfd::MessageDialogResult::Ok;
            if (studio.get_unsaved() || studio.get_modified()) && !confirm_loss("Discard unsaved skin edits?", "One or more working copies have pending edits. Closing now will discard those changes.") {return slint::CloseRequestResponse::KeepWindowShown;}
            if !ui.global::<TournamentClientState>().get_failure().is_empty() && !confirm_loss("Close without saving the match?", "Tournament Client could not save its latest changes. Cancel to retry.") {return slint::CloseRequestResponse::KeepWindowShown;}
            if ui.global::<Draft>().get_dirty()
                && rfd::MessageDialog::new()
                    .set_title("Discard storyboard edits?")
                    .set_description("Your unsaved project changes will be lost.")
                    .set_buttons(rfd::MessageButtons::OkCancel)
                    .show()
                    != rfd::MessageDialogResult::Ok
            {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            if state.get_dirty()
                && rfd::MessageDialog::new()
                    .set_title("Discard collection changes?")
                    .set_description("Unsaved collection changes will be lost.")
                    .set_buttons(rfd::MessageButtons::OkCancel)
                    .show()
                    != rfd::MessageDialogResult::Ok
            {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
        }
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });
    let initial = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(ui) = initial.upgrade() {
            ui.invoke_focus_page();
        }
    });
    let result = if let Some(i) = experiment {
        trace.run(&ui, &args[i + 1..])
    } else if args.iter().any(|a| a == "--workflows") {
        workflows::run(&ui)
    } else if args.iter().any(|a| a == "--capture") {
        smoke::catalog(&ui)
    } else if args.iter().any(|a| a == "--smoke") {
        smoke::run(&ui)
    } else {
        ui.run().map_err(Into::into)
    };
    _viewer.stop();
    viewer::stop_stream();
    if testing {
        eprintln!("Stopped event loop");
    }
    if let Some(device) = &gpu {
        device.poll(slint::wgpu_30::wgpu::PollType::wait_indefinitely())?;
    }
    ui.global::<Player>().set_frame(slint::Image::default());
    drop(_viewer);
    drop(viewer_preferences);
    drop(metrics_preferences);
    let check_preferences = args.iter().any(|s| s == "--workflows")
        && result.is_ok()
        && (!ui.get_standalone() || ui.get_route() == "replay-viewer");
    if check_preferences {
        ui.global::<bindings::ThemeState>().set_choice(2);
        ui.global::<bindings::MusicState>().set_volume(0.37);
    }
    let saved = options.finish(&ui);
    drop(ui);
    if testing {
        eprintln!("Dropped main window");
    }
    if let Some(handle) = auditor {
        handle.join().map_err(|_| "Audit worker failed")?;
    }
    if let Some(device) = &gpu {
        device.poll(slint::wgpu_30::wgpu::PollType::wait_indefinitely())?;
    }
    if testing {
        eprintln!("Drained rendering queue");
    }
    result?;
    saved?;
    if check_preferences {
        // Transfer only the three files into a separate process with its own
        // fresh data directory. Never accept a caller-supplied writable path.
        use std::process::{Command, Stdio};
        let snapshot = PREFERENCE_FILES
            .iter()
            .map(|name| std::fs::read(root.join(name)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--software", "--restore-check"])
            .stdin(Stdio::piped())
            .spawn()?;
        let pipe = child.stdin.take().ok_or("Missing preferences input")?;
        let sent = serde_json::to_writer(pipe, &snapshot);
        let status = child.wait()?;
        sent?;
        if !status.success() {
            return Err("Preference restart check failed".into());
        }
        eprintln!(
            "Restored theme, volume, performance overlay and viewer preferences in a fresh process"
        );
    }
    Ok(())
}

const PREFERENCE_FILES: [&str; 3] = [
    "preferences-v1.json",
    "viewer-options-v1.json",
    "overlay-options-v1.json",
];
