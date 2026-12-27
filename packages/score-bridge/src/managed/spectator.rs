//! One normalized cursor sample for opt-in, fullscreen standard gameplay.
use super::Reply;
use tauri::WebviewWindow;

fn playfield(width: u32, height: u32, x: f64, y: f64, stable: bool) -> Option<[f64; 2]> {
    let width = f64::from(width);
    let height = f64::from(height);
    if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
        return None;
    }
    // Fit the 4:3 field to 80% of the limiting axis. Stable shifts its centre
    // down by 8 map units to align with the legacy 640×480 storyboard.
    let scale = (width / 512.0).min(height / 384.0) * 0.8;
    let shift = if stable { 8.0 } else { 0.0 };
    Some([
        ((x - width / 2.0) / scale + 256.0).clamp(0.0, 512.0),
        ((y - height / 2.0) / scale + 192.0 - shift).clamp(0.0, 384.0),
    ])
}

/// Read a single game-space position during player-initiated sharing.
///
/// A cursor outside the primary display or a focused Toolbox returns no sample.
/// The caller checks game focus and play state before and after each sample.
///
/// # Errors
/// Rejects non-main windows and unavailable focus, monitor or pointer queries.
#[tauri::command]
pub fn spectator_cursor(window: WebviewWindow, stable: bool) -> Reply<Option<[f64; 2]>> {
    const UNAVAILABLE: &str = "Cannot read a primary display pointer.";
    if window.label() != "main" {
        return Err(UNAVAILABLE);
    }
    if window.is_focused().map_err(|_| UNAVAILABLE)? {
        return Ok(None);
    }
    let monitor = window
        .primary_monitor()
        .map_err(|_| UNAVAILABLE)?
        .ok_or(UNAVAILABLE)?;
    let cursor = window.cursor_position().map_err(|_| UNAVAILABLE)?;
    let origin = monitor.position();
    let size = monitor.size();
    Ok(playfield(
        size.width,
        size.height,
        cursor.x - f64::from(origin.x),
        cursor.y - f64::from(origin.y),
        stable,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_client_centres_and_clamps_margins() {
        assert_eq!(playfield(1920, 1080, 960., 540., false), Some([256., 192.]));
        assert_eq!(playfield(1920, 1080, 960., 558., true), Some([256., 192.]));
        assert_eq!(playfield(1920, 1080, 0., 0., true), Some([0., 0.]));
        assert_eq!(
            playfield(1920, 1080, 1919., 1079., true),
            Some([512., 384.])
        );
        assert_eq!(playfield(640, 960, 256., 480., false), Some([192., 192.]));
    }

    #[test]
    fn excludes_other_displays_and_invalid_samples() {
        assert!(playfield(1920, 1080, -1., 400., true).is_none());
        assert!(playfield(1920, 1080, 1920., 400., true).is_none());
        assert!(playfield(1920, 1080, 400., f64::NAN, false).is_none());
        assert!(playfield(0, 0, 0., 0., false).is_none());
    }
}
