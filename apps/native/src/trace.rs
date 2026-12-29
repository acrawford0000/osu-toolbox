//! Native replay experiment. Record Slint rendering notifications without synchronous GPU waits.
use crate::{Player, Toolbox};
use slint::{ComponentHandle, Model, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Row {
    chart: f32,
    submit: u128,
    pump: u128,
    encode: u128,
    main: u128,
    grid: u128,
    views: u8,
    modes: [&'static str; 2],
    telemetry: crate::audio::AudioTelemetry,
}
#[derive(Clone)]
pub(crate) struct Trace {
    start: Instant,
    enabled: bool,
    interactive: bool,
    finished: Rc<Cell<bool>>,
    raster_still: bool,
    published: Rc<Cell<Option<(f32, bool)>>>,
    grid_window: Rc<RefCell<Option<slint::Weak<crate::bindings::LinkedViewer>>>>,
    audio: Rc<Cell<crate::audio::AudioTelemetry>>,
    rows: Rc<RefCell<Vec<Row>>>,
    // Count actual window callbacks even when a replay frame is reused.
    redraws: Rc<RefCell<[Vec<u64>; 2]>>,
}
impl Trace {
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            start: Instant::now(),
            enabled,
            finished: Default::default(),
            raster_still: enabled
                && std::env::args_os().any(|a| a == "--software")
                && std::env::args_os().any(|a| a == "--snapshot-seek"),
            published: Default::default(),
            interactive: enabled && std::env::args_os().any(|a| a == "--hold-open"),
            grid_window: Default::default(),
            audio: Default::default(),
            rows: Default::default(),
            redraws: Default::default(),
        }
    }
    pub(crate) fn link(&self, window: &crate::bindings::LinkedViewer) {
        let matched = self.enabled && std::env::args_os().any(|a| a == "--match-surfaces");
        if matched {
            window.global::<Player>().set_matched_surface(true);
            window
                .window()
                .set_position(slint::PhysicalPosition::new(48, 32));
        }
        if matched
            || (self.enabled
                && std::env::args_os().any(|a| a == "--snapshot-seek" || a == "--full-grid"))
        {
            let compact = !matched && std::env::args_os().any(|a| a == "--snapshot-windowed");
            let (w, h) = if compact { (1120, 700) } else { (1920, 1080) };
            window.window().set_size(slint::PhysicalSize::new(w, h));
            window.global::<Player>().set_immersive(!compact);
        }
        if self.enabled {
            self.grid_window.replace(Some(window.as_weak()));
        }
    }
    // quit_event_loop is asynchronous. Do not publish another frame after
    // acknowledging the terminal redraw while the event queue drains.
    pub(crate) fn finished(&self) -> bool {
        self.enabled && self.finished.get()
    }
    pub(crate) fn raster_still(&self) -> bool {
        self.raster_still
    }
    // Software snapshots wait for worker publication, never fabricate GPU timings.
    pub(crate) fn raster_published(&self, chart: f32, grid: bool) {
        if self.raster_still {
            self.published.set(Some((chart, grid)));
        }
    }
    pub(crate) fn active(&self) -> bool {
        self.enabled
    }
    pub(crate) fn audio(&self, value: crate::audio::AudioTelemetry) {
        if self.enabled {
            self.audio.set(value);
        }
    }
    pub(crate) fn submit(&self, chart: f32, grid: bool, pump: Instant, encode: Instant) {
        if self.enabled && !self.interactive {
            self.rows.borrow_mut().push(Row {
                chart,
                pump: pump.duration_since(self.start).as_micros(),
                encode: encode.duration_since(self.start).as_micros(),
                telemetry: self.audio.get(),
                submit: self.start.elapsed().as_micros(),
                views: if grid { 5 } else { 1 },
                ..Default::default()
            });
        }
    }
    pub(crate) fn rendered(&self, linked: bool) {
        if self.enabled
            && let Some(row) = self.rows.borrow_mut().last_mut()
        {
            let t = self.start.elapsed().as_micros();
            let mut redraws = self.redraws.borrow_mut();
            let samples = &mut redraws[usize::from(linked)];
            if samples.len() < 300_000 {
                samples.push(t as u64);
            }
            if (linked && row.grid != 0) || (!linked && row.main != 0) {
                return;
            }
            use slint::wgpu_30::wgpu::PresentMode;
            row.modes[usize::from(linked)] =
                match i_slint_renderer_femtovg::wgpu::current_present_mode() {
                    PresentMode::Immediate => "Immediate",
                    PresentMode::Mailbox => "Mailbox",
                    PresentMode::Fifo => "Fifo",
                    _ => "Other",
                };
            if linked {
                if row.grid == 0 {
                    row.grid = t;
                }
            } else if row.main == 0 {
                row.main = t;
            }
        }
    }
    pub(crate) fn run(
        &self,
        ui: &Toolbox,
        args: &[std::ffi::OsString],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let [start, end, layout, map, recordings @ ..] = args else {
            return Err("Expected start end solo|grid map [A B C]".into());
        };
        let from: f32 = start.to_str().ok_or("Invalid start")?.parse()?;
        let to: f32 = end.to_str().ok_or("Invalid end")?.parse()?;
        if !(0.0..to).contains(&from)
            || to - from > 600000.
            || (layout != "grid" && layout != "solo")
            || !matches!(recordings.len(), 0..=3 | 7..=9)
        {
            return Err("Invalid clock range, layout or roster".into());
        }
        let grid = layout == "grid";
        let with_audio = recordings.len() == 9;
        let capture = std::env::args_os().any(|a| a == "--snapshot-seek");
        if std::env::args_os().any(|a| a == "--snapshot-single")
            && (!capture || grid || !matches!(recordings.len(), 2 | 3))
        {
            return Err("Single capture needs solo, replay, skin and optional background".into());
        }
        // Explicit UI evidence only. Normal benchmark runs never read pixels back.
        let mut snapshot_metrics = std::env::args_os().any(|a| a == "--snapshot-performance");
        let metrics_captured = Rc::new(Cell::new(!snapshot_metrics));
        let captured = metrics_captured.clone();
        if snapshot_metrics {
            if capture
                || self.interactive
                || to - from <= 3000.
                || std::env::args_os().any(|a| a == "--match-surfaces")
            {
                return Err(
                    "Performance evidence requires a live trace longer than three seconds".into(),
                );
            }
            ui.global::<crate::bindings::Preferences>()
                .set_overlay(true);
        }
        let grid_window = self.grid_window.clone();
        let raster_still = self.raster_still;
        let published = self.published.clone();
        let interactive = self.interactive;
        // Keep the normal app chrome at the requested --capture --size
        // for UI comparisons. Performance probes still own their surface.
        let workspace = capture && std::env::args_os().any(|a| a == "--capture");
        let populated = workspace && !grid && std::env::args_os().any(|a| a == "--snapshot-search");
        if populated {
            crate::workflows::seed_trace_search(
                map,
                recordings.first().ok_or("Missing search recording")?,
                recordings.get(2),
            )?;
        }
        let require_cover = populated && recordings.len() == 3;
        let mut pending_search: Option<(std::path::PathBuf, Instant)> = None;
        if std::env::args_os().any(|a| a == "--match-surfaces") {
            if with_audio || interactive {
                return Err("Matched surfaces require a muted, automated run without media".into());
            }
            ui.global::<Player>().set_matched_surface(true);
            let (width, height) = crate::viewer::dimensions(0);
            ui.window()
                .set_size(slint::PhysicalSize::new(width, height));
            ui.window().set_position(slint::PhysicalPosition::new(0, 0));
        } else if !workspace {
            ui.window().set_size(slint::PhysicalSize::new(1150, 733));
        }
        ui.global::<Player>().set_immersive(!workspace);
        let dark = workspace && !std::env::args_os().any(|a| a == "--light");
        ui.global::<crate::bindings::ThemeState>()
            .set_choice(if dark { 1 } else { 2 });
        let audio = self.audio.clone();
        ui.global::<Player>()
            .set_muted(!std::env::args_os().any(|a| a == "--audible"));
        ui.set_route("replay-viewer".into());
        crate::viewer::fixture(ui, map.into(), recordings.iter().map(Into::into).collect())?;
        let weak = ui.as_weak();
        let ok = self.finished.clone();
        let passed = ok.clone();
        let timer = Timer::default();
        if interactive {
            let seek = Timer::default();
            let seek = Rc::new(seek);
            let handle = Rc::downgrade(&seek);
            seek.start(TimerMode::Repeated, Duration::from_millis(25), move || {
                let Some(ui) = weak.upgrade() else { return };
                let p = ui.global::<Player>();
                if p.get_loading() {
                    return;
                }
                if let Some(timer) = handle.upgrade() {
                    timer.stop();
                }
                if p.get_duration() > 0. {
                    p.invoke_seek(from);
                    p.set_linked(grid);
                    eprintln!("Interactive replay ready");
                } else {
                    eprintln!("Cannot load interactive replay");
                }
            });
            ui.run()?;
            return Ok(());
        }
        let test_unlimited = std::env::args_os().any(|a| a == "--test-unlimited");
        let mut started = false;
        let mut prepared = None;
        let mut returning = capture && std::env::args_os().any(|a| a == "--return-seek");
        let full_grid = grid && std::env::args_os().any(|a| a == "--full-grid");
        let mut still_target = from;
        let start = Instant::now();
        let rows = self.rows.clone();
        timer.start(TimerMode::Repeated, Duration::from_millis(12), move || {
            let Some(ui) = weak.upgrade() else { return };
            let p = ui.global::<Player>();
            if passed.get() {
                return;
            }
            if let Some((dir, since)) = &pending_search {
                let artwork = p
                    .get_library_covers()
                    .row_data(0)
                    .is_some_and(|cover| cover.size().width > 0);
                let stats = p
                    .get_library_summaries()
                    .row_data(0)
                    .is_some_and(|row| !row.stats.is_empty());
                let rows = p.get_library_rows().row_count();
                if since.elapsed() > Duration::from_secs(25) {
                    eprintln!(
                        "Incomplete search capture rows={rows} artwork={artwork} stats={stats}"
                    );
                } else if p.get_library_busy() || rows == 0 || (require_cover && !artwork) || !stats
                {
                    return;
                } else if let Err(e) = crate::smoke::capture(&ui, dir, "search") {
                    eprintln!("Search snapshot failed {e}");
                } else {
                    eprintln!("Search verified rows={rows} artwork={artwork} stats={stats}");
                    eprintln!("Evidence {}", dir.display());
                    passed.set(true);
                }
                let _ = slint::quit_event_loop();
                return;
            }
            let playback = if started {
                (to.min(p.get_duration()) - from).max(0.)
            } else {
                0.
            };
            if start.elapsed().as_secs_f32() > playback / 1000. + 15. {
                eprintln!("Timed out waiting for replay draws");
                let _ = slint::quit_event_loop();
                return;
            }
            if p.get_loading() {
                return;
            }
            if p.get_duration() <= from {
                eprintln!("Failed to load fixture or start beyond chart end");
                let _ = slint::quit_event_loop();
                return;
            }
            if with_audio {
                match audio.get().status {
                    crate::audio::AudioStatus::Ready => {}
                    crate::audio::AudioStatus::Failed(e) => {
                        eprintln!("Audio failed {e}");
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    _ => return,
                }
            }
            // A key or focus change during setup must not turn a still into a
            // moving trace that can never reach the requested exact timestamp.
            if !started && prepared.is_some() && (p.get_playing() || p.get_time() != still_target) {
                p.set_playing(false);
                p.invoke_seek(still_target);
                return;
            }
            if started && snapshot_metrics && p.get_time() >= from + 3000. {
                snapshot_metrics = false;
                if !ui.global::<crate::bindings::Preferences>().get_overlay() {
                    eprintln!("Performance overlay disabled during evidence capture");
                    let _ = slint::quit_event_loop();
                    return;
                }
                match tempfile::Builder::new()
                    .prefix("toolbox-metrics-")
                    .tempdir()
                {
                    Ok(dir) => {
                        let dir = dir.keep();
                        let snapshot = || -> Result<(), Box<dyn std::error::Error>> {
                            crate::smoke::capture(&ui, &dir, "performance")?;
                            if grid {
                                use crate::bindings::MetricsState;
                                use slint::Model;
                                let linked = grid_window
                                    .borrow()
                                    .as_ref()
                                    .and_then(slint::Weak::upgrade)
                                    .ok_or("Missing linked viewer")?;
                                let state = linked.global::<MetricsState>();
                                let lines = state.get_lines();
                                let active = lines.row_data(0).is_some_and(|v| {
                                    v.strip_suffix(" FPS")
                                        .and_then(|n| n.parse::<f64>().ok())
                                        .is_some_and(|fps| fps > 0.)
                                });
                                let draw = lines.row_data(2).is_some_and(|v| v.ends_with(" ms"));
                                if !linked.get_show_metrics()
                                    || !active
                                    || !draw
                                    || state.get_render_api()
                                        != ui.global::<MetricsState>().get_render_api()
                                {
                                    return Err("Missing live linked metrics".into());
                                }
                                crate::smoke::capture(&linked, &dir, "performance-grid")?;
                            }
                            Ok(())
                        };
                        match snapshot() {
                            Ok(()) => {
                                captured.set(true);
                                eprintln!("Performance evidence {}", dir.display());
                            }
                            Err(error) => eprintln!("Performance capture failed {error}"),
                        }
                    }
                    Err(error) => eprintln!("Performance capture failed {error}"),
                }
            }
            if !started {
                let Some(ready_since): Option<Instant> = prepared else {
                    p.set_linked(grid);
                    if returning {
                        still_target = (from + 900.).min(p.get_duration() - 1.);
                    }
                    p.invoke_seek(still_target);
                    prepared = Some(Instant::now());
                    return;
                };
                if grid && (!p.get_compare() || !p.get_linked()) {
                    eprintln!("Comparison window unavailable");
                    let _ = slint::quit_event_loop();
                    return;
                }
                if raster_still {
                    if published.get() != Some((still_target, grid)) {
                        return;
                    }
                } else if !rows.borrow().last().is_some_and(|r| {
                    r.chart == still_target
                        && r.views == if grid { 5 } else { 1 }
                        && r.main != 0
                        && (!grid || r.grid != 0)
                }) {
                    return;
                }
                if returning {
                    returning = false;
                    eprintln!("Return seek {} to {}", still_target, from);
                    still_target = from;
                    p.invoke_seek(from);
                    prepared = Some(Instant::now());
                    return;
                }
                if capture && ready_since.elapsed() < Duration::from_millis(600) {
                    return;
                }
                eprintln!(
                    "Start frame ready after {} us",
                    ready_since.elapsed().as_micros()
                );
                if full_grid {
                    let size = grid_window
                        .borrow()
                        .as_ref()
                        .and_then(slint::Weak::upgrade)
                        .map(|w| w.window().size());
                    if size != Some(slint::PhysicalSize::new(1920, 1080)) {
                        eprintln!("Unexpected full grid {size:?}");
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    eprintln!(
                        "Full grid 1920x1080 HUD={} GPU HUD={}",
                        ui.global::<crate::bindings::ViewerOptions>().get_show_hud(),
                        p.get_gpu_hud()
                    );
                }
                if p.get_matched_surface() {
                    let linked = grid_window.borrow().as_ref().and_then(slint::Weak::upgrade);
                    let main = ui.window().size();
                    let size = linked.as_ref().map(|w| w.window().size());
                    eprintln!(
                        "Matched main {main:?} {:?} grid {size:?} {:?}",
                        ui.window().position(),
                        linked.as_ref().map(|w| w.window().position())
                    );
                    let (width, height) = crate::viewer::dimensions(0);
                    if main != slint::PhysicalSize::new(width, height)
                        || (grid && size != Some(slint::PhysicalSize::new(1920, 1080)))
                    {
                        eprintln!("Unexpected surface dimensions");
                        let _ = slint::quit_event_loop();
                        return;
                    }
                }
                if capture {
                    let mut snapshot = || -> Result<(), Box<dyn std::error::Error>> {
                        let dir = tempfile::Builder::new()
                            .prefix("toolbox-seek-")
                            .tempdir()?
                            .keep();
                        crate::smoke::capture(&ui, &dir, "main")?;
                        if workspace && !grid {
                            ui.set_viewer_section("options".into());
                            crate::smoke::capture(&ui, &dir, "options")?;
                            ui.set_viewer_section("compare".into());
                            crate::smoke::capture(&ui, &dir, "windows")?;
                            ui.set_viewer_section("viewer".into());
                            p.invoke_browse(0);
                            if populated {
                                pending_search = Some((dir, Instant::now()));
                                return Ok(());
                            }
                            crate::smoke::capture(&ui, &dir, "search")?;
                        }
                        if grid {
                            let linked = grid_window
                                .borrow()
                                .as_ref()
                                .and_then(slint::Weak::upgrade)
                                .ok_or("Missing linked viewer")?;
                            crate::smoke::capture(&linked, &dir, "grid")?;
                        }
                        eprintln!("Evidence {}", dir.display());
                        Ok(())
                    };
                    match snapshot() {
                        Ok(()) if pending_search.is_some() => return,
                        Ok(()) => passed.set(true),
                        Err(e) => eprintln!("Snapshot failed {e}"),
                    }
                    let _ = slint::quit_event_loop();
                    return;
                }
                if test_unlimited {
                    // Exercise the same focused key bindings as the viewer, on
                    // a temporary trace profile. Fail if either window ignores it.
                    let options = ui.global::<crate::bindings::ViewerOptions>();
                    let f8 = slint::platform::Key::F8;
                    if options.get_unlimited() || !options.get_gpu_available() {
                        eprintln!("Expected a default GPU viewer before testing F8");
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    crate::smoke::key(&ui, f8.into());
                    if !options.get_unlimited() {
                        eprintln!("Main window did not turn on Unlimited FPS");
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    if grid {
                        let linked = grid_window.borrow().as_ref().and_then(slint::Weak::upgrade);
                        let Some(linked) = linked else {
                            let _ = slint::quit_event_loop();
                            return;
                        };
                        for expected in [false, true] {
                            crate::smoke::key(&linked, f8.into());
                            if options.get_unlimited() != expected {
                                eprintln!("Linked F8 did not update the main setting");
                                let _ = slint::quit_event_loop();
                                return;
                            }
                        }
                    }
                    eprintln!("Unlimited FPS keyboard check passed grid={grid}");
                }
                p.set_playing(true);
                started = true;
            } else if p.get_time() >= to.min(p.get_duration()) {
                p.set_playing(false);
                let rows = rows.borrow();
                if let Some(row) = rows.last()
                    && row.chart >= to.min(p.get_duration())
                    && row.main > 0
                    && (!grid || row.grid > 0)
                {
                    passed.set(true);
                    let _ = slint::quit_event_loop();
                }
            }
        });
        ui.run()?;
        timer.stop();
        println!(
            "frame,chart_ms,views,submitted_us,main_after_render_us,grid_after_render_us,drift_ms,corrections,pump_us,encode_start_us,audio_observation,seek_requested,seek_applied,residual_ms,main_present,grid_present"
        );
        let rows = self.rows.borrow();
        if let (Some(first), Some(last)) = (
            rows.iter().find(|r| r.chart >= from + 250.),
            rows.iter().rev().find(|r| r.chart < to),
        ) {
            for (index, times) in self.redraws.borrow().iter().enumerate() {
                let begin = times.partition_point(|&t| u128::from(t) < first.submit);
                let end = times.partition_point(|&t| u128::from(t) < last.submit);
                if end <= begin + 1 {
                    continue;
                }
                let times = &times[begin..end];
                let mut gaps: Vec<_> = times.windows(2).map(|p| p[1] - p[0]).collect();
                gaps.sort_unstable();
                let fps = gaps.len() as f64 * 1_000_000.
                    / (times[times.len() - 1] - times[0]).max(1) as f64;
                eprintln!(
                    "Window callbacks {}",
                    serde_json::json!({
                        "grid": index == 1, "count": times.len(), "fps": fps,
                        "p99Us": gaps[(gaps.len()*99).div_ceil(100)-1],
                        "maxUs": gaps.last(), "over33ms": gaps.iter().filter(|&&t| t > 33000).count()
                    })
                );
            }
        }
        for (i, r) in rows.iter().enumerate() {
            println!(
                "{i},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                r.chart,
                r.views,
                r.submit,
                r.main,
                r.grid,
                r.telemetry.drift_ms,
                r.telemetry.corrections,
                r.pump,
                r.encode,
                r.telemetry.observations,
                r.telemetry.requested_seek,
                r.telemetry.applied_seek,
                r.telemetry.residual_ms,
                r.modes[0],
                r.modes[1]
            );
        }
        if !metrics_captured.get() {
            return Err("Missing performance overlay snapshot".into());
        }
        if !ok.get() || (!capture && rows.len() < 2) {
            return Err("Missing replay redraws".into());
        }
        Ok(())
    }
}
