//! Toolbox-only companion commands. All paths come from native pickers.
pub(super) mod catalog;
pub(super) mod library;
use pp_companion::{Program, Session};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex};
use tauri::{Manager, Window};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
type Reply<T> = Result<T, &'static str>;
const BUSY: &str = "Another companion operation is in progress. Try again.";
const FAILED: &str = "The companion operation could not complete.";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    tosu: pp_companion::Report,
    jkps: pp_companion::Report,
    dashboard: pp_companion::Dashboard,
    themes: Vec<pp_companion::Theme>,
    active_theme: Option<usize>,
    windows: bool,
}
fn main_only(window: &Window) -> Reply<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Open PP Counter in Toolbox.")
    }
}
#[tauri::command]
pub(super) async fn pp_status(window: Window) -> Reply<Snapshot> {
    main_only(&window)?;
    let dashboard = pp_companion::dashboard().await;
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<Mutex<Session>>();
        let mut session = state.try_lock().map_err(|_| BUSY)?;
        let (tosu, jkps, active_theme) = session.status()?;
        Ok(Snapshot {
            tosu,
            jkps,
            active_theme,
            themes: session.themes(),
            dashboard,
            windows: cfg!(windows),
        })
    })
    .await
    .map_err(|_| FAILED)?
}
#[tauri::command]
pub(super) async fn pp_latest(window: Window) -> Reply<String> {
    main_only(&window)?;
    pp_companion::latest().await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Link {
    Dashboard,
    Releases,
    TosuGallery,
    StreamGallery,
    Jkps,
    Themes,
}
#[tauri::command]
pub(super) async fn pp_open(window: Window, link: Link) -> Reply<()> {
    main_only(&window)?;
    let address = match link {
        Link::Dashboard if pp_companion::dashboard().await.ready => pp_companion::DASHBOARD,
        Link::Dashboard => return Err("The local tosu dashboard is unavailable. Refresh status."),
        Link::Releases => "https://github.com/tosuapp/tosu/releases/latest",
        Link::TosuGallery => "https://github.com/tosuapp/counters/tree/master/counters",
        Link::StreamGallery => {
            "https://github.com/Piotrekol/StreamCompanion-overlays/tree/master/overlays"
        }
        Link::Jkps => "https://github.com/Tonetfal/JKPS/releases/latest",
        Link::Themes => "https://github.com/Tonetfal/JKPS/blob/main/Wiki/Themes.md",
    };
    tauri::async_runtime::spawn_blocking(move || opener::open_browser(address))
        .await
        .map_err(|_| FAILED)?
        .map_err(|_| "Could not open your browser.")
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum Action {
    Locate { program: Program },
    Launch { program: Program, theme: usize },
    Theme,
    Preset { id: String },
    CloseJkps,
    Publish { id: String },
}
fn confirm(window: &Window, message: String) -> bool {
    window
        .dialog()
        .message(message)
        .title("PP Counter")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::YesNo)
        .parent(window)
        .blocking_show()
}
fn local(file: tauri_plugin_dialog::FilePath) -> Reply<PathBuf> {
    let path = file.into_path().map_err(|_| "Choose a local file.")?;
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
    {
        return Err("Choose a local drive.");
    }
    Ok(path)
}
#[tauri::command]
pub(super) async fn pp_companion_action(window: Window, action: Action) -> Reply<Option<usize>> {
    main_only(&window)?;
    if matches!(
        action,
        Action::Launch {
            program: Program::Tosu,
            ..
        }
    ) {
        let dashboard = pp_companion::dashboard().await;
        if dashboard.ready || dashboard.conflict {
            return Err("Port 24050 is already in use. Refresh status.");
        }
    }
    tauri::async_runtime::spawn_blocking(move || perform(window, action))
        .await
        .map_err(|_| FAILED)?
}
fn perform(window: Window, action: Action) -> Reply<Option<usize>> {
    let state = window.state::<Mutex<Session>>();
    let mut session = state.try_lock().map_err(|_| BUSY)?;
    let picker = || window.dialog().file().set_parent(&window);
    match action {
        Action::Locate { program } => {
            let title = match program {
                Program::Tosu => "Select tosu",
                Program::Jkps => "Select JKPS.exe",
            };
            let Some(file) = picker().set_title(title).blocking_pick_file() else {
                return Ok(None);
            };
            session.locate(program, local(file)?)?;
        }
        Action::Preset { id } => {
            if session.themes().len() >= 16 {
                return Err("Local theme limit reached. Restart Toolbox to choose more themes.");
            }
            let recipe = window
                .state::<catalog::Catalog>()
                .find(&id)
                .filter(|r| r.theme())
                .ok_or(FAILED)?;
            let Some(folder) = picker()
                .set_title("Choose a parent folder for the new JKPS color preset")
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let chosen = pp_companion::community::Destination::new(local(folder)?)?;
            let root = chosen.path()?;
            if !confirm(
                &window,
                format!(
                    "Save a new JKPS color preset in {}? Existing folders will stay unchanged.",
                    root.join(format!("Toolbox-{id}")).display()
                ),
            ) {
                return Ok(None);
            }
            score_bridge::managed::check_companion_folder(&window, chosen.path()?)?;
            return session
                .select_theme(recipe.save_theme(chosen.path()?)?)
                .map(Some)
                .map_err(|_| "Preset saved. Choose Add local theme to select the saved JKPS.cfg.");
        }
        Action::Theme => {
            let Some(file) = picker()
                .set_title("Choose a trusted theme’s JKPS.cfg")
                .add_filter("JKPS configuration", &["cfg"])
                .blocking_pick_file()
            else {
                return Ok(None);
            };
            return session.select_theme(local(file)?).map(Some);
        }
        Action::Launch { program, theme } => {
            let started = session.launch(program, theme, |path, folder| {
                let note = match program {
                    Program::Tosu => "tosu reads game data and may update itself and open the dashboard at startup.",
                    Program::Jkps => "JKPS monitors key presses and can replace JKPS.cfg, statistics, logs and temporary files in this folder.",
                };
                let accepted = confirm(
                    &window,
                    format!(
                        "Launch this trusted companion?\n\n{}\n\nWorking folder: {}\n\n{note}",
                        path.display(),
                        folder.display()
                    ),
                );
                if accepted {
                    score_bridge::managed::check_companion_folder(&window, folder)?;
                    score_bridge::managed::check_companion_folder(&window, path.parent().ok_or(FAILED)?)?;
                }
                Ok(accepted)
            })?;
            if !started {
                return Ok(None);
            }
        }
        Action::CloseJkps => session.close_jkps()?,
        Action::Publish { id } => {
            let recipe = window.state::<catalog::Catalog>().find(&id);
            if pp_companion::catalog::size(&id, recipe.as_ref()).is_none() {
                return Err("Unknown overlay.");
            }
            let Some(folder) = picker()
                .set_title("Choose tosu’s static folder")
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let root = local(folder)?;
            if !confirm(
                &window,
                format!(
                    "Create a new Toolbox overlay for {id} inside this static folder?\n\n{}\n\nThis adds HTML, JavaScript and metadata. Existing files will be left alone.",
                    root.display()
                ),
            ) {
                return Ok(None);
            }
            score_bridge::managed::check_companion_folder(&window, &root)?;
            pp_companion::publish_recipe(&root, &id, recipe.as_ref())?;
        }
    }
    Ok(Some(0))
}
