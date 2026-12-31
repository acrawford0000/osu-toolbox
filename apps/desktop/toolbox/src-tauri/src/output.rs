//! One first-party PP surface, with no access to the main Toolbox command set.
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{
    Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent,
    ipc::Invoke,
    menu::{CheckMenuItem, Menu, MenuItem},
    webview::NewWindowResponse,
};
use tokio::sync::Mutex;
const PREFIX: &str = "pp-output-";
const ERROR: &str = "Overlay window unavailable. Reset its position or reopen it.";
type Reply<T> = Result<T, &'static str>;

#[derive(Default)]
pub(super) struct Output(Mutex<()>);

pub(super) fn restrict_counter_and_preview_commands<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    let handler = score_bridge::managed::preview::restrict_preview_commands(handler);
    move |invoke| {
        if invoke.message.webview_ref().label().starts_with(PREFIX)
            && !matches!(invoke.message.command(), "pp_gesture" | "pp_ready")
        {
            invoke.resolver.reject("Display only.");
            true
        } else {
            handler(invoke)
        }
    }
}
pub(super) fn cleanup(window: &Window, event: &WindowEvent) {
    if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
        for (key, w) in window.webview_windows() {
            if key.starts_with(PREFIX) {
                let _ = w.destroy();
            }
        }
    }
}

#[derive(Serialize)]
pub(super) struct Status {
    id: String,
    pinned: bool,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum Action {
    Status,
    Show { id: String },
    Pin { value: bool },
    Close,
    Move,
    Reset,
    Step { x: i32, y: i32 },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Gesture {
    Drag,
    Menu,
    Close,
    Reset,
    Left,
    Right,
    Up,
    Down,
}

fn step(child: &WebviewWindow, x: i32, y: i32) -> Reply<()> {
    let mut pos = child.outer_position().map_err(|_| ERROR)?;
    pos.x = pos.x.saturating_add(x.clamp(-1, 1) * 10);
    pos.y = pos.y.saturating_add(y.clamp(-1, 1) * 10);
    child.set_position(pos).map_err(|_| ERROR)
}

fn menu(child: &WebviewWindow) -> tauri::Result<()> {
    let check = CheckMenuItem::with_id(
        child,
        "pp-top",
        "Always on top",
        true,
        child.is_always_on_top()?,
        None::<&str>,
    )?;
    let reset = MenuItem::with_id(child, "pp-reset", "Reset position", true, None::<&str>)?;
    let close = MenuItem::with_id(child, "pp-close", "Close overlay", true, None::<&str>)?;
    let popup = Menu::with_items(child, &[&check, &reset, &close])?;
    child.popup_menu(&popup)
}
#[tauri::command]
pub(super) async fn pp_ready(window: WebviewWindow) -> bool {
    window.label().starts_with(PREFIX) && pp_companion::dashboard().await.ready
}
#[tauri::command]
pub(super) async fn pp_gesture(window: WebviewWindow, gesture: Gesture) -> Reply<()> {
    if !window.label().starts_with(PREFIX) {
        return Err(ERROR);
    }
    match gesture {
        Gesture::Drag => window.start_dragging(),
        Gesture::Menu => menu(&window),
        Gesture::Close => window.destroy(),
        Gesture::Reset => window.center(),
        Gesture::Left => return step(&window, -1, 0),
        Gesture::Right => return step(&window, 1, 0),
        Gesture::Up => return step(&window, 0, -1),
        Gesture::Down => return step(&window, 0, 1),
    }
    .map_err(|_| ERROR)
}
fn create(owner: &WebviewWindow, id: &str, old: Option<&WebviewWindow>) -> Reply<WebviewWindow> {
    let recipe = owner.state::<crate::counter::catalog::Catalog>().find(id);
    let (width, height) = pp_companion::catalog::size(id, recipe.as_ref()).ok_or(ERROR)?;
    let snapshot = serde_json::to_string(&recipe).map_err(|_| ERROR)?;
    let base = owner.url().map_err(|_| ERROR)?;
    let label = format!("{PREFIX}{id}");
    let expected = label.clone();
    let route = WebviewUrl::App(format!("index.html#{label}").into());
    let pinned = old.is_some_and(|w| w.is_always_on_top().unwrap_or(false));
    let child = WebviewWindowBuilder::new(owner.app_handle(), label, route)
        .initialization_script(format!("window.__counterRecipe={snapshot};"))
        .title(format!("PP Counter · {id}"))
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .inner_size(width.into(), height.into())
        .center()
        .focused(false)
        .visible(false)
        .always_on_top(pinned)
        .on_navigation(move |url| {
            url.scheme() == base.scheme()
                && url.host() == base.host()
                && url.port() == base.port()
                && matches!(url.path(), "/" | "/index.html")
                && url.query().is_none()
                && url.fragment() == Some(&expected)
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_menu_event(|window, e| match e.id().as_ref() {
            "pp-top" => {
                if let Ok(value) = window.is_always_on_top() {
                    let _ = window.set_always_on_top(!value);
                }
            }
            "pp-reset" => {
                let _ = window.center();
            }
            "pp-close" => {
                let _ = window.destroy();
            }
            _ => {}
        })
        .build()
        .map_err(|_| ERROR)?;
    if let Some(pos) = old.and_then(|w| w.outer_position().ok()) {
        let _ = child.set_position(pos);
    }
    if owner.get_webview_window("main").is_none()
        || child.show().is_err()
        || old.is_some_and(|w| w.destroy().is_err())
    {
        let _ = child.destroy();
        return Err(ERROR);
    }
    Ok(child)
}
fn current(owner: &WebviewWindow) -> Option<WebviewWindow> {
    owner
        .webview_windows()
        .into_iter()
        .find(|(key, _)| key.starts_with(PREFIX))
        .map(|(_, w)| w)
}
#[tauri::command]
pub(super) async fn pp_window(
    window: WebviewWindow,
    action: Action,
    state: tauri::State<'_, Output>,
) -> Reply<Option<Status>> {
    if window.label() != "main" {
        return Err(ERROR);
    }
    let _lock = state.0.lock().await;
    let previous = current(&window);
    let child = if let Action::Show { id } = action {
        if previous
            .as_ref()
            .is_some_and(|w| w.label().strip_prefix(PREFIX) == Some(&id))
        {
            let same = previous.ok_or(ERROR)?;
            same.show().map_err(|_| ERROR)?;
            same
        } else {
            create(&window, &id, previous.as_ref())?
        }
    } else {
        let Some(child) = previous else {
            return Ok(None);
        };
        match action {
            Action::Close => {
                child.destroy().map_err(|_| ERROR)?;
                for _ in 0..80 {
                    if window.get_webview_window(child.label()).is_none() {
                        return Ok(None);
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                return Err(ERROR);
            }
            Action::Pin { value } => child.set_always_on_top(value).map_err(|_| ERROR)?,
            Action::Move => child.set_focus().map_err(|_| ERROR)?,
            Action::Reset => child.center().map_err(|_| ERROR)?,
            Action::Step { x, y } => step(&child, x, y)?,
            Action::Status | Action::Show { .. } => {}
        }
        child
    };
    Ok(Some(Status {
        id: child.label().strip_prefix(PREFIX).ok_or(ERROR)?.to_owned(),
        pinned: child.is_always_on_top().map_err(|_| ERROR)?,
    }))
}
