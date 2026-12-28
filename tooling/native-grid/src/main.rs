//! Diagnostic native presentation only. No WebView, storage or game access.
#![forbid(unsafe_code)]
mod composite;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{PhysicalSize, WindowBuilder, WindowEvent};
use wgpu::CurrentSurfaceTexture as Frame;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(
    window: &tauri::Window,
    surface: wgpu::Surface<'static>,
    instance: wgpu::Instance,
    stop: &AtomicBool,
) -> Result<()> {
    let adapter =
        tauri::async_runtime::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
    let info = adapter.get_info();
    println!(
        "adapter={} {:?} {:?}",
        info.name, info.backend, info.device_type
    );
    if info.device_type == wgpu::DeviceType::Cpu {
        return Err("Software adapter".into());
    }
    let (device, queue) =
        tauri::async_runtime::block_on(adapter.request_device(&Default::default()))?;
    let lost = Arc::new(AtomicBool::new(false));
    let flag = lost.clone();
    device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));
    let flag = lost.clone();
    device.on_uncaptured_error(Arc::new(move |error| {
        eprintln!("Graphics error: {error}");
        flag.store(true, Ordering::Release);
    }));
    let mut configured = None;
    let mut composite = None;
    let tiles: Vec<_> = (0..4)
        .map(|_| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Test tile"),
                size: wgpu::Extent3d {
                    width: 960,
                    height: 540,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        })
        .collect();
    let start = Instant::now();
    let mut count = 0;
    let mut previous = None;
    let mut gaps = vec![];
    let mut resized = false;
    while !stop.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(8) && count < 480 {
        if lost.load(Ordering::Acquire) {
            return Err("Device lost".into());
        }
        let size = window.inner_size()?;
        let (w, h) = (size.width, size.height);
        if w == 0 || h == 0 || window.is_minimized()? {
            std::thread::sleep(Duration::from_millis(25));
            continue;
        }
        if w > 4096 || h > 4096 {
            return Err("Unsupported dimensions".into());
        }
        if configured != Some(size) {
            let mut config = surface
                .get_default_config(&adapter, w, h)
                .ok_or("No surface format")?;
            config.format = surface
                .get_capabilities(&adapter)
                .formats
                .into_iter()
                .find(|fmt| {
                    matches!(
                        fmt,
                        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                    )
                })
                .ok_or("No linear presentation format")?;
            surface.configure(&device, &config);
            composite = Some(composite::Composite::new(&device, config.format));
            println!(
                "size={w}x{h} mode={:?} focused={}",
                config.present_mode,
                window.is_focused()?
            );
            configured = Some(size);
        }
        let frame = match surface.get_current_texture() {
            Frame::Success(f) => f,
            Frame::Suboptimal(f) => {
                configured = None;
                f
            }
            Frame::Timeout | Frame::Occluded => {
                std::thread::sleep(Duration::from_millis(15));
                continue;
            }
            Frame::Outdated => {
                configured = None;
                continue;
            }
            Frame::Lost | Frame::Validation => return Err("Surface unavailable".into()),
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        for (i, tile) in tiles.iter().enumerate() {
            let view = tile.create_view(&Default::default());
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.02 + i as f64 * 0.04,
                            g: 0.04,
                            b: 0.1 + count as f64 / 2000.,
                            a: 1.,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        composite.as_mut().ok_or("Missing pipeline")?.draw(
            &device,
            &mut encoder,
            &frame.texture,
            &tiles,
        );
        queue.submit([encoder.finish()]);
        queue.present(frame);
        let now = Instant::now();
        if let Some(last) = previous.replace(now) {
            gaps.push(now.duration_since(last).as_micros());
        }
        count += 1;
        if count == 160 {
            window.set_size(PhysicalSize::new(960, 540))?;
        }
        if count > 160 && w == 960 && h == 540 {
            resized = true;
        }
        if count == 300 {
            window.set_size(PhysicalSize::new(1280, 720))?;
        }
    }
    gaps.sort_unstable();
    if count < 301 || !resized {
        return Err("Incomplete presentation or resize test".into());
    }
    println!(
        "present_calls={count} p99_us={} worst_us={} elapsed_ms={}",
        gaps[gaps.len() * 99 / 100],
        gaps[gaps.len() - 1],
        start.elapsed().as_millis()
    );
    Ok(())
}
fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .setup(|app| {
            let window = WindowBuilder::new(app, "probe")
                .title("Toolbox · native surface check")
                .inner_size(1280., 720.)
                .build()?;
            let stop = Arc::new(AtomicBool::new(false));
            let event = stop.clone();
            window.on_window_event(move |e| {
                if let WindowEvent::CloseRequested { api, .. } = e {
                    api.prevent_close();
                    event.store(true, Ordering::Release);
                }
            });
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            descriptor.backends = wgpu::Backends::VULKAN;
            let instance = wgpu::Instance::new(descriptor);
            let surface = instance.create_surface(window.clone())?;
            std::thread::spawn(move || {
                let result = run(&window, surface, instance, &stop);
                if let Err(error) = result {
                    eprintln!("probe failed: {error}")
                }
                let _ = window.destroy();
            });
            Ok(())
        })
        .run(tauri::generate_context!())
}
