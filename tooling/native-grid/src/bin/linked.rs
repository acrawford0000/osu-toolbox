//! Two-window presentation benchmark. No Tauri commands or external URLs.
#![forbid(unsafe_code)]
#[path = "../capture.rs"]
mod capture;
#[path = "../clock.rs"]
mod clock;
#[path = "../composite.rs"]
mod composite;
use replay_renderer::{ReplayRenderer, Strategy, gpu::GpuRenderer, skin, wgpu};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{PhysicalSize, Window, WindowBuilder, WindowEvent};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Positions = Vec<(f64, f32, f32, u32)>;
struct Scene {
    clock: clock::Clock,
    chart: ReplayRenderer,
    inputs: Vec<Positions>,
    skins: Vec<skin::Skin>,
    stable: [bool; 4],
    begin: f64,
    end: f64,
    dimensions: [(u32, u32); 2],
}
impl Scene {
    fn load() -> Result<Self> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let [case, path, rest @ ..] = args.as_slice() else {
            return Err("Expected mayday CHART A B C SKIN_A SKIN_B SKIN_C SKIN_D or serious CHART or auto CHART".into());
        };
        let chart = osu_media::read_file(Path::new(path), 8 << 20)?;
        let mut inputs = vec![];
        let mut skins = vec![];
        let mut stable = [false; 4];
        let mut dimensions = [(1122, 631), (960, 540)];
        let (begin, end) = if case == "mayday" && rest.len() == 7 {
            let hash = format!("{:x}", md5::compute(&chart));
            for (i, p) in rest[..3].iter().enumerate() {
                let r = osu_replay::decode(&osu_media::read_file(
                    Path::new(p),
                    osu_replay::MAX_REPLAY_BYTES,
                )?)?;
                if r.mode != 0 || r.hash != hash || r.mods != 0 || r.frames.is_empty() {
                    return Err("Expected matching NM replay".into());
                }
                stable[i] = r.lazer.is_none();
                inputs.push(r.frames);
            }
            for p in &rest[3..] {
                skins.push(skin::snapshot(Path::new(p))?);
            }
            (210000., 240271.)
        } else if case == "serious" && rest.is_empty() {
            dimensions = [(850, 477), (960, 540)];
            (43500., 69996.)
        } else if case == "auto" && rest.is_empty() {
            (0., 3000.)
        } else {
            return Err("Invalid case".into());
        };
        inputs.resize_with(4, Vec::new);
        let chart = ReplayRenderer::new(osu_replay::beatmap(&chart)?).ok_or("Unsupported chart")?;
        Ok(Self {
            clock: clock::Clock::default(),
            chart,
            inputs,
            skins,
            stable,
            begin,
            end,
            dimensions,
        })
    }
}
fn raster(scene: &mut Scene, time: f64, i: usize, buf: &mut Vec<u8>) -> Result<()> {
    let slot = i.saturating_sub(1);
    let (w, h) = scene.dimensions[usize::from(i != 0)];
    buf.resize((w * h * 4) as usize, 0);
    scene.chart.set_stable_field(scene.stable[slot]);
    if !scene.chart.render_skinned(
        time,
        &scene.inputs[slot],
        Strategy::Cached,
        (w, h),
        buf,
        (scene.skins.get(slot), false),
    ) {
        return Err("CPU render failed".into());
    }
    Ok(())
}
fn cpu(windows: &[Window], scene: &mut Scene, stop: &AtomicBool, origin: Instant) -> Result<()> {
    let mut displays = Vec::new();
    for window in windows {
        let context = softbuffer::Context::new(window.clone())?;
        displays.push(softbuffer::Surface::new(&context, window.clone())?);
    }
    let mut pixels = Vec::new();
    let mut n = 0;
    let mut counts = [0u32; 2];
    while !stop.load(Ordering::Acquire) {
        let t = scene.clock.time(origin, scene.begin);
        if !scene.clock.controlled() && t > scene.end {
            break;
        }
        let before = counts;
        for (j, surface) in displays.iter_mut().enumerate() {
            let size = windows[j].inner_size()?;
            let cols = if j == 0 { 1 } else { 2 };
            if size.width < cols || size.height < cols || windows[j].is_minimized()? {
                continue;
            }
            if size.width > 4096 || size.height > 4096 {
                return Err("Oversized surface".into());
            }
            let (w, h) = (size.width / cols, size.height / cols);
            scene.dimensions[j] = (w, h);
            surface.resize(size.width.try_into()?, size.height.try_into()?)?;
            let mut dst = surface.buffer_mut()?;
            if size.width % cols != 0 || size.height % cols != 0 {
                dst.fill(0);
            }
            for k in 0..cols * cols {
                raster(scene, t, j + k as usize, &mut pixels)?;
                for (y, row) in pixels.chunks_exact(4 * w as usize).enumerate() {
                    let start = (k / cols * h + y as u32) * size.width + k % cols * w;
                    for (p, c) in dst[start as usize..].iter_mut().zip(row.chunks_exact(4)) {
                        *p = u32::from_be_bytes([0, c[0], c[1], c[2]]);
                    }
                }
            }
            dst.present()?;
            counts[j] += 1;
        }
        if counts == before {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        println!("cpu,{n},{t:.3},{}", origin.elapsed().as_micros());
        n += 1;
    }
    eprintln!("raster counts {counts:?}");
    if counts.contains(&0) {
        return Err("Missing raster frames".into());
    }
    Ok(())
}

struct Display {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    composite: composite::Composite,
}
impl Display {
    fn acquire(
        &mut self,
        device: &wgpu::Device,
        window: &Window,
    ) -> Result<Option<wgpu::SurfaceTexture>> {
        use wgpu::CurrentSurfaceTexture::*;
        let size = window.inner_size()?;
        if size.width == 0 || size.height == 0 || window.is_minimized()? {
            return Ok(None);
        }
        if size.width > 4096 || size.height > 4096 {
            return Err("Oversized surface".into());
        }
        if size.width != self.config.width || size.height != self.config.height {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(device, &self.config);
        }
        match self.surface.get_current_texture() {
            Success(f) => Ok(Some(f)),
            Suboptimal(f) => {
                self.config.width = 0;
                Ok(Some(f))
            }
            Timeout | Occluded => Ok(None),
            Outdated => {
                self.config.width = 0;
                Ok(None)
            }
            _ => Err("Surface lost".into()),
        }
    }
}
fn gpu(
    instance: wgpu::Instance,
    surfaces: Vec<wgpu::Surface<'static>>,
    windows: &[Window],
    scene: &Scene,
    stop: &AtomicBool,
    origin: &mut Option<Instant>,
) -> Result<()> {
    let adapter =
        tauri::async_runtime::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surfaces[0]),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
    let info = adapter.get_info();
    eprintln!("{} {:?} {:?}", info.name, info.device_type, info.backend);
    if info.device_type == wgpu::DeviceType::Cpu {
        return Err("CPU adapter".into());
    }
    let (device, queue) =
        tauri::async_runtime::block_on(adapter.request_device(&Default::default()))?;
    if !GpuRenderer::supports(&device.limits()) {
        return Err("Unsupported renderer limits".into());
    }
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();
    device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));
    let flag = failed.clone();
    device.on_uncaptured_error(Arc::new(move |e| {
        eprintln!("{e}");
        flag.store(true, Ordering::Release);
    }));
    let mut displays = Vec::new();
    for (surface, window) in surfaces.into_iter().zip(windows) {
        let size = window.inner_size()?;
        let mut config = surface
            .get_default_config(&adapter, size.width, size.height)
            .ok_or("No surface format")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .ok_or("No compatible format")?;
        if std::env::var_os("GRID_UNCAPPED").is_some() {
            config.present_mode = wgpu::PresentMode::AutoNoVsync;
        }
        surface.configure(&device, &config);
        eprintln!(
            "{}x{} {:?} {:?}",
            size.width, size.height, config.format, config.present_mode
        );
        let composite = composite::Composite::new(&device, config.format);
        displays.push(Display {
            surface,
            config,
            composite,
        });
    }
    let mut renderers = Vec::new();
    for i in [0, 0, 1, 2, 3] {
        let mut r = GpuRenderer::new(&device, &queue);
        if let Some(skin) = scene.skins.get(i) {
            r.set_skin_for_mode(skin, scene.chart.mode());
        }
        r.set_stable_field(scene.stable[i]);
        renderers.push(r);
    }
    let start = Instant::now();
    *origin = Some(start);
    let mut n = 0;
    let seek = std::env::var("GRID_PAUSED_MS")
        .ok()
        .map(|s| s.parse::<u32>())
        .transpose()?;
    let minimize = std::env::var_os("GRID_TEST_MINIMIZE").is_some();
    let lose = std::env::var_os("GRID_TEST_LOSS").is_some();
    while !stop.load(Ordering::Acquire) {
        if !scene.clock.controlled()
            && start.elapsed().as_secs_f64() * 1000. > scene.end - scene.begin
        {
            break;
        }
        if failed.load(Ordering::Acquire) {
            return Err("Device lost".into());
        }
        let main = displays[0].acquire(&device, &windows[0])?;
        let grid = displays[1].acquire(&device, &windows[1])?;
        if main.is_none() && grid.is_none() {
            std::thread::sleep(Duration::from_millis(8));
            continue;
        }
        let paired = main.is_some() && grid.is_some();
        let t = seek
            .map(f64::from)
            .unwrap_or_else(|| scene.clock.time(start, scene.begin));
        if !scene.clock.controlled() && t > scene.end {
            break;
        }
        let begin = start.elapsed().as_micros();
        let mut enc = device.create_command_encoder(&Default::default());
        let mut tiles = Vec::with_capacity(5);
        for (i, r) in renderers.iter_mut().enumerate() {
            let (w, h) = scene.dimensions[usize::from(i != 0)];
            tiles.push(
                r.encode(
                    &mut enc,
                    &scene.chart,
                    t,
                    &scene.inputs[i.saturating_sub(1)],
                    w,
                    h,
                )
                .ok_or_else(|| format!("Renderer declined view {i} at {t:.3} ms"))?,
            );
        }
        if let Some(main) = &main {
            displays[0]
                .composite
                .draw(&device, &mut enc, &main.texture, &tiles[..1]);
        }
        if let Some(grid) = &grid {
            displays[1]
                .composite
                .draw(&device, &mut enc, &grid.texture, &tiles[1..]);
        }
        let commands = enc.finish();
        let encoded = start.elapsed().as_micros();
        queue.submit([commands]);
        let submitted = start.elapsed().as_micros();
        queue.on_submitted_work_done(move || {
            println!("complete,{n},{}", start.elapsed().as_micros())
        });
        if let Some(main) = main {
            queue.present(main);
        }
        let one = start.elapsed().as_micros();
        if let Some(grid) = grid {
            queue.present(grid);
        }
        let kind = if paired { "gpu" } else { "partial" };
        println!(
            "{kind},{n},{t:.3},{begin},{encoded},{submitted},{one},{}",
            start.elapsed().as_micros()
        );
        if let Some(ms) = seek {
            capture::save(
                &device,
                &queue,
                scene.dimensions[0],
                &tiles[..1],
                &format!("main-{ms}.png"),
            )?;
            let (w, h) = scene.dimensions[1];
            capture::save(
                &device,
                &queue,
                (w * 2, h * 2),
                &tiles[1..],
                &format!("grid-{ms}.png"),
            )?;
            return Ok(());
        }
        n += 1;
        if minimize && n == 12 {
            windows[1].minimize()?;
            let grid = windows[1].clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                let _ = grid.unminimize();
            });
        }
        if lose && n == 12 {
            device.destroy();
            return Err("Forced device teardown".into());
        }
    }
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    if n == 0 {
        return Err("No GPU frames".into());
    }
    Ok(())
}
fn main() -> Result<()> {
    let mut scene = Scene::load()?;
    let cpu_only = std::env::var_os("GRID_CPU").is_some();
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = (!cpu_only
        && !wgpu::Instance::enabled_backend_features()
            .intersection(descriptor.backends)
            .is_empty())
    .then(|| wgpu::Instance::new(descriptor));
    let failed = Arc::new(AtomicBool::new(false));
    let worker_failed = failed.clone();
    tauri::Builder::default()
        .setup(move |app| {
            let stop = Arc::new(AtomicBool::new(false));
            if std::env::var_os("GRID_CONTROL").is_some() {
                scene.clock.attach(stop.clone());
            }
            let mut windows = Vec::new();
            for i in 0..2 {
                let (w, h) = scene.dimensions[i];
                let cols = if i == 0 { 1 } else { 2 };
                let win = WindowBuilder::new(app, format!("probe-{i}"))
                    .title("Replay grid · native benchmark")
                    .decorations(false)
                    .visible(false)
                    .build()?;
                win.set_size(PhysicalSize::new(w * cols, h * cols))?;
                let signal = stop.clone();
                win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        signal.store(true, Ordering::Release);
                    }
                });
                if i == 0 {
                    win.set_position(tauri::PhysicalPosition::new(0, 0))?;
                } else {
                    win.set_position(tauri::PhysicalPosition::new(48, 32))?;
                }
                win.show()?;
                windows.push(win);
            }
            let surfaces = instance.as_ref().map(|inst| {
                windows
                    .iter()
                    .map(|w| inst.create_surface(w.clone()))
                    .collect::<std::result::Result<Vec<_>, _>>()
            });
            std::thread::spawn(move || {
                let mut origin = None;
                let result = match (instance, surfaces) {
                    (Some(inst), Some(Ok(s))) => gpu(inst, s, &windows, &scene, &stop, &mut origin),
                    _ => Err("CPU selected or surface unavailable".into()),
                };
                if let Err(e) = result {
                    eprintln!("raster fallback: {e}");
                    if let Err(e) = cpu(
                        &windows,
                        &mut scene,
                        &stop,
                        origin.unwrap_or_else(Instant::now),
                    ) {
                        worker_failed.store(true, Ordering::Release);
                        eprintln!("error: {e}");
                    }
                }
                for window in windows {
                    let _ = window.destroy();
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())?;
    if failed.load(Ordering::Acquire) {
        return Err("Presentation failed".into());
    }
    Ok(())
}
