use crate::managed::Reply;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::WebviewWindow;

const UNAVAILABLE: &str =
    "Screen color selection is unavailable. You can still choose a color in the editor.";
static SAMPLING: AtomicBool = AtomicBool::new(false);

struct Selection;
impl Drop for Selection {
    fn drop(&mut self) {
        SAMPLING.store(false, Ordering::Release);
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn hex_color(red: f64, green: f64, blue: f64) -> Reply<String> {
    if ![red, green, blue]
        .iter()
        .all(|component| component.is_finite())
    {
        return Err(UNAVAILABLE);
    }
    let quantize = |component: f64| (component.clamp(0., 1.) * 255.).round() as u8;
    Ok(format!(
        "#{:02x}{:02x}{:02x}",
        quantize(red),
        quantize(green),
        quantize(blue)
    ))
}

/// Ask the desktop to display a color picker, returning one selected RGB
/// value. Cancelling returns an empty response.
///
/// # Errors
/// Reports an unavailable picker or a command from outside the main window.
#[tauri::command]
pub async fn studio_sample_color(window: WebviewWindow) -> Reply<Option<String>> {
    if window.label() != "main" {
        return Err(UNAVAILABLE);
    }
    if SAMPLING.swap(true, Ordering::Acquire) {
        return Err("Finish the open color selection first.");
    }
    let _selection = Selection;
    pick(window).await
}

#[cfg(any(test, target_os = "macos"))]
fn panel_color(response: &str) -> Reply<Option<String>> {
    let text = response.trim();
    if text == "\"cancelled\"" || text == "cancelled" {
        return Ok(None);
    }
    let text = text
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .ok_or(UNAVAILABLE)?;
    let mut components = text.split(',');
    let mut read = || {
        let value = components.next()?.trim().parse::<u16>().ok()?;
        Some(f64::from(value) / 65_535.)
    };
    let (Some(red), Some(green), Some(blue)) = (read(), read(), read()) else {
        return Err(UNAVAILABLE);
    };
    if components.next().is_some() {
        return Err(UNAVAILABLE);
    }
    hex_color(red, green, blue).map(Some)
}

#[cfg(target_os = "macos")]
async fn pick(_window: WebviewWindow) -> Reply<Option<String>> {
    use std::{process::Stdio, time::Duration};
    use tokio::{process::Command, time::timeout};

    // OS Standard Additions displays the built-in color panel, including
    // its eyedropper. The script and executable are fixed, with no inputs.
    const SCRIPT: &str = r#"try
    return (choose color)
on error number -128
    return "cancelled"
end try"#;
    let output = timeout(
        Duration::from_secs(120),
        Command::new("/usr/bin/osascript")
            .args(["-s", "s", "-e", SCRIPT])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| UNAVAILABLE)?
    .map_err(|_| UNAVAILABLE)?;
    if !output.status.success() || output.stdout.len() > 128 {
        return Err(UNAVAILABLE);
    }
    panel_color(std::str::from_utf8(&output.stdout).map_err(|_| UNAVAILABLE)?)
}

#[cfg(target_os = "linux")]
async fn pick(_window: WebviewWindow) -> Reply<Option<String>> {
    use futures_util::StreamExt;
    use std::{collections::HashMap, time::Duration};
    use tokio::time::timeout;
    use zbus::{
        Connection, Proxy,
        zvariant::{OwnedObjectPath, OwnedValue, Structure, Value},
    };

    const DESKTOP: &str = "org.freedesktop.portal.Desktop";
    const SERVICE: &str = "/org/freedesktop/portal/desktop";
    const TOKEN: &str = "osu_toolbox_color";
    const REQUEST: &str = "org.freedesktop.portal.Request";
    const SETUP: Duration = Duration::from_secs(5);
    const PICK: Duration = Duration::from_secs(90);

    let connection = timeout(SETUP, Connection::session())
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    let sender = connection
        .unique_name()
        .ok_or(UNAVAILABLE)?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let expected = format!("{SERVICE}/request/{sender}/{TOKEN}");
    let request = Proxy::new(&connection, DESKTOP, expected.as_str(), REQUEST)
        .await
        .map_err(|_| UNAVAILABLE)?;
    // Subscribe before opening the picker. Some portal backends respond
    // before the request method reply is dispatched to the caller.
    let mut events = timeout(SETUP, request.receive_signal("Response"))
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    let portal = Proxy::new(
        &connection,
        DESKTOP,
        SERVICE,
        "org.freedesktop.portal.Screenshot",
    )
    .await
    .map_err(|_| UNAVAILABLE)?;
    let options = HashMap::from([("handle_token", Value::from(TOKEN))]);
    let actual: OwnedObjectPath = timeout(SETUP, portal.call("PickColor", &("", options)))
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    if actual.as_str() != expected {
        // Legacy portals without path tokens are unsupported. Cancel the
        // request they opened instead of leaving a second picker running.
        if let Ok(other) = Proxy::new(&connection, DESKTOP, actual.as_str(), REQUEST).await {
            let _ = timeout(SETUP, other.call::<_, _, ()>("Close", &())).await;
        }
        return Err(UNAVAILABLE);
    }
    let Ok(Some(event)) = timeout(PICK, events.next()).await else {
        let _ = timeout(SETUP, request.call::<_, _, ()>("Close", &())).await;
        return Err(UNAVAILABLE);
    };
    let (status, mut values): (u32, HashMap<String, OwnedValue>) =
        event.body().deserialize().map_err(|_| UNAVAILABLE)?;
    match status {
        0 => {
            let color = Structure::try_from(values.remove("color").ok_or(UNAVAILABLE)?)
                .map_err(|_| UNAVAILABLE)?;
            let (red, green, blue) = <(f64, f64, f64)>::try_from(color).map_err(|_| UNAVAILABLE)?;
            hex_color(red, green, blue).map(Some)
        }
        1 => Ok(None),
        _ => Err(UNAVAILABLE),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
async fn pick(_window: WebviewWindow) -> Reply<Option<String>> {
    // Windows desktop builds use the interactive WebView EyeDropper API.
    Err(UNAVAILABLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_color_panel_rgb_values_and_cancellation() -> Reply<()> {
        assert_eq!(
            panel_color("{65535, 0, 32768}\n")?.as_deref(),
            Some("#ff0080")
        );
        assert_eq!(panel_color("\"cancelled\"\n")?, None);
        for malformed in ["65535, 2, 3", "{255, 255}", "{0,0,0,1}", "{65536, 0, -1}"] {
            assert!(panel_color(malformed).is_err());
        }
        Ok(())
    }
    #[test]
    fn converts_srgb_and_rejects_nonfinite_responses() -> Reply<()> {
        assert_eq!(hex_color(0., 0.5, 1.)?, "#0080ff");
        assert_eq!(hex_color(-0.1, 1.2, 0.)?, "#00ff00");
        assert!(hex_color(f64::NAN, 0.0, 0.0).is_err());
        Ok(())
    }
}
