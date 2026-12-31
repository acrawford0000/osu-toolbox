//! A worker produces the main playfield alone or a synchronized set
//! of the main playfield and all four linked views. When available, the GPU replay HUD shares the same command
//! buffer and completion fence. Slint samples only finished sets. Visible surfaces keep their own presentation policy.
use super::{Batch, RenderSettings, Session, wgpu};
use crate::replay_native::gpu::RenderSlot;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const SLOTS: usize = 4; // one visible, one ready, two queued
const DEPTH: usize = 2;
type Source = Arc<RwLock<Option<Session>>>;

#[derive(Clone, Copy)]
pub(super) struct Clock {
    pub(super) epoch: u64,
    pub(super) continuous: bool,
    pub(super) chart: f32,
    pub(super) end: f32,
    pub(super) rate: f32,
    pub(super) at: Instant,
    pub(super) cfg: RenderSettings,
}
impl Clock {
    fn accepts(self, frame: &Frame, minimum: f32) -> bool {
        // A late frame can still be the newest available. A fixed age
        // cutoff freezes playback on adapters slower than that cutoff.
        // The epoch changes on seeks, so only monotonic samples from the
        // active transport and settings can replace the displayed frame.
        self.matches(frame.request) && frame.chart > minimum && frame.chart <= self.chart
    }
    fn sample(self, now: Instant) -> f32 {
        (self.chart + now.saturating_duration_since(self.at).as_secs_f32() * 1000. * self.rate)
            .min(self.end)
    }
    fn matches(self, other: Self) -> bool {
        self.epoch == other.epoch
            && self.cfg == other.cfg
            && self.rate == other.rate
            && self.end == other.end
    }
}

struct Frame {
    slot: usize,
    request: Clock,
    chart: f32,
    sampled: Instant,
    images: [Option<wgpu::Texture>; 5],
}

#[derive(Default)]
struct Stats {
    hud: bool,
    completed: u64,
    taken: u64,
    held: u64,
    first: Option<Instant>,
    last: Option<Instant>,
    initial_chart: f32,
    previous_chart: f32,
    repeated: u64,
    gaps: Vec<u64>,
    latency: Vec<u64>,
    age: Vec<u64>,
}
impl Stats {
    fn complete(&mut self, frame: &Frame, now: Instant, trace: bool) {
        if let Some(prev) = self.last {
            self.repeated += u64::from(frame.chart <= self.previous_chart);
            if trace && self.gaps.len() < 300_000 {
                self.gaps.push(now.duration_since(prev).as_micros() as u64);
                self.latency
                    .push(now.duration_since(frame.sampled).as_micros() as u64);
            }
        } else {
            self.first = Some(now);
            self.initial_chart = frame.chart;
        }
        self.previous_chart = frame.chart;
        self.last = Some(now);
        self.completed += 1;
    }
    fn report(&mut self, grid: bool) {
        let (Some(first), Some(last)) = (self.first, self.last) else {
            return;
        };
        if self.gaps.is_empty() {
            return;
        }
        let dist = |values: &mut [u64]| {
            values.sort_unstable();
            let p = |percent: usize| {
                values
                    .get((percent * values.len()).div_ceil(100).saturating_sub(1))
                    .copied()
            };
            serde_json::json!({"n":values.len(),"p50":p(50),"p95":p(95),"p99":p(99),"max":p(100),"over700":values.iter().filter(|&&us|us>1428).count()})
        };
        let seconds = (last - first).as_secs_f64();
        let mut rolling = usize::MAX;
        let mut left = 0;
        let mut elapsed = 0;
        for (i, &gap) in self.gaps.iter().enumerate() {
            elapsed += gap;
            if elapsed >= 1_000_000 {
                while elapsed >= 1_000_000 && left <= i {
                    elapsed -= self.gaps[left];
                    left += 1;
                }
                rolling = rolling.min(i + 2 - left);
            }
        }
        eprintln!(
            "{} GPU {}",
            if grid { "Five-view" } else { "Solo" },
            serde_json::json!({
                "minRollingSecond":(rolling!=usize::MAX).then_some(rolling),"fullHud":self.hud,"completed":self.completed,"repeated":self.repeated,"sampled":self.taken,"held":self.held,
                "firstMs":self.initial_chart,"lastMs":self.previous_chart,
                "seconds":seconds,"fps":(self.completed-1) as f64/seconds.max(1e-6),
                "gapUs":dist(&mut self.gaps),"renderUs":dist(&mut self.latency),"selectedAgeUs":dist(&mut self.age)
            })
        );
    }
}

struct Exchange {
    clock: Clock,
    visible: Option<usize>,
    ready: Option<Frame>,
    stats: Stats,
    stop: bool,
}

// At most one worker can own GPU resources for this UI thread. Closing a
// pop-out never waits for the device. At app shutdown drain the worker before
// the host drains the shared device.
struct Worker {
    state: std::sync::Weak<Mutex<Exchange>>,
    handle: std::thread::JoinHandle<()>,
}
thread_local! {
    static WORKER:std::cell::RefCell<Option<Worker>>=const{std::cell::RefCell::new(None)};
}
pub(crate) fn shutdown() {
    if let Some(worker) = WORKER.take() {
        if let Some(state) = worker.state.upgrade()
            && let Ok(mut exchange) = state.lock()
        {
            exchange.stop = true;
        }
        worker.handle.thread().unpark();
        let _ = worker.handle.join();
    }
}

pub(super) struct Producer {
    grid: bool,
    state: Arc<Mutex<Exchange>>,
    trace: bool,
    thread: std::thread::Thread,
}

impl Producer {
    pub(super) fn retiring() -> bool {
        WORKER.with_borrow(|worker| worker.as_ref().is_some_and(|w| !w.handle.is_finished()))
    }

    pub(super) fn start(
        batch: &Batch,
        source: Source,
        version: Arc<AtomicU64>,
        clock: Clock,
        grid: bool,
        trace: bool,
    ) -> Option<Self> {
        let selected = clock.cfg.views(grid);
        if batch.views.len() < selected.end || Self::retiring() {
            return None;
        }
        shutdown();
        let generation = version.load(Ordering::Acquire);
        let depth = if std::env::args_os().any(|a| a == "--stream-depth=1") {
            1
        } else {
            DEPTH
        };
        let delay = if trace && std::env::args_os().any(|a| a == "--stall-replay") {
            110
        } else if trace && std::env::args_os().any(|a| a == "--slow-replay") {
            30
        } else {
            0
        };
        let mut overlay = batch
            .overlay
            .as_ref()
            .filter(|_| grid)
            .map(|hud| hud.fork(&batch.device));
        let state = Arc::new(Mutex::new(Exchange {
            clock,
            visible: None,
            ready: None,
            stop: false,
            stats: Stats {
                hud: clock.cfg.gpu_hud && overlay.is_some(),
                ..Stats::default()
            },
        }));
        let worker = state.clone();
        let device = batch.device.clone();
        let queue = batch.queue.clone();
        let mut views = batch.views[selected.clone()]
            .iter()
            .map(|v| v.sibling())
            .collect::<Vec<_>>();
        let thread = std::thread::Builder::new()
            .name("replay-frames".into())
            .spawn(move || {
                let mut slots: [[RenderSlot; 5]; SLOTS] = Default::default();
                let mut pending = VecDeque::<(wgpu::SubmissionIndex, Frame)>::with_capacity(DEPTH);
                let mut previous = None::<(Clock, f32)>;
                loop {
                    let Ok(exchange) = worker.lock() else { return };
                    if exchange.stop || version.load(Ordering::Acquire) != generation {
                        return;
                    }
                    let anchor = exchange.clock;
                    let slot = (0..SLOTS).find(|&i| {
                        Some(i) != exchange.visible
                            && exchange.ready.as_ref().is_none_or(|r| r.slot != i)
                            && pending.iter().all(|(_, f)| f.slot != i)
                    });
                    drop(exchange);
                    let now = Instant::now();
                    let t = anchor.sample(now);
                    // One request per UI tick in paced mode. A slow worker
                    // skips superseded requests instead of building a queue.
                    let fresh = anchor.at.elapsed() < Duration::from_millis(50)
                        && previous.is_none_or(|(c, p)| {
                            !c.matches(anchor)
                                || ((anchor.continuous || anchor.at != c.at) && t > p)
                        });
                    if fresh
                        && pending.len()
                            < if anchor.continuous && delay == 0 {
                                depth
                            } else {
                                1
                            }
                        && let Some(slot) = slot
                    {
                        let Ok(current) = source.try_read() else {
                            return;
                        };
                        if version.load(Ordering::Acquire) != generation {
                            return;
                        }
                        let Some(s) = current.as_ref() else { return };
                        let mut encoder =
                            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("Linked replay stream"),
                            });
                        let mut images: [Option<wgpu::Texture>; 5] = Default::default();
                        let mut hud = overlay.as_mut().filter(|_| anchor.cfg.gpu_hud);
                        if let Some(hud) = hud.as_deref_mut()
                            && hud.prepare(&queue, s, t, anchor.cfg).is_none()
                        {
                            return;
                        }
                        // Encoding a cold slider can submit its own cache fill.
                        // Exclude surface changes from the first such submission
                        // through the final one, never during a completion wait.
                        let batch_guard = i_slint_renderer_femtovg::wgpu::offscreen_batch();
                        for (i, view) in selected.clone().zip(&mut views) {
                            view.swap_slot(&mut slots[slot][i]);
                            let Some(image) = Batch::encode_view(
                                view,
                                &mut encoder,
                                s,
                                t,
                                i,
                                anchor.cfg,
                                hud.as_deref(),
                            ) else {
                                return;
                            };
                            view.swap_slot(&mut slots[slot][i]);
                            images[i] = Some(image);
                        }
                        drop(current);
                        let id = queue.submit([encoder.finish()]);
                        drop(batch_guard);
                        pending.push_back((
                            id,
                            Frame {
                                slot,
                                request: anchor,
                                chart: t,
                                sampled: now,
                                images,
                            },
                        ));
                        previous = Some((anchor, t));
                        continue;
                    }
                    if let Some((index, frame)) = pending.pop_front() {
                        // Wait off the UI thread for this exact submission, never for
                        // the queue to empty. This bounds render-ahead to two sets.
                        if device
                            .poll(wgpu::PollType::Wait {
                                submission_index: Some(index),
                                timeout: Some(Duration::from_secs(2)),
                            })
                            .is_err()
                        {
                            return;
                        }
                        // Delay only the replay producer in the isolation check.
                        // No lock or device resources are held across this wait.
                        if delay != 0 {
                            std::thread::sleep(Duration::from_millis(delay));
                        }
                        let completed = Instant::now();
                        let Ok(mut exchange) = worker.lock() else {
                            return;
                        };
                        if exchange.clock.matches(frame.request) && !exchange.stop {
                            exchange.stats.complete(&frame, completed, trace);
                            let old = exchange.ready.replace(frame);
                            drop(exchange);
                            drop(old);
                        }
                    } else {
                        // Producer::take and shutdown wake the worker. No
                        // independent polling is needed while display-paced.
                        if anchor.continuous {
                            std::thread::park_timeout(Duration::from_millis(2));
                        } else {
                            std::thread::park();
                        }
                    }
                }
            })
            .ok()?;
        let wake = thread.thread().clone();
        WORKER.set(Some(Worker {
            state: Arc::downgrade(&state),
            handle: thread,
        }));
        Some(Self {
            grid,
            state,
            thread: wake,
            trace,
        })
    }

    pub(super) fn finished(&self) -> bool {
        WORKER.with_borrow(|worker| worker.as_ref().is_none_or(|w| w.handle.is_finished()))
    }

    pub(super) fn count(&self) -> u64 {
        self.state.lock().map_or(0, |s| s.stats.completed)
    }

    // The host calls this only once both AfterRendering callbacks have fired.
    // Do not return an older set than a synchronous bootstrap or a seek.
    pub(super) fn take(&self, clock: Clock, minimum: f32) -> Option<(f32, Vec<slint::Image>)> {
        let mut exchange = self.state.lock().ok()?;
        exchange.stats.hud &= clock.cfg.gpu_hud;
        exchange.clock = clock;
        self.thread.unpark();
        exchange.stats.held += 1;
        let ready = exchange.ready.take()?;
        if !clock.accepts(&ready, minimum) {
            return None;
        }
        let mut images = Vec::with_capacity(clock.cfg.views(self.grid).len());
        for image in ready.images.into_iter().flatten() {
            images.push(slint::Image::try_from(image).ok()?);
        }
        exchange.visible = Some(ready.slot);
        exchange.stats.taken += 1;
        exchange.stats.held -= 1;
        if self.trace && exchange.stats.age.len() < 300_000 {
            exchange
                .stats
                .age
                .push(ready.sampled.elapsed().as_micros() as u64);
        }
        Some((ready.chart, images))
    }
}
impl Drop for Producer {
    fn drop(&mut self) {
        if let Ok(mut exchange) = self.state.lock() {
            exchange.stop = true;
            if self.trace {
                exchange.stats.report(self.grid);
            }
        }
        self.thread.unpark();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_rejects_old_generations_settings_and_frames() {
        let clock = Clock {
            epoch: 7,
            continuous: true,
            chart: 110.,
            end: 120.,
            rate: 2.,
            at: Instant::now(),
            cfg: RenderSettings {
                solo_view: 0,
                cursor: 1.,
                trails: true,
                flying_notes: true,
                mania: 0,
                quality: 1.,
                gpu_hud: false,
            },
        };
        let mut frame = Frame {
            slot: 0,
            request: clock,
            chart: 108.,
            sampled: clock.at,
            images: Default::default(),
        };
        assert_eq!(clock.sample(clock.at + Duration::from_millis(2)), 114.);
        assert_eq!(clock.sample(clock.at + Duration::from_millis(8)), 120.);
        assert!(clock.accepts(&frame, 107.));
        assert!(!clock.accepts(&frame, 108.));
        assert!(!Clock { epoch: 8, ..clock }.accepts(&frame, 107.));
        assert!(!Clock { rate: 1., ..clock }.accepts(&frame, 107.));
        assert!(
            !Clock {
                chart: 106.,
                ..clock
            }
            .accepts(&frame, 107.)
        );
        assert!(
            !Clock {
                cfg: RenderSettings {
                    trails: false,
                    ..clock.cfg
                },
                ..clock
            }
            .accepts(&frame, 107.)
        );
        frame.sampled -= Duration::from_millis(110);
        assert!(clock.accepts(&frame, 107.));
        assert!(!Clock { epoch: 8, ..clock }.accepts(&frame, 107.));
        assert!(!clock.accepts(&frame, 108.));
    }
}
