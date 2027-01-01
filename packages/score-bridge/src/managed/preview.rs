//! Desktop-only presentation windows and interactive color selection.

use super::Reply;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{
    Manager, PhysicalSize, PhysicalUnit, PixelUnit, Runtime, Url, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent, WindowSizeConstraints, ipc::Invoke,
    webview::NewWindowResponse,
};
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};

mod sampler;
pub use sampler::*;

const MAX_PREVIEWS: usize = 10;
const BROADCAST: PhysicalSize<i32> = PhysicalSize::new(1920, 1080);

// Keep the OBS capture area fixed even if the destination monitor has a different DPI.
fn broadcast_constraints() -> WindowSizeConstraints {
    let width = Some(PixelUnit::Physical(PhysicalUnit(BROADCAST.width)));
    let height = Some(PixelUnit::Physical(PhysicalUnit(BROADCAST.height)));
    WindowSizeConstraints {
        min_width: width,
        min_height: height,
        max_width: width,
        max_height: height,
    }
}

const FAILED: &str = "Could not open the preview window. Try closing and reopening it.";
const READ_ONLY: &str = "Preview windows can only display playback.";
const CLOSE_FAILED: &str = "Could not close the preview window.";
// Serialize lifecycle calls. A fresh session identifies each window, so a delayed
// close can never destroy the next window with the same display number.
static PREVIEW_LIFECYCLE: Mutex<()> = Mutex::const_new(());
static MAIN_CLOSED: AtomicBool = AtomicBool::new(false);

fn preview_label(id: &str, session: &str) -> Reply<String> {
    if id == "scoreboard" && valid_session(session) {
        return Ok(format!("preview-scoreboard-{session}"));
    }
    if !valid_session(session)
        || id.starts_with('0')
        || id.bytes().any(|b| !b.is_ascii_digit())
        || !matches!(id.parse::<usize>(), Ok(1..=MAX_PREVIEWS))
    {
        return Err("This preview session is invalid.");
    }
    Ok(format!("preview-{id}-{session}"))
}

fn valid_session(session: &str) -> bool {
    session.len() == 36
        && session
            .bytes()
            .enumerate()
            .all(|(index, byte)| match index {
                8 | 13 | 18 | 23 => byte == b'-',
                14 => byte == b'4',
                19 => matches!(byte, b'8' | b'9' | b'a' | b'b'),
                _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
            })
}

fn is_preview_route(url: &Url, base: &Url, fragment: &str) -> bool {
    url.scheme() == base.scheme()
        && url.host() == base.host()
        && url.port_or_known_default() == base.port_or_known_default()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.path(), "/" | "/index.html")
        && url.query().is_none()
        && url.fragment() == Some(fragment)
}

/// Destroy detached previews when their owning main window goes away.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" || !matches!(event, WindowEvent::Destroyed) {
        return;
    }
    MAIN_CLOSED.store(true, Ordering::Release);
    if let Some(state) = window.try_state::<super::Managed>() {
        state.image_previews.close();
    }
    for (label, preview) in window.app_handle().webview_windows() {
        if label.starts_with("preview-") {
            let _ = preview.destroy();
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum FullscreenAction {
    Read,
    Toggle,
    Exit,
}

// Tauri supplies the invoking window. The general window plugin accepts a
// target label, which would let a preview control its parent or siblings.
#[tauri::command]
async fn window_fullscreen<R: Runtime>(
    window: Window<R>,
    action: FullscreenAction,
) -> tauri::Result<bool> {
    let active = window.is_fullscreen()?;
    let next = match action {
        FullscreenAction::Read => return Ok(active),
        FullscreenAction::Toggle => !active,
        FullscreenAction::Exit => false,
    };
    if next != active {
        window.set_fullscreen(next)?;
    }
    Ok(next)
}

/// Detached previews may only control their own fullscreen state or read their monitor rate.
pub fn restrict_preview_commands<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    let fullscreen: fn(Invoke<R>) -> bool = tauri::generate_handler![window_fullscreen];
    move |invoke| {
        if invoke.message.command() == "window_fullscreen" {
            fullscreen(invoke)
        } else if invoke.message.command() != "monitor_refresh"
            && invoke.message.webview_ref().label().starts_with("preview-")
        {
            invoke.resolver.reject(READ_ONLY);
            true
        } else {
            handler(invoke)
        }
    }
}

/// Open or focus a local, read-only preview on the host's application origin.
///
/// # Errors
/// Rejects calls from outside the main window, invalid IDs and preview sessions,
/// and window errors.
#[tauri::command]
pub async fn open_preview_window(window: WebviewWindow, id: String, session: String) -> Reply<()> {
    if window.label() != "main" || MAIN_CLOSED.load(Ordering::Acquire) {
        return Err(READ_ONLY);
    }
    let label = preview_label(&id, &session)?;
    let _lifecycle = PREVIEW_LIFECYCLE.lock().await;
    if MAIN_CLOSED.load(Ordering::Acquire) {
        return Err(READ_ONLY);
    }
    let app = window.app_handle();
    let visible = window.is_visible().ok() != Some(false);
    if let Some(existing) = app.get_webview_window(&label) {
        return if visible {
            existing.set_focus().map_err(|_| FAILED)
        } else {
            Ok(())
        };
    }
    // Apply the same limit even if a stale or malformed host bypasses the UI.
    if app
        .webview_windows()
        .keys()
        .filter(|key| key.starts_with("preview-"))
        .count()
        >= MAX_PREVIEWS
    {
        return Err("All ten preview windows are open. Close one first.");
    }
    let base = window.url().map_err(|_| FAILED)?;
    let expected_fragment = label.clone();
    let route = WebviewUrl::App(format!("index.html#{expected_fragment}").into());
    // On Windows this command must be async because the webview builder
    // relies on the main event loop while it creates the window.
    let builder = WebviewWindowBuilder::new(app, label.as_str(), route)
        .title(format!("osu! Toolbox · Preview {id}"));
    let builder = if id == "scoreboard" {
        let size = BROADCAST.to_logical::<f64>(window.scale_factor().map_err(|_| FAILED)?);
        builder
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .inner_size(size.width, size.height)
            .inner_size_constraints(broadcast_constraints())
    } else {
        builder.inner_size(1024., 640.).min_inner_size(380., 280.)
    };
    let child = builder
        .visible(visible)
        .focused(visible)
        .on_navigation(move |url| is_preview_route(url, &base, &expected_fragment))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()
        .map_err(|_| FAILED)?;
    if MAIN_CLOSED.load(Ordering::Acquire) {
        let _ = child.destroy();
        return Err(READ_ONLY);
    }
    if id == "scoreboard" && child.set_size(BROADCAST).is_err() {
        let _ = child.destroy();
        return Err(FAILED);
    }
    Ok(())
}

/// Close one detached preview from the main app window.
///
/// # Errors
/// Rejects an invalid ID, a command from outside the main window, or a close failure.
#[tauri::command]
pub async fn close_preview_window(window: WebviewWindow, id: String, session: String) -> Reply<()> {
    if window.label() != "main" {
        return Err(READ_ONLY);
    }
    let label = preview_label(&id, &session)?;
    let _lifecycle = PREVIEW_LIFECYCLE.lock().await;
    let app = window.app_handle();
    if let Some(preview) = app.get_webview_window(&label) {
        // The preview has no unsaved state. Destroy it and acknowledge only
        // after the event loop releases the label so immediate reopen works.
        let _ = preview.destroy();
        timeout(Duration::from_secs(3), async {
            while app.get_webview_window(&label).is_some() {
                sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .map_err(|_| CLOSE_FAILED)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoreboard_preserves_full_hd_capture_pixels_at_fractional_dpi() {
        let bounds = broadcast_constraints();
        assert_eq!(bounds.min_width, bounds.max_width);
        assert_eq!(bounds.min_height, bounds.max_height);
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            assert_eq!(
                bounds.min_width.expect("width").to_physical::<i32>(scale).0,
                1920
            );
            assert_eq!(
                bounds
                    .min_height
                    .expect("height")
                    .to_physical::<i32>(scale)
                    .0,
                1080
            );
        }
    }

    #[test]
    fn preview_ids_are_scoped_to_session_and_routes_stay_on_the_app_origin()
    -> Result<(), Box<dyn std::error::Error>> {
        let session = "14688d51-bb77-4985-8caa-c85feb59f6e5";
        for allowed in ["1", "2", "5", "10", "scoreboard"] {
            assert_eq!(
                preview_label(allowed, session)?,
                format!("preview-{allowed}-{session}")
            );
        }
        for denied in [
            "",
            "0",
            "01",
            "+1",
            "11",
            "100",
            "4294967296",
            "../1",
            "scoreboard-1",
            "scoreboard#tools",
            "1#settings",
        ] {
            assert!(preview_label(denied, session).is_err());
        }
        assert_ne!(
            preview_label("1", session)?,
            preview_label("1", "a3dee6d1-7dc5-4d8a-8caa-eb440dff282e")?
        );
        assert!(valid_session(session));
        for denied in [
            "",
            "14688d51-BB77-4985-8CAA-C85FEB59F6E5",
            "14688d51-bb77-4985-0caa-c85feb59f6e5",
            "14688d51-bb77-4985-8caa-c85feb59f6e5#",
        ] {
            assert!(!valid_session(denied));
            assert!(preview_label("scoreboard", denied).is_err());
        }
        let fragment = format!("preview-1-{session}");
        for scheme in ["tauri", "http"] {
            let base = Url::parse(&format!("{scheme}://localhost/#tools"))?;
            let wanted = format!("index.html#{fragment}");
            assert!(is_preview_route(&base.join(&wanted)?, &base, &fragment));
            for denied in ["preview-2", "api", "settings"] {
                assert!(!is_preview_route(
                    &base.join(&format!("index.html#{denied}"))?,
                    &base,
                    &fragment
                ));
            }
            assert!(!is_preview_route(
                &base.join(&format!("//example.org/{wanted}"))?,
                &base,
                &fragment
            ));
            assert!(!is_preview_route(
                &base.join(&format!("index.html?alternate#{fragment}"))?,
                &base,
                &fragment
            ));
            assert!(!is_preview_route(
                &base.join("index.html#preview-1-a3dee6d1-7dc5-4d8a-8caa-eb440dff282e")?,
                &base,
                &fragment
            ));
        }
        Ok(())
    }
}
