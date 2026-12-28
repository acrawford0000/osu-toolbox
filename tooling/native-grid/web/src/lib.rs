//! WebView probe using the same chart, GPU instance encoder and raster backend.
#![forbid(unsafe_code)]
#[path = "../../src/composite.rs"]
mod composite;
use replay_renderer::{ReplayRenderer, Strategy, gpu::GpuRenderer};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlCanvasElement, OffscreenCanvas};
mod decoded;
use wgpu::*;
fn error(e: impl ToString) -> JsValue {
    JsValue::from_str(&e.to_string())
}
struct Gpu {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    renderer: GpuRenderer,
    composite: composite::Composite,
    lost: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
#[wasm_bindgen]
pub struct Player {
    chart: ReplayRenderer,
    hash: String,
    overlay: bool,
    frames: Vec<(f64, f32, f32, u32)>,
    stable: bool,
    skin: replay_renderer::skin::Skin,
    gpu: Option<Gpu>,
    w: u32,
    h: u32,
}
#[wasm_bindgen]
impl Player {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8], w: u32, h: u32) -> Result<Player, JsValue> {
        if w == 0 || h == 0 || w > 2048 || h > 2048 || bytes.len() > 8 << 20 {
            return Err(error("Invalid input"));
        }
        let chart = ReplayRenderer::new(osu_replay::beatmap(bytes).map_err(error)?)
            .ok_or_else(|| error("Unsupported map"))?;
        // Force the textured slider branch even for the tiny built-in chart.
        let mut skin = replay_renderer::skin::Skin::default();
        let rgba = (0..32 * 32)
            .flat_map(|i: i32| {
                let inside = (i % 32 - 16).pow(2) + (i / 32 - 16).pow(2) <= 225;
                [255, 255, 255, if inside { 255 } else { 0 }]
            })
            .collect();
        skin.images.insert(
            "hitcircle".into(),
            replay_renderer::skin::Sprite {
                width: 32,
                height: 32,
                density: 1,
                rgba,
            },
        );
        Ok(Self {
            chart,
            overlay: false,
            hash: format!("{:x}", md5::compute(bytes)),
            frames: Vec::new(),
            stable: false,
            skin,
            gpu: None,
            w,
            h,
        })
    }
    pub fn load(&mut self, recording: &[u8], skin: &[u8]) -> Result<(), JsValue> {
        if self.gpu.is_some() || recording.len() > osu_replay::MAX_REPLAY_BYTES {
            return Err(error("Invalid recording"));
        }
        let selected = replay_renderer::skin::snapshot_bytes(skin).map_err(error)?;
        if !recording.is_empty() {
            let replay = osu_replay::decode(recording).map_err(error)?;
            if replay.hash != self.hash
                || replay.mods != 0
                || replay.mode != self.chart.mode()
                || replay.frames.is_empty()
            {
                return Err(error("Expected a matching NM recording"));
            }
            self.stable = replay.lazer.is_none();
            self.frames = replay.frames;
        } else {
            self.frames.clear();
            self.stable = false;
        }
        self.chart.set_stable_field(self.stable);
        self.skin = selected;
        Ok(())
    }
    pub async fn connect(&mut self, canvas: JsValue, gl: bool) -> Result<(), JsValue> {
        let mut desc = InstanceDescriptor::new_without_display_handle();
        desc.backends = if gl {
            Backends::GL
        } else {
            Backends::BROWSER_WEBGPU
        };
        let instance = Instance::new(desc);
        let surface = instance
            .create_surface(if let Some(c) = canvas.dyn_ref::<HtmlCanvasElement>() {
                SurfaceTarget::Canvas(c.clone())
            } else {
                SurfaceTarget::OffscreenCanvas(canvas.dyn_into::<OffscreenCanvas>()?)
            })
            .map_err(error)?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(error)?;
        if adapter.get_info().device_type == DeviceType::Cpu {
            return Err(error("Software adapter"));
        }
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                required_limits: if gl {
                    // The skinned ruleset atlas uses a 4096-wide page. WebGL2's
                    // portable default of 2048 can omit required sprites.
                    let mut limits = Limits::downlevel_webgl2_defaults();
                    limits.max_texture_dimension_2d =
                        adapter.limits().max_texture_dimension_2d.min(4096);
                    limits
                } else {
                    Limits::default()
                },
                ..Default::default()
            })
            .await
            .map_err(error)?;
        if !GpuRenderer::supports(&device.limits()) {
            return Err(error("Unsupported renderer limits"));
        }
        let lost = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |_, _| {
            flag.store(true, std::sync::atomic::Ordering::Release)
        });
        let flag = lost.clone();
        device.on_uncaptured_error(std::sync::Arc::new(move |e| {
            web_sys::console::error_1(&error(e));
            flag.store(true, std::sync::atomic::Ordering::Release)
        }));
        let mut config = surface
            .get_default_config(&adapter, self.w, self.h)
            .ok_or_else(|| error("No surface"))?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
            .ok_or_else(|| error("No linear output"))?;
        if self.overlay && !gl {
            config.alpha_mode = CompositeAlphaMode::PreMultiplied;
        }
        surface.configure(&device, &config);
        let mut renderer = GpuRenderer::new(&device, &queue);
        renderer.set_skin_for_mode(&self.skin, self.chart.mode());
        renderer.set_transparent(self.overlay);
        renderer.set_stable_field(self.stable);
        let composite = composite::Composite::new(&device, config.format);
        self.gpu = Some(Gpu {
            surface,
            device,
            queue,
            renderer,
            composite,
            lost,
        });
        Ok(())
    }
    pub fn draw(&mut self, time: f64) -> Result<(), JsValue> {
        let g = self.gpu.as_mut().ok_or_else(|| error("No device"))?;
        if g.lost.load(std::sync::atomic::Ordering::Acquire) {
            return Err(error("Device lost"));
        }
        let mut enc = g.device.create_command_encoder(&Default::default());
        let tex = g
            .renderer
            .encode(&mut enc, &self.chart, time, &self.frames, self.w, self.h)
            .ok_or_else(|| error("Over budget"))?;
        let frame = match g.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => return Err(error("Surface lost")),
        };
        g.composite
            .draw(&g.device, &mut enc, &frame.texture, &[tex]);
        g.queue.submit([enc.finish()]);
        g.queue.present(frame);
        Ok(())
    }
    pub fn destroy_device(&self) {
        if let Some(g) = &self.gpu {
            g.device.destroy()
        }
    }
    pub fn raster(&mut self, time: f64) -> Result<Vec<u8>, JsValue> {
        let mut pixels = vec![0; (self.w * self.h * 4) as usize];
        self.chart
            .render_skinned(
                time,
                &self.frames,
                Strategy::Cached,
                (self.w, self.h),
                &mut pixels,
                (Some(&self.skin), false),
            )
            .then_some(pixels)
            .ok_or_else(|| error("Raster failed"))
    }
}
