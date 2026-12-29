//! Per-window diagnostics with persisted options and session-only recordings. Render hooks never call back into Slint.
use crate::{
    Toolbox,
    bindings::{LinkedViewer, MetricsState},
};
use serde::Serialize;
use slint::{Color, ComponentHandle, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const TICK: Duration = Duration::from_millis(250);
const STUTTER: Duration = Duration::from_millis(50);
const LIMIT: usize = 120;
const MAX_INTERVALS: usize = 4096;

#[derive(Default)]
struct Times {
    recent: VecDeque<Duration>,
    peak: Option<Duration>,
}

impl Times {
    fn add(&mut self, value: Duration) {
        self.peak = Some(self.peak.map_or(value, |old| old.max(value)));
        if self.recent.len() == MAX_INTERVALS {
            self.recent.pop_front();
        }
        self.recent.push_back(value);
    }

    fn take(&mut self) -> Timing {
        let n = self.recent.len();
        let (p95_ms, p99_ms) = if n == 0 {
            (None, None)
        } else {
            let rank95 = (95 * n).div_ceil(100) - 1;
            let rank99 = (99 * n).div_ceil(100) - 1;
            let (_, p95, tail) = self.recent.make_contiguous().select_nth_unstable(rank95);
            let p99 = if rank99 == rank95 {
                *p95
            } else {
                *tail.select_nth_unstable(rank99 - rank95 - 1).1
            };
            (Some(ms(*p95)), Some(ms(p99)))
        };
        self.recent.clear();
        Timing {
            p95_ms,
            p99_ms,
            max_ms: self.peak.take().map(ms),
        }
    }
}

fn ms(value: Duration) -> f64 {
    value.as_secs_f64() * 1000.
}

#[derive(Serialize)]
struct Timing {
    p95_ms: Option<f64>,
    p99_ms: Option<f64>,
    max_ms: Option<f64>,
}

#[derive(Default)]
struct Bucket {
    frames: u64,
    gap: Times,
    stutters: u32,
    draw: Times,
    delay: Times,
    last: Option<Instant>,
}

impl Bucket {
    fn frame(&mut self, now: Instant, draw: Option<Duration>) {
        self.frames += 1;
        if let Some(last) = self.last.replace(now) {
            let gap = now.duration_since(last);
            self.gap.add(gap);
            if gap > STUTTER {
                self.stutters = self.stutters.saturating_add(1);
            }
        }
        if let Some(duration) = draw {
            self.draw.add(duration);
        }
    }

    fn sample(
        &mut self,
        elapsed: Duration,
        observed: bool,
        size: slint::PhysicalSize,
        host: Host,
    ) -> Sample {
        let frames = std::mem::take(&mut self.frames);
        Sample {
            interval_ms: ms(elapsed),
            fps: (observed && !elapsed.is_zero()).then(|| frames as f64 / elapsed.as_secs_f64()),
            stutters: self.gap.peak.map(|_| std::mem::take(&mut self.stutters)),
            gap: self.gap.take(),
            draw: self.draw.take(),
            delay: self.delay.take(),
            width: size.width,
            height: size.height,
            host,
        }
    }
}

// The main winit window and its rendering notifier share the event-loop thread.
// Keep separate windows for UI refresh and one-second recording.
#[derive(Default)]
struct Counters {
    observed: bool,
    before: Option<Instant>,
    display: Option<Bucket>,
    capture: Option<Bucket>,
}

thread_local! {
    static COUNTERS: RefCell<Counters> = RefCell::default();
    // Both windows share one process and UI thread. Only sample the PID once.
    static HOST: RefCell<HostSampler> = RefCell::default();
}

impl Counters {
    fn rendering(&mut self) {
        if self.display.is_some() || self.capture.is_some() {
            self.before = Some(Instant::now());
        }
    }

    fn rendered(&mut self) {
        self.observed = true;
        if self.display.is_none() && self.capture.is_none() {
            return;
        }
        let now = Instant::now();
        let draw = self.before.take().map(|start| now.duration_since(start));
        for bucket in [&mut self.display, &mut self.capture].into_iter().flatten() {
            bucket.frame(now, draw);
        }
    }
}

pub(crate) fn rendering() {
    COUNTERS.with_borrow_mut(Counters::rendering);
}

pub(crate) fn rendered() {
    COUNTERS.with_borrow_mut(Counters::rendered);
}

#[derive(Default, Clone, Copy, Serialize)]
struct Host {
    resident_bytes: Option<u64>,
    cpu_percent: Option<f64>,
    private_bytes: Option<u64>,
}

type Reading = (Instant, u64, Host);

// Only query our PID. Never enumerate process trees, names or command lines.
fn read_host() -> Option<Reading> {
    let pid = Pid::from_u32(std::process::id());
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_memory()
            .with_cpu(),
    );
    let process = system.process(pid)?;
    Some((
        Instant::now(),
        process.accumulated_cpu_time(),
        Host {
            resident_bytes: Some(process.memory()).filter(|v| *v > 0),
            cpu_percent: None,
            // Other platforms report virtual address space here, not private commit.
            private_bytes: cfg!(windows)
                .then(|| process.virtual_memory())
                .filter(|v| *v > 0),
        },
    ))
}

#[derive(Default)]
struct HostSampler {
    worker: Option<JoinHandle<Option<Reading>>>,
    last: Option<Reading>,
    attempted: Option<Instant>,
}

impl HostSampler {
    fn poll(&mut self, now: Instant) -> Host {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            let mut next = self.worker.take().and_then(|job| job.join().ok().flatten());
            if let (Some((prev, cpu, _)), Some((at, total, host))) = (self.last, &mut next) {
                let elapsed = ms(at.duration_since(prev));
                if elapsed > 0. {
                    host.cpu_percent = total
                        .checked_sub(cpu)
                        .map(|delta| delta as f64 * 100. / elapsed);
                }
            }
            self.last = next;
        }
        if self.worker.is_none()
            && self
                .attempted
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(2))
        {
            self.attempted = Some(now);
            self.worker = thread::Builder::new().spawn(read_host).ok();
        }
        self.last
            .filter(|(at, _, _)| now.duration_since(*at) <= Duration::from_secs(4))
            .map_or_else(Host::default, |(_, _, host)| host)
    }
}

#[derive(Serialize)]
struct Sample {
    interval_ms: f64,
    fps: Option<f64>,
    gap: Timing,
    stutters: Option<u32>,
    draw: Timing,
    delay: Timing,
    width: u32,
    height: u32,
    host: Host,
}

fn value(n: Option<f64>, unit: &str) -> String {
    n.map_or_else(|| "—".into(), |v| format!("{v:.1}{unit}"))
}

fn memory(n: Option<u64>) -> String {
    value(n.map(|v| v as f64 / 1048576.), " MiB")
}

impl Sample {
    fn lines(&self) -> [String; 8] {
        [
            format!("{} FPS", value(self.fps, "")),
            format!(
                "Frame p95  {}\nFrame p99  {}\nStutters >50 ms  {}",
                value(self.gap.p95_ms, " ms"),
                value(self.gap.p99_ms, " ms"),
                self.stutters.map_or_else(|| "—".into(), |n| n.to_string())
            ),
            format!("Draw p95  {}", value(self.draw.p95_ms, " ms")),
            format!("Timer p95  {}", value(self.delay.p95_ms, " ms")),
            format!("{} × {} px", self.width, self.height),
            format!("Host RAM  {}", memory(self.host.resident_bytes)),
            format!("Host CPU  {}", value(self.host.cpu_percent, "%")),
            format!("Commit  {}", memory(self.host.private_bytes)),
        ]
    }
}

#[derive(Default)]
struct Session {
    last_tick: Option<Instant>,
    display: Option<Instant>,
    deadline: Option<Instant>,
    period: Option<Instant>,
    samples: Vec<Sample>,
}

impl Session {
    fn plot(&self, state: &MetricsState<'_>, metric: i32) {
        let unit = match metric {
            3 | 5 => " MiB",
            4 => "%",
            6 => " FPS",
            _ => " ms",
        };
        let values: Vec<_> = self
            .samples
            .iter()
            .map(|s| match metric {
                1 => s.draw.max_ms,
                2 => s.delay.max_ms,
                3 => s.host.resident_bytes.map(|v| v as f64 / 1048576.),
                4 => s.host.cpu_percent,
                5 => s.host.private_bytes.map(|v| v as f64 / 1048576.),
                6 => s.fps,
                7 => s.gap.p95_ms,
                8 => s.gap.p99_ms,
                9 => s.stutters.map(f64::from),
                _ => s.gap.max_ms,
            })
            .collect();
        let low = values.iter().flatten().copied().reduce(f64::min);
        let high = values.iter().flatten().copied().reduce(f64::max);
        let selected = values
            .get(state.get_selected().saturating_sub(1) as usize)
            .copied()
            .flatten();
        let reading = |n: Option<f64>| {
            if metric == 9 {
                n.map_or_else(|| "—".into(), |v| format!("{v:.0}"))
            } else {
                value(n, unit)
            }
        };
        state.set_range_label(
            format!(
                "Range · {} – {}    Selected · {}",
                reading(low),
                reading(high),
                reading(selected)
            )
            .into(),
        );
        let floor = low.unwrap_or_default();
        let span = high.unwrap_or_default() - floor;
        let bars: Vec<f32> = values
            .into_iter()
            .map(|v| {
                v.map_or(-1., |v| {
                    if span > 0. {
                        ((v - floor) / span) as f32
                    } else if v > 0. {
                        1.
                    } else {
                        0.
                    }
                })
            })
            .collect();
        state.set_trend(Rc::new(VecModel::from(bars)).into());
    }

    fn inspect(&self, state: &MetricsState<'_>, index: i32) {
        let i = index.saturating_sub(1) as usize;
        if let Some(sample) = self.samples.get(i) {
            let seconds = self.samples[..=i]
                .iter()
                .map(|s| s.interval_ms)
                .sum::<f64>()
                / 1000.;
            state.set_selected(index);
            self.plot(state, state.get_metric());
            state.set_point(
                format!(
                    "Sample {index} · At {seconds:.1} s\n{}",
                    sample.lines().join(" · ").replace('\n', " · ")
                )
                .into(),
            );
        }
    }

    fn finish(&mut self, state: &MetricsState<'_>) {
        self.deadline = None;
        self.period = None;
        COUNTERS.with_borrow_mut(|c| c.capture = None);
        state.set_remaining(0);
        state.set_samples(self.samples.len() as i32);
        let peak = |f: fn(&Sample) -> Option<f64>| {
            value(self.samples.iter().filter_map(f).reduce(f64::max), " ms")
        };
        let ram = self
            .samples
            .iter()
            .filter_map(|s| s.host.resident_bytes)
            .max();
        let commit = self
            .samples
            .iter()
            .filter_map(|s| s.host.private_bytes)
            .max();
        let stutters = self
            .samples
            .iter()
            .filter_map(|s| s.stutters.map(u64::from))
            .reduce(|a, b| a + b);
        state.set_summary(format!(
            "Longest frame gap · {}    Peak frame p99 · {}\nStutters >50 ms · {}    Slowest draw · {}\nLongest timer delay · {}    Peak host RAM · {}    Peak commit · {}",
            peak(|s| s.gap.max_ms), peak(|s| s.gap.p99_ms),
            stutters.map_or_else(|| "—".into(), |n| n.to_string()), peak(|s| s.draw.max_ms), peak(|s| s.delay.max_ms), memory(ram), memory(commit)
        ).into());
        self.inspect(state, 1);
    }

    fn reset(&mut self, state: &MetricsState<'_>) {
        self.samples.clear();
        state.set_trend(Default::default());
        state.set_range_label(Default::default());
        state.set_samples(0);
        state.set_selected(1);
        state.set_summary(Default::default());
        state.set_point(Default::default());
        state.set_status(Default::default());
    }

    fn record(&mut self, ui: &Toolbox) {
        let state = ui.global::<MetricsState>();
        let now = Instant::now();
        if self.deadline.is_some() {
            COUNTERS.with(|c| self.update(&state, ui.window().size(), c, now, true));
            return;
        }
        self.reset(&state);
        let seconds = [10, 30, 60, 120][state.get_duration_index().clamp(0, 3) as usize];
        self.deadline = Some(now + Duration::from_secs(seconds));
        self.period = Some(now);
        HOST.with_borrow_mut(|host| host.poll(now));
        COUNTERS.with_borrow_mut(|c| c.capture = Some(Bucket::default()));
        state.set_remaining(seconds as i32);
    }

    fn tick(
        &mut self,
        state: &MetricsState<'_>,
        window: &slint::Window,
        counters: &RefCell<Counters>,
        active: bool,
    ) {
        if active {
            self.update(state, window.size(), counters, Instant::now(), false);
        } else {
            self.last_tick = None;
            self.display = None;
            let mut c = counters.borrow_mut();
            c.display = None;
            c.before = None;
            state.set_lines(Default::default());
        }
    }

    fn update(
        &mut self,
        state: &MetricsState<'_>,
        size: slint::PhysicalSize,
        counters: &RefCell<Counters>,
        now: Instant,
        stop: bool,
    ) {
        let host =
            if self.deadline.is_some() || state.get_cpu() || state.get_host() || state.get_commit()
            {
                HOST.with_borrow_mut(|host| host.poll(now))
            } else {
                Host::default()
            };
        let refresh =
            Duration::from_millis([500, 1000, 2000][state.get_refresh().clamp(0, 2) as usize]);
        let display = self.display.get_or_insert(now);
        let elapsed = now.duration_since(*display);
        let delay = self
            .last_tick
            .replace(now)
            .map(|t| now.duration_since(t).saturating_sub(TICK));
        let mut done = false;
        {
            let mut counters = counters.borrow_mut();
            let c = &mut *counters;
            let observed = c.observed;
            let live = c.display.get_or_insert_default();
            if let Some(d) = delay.filter(|_| !stop) {
                live.delay.add(d);
                if let Some(capture) = &mut c.capture {
                    capture.delay.add(d);
                }
            }
            if elapsed >= refresh {
                let lines = live
                    .sample(elapsed, observed, size, host)
                    .lines()
                    .map(SharedString::from);
                state.set_lines(Rc::new(VecModel::from(Vec::from(lines))).into());
                *display = now;
            }
            if let (Some(end), Some(start), Some(capture)) =
                (self.deadline, self.period, &mut c.capture)
            {
                let left = end.saturating_duration_since(now);
                let duration = now.duration_since(start);
                done = stop || left.is_zero();
                if (done || duration >= Duration::from_secs(1))
                    && !duration.is_zero()
                    && self.samples.len() < LIMIT
                {
                    self.samples
                        .push(capture.sample(duration, observed, size, host));
                    self.period = Some(now);
                }
                let remaining = left.as_secs_f64().ceil() as i32;
                if !done && remaining != state.get_remaining() {
                    state.set_remaining(remaining);
                }
            }
        }
        if done {
            self.finish(state);
        }
    }
}

fn colors(text: &str) -> Option<(Color, Color)> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = rgb.to_be_bytes();
    let linear = |channel: u8| {
        let c = f64::from(channel) / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lightness = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    let bg = if lightness > 0.179 { 0 } else { 255 };
    Some((Color::from_rgb_u8(r, g, b), Color::from_rgb_u8(bg, bg, bg)))
}

/// Slint globals belong to a single top-level component. Mirror preferences
/// only at overlay refresh time. Each linked window owns its samples and is
/// never included in the main window's profiler recording.
pub(crate) fn connect_linked(
    main: &Toolbox,
    linked: &LinkedViewer,
) -> impl Fn(&slint::RenderingState) + use<> {
    let counters = Rc::new(RefCell::new(Counters::default()));
    let samples = counters.clone();
    let session = RefCell::new(Session::default());
    let host = main.as_weak();
    let remote = linked.as_weak();
    linked.global::<MetricsState>().on_tick(move |active| {
        let (Some(main), Some(linked)) = (host.upgrade(), remote.upgrade()) else {
            return;
        };
        let state = linked.global::<MetricsState>();
        if active {
            let source = main.global::<MetricsState>();
            state.set_render_api(source.get_render_api());
            state.set_replay_raster(source.get_replay_raster());
            state.set_corner(source.get_corner());
            state.set_size(source.get_size());
            state.set_refresh(source.get_refresh());
            state.set_automatic(source.get_automatic());
            state.set_foreground(source.get_foreground());
            state.set_backdrop(source.get_backdrop());
            state.set_fps(source.get_fps());
            state.set_pacing(source.get_pacing());
            state.set_paint(source.get_paint());
            state.set_latency(source.get_latency());
            state.set_pixels(source.get_pixels());
            state.set_host(source.get_host());
            state.set_cpu(source.get_cpu());
            state.set_commit(source.get_commit());
        }
        session
            .borrow_mut()
            .tick(&state, linked.window(), &samples, active);
    });
    move |phase| match phase {
        slint::RenderingState::BeforeRendering => counters.borrow_mut().rendering(),
        slint::RenderingState::AfterRendering => counters.borrow_mut().rendered(),
        _ => {}
    }
}

/// Retain this timer until the event loop exits, then drop it before the window.
pub(crate) fn connect(ui: &Toolbox) -> slint::Timer {
    let session = Rc::new(RefCell::new(Session::default()));
    let state = ui.global::<MetricsState>();
    let weak = ui.as_weak();
    state.on_tint(move |hex| {
        if let Some(ui) = weak.upgrade() {
            let state = ui.global::<MetricsState>();
            let pair = colors(hex.as_str());
            state.set_invalid(pair.is_none());
            if let Some((fg, bg)) = pair {
                state.set_foreground(fg);
                state.set_backdrop(bg);
            }
        }
    });
    let weak = ui.as_weak();
    let data = Rc::clone(&session);
    state.on_tick(move |active| {
        if let Some(ui) = weak.upgrade() {
            COUNTERS.with(|c| {
                data.borrow_mut()
                    .tick(&ui.global::<MetricsState>(), ui.window(), c, active)
            });
        }
    });
    let weak = ui.as_weak();
    let data = Rc::clone(&session);
    state.on_record(move || {
        if let Some(ui) = weak.upgrade() {
            data.borrow_mut().record(&ui);
        }
    });
    let weak = ui.as_weak();
    let data = Rc::clone(&session);
    state.on_clear(move || {
        if let Some(ui) = weak.upgrade() {
            data.borrow_mut().reset(&ui.global::<MetricsState>());
        }
    });
    let weak = ui.as_weak();
    let data = Rc::clone(&session);
    state.on_plot(move |metric| {
        if let Some(ui) = weak.upgrade() {
            data.borrow().plot(&ui.global::<MetricsState>(), metric);
        }
    });
    let weak = ui.as_weak();
    let data = Rc::clone(&session);
    state.on_inspect(move |index| {
        if let Some(ui) = weak.upgrade() {
            data.borrow().inspect(&ui.global::<MetricsState>(), index);
        }
    });
    let weak = ui.as_weak();
    state.on_copy_profile(move || {
        if let Some(ui) = weak.upgrade() {
            let data = session.borrow();
            let profile = serde_json::json!({"schema":"native-1", "stutter_gap_over_ms": STUTTER.as_millis(), "samples": &data.samples});
            let copied =
                arboard::Clipboard::new().and_then(|mut clip| clip.set_text(profile.to_string()));
            ui.global::<MetricsState>().set_status(if copied.is_ok() {
                "Profile copied as JSON.".into()
            } else {
                "Clipboard unavailable. Try again.".into()
            });
        }
    });
    options::restore(ui)
}

// Preferences are shared by the native hosts. The profiler and the visibility
// toggle belong to Session and Preferences respectively, never this sidecar.
mod options {
    use super::{MetricsState, Toolbox};
    use serde::{Deserialize, Serialize};
    use slint::{ComponentHandle, Timer, TimerMode};
    use std::{
        io::{self, Write},
        path::{Path, PathBuf},
        thread::{self, JoinHandle},
        time::Duration,
    };

    const FILE: &str = "overlay-options-v1.json";
    const LOCK: &str = "overlay-options-v1.lock";
    const MAX_BYTES: usize = 4096;
    const UNAVAILABLE: &str = "Could not load overlay options. Changes apply to this window only.";

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    struct Options {
        corner: i32,
        size: i32,
        refresh: i32,
        duration: i32,
        automatic: bool,
        rgb: [u8; 3],
        // Same order as Sample::lines. The selection is one nonempty set.
        metrics: [bool; 8],
    }

    impl Options {
        fn capture(ui: &Toolbox) -> Self {
            let state = ui.global::<MetricsState>();
            // Read the committed color, never a partial or invalid text draft.
            let color = state.get_foreground();
            Self {
                corner: state.get_corner(),
                size: state.get_size(),
                refresh: state.get_refresh(),
                duration: state.get_duration_index(),
                automatic: state.get_automatic(),
                rgb: [color.red(), color.green(), color.blue()],
                metrics: [
                    state.get_fps(),
                    state.get_pacing(),
                    state.get_paint(),
                    state.get_latency(),
                    state.get_pixels(),
                    state.get_host(),
                    state.get_cpu(),
                    state.get_commit(),
                ],
            }
        }

        fn apply(self, ui: &Toolbox) {
            let state = ui.global::<MetricsState>();
            state.set_corner(self.corner);
            state.set_size(self.size);
            state.set_refresh(self.refresh);
            state.set_duration_index(self.duration);
            let [r, g, b] = self.rgb;
            state.set_hex(format!("#{r:02x}{g:02x}{b:02x}").into());
            state.invoke_tint(state.get_hex());
            state.set_automatic(self.automatic);
            let [fps, pacing, paint, latency, pixels, host, cpu, commit] = self.metrics;
            state.set_fps(fps);
            state.set_pacing(pacing);
            state.set_paint(paint);
            state.set_latency(latency);
            state.set_pixels(pixels);
            state.set_host(host);
            state.set_cpu(cpu);
            state.set_commit(commit);
        }

        fn validate(self) -> io::Result<Self> {
            if (0..4).contains(&self.corner)
                && (0..4).contains(&self.size)
                && (0..3).contains(&self.refresh)
                && (0..4).contains(&self.duration)
                && self.metrics.contains(&true)
            {
                Ok(self)
            } else {
                Err(io::ErrorKind::InvalidData.into())
            }
        }

        fn merge(self, previous: Self, disk: Self) -> Self {
            fn field<T: PartialEq>(old: T, new: T, disk: T) -> T {
                if old == new { disk } else { new }
            }
            Self {
                corner: field(previous.corner, self.corner, disk.corner),
                size: field(previous.size, self.size, disk.size),
                refresh: field(previous.refresh, self.refresh, disk.refresh),
                duration: field(previous.duration, self.duration, disk.duration),
                automatic: field(previous.automatic, self.automatic, disk.automatic),
                rgb: field(previous.rgb, self.rgb, disk.rgb),
                metrics: field(previous.metrics, self.metrics, disk.metrics),
            }
        }
    }

    fn load(root: &Path) -> io::Result<Option<Options>> {
        if !osu_media::pinned_directory(root) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        match osu_media::read_file(&root.join(FILE), MAX_BYTES) {
            Ok(bytes) => serde_json::from_slice::<Options>(&bytes)?
                .validate()
                .map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn save(root: &Path, previous: Options, next: Options) -> io::Result<()> {
        next.validate()?;
        if !osu_media::pinned_directory(root) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // The lock survives atomic replacement of the settings file.
        let lock = root.join(LOCK);
        let guard = crate::preferences::open_lock(&lock)?;
        guard.try_lock()?;
        let merged = next
            .merge(previous, load(root)?.unwrap_or(previous))
            .validate()?;
        let mut temp = tempfile::NamedTempFile::new_in(root)?;
        temp.write_all(&serde_json::to_vec(&merged)?)?;
        temp.as_file().sync_all()?;
        temp.persist(root.join(FILE))?;
        Ok(())
    }

    struct Writer {
        ui: slint::Weak<Toolbox>,
        root: PathBuf,
        saved: Options,
        pending: Option<(Options, JoinHandle<io::Result<()>>)>,
    }

    impl Writer {
        fn finish(&mut self) -> io::Result<()> {
            if let Some((sent, worker)) = self.pending.take() {
                worker
                    .join()
                    .map_err(|_| io::Error::other("overlay writer stopped"))??;
                self.saved = sent;
            }
            Ok(())
        }

        fn poll(&mut self, next: Options) -> io::Result<()> {
            if self
                .pending
                .as_ref()
                .is_some_and(|(_, job)| !job.is_finished())
            {
                return Ok(());
            }
            self.finish()?;
            if self.saved != next {
                let root = self.root.clone();
                let previous = self.saved;
                let worker = thread::Builder::new()
                    .name("overlay-options".into())
                    .spawn(move || save(&root, previous, next))?;
                self.pending = Some((next, worker));
            }
            Ok(())
        }

        fn flush(&mut self, next: Option<Options>) -> io::Result<()> {
            let result = self.finish();
            let Some(next) = next else {
                return result;
            };
            if next == self.saved {
                return Ok(());
            }
            // Allow another host a short time to release the lock on simultaneous exit.
            for _ in 0..3 {
                match save(&self.root, self.saved, next) {
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    other => return other,
                }
            }
            save(&self.root, self.saved, next)
        }
    }

    impl Drop for Writer {
        fn drop(&mut self) {
            let next = self.ui.upgrade().map(|ui| Options::capture(&ui));
            if self.flush(next).is_err() {
                eprintln!("Could not save overlay options on exit.");
            }
        }
    }

    pub(super) fn restore(ui: &Toolbox) -> Timer {
        let timer = Timer::default();
        let state = ui.global::<MetricsState>();
        let Some(root) = crate::data_root() else {
            state.set_storage_status(UNAVAILABLE.into());
            return timer;
        };
        match load(&root) {
            Ok(Some(options)) => options.apply(ui),
            Ok(None) => (),
            Err(_) => {
                state.set_storage_status(UNAVAILABLE.into());
                return timer;
            }
        }
        let mut writer = Writer {
            ui: ui.as_weak(),
            root,
            saved: Options::capture(ui),
            pending: None,
        };
        let mut retry = 0;
        timer.start(TimerMode::Repeated, Duration::from_millis(400), move || {
            if retry > 0 {
                retry -= 1;
                return;
            }
            let Some(ui) = writer.ui.upgrade() else {
                return;
            };
            let state = ui.global::<MetricsState>();
            if writer.poll(Options::capture(&ui)).is_err() {
                retry = 12;
                state.set_storage_status("Could not save overlay options. Retrying…".into());
            } else if writer.pending.is_none() && !state.get_storage_status().is_empty() {
                state.set_storage_status(Default::default());
            }
        });
        timer
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const INITIAL: Options = Options {
            corner: 0,
            size: 1,
            refresh: 1,
            duration: 1,
            automatic: true,
            rgb: [255; 3],
            metrics: [true, true, true, false, false, false, false, false],
        };

        #[test]
        fn round_trip_and_merge_two_windows() -> io::Result<()> {
            let temp = tempfile::tempdir()?;
            let root = osu_media::selected_directory(temp.path())?;
            assert_eq!(load(&root)?, None);
            let first = Options {
                corner: 3,
                size: 0,
                rgb: [0, 64, 128],
                automatic: false,
                ..INITIAL
            };
            save(&root, INITIAL, first)?;
            assert_eq!(load(&root)?, Some(first));
            let second = Options {
                refresh: 2,
                duration: 3,
                metrics: [true; 8],
                ..INITIAL
            };
            save(&root, INITIAL, second)?;
            assert_eq!(
                load(&root)?,
                Some(Options {
                    refresh: 2,
                    duration: 3,
                    metrics: [true; 8],
                    ..first
                })
            );
            let bytes = std::fs::read(root.join(FILE))?;
            assert!(bytes.len() <= MAX_BYTES);
            let fields = serde_json::from_slice::<serde_json::Value>(&bytes)?;
            assert_eq!(fields.as_object().map(|map| map.len()), Some(7));
            assert!(fields.get("enabled").is_none() && fields.get("samples").is_none());
            Ok(())
        }

        #[test]
        fn invalid_options_never_replace_the_last_file() -> io::Result<()> {
            let temp = tempfile::tempdir()?;
            let root = osu_media::selected_directory(temp.path())?;
            save(&root, INITIAL, INITIAL)?;
            for invalid in [
                Options {
                    refresh: 3,
                    ..INITIAL
                },
                Options {
                    duration: 4,
                    ..INITIAL
                },
                Options {
                    corner: -1,
                    ..INITIAL
                },
                Options { size: 4, ..INITIAL },
                Options {
                    metrics: [false; 8],
                    ..INITIAL
                },
            ] {
                assert!(save(&root, INITIAL, invalid).is_err());
            }
            assert_eq!(load(&root)?, Some(INITIAL));
            let mut unknown = serde_json::to_value(INITIAL)?;
            unknown["samples"] = serde_json::json!([]);
            for bytes in [
                vec![b'{'],
                vec![b' '; MAX_BYTES + 1],
                serde_json::to_vec(&unknown)?,
            ] {
                std::fs::write(root.join(FILE), &bytes)?;
                assert!(load(&root).is_err());
                assert!(save(&root, INITIAL, INITIAL).is_err());
                assert_eq!(std::fs::read(root.join(FILE))?, bytes);
            }
            Ok(())
        }

        #[test]
        fn closing_joins_the_worker_then_saves_the_final_edit() -> io::Result<()> {
            let temp = tempfile::tempdir()?;
            let root = osu_media::selected_directory(temp.path())?;
            let mut writer = Writer {
                ui: slint::Weak::default(),
                root: root.clone(),
                saved: INITIAL,
                pending: None,
            };
            writer.poll(INITIAL)?;
            assert!(writer.pending.is_none() && !root.join(FILE).exists());
            writer.poll(Options {
                corner: 2,
                ..INITIAL
            })?;
            assert!(writer.pending.is_some());
            // Undo the in-flight corner edit and change the refresh rate before the next poll.
            let last = Options {
                refresh: 0,
                ..INITIAL
            };
            writer.flush(Some(last))?;
            assert_eq!(load(&root)?, Some(last));
            Ok(())
        }

        #[test]
        fn busy_lock_defers_writes_until_released() -> io::Result<()> {
            let temp = tempfile::tempdir()?;
            let root = osu_media::selected_directory(temp.path())?;
            std::fs::File::create_new(root.join(LOCK))?;
            let guard = osu_media::open_file(&root.join(LOCK))?;
            guard.try_lock()?;
            assert!(save(&root, INITIAL, INITIAL).is_err());
            assert!(!root.join(FILE).exists());
            drop(guard);
            save(&root, INITIAL, INITIAL)?;
            assert_eq!(load(&root)?, Some(INITIAL));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_window_does_not_count_main_frames_or_reuse_closed_windows() {
        let live = || Counters {
            display: Some(Bucket::default()),
            ..Default::default()
        };
        let mut main = live();
        main.capture = Some(Bucket::default());
        let mut linked = live();
        main.rendering();
        linked.rendering();
        linked.rendered();
        linked.rendering();
        linked.rendered();
        main.rendered();
        assert_eq!(main.display.as_ref().expect("main display").frames, 1);
        assert_eq!(main.capture.as_ref().expect("main recording").frames, 1);
        assert_eq!(linked.display.as_ref().expect("linked display").frames, 2);
        assert_eq!(
            linked
                .display
                .as_ref()
                .expect("linked display")
                .draw
                .recent
                .len(),
            2
        );
        assert!(linked.capture.is_none());
        assert_eq!(live().display.expect("new linked display").frames, 0);
    }

    #[test]
    fn nearest_rank_and_reset() {
        let mut times = Times::default();
        for n in (1..=20).rev() {
            times.add(Duration::from_millis(n));
        }
        let timing = times.take();
        assert_eq!(timing.p95_ms, Some(19.));
        assert_eq!(timing.p99_ms, Some(20.));
        assert_eq!(timing.max_ms, Some(20.));
        assert_eq!(times.take().max_ms, None);
    }

    #[test]
    fn p99_uses_nearest_rank_and_clears_between_intervals() {
        let mut times = Times::default();
        for n in (1..=100).rev() {
            times.add(Duration::from_millis(n));
        }
        let timing = times.take();
        assert_eq!(timing.p95_ms, Some(95.));
        assert_eq!(timing.p99_ms, Some(99.));
        assert_eq!(times.take().p99_ms, None);
    }

    #[test]
    fn stutters_count_only_gaps_above_threshold_across_samples() {
        let mut bucket = Bucket::default();
        let size = slint::PhysicalSize::new(800, 600);
        let sample = |b: &mut Bucket| b.sample(Duration::from_secs(1), true, size, Host::default());
        let start = Instant::now();
        bucket.frame(start, None);
        assert_eq!(sample(&mut bucket).stutters, None);
        bucket.frame(start + STUTTER, None);
        bucket.frame(start + STUTTER * 2 + Duration::from_nanos(1), None);
        assert_eq!(sample(&mut bucket).stutters, Some(1));
        bucket.frame(start + STUTTER * 3, None);
        assert_eq!(sample(&mut bucket).stutters, Some(0));
        assert_eq!(sample(&mut bucket).stutters, None);
    }

    #[test]
    fn bounded_history_retains_peak() {
        let mut times = Times::default();
        times.add(Duration::from_secs(5));
        for _ in 0..MAX_INTERVALS {
            times.add(Duration::from_millis(1));
        }
        assert_eq!(times.recent.len(), MAX_INTERVALS);
        let timing = times.take();
        assert_eq!(timing.max_ms, Some(5000.));
        assert_eq!(timing.p95_ms, Some(1.));
    }

    #[test]
    fn idle_and_missing_are_distinct() {
        let mut bucket = Bucket::default();
        let size = slint::PhysicalSize::new(800, 600);
        let second = Duration::from_secs(1);
        assert_eq!(
            bucket.sample(second, false, size, Host::default()).fps,
            None
        );
        let start = Instant::now();
        bucket.frame(start, None);
        bucket.frame(start + Duration::from_millis(24), None);
        let point = bucket.sample(second, true, size, Host::default());
        assert_eq!(point.fps, Some(2.));
        assert_eq!(point.gap.p95_ms, Some(24.));
        assert_eq!(point.draw.p95_ms, None);
        let idle = bucket.sample(second, true, size, Host::default());
        assert_eq!(idle.fps, Some(0.));
        assert_eq!(idle.gap.max_ms, None);
    }

    #[test]
    fn contrast_uses_linear_channels_and_rejects_invalid_input() {
        let white = Color::from_rgb_u8(255, 255, 255);
        let black = Color::from_rgb_u8(0, 0, 0);
        assert_eq!(colors("#ffffff"), Some((white, black)));
        assert_eq!(colors("#000000"), Some((black, white)));
        assert_eq!(colors("#00zzff"), None);
        assert_eq!(colors("#fff"), None);
    }
}
