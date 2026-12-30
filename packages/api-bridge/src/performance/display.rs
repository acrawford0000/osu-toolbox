//! Read the active presentation mode, never the highest supported mode.
use windows::{
    Devices::Display::Core::{DisplayManager, DisplayManagerOptions, DisplayManagerResult},
    UI::WindowManagement::WindowingEnvironment,
};

pub(super) fn refresh(x: i32, y: i32) -> Option<f64> {
    let manager = DisplayManager::Create(DisplayManagerOptions::None).ok()?;
    let rate = lookup(&manager, x, y);
    let _ = manager.Close();
    rate
}

fn lookup(manager: &DisplayManager, x: i32, y: i32) -> Option<f64> {
    let result = manager.TryReadCurrentStateForAllTargets().ok()?;
    if result.ErrorCode().ok()? != DisplayManagerResult::Success {
        return None;
    }
    // Tauri and WinRT both expose the origin of the usable desktop area.
    // Region and path order differ, even between two identical displays.
    let mut id = None;
    let environments = WindowingEnvironment::FindAll().ok()?;
    for i in 0..environments.Size().ok()? {
        let regions = environments.GetAt(i).ok()?.GetDisplayRegions().ok()?;
        for j in 0..regions.Size().ok()? {
            let region = regions.GetAt(j).ok()?;
            if !region.IsVisible().ok()? {
                continue;
            }
            let origin = region.WorkAreaOffset().ok()?;
            if f64::from(origin.X) == f64::from(x) && f64::from(origin.Y) == f64::from(y) {
                let device = region.DisplayMonitorDeviceId().ok()?;
                if device.is_empty() || id.as_ref().is_some_and(|other| other != &device) {
                    return None;
                }
                id = Some(device);
            }
        }
    }
    let id = id?;
    let views = result.State().ok()?.Views().ok()?;
    for i in 0..views.Size().ok()? {
        let paths = views.GetAt(i).ok()?.Paths().ok()?;
        for j in 0..paths.Size().ok()? {
            let path = paths.GetAt(j).ok()?;
            let Ok(monitor) = path.Target().and_then(|target| target.TryGetMonitor()) else {
                continue;
            };
            if monitor.DeviceId().ok().as_ref() != Some(&id) {
                continue;
            }
            let rate = path.PresentationRate().ok()?.Value().ok()?;
            let sync = rate.VerticalSyncRate;
            let hz = f64::from(sync.Numerator)
                / f64::from(sync.Denominator)
                / f64::from(rate.VerticalSyncsPerPresentation);
            return (10.0..=1000.0).contains(&hz).then_some(hz);
        }
    }
    None
}
