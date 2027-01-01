//! One display-only webview for the installed counter served by tosu.
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{
    Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent,
    ipc::Invoke,
    menu::{CheckMenuItem, Menu, MenuItem},
    webview::{NewWindowResponse, PermissionResponse},
};
use tokio::sync::Mutex;
const PREFIX: &str = "pp-tosu-";
const ERROR: &str = "Overlay window unavailable. Reset its position or reopen it.";
type Reply<T> = Result<T, &'static str>;

#[derive(Default)]
pub(super) struct Output(Mutex<()>);

pub(super) fn restrict_counter_and_preview_commands<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    let handler = score_bridge::managed::preview::restrict_preview_commands(handler);
    move |invoke| {
        if invoke.message.webview_ref().label().starts_with(PREFIX) {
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
fn step(child: &WebviewWindow, x: i32, y: i32) -> Reply<()> {
    let mut pos = child.outer_position().map_err(|_| ERROR)?;
    pos.x = pos.x.saturating_add(x.clamp(-1, 1) * 10);
    pos.y = pos.y.saturating_add(y.clamp(-1, 1) * 10);
    child.set_position(pos).map_err(|_| ERROR)
}

fn menu(child: &WebviewWindow) -> tauri::Result<()> {
    let check = CheckMenuItem::with_id(
        child,
        format!("{}:top", child.label()),
        "Always on top",
        true,
        child.is_always_on_top()?,
        None::<&str>,
    )?;
    let reset = MenuItem::with_id(
        child,
        format!("{}:reset", child.label()),
        "Reset position",
        true,
        None::<&str>,
    )?;
    let close = MenuItem::with_id(
        child,
        format!("{}:close", child.label()),
        "Close overlay",
        true,
        None::<&str>,
    )?;
    let popup = Menu::with_items(child, &[&check, &reset, &close])?;
    child.popup_menu(&popup)
}
// The external page gets no IPC permissions. Both gesture URLs are intercepted
// before any request. Only a native menu selection changes window state.
const GESTURES: &str = r"
  (() => {
    if (window !== window.top || location.href !== __COUNTER_URL__) return;
    const signal = action => location.replace('?pp-' + action);
    addEventListener('contextmenu', event => {
      event.preventDefault();
      if (event.isTrusted) signal('menu');
    }, true);
    addEventListener('keydown', event => {
      if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
        event.preventDefault();
        if (event.isTrusted && !event.repeat) signal('menu');
      }
    }, true);
    addEventListener('mousedown', event => {
      if (event.isTrusted && event.button === 0) {
        event.preventDefault();
        signal('drag');
      }
    }, true);
  })();
";

fn create(
    owner: &Window,
    id: &str,
    address: &str,
    old: Option<&WebviewWindow>,
) -> Reply<WebviewWindow> {
    let recipe = owner.state::<crate::counter::catalog::Catalog>().find(id);
    let (width, height) = pp_companion::catalog::size(id, recipe.as_ref()).ok_or(ERROR)?;
    let label = format!("{PREFIX}{id}");
    let expected = tauri::Url::parse(address).map_err(|_| ERROR)?;
    let route = WebviewUrl::External(expected.clone());
    let menu_url = expected.join("?pp-menu").map_err(|_| ERROR)?;
    let drag_url = expected.join("?pp-drag").map_err(|_| ERROR)?;
    let app = owner.app_handle().clone();
    let target = label.clone();
    let active = std::sync::Arc::new(std::sync::Mutex::new(()));
    let pinned = old.is_some_and(|w| w.is_always_on_top().unwrap_or(false));
    let child = WebviewWindowBuilder::new(owner.app_handle(), label, route)
        .title(format!("tosu · {id}"))
        .decorations(false)
        .shadow(false)
        .incognito(true)
        .initialization_script(GESTURES.replace(
            "__COUNTER_URL__",
            &serde_json::to_string(expected.as_str()).map_err(|_| ERROR)?,
        ))
        .maximizable(false)
        .resizable(false)
        .inner_size(width.into(), height.into())
        .center()
        .focused(false)
        .visible(false)
        .always_on_top(pinned)
        .on_navigation(move |url| {
            if url == &expected {
                return true;
            }
            let popup = url == &menu_url;
            if (popup || url == &drag_url)
                && let Some(child) = app.get_webview_window(&target)
            {
                // Return from WebView2's navigation callback before entering a native modal loop.
                let active = active.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let Ok(_guard) = active.try_lock() else {
                        return;
                    };
                    if popup {
                        let _ = menu(&child);
                    } else {
                        let _ = child.start_dragging();
                    }
                });
            }
            false
        })
        .on_menu_event(|window, e| match e.id().as_ref().split_once(':') {
            Some((label, "top")) if label == window.label() => {
                if let Ok(value) = window.is_always_on_top() {
                    let _ = window.set_always_on_top(!value);
                }
            }
            Some((label, "reset")) if label == window.label() => {
                let _ = window.center();
            }
            Some((label, "close")) if label == window.label() => {
                let _ = window.destroy();
            }
            _ => {}
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .on_download(|_, _| false)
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
fn current(owner: &Window) -> Option<WebviewWindow> {
    owner
        .webview_windows()
        .into_iter()
        .find(|(key, _)| key.starts_with(PREFIX))
        .map(|(_, w)| w)
}
#[tauri::command]
pub(super) async fn pp_window(
    window: Window,
    action: Action,
    state: tauri::State<'_, Output>,
) -> Reply<Option<Status>> {
    if window.label() != "main" {
        return Err(ERROR);
    }
    let _lock = state.0.lock().await;
    let previous = current(&window);
    let child = if let Action::Show { id } = action {
        let address = crate::counter::served_counter(window.clone(), id.clone()).await?;
        if previous
            .as_ref()
            .is_some_and(|w| w.label().strip_prefix(PREFIX) == Some(&id))
        {
            let same = previous.ok_or(ERROR)?;
            same.reload().map_err(|_| ERROR)?;
            same.unminimize().map_err(|_| ERROR)?;
            same.show().map_err(|_| ERROR)?;
            same.set_focus().map_err(|_| ERROR)?;
            same
        } else {
            create(&window, &id, &address, previous.as_ref())?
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
            Action::Move => {
                child.unminimize().map_err(|_| ERROR)?;
                child.set_focus().map_err(|_| ERROR)?;
            }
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
