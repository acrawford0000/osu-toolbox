//! Shared display preferences and a single, on-demand native sampler per desktop host.
use crate::updates::storage;
use serde::{Deserialize, Serialize};
use std::{
    io::ErrorKind,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Manager};

/// Current monitor's configured presentation frequency. Unknown rates leave
/// the caller on the webview's native cadence. No device identifiers leave Rust.
#[tauri::command]
pub async fn monitor_refresh(window: tauri::Window) -> Option<f64> {
    #[cfg(windows)]
    {
        let position = window.current_monitor().ok()??.work_area().position;
        tauri::async_runtime::spawn_blocking(move || display::refresh(position.x, position.y))
            .await
            .ok()
            .flatten()
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

#[cfg(windows)]
mod display;

const FILE: &str = "performance-v1.json";
const ERROR: &str = "Could not access performance settings.";
type Reply<T> = Result<T, &'static str>;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Metric {
    Fps,
    Pacing,
    Draws,
    Paint,
    Pixels,
    Surfaces,
    Host,
    Cpu,
    Group,
    Windows,
}

/// Display settings only. Recordings and samples are never saved to the shared store.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    enabled: bool,
    metrics: Vec<Metric>,
    corner: String,
    size: u8,
    interval: u16,
    color: Option<String>,
    seconds: u16,
}

impl Preferences {
    fn validate(&self) -> Reply<()> {
        if self.metrics.is_empty()
            || self.metrics.len() > 10
            || !matches!(self.corner.as_str(), "tl" | "tr" | "bl" | "br")
            || !matches!(self.size, 11 | 13 | 16 | 20)
            || !matches!(self.interval, 500 | 1000 | 2000)
            || !matches!(self.seconds, 10 | 30 | 60 | 120)
            || self.color.as_deref().is_some_and(|color| {
                color.len() != 7
                    || !color.starts_with('#')
                    || !color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            })
        {
            return Err(ERROR);
        }
        Ok(())
    }
}

fn home(app: &AppHandle) -> Reply<PathBuf> {
    let path = app.path().app_local_data_dir().map_err(|_| ERROR)?;
    Ok(toolbox_storage::shared_home(&path))
}

/// Load shared performance display preferences without starting a sampler.
///
/// # Errors
/// Returns an error for unreadable or invalid settings.
#[tauri::command]
pub async fn performance_preferences(app: AppHandle) -> Reply<Option<Preferences>> {
    let path = home(&app)?.join(FILE);
    tauri::async_runtime::spawn_blocking(move || match osu_media::read_file(&path, 2048) {
        Ok(data) => {
            let value: Preferences = serde_json::from_slice(&data).map_err(|_| ERROR)?;
            value.validate()?;
            Ok(Some(value))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(ERROR),
    })
    .await
    .map_err(|_| ERROR)?
}

/// Atomically save the shared opt-in and display settings.
///
/// # Errors
/// Returns an error on invalid settings or unavailable storage.
#[tauri::command]
pub async fn save_performance_preferences(app: AppHandle, preferences: Preferences) -> Reply<()> {
    preferences.validate()?;
    let root = home(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = toolbox_storage::work()?;
        let bytes = serde_json::to_vec(&preferences).map_err(|_| ERROR)?;
        storage::replace(&storage::directory(&root).map_err(|_| ERROR)?, FILE, &bytes)
            .map_err(|_| ERROR)
    })
    .await
    .map_err(|_| ERROR)?
}

/// Process-level counters. No identifiers, paths, or per-window RAM attribution.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    host_bytes: u64,
    #[serde(skip)]
    host_cpu_ms: u64,
    host_cpu: Option<f64>,
    group_bytes: Option<u64>,
    runtime_processes: usize,
}

#[cfg(windows)]
fn runtime_children(system: &System, host: Pid) -> Vec<Pid> {
    // Include only WebView2 descendants. Other WebView2 apps and unrelated
    // programs launched by the user are outside this estimate.
    let mut ids = vec![host];
    let mut cursor = 0;
    while let Some(&parent) = ids.get(cursor) {
        let parent_started = system
            .process(parent)
            .map_or(0, sysinfo::Process::start_time);
        for (&pid, process) in system.processes() {
            if process.parent() == Some(parent)
                && process.name().eq_ignore_ascii_case("msedgewebview2.exe")
                && process.start_time() >= parent_started
                && !ids.contains(&pid)
            {
                ids.push(pid);
            }
        }
        cursor += 1;
    }
    ids
}

fn sample(include_group: bool) -> Reply<Sample> {
    let host = Pid::from_u32(std::process::id());
    let mut system = System::new().map_err(|_| "Host measurements unavailable.")?;
    let basic = ProcessRefreshKind::nothing().without_tasks();
    #[cfg(windows)]
    let ids = if include_group {
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, basic);
        runtime_children(&system, host)
    } else {
        vec![host]
    };
    #[cfg(not(windows))]
    let ids = {
        let _ = include_group;
        [host]
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&ids),
        true,
        basic.with_memory().with_cpu(),
    );
    let process = system
        .process(host)
        .filter(|p| p.memory() > 0)
        .ok_or("Host measurements unavailable.")?;
    // Windows sysinfo 0.40.5 reads PrivateUsage (commit) here. Other systems
    // use virtual address space, which must never be presented as that metric.
    #[cfg(windows)]
    let group_bytes = if ids.len() > 1 {
        ids.iter().try_fold(0u64, |total, pid| {
            let amount = system.process(*pid)?.virtual_memory();
            (amount > 0).then(|| total.saturating_add(amount))
        })
    } else {
        None
    };
    #[cfg(not(windows))]
    let group_bytes = None;
    Ok(Sample {
        host_bytes: process.memory(),
        host_cpu_ms: process.accumulated_cpu_time(),
        host_cpu: None,
        group_bytes,
        runtime_processes: ids.len() - 1,
    })
}

/// Sample this desktop host and, on Windows, its WebView2 process tree.
///
/// # Errors
/// Returns an error if the platform or worker cannot provide counters.
#[tauri::command]
pub async fn performance_sample(include_group: bool) -> Reply<Sample> {
    static LAST: Mutex<Option<(Instant, Sample)>> = Mutex::new(None);
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = LAST.lock().map_err(|_| "Sampler unavailable.")?;
        if let Some((at, value)) = *last
            && at.elapsed() < Duration::from_millis(1500)
        {
            return Ok(value);
        }
        let mut value = sample(include_group)?;
        let now = Instant::now();
        if let Some((at, previous)) = *last {
            let seconds = now.duration_since(at).as_secs_f64();
            if seconds < 6.0 {
                value.host_cpu = Some(
                    value.host_cpu_ms.saturating_sub(previous.host_cpu_ms) as f64
                        / (seconds * 10.0),
                );
            }
        }
        *last = Some((now, value));
        Ok(value)
    })
    .await
    .map_err(|_| "Sampler unavailable.")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_sample_reads_only_aggregate_fields() {
        let result = sample(true).expect("read host counters");
        assert!(result.host_bytes > 0);
        assert_eq!(
            serde_json::to_value(result)
                .expect("encode counters")
                .as_object()
                .expect("counter object")
                .len(),
            4
        );
    }

    #[test]
    fn settings_are_typed_and_bounded() {
        let mut preferences: Preferences = serde_json::from_str(r##"{"enabled":true,"corner":"br","metrics":["draws","fps"],"size":13,"interval":1000,"seconds":30,"color":"#abcdef"}"##).expect("valid settings");
        preferences
            .validate()
            .expect("allow standard display settings");
        preferences.color = Some("bad".into());
        assert!(preferences.validate().is_err());
        preferences.color = None;
        preferences.interval = 0;
        assert!(preferences.validate().is_err());
    }
}
