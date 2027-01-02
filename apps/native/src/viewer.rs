use crate::{
    Player, Toolbox,
    replay_native::{ReplayRenderer, Strategy},
};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
use std::{
    cell::{Cell, RefCell},
    io::Read,
    rc::Rc,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
        mpsc::sync_channel,
    },
    time::{Duration, Instant},
};

use crate::bindings::{LinkedViewer, Palette, ViewerOptions};
use crate::replay_native::{gpu::GpuRenderer, skin};
use std::path::PathBuf;
#[path = "../../../modules/replay-viewer/native/background.rs"]
pub(crate) mod background;
#[path = "viewer_digits.rs"]
mod digits;
#[path = "../../../modules/replay-viewer/native/library.rs"]
mod library;
#[path = "viewer_hud.rs"]
mod overlay;
#[path = "viewer_stream.rs"]
mod stream;
pub(crate) use stream::shutdown as stop_stream;

use crate::bindings::{HudGlyph, PlayReadout, TimingMark};
use crate::replay_native::live_hud::LiveHud;

#[derive(Clone, Default)]
struct Details {
    label: String,
    live: LiveHud,
    mode_hud: bool,
    life: Vec<(f64, f32)>,
    mods: Vec<String>,
    score: String,
    combo: String,
    lazer: bool,
    review: String,
    accuracy: Option<f64>,
    misses: u32,
    analysis: Option<Arc<crate::replay_native::Analysis>>,
    sound_plan: crate::replay_native::SoundPlan,
}
impl Details {
    fn install(
        &mut self,
        renderer: &mut ReplayRenderer,
        slot: usize,
        replay: Option<&osu_replay::Replay>,
    ) {
        let Some(recording) = replay else {
            renderer.set_recorded_input(slot, &[], false, None);
            return;
        };
        renderer.set_replay_input(slot, recording, Some(&self.live));
        if let Some(hud) = renderer.mode_hud(slot) {
            self.live = hud;
            self.mode_hud = true;
        }
    }

    // The decoder validates the sample order and range. Never show future HP.
    fn health_at(&self, time: f64) -> Option<f32> {
        if let Some(hp) = self.live.health(time) {
            return Some(hp);
        }
        let end = self.life.partition_point(|&(at, _)| at <= time);
        self.life[..end].last().map(|&(_, hp)| hp)
    }

    fn new(r: &mut osu_replay::Replay, renderer: &ReplayRenderer) -> Self {
        let (analysis, sound_plan, live) = renderer
            .playback_hud(r)
            .map(|(a, s, h)| (Some(Arc::new(a)), s, h))
            .unwrap_or_default();
        Self {
            mode_hud: false,
            label: std::mem::take(&mut r.player),
            life: r.life_graph.take().unwrap_or_default(),
            // Legacy flags are rejected by both loaders. Lazer can still
            // record mods without a corresponding legacy bit.
            mods: r
                .lazer
                .as_ref()
                .and_then(|ext| ext.get("mods")?.as_array())
                .into_iter()
                .flatten()
                .filter_map(|item| item.get("acronym")?.as_str())
                .filter(|code| {
                    (1..=4).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                .take(6)
                .map(str::to_owned)
                .collect(),
            review: analysis.as_ref().map_or_else(String::new, |a| {
                format!(
                    " · {} judgments · {} misses · {} breaks",
                    a.events.len(),
                    a.misses.len(),
                    a.breaks.len()
                )
            }),
            live,
            analysis,
            sound_plan,
            accuracy: r.accuracy,
            misses: r.misses,
            score: format!("Final score {}", r.score),
            combo: format!("Max combo {}×", r.combo),
            lazer: r.version >= 30000000,
        }
    }
}
#[derive(Default)]
struct Art {
    artist: String,
    saved_play: Option<Box<(Details, Frames)>>,
    auto_frames: Vec<(f64, f32, f32, u32)>,
    background: Option<Buffer>,
    skins: Vec<skin::Skin>,
    players: [Details; 4],
    timeline: crate::timeline::TimelineData,
    mix: Option<Mix>,
    song: Option<crate::audio::Song>,
    sound_source: usize,
    playable: [bool; 4],
    keep_position: bool,
}
struct Mix {
    song: Option<crate::audio::Song>,
    waves: Vec<Vec<u8>>,
    events: Vec<crate::audio::HitEvent>,
}
fn prepare_mix(s: &Session, strict: bool) -> Result<Mix, &'static str> {
    let slot = s.art.sound_source;
    let b = s
        .art
        .skins
        .get(slot)
        .ok_or("Choose a skin for this slot.")?;
    let layers = s.art.players[slot].sound_plan.layers(b);
    let mut waves = Vec::new();
    let mut indices = std::collections::HashMap::new();
    let mut events = Vec::with_capacity(layers.len());
    for (time_ms, name, gain) in layers {
        if !strict && name.is_none() {
            continue;
        }
        let time_ms = time_ms - f64::from(s.offsets[slot]);
        if time_ms < 0. {
            continue;
        }
        let name = name.ok_or("Missing hitsound")?;
        let sample = if let Some(i) = indices.get(name) {
            *i
        } else {
            let index = waves.len();
            waves.push(b.sounds.get(name).ok_or("Missing clip")?.clone());
            indices.insert(name, index);
            index
        };
        events.push(crate::audio::HitEvent {
            time_ms,
            sample,
            gain,
        });
    }
    eprintln!(
        "{} schedule {} voices, {} unique clips",
        ["A", "B", "C", "D"][slot],
        events.len(),
        waves.len()
    );
    if events.is_empty() {
        return Err("No recorded skin samples for this slot.");
    }
    Ok(Mix {
        song: s.art.song.clone(),
        waves,
        events,
    })
}
fn artwork(path: &std::path::Path, bytes: &[u8]) -> Art {
    let background = background::load(path, bytes)
        .map(|i| Buffer::clone_from_slice(i.as_raw(), i.width(), i.height()));
    Art {
        background,
        ..Art::default()
    }
}
use slint::wgpu_30::{WGPUConfiguration, wgpu};

pub(crate) fn device(
    backend: Option<wgpu::Backends>,
) -> Result<WGPUConfiguration, Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Builder::new_current_thread().build()?;
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if let Some(backend) = backend {
        descriptor.backends = backend;
    }
    let instance = wgpu::Instance::new(descriptor);
    let adapter = rt.block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))?;
    let info = adapter.get_info();
    eprintln!(
        "Desktop adapter {} {:?} {:?}",
        info.name, info.backend, info.device_type
    );
    let (device, queue) = rt.block_on(adapter.request_device(&Default::default()))?;
    if !GpuRenderer::supports(&device.limits()) {
        return Err("GPU device lacks the required replay storage or vertex limits".into());
    }
    Ok(WGPUConfiguration::Manual {
        instance,
        adapter,
        device,
        queue,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RenderSettings {
    solo_view: usize,
    cursor: f32,
    trails: bool,
    flying_notes: bool,
    mania: i32,
    quality: f32,
    gpu_hud: bool,
}
impl RenderSettings {
    fn views(self, grid: bool) -> std::ops::Range<usize> {
        if grid {
            0..5
        } else {
            self.solo_view..self.solo_view + 1
        }
    }

    fn size(self, i: usize) -> (u32, u32) {
        let (w, h) = dimensions(i);
        (
            (w as f32 * self.quality).round() as u32,
            (h as f32 * self.quality).round() as u32,
        )
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Sharing {
    Separate,
    Pipeline,
    Atlas,
}
impl Sharing {
    fn configured() -> Self {
        match std::env::var("TOOLBOX_REPLAY_SHARING").as_deref() {
            Ok("pipeline") => Self::Pipeline,
            Ok("separate") => Self::Separate,
            // Only the main and linked A use the same skin. Siblings own
            // their writable buffers, cache slots and targets independently.
            _ => Self::Atlas,
        }
    }
}
struct Batch {
    sharing: Sharing,
    device: wgpu::Device,
    queue: wgpu::Queue,
    views: Vec<GpuRenderer>,
    stream: Option<stream::Producer>,
    overlay: Option<overlay::Overlay>,
    checked_hud: bool,
}
impl Batch {
    fn encode_view(
        view: &mut GpuRenderer,
        encoder: &mut wgpu::CommandEncoder,
        s: &Session,
        t: f32,
        i: usize,
        cfg: RenderSettings,
        hud: Option<&overlay::Overlay>,
    ) -> Option<wgpu::Texture> {
        view.set_transparent(s.art.background.is_some() || s.stage_shade());
        let (w, h) = cfg.size(i);
        view.set_options(cfg.cursor, cfg.trails, cfg.mania);
        view.set_flying_notes(cfg.flying_notes);
        view.select_recording(i.saturating_sub(1));
        view.set_stable_field(s.stable_field(i));
        view.encode_with_overlay(
            encoder,
            &s.renderer,
            f64::from(t) + f64::from(s.offsets[i.saturating_sub(1)]),
            s.input(i),
            (w, h),
            |pass| {
                if let Some(hud) = hud {
                    hud.draw(pass, i);
                }
            },
        )
    }

    fn render(
        &mut self,
        s: &Session,
        t: f32,
        grid: bool,
        cfg: RenderSettings,
    ) -> Option<Vec<slint::Image>> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Replay main and linked playfields"),
            });
        let views = cfg.views(grid);
        let mut hud = self.overlay.as_mut().filter(|_| grid && cfg.gpu_hud);
        if let Some(hud) = hud.as_deref_mut() {
            hud.prepare(&self.queue, s, t, cfg)?;
        }
        let mut images = Vec::with_capacity(views.len());
        for i in views {
            while i >= self.views.len() {
                let i = self.views.len();
                let start = Instant::now();
                let skin = s.art.skins.get(i.saturating_sub(1));
                let reuse = self.sharing == Sharing::Atlas && i == 1;
                let view = if reuse {
                    // Main and linked A have the same material. Writes stay per-view.
                    self.views[0].sibling()
                } else if i > 0 && self.sharing != Sharing::Separate {
                    self.views[0].sibling_for_mode(skin, s.renderer.mode())
                } else {
                    let mut view = GpuRenderer::new(&self.device, &self.queue);
                    if let Some(skin) = skin {
                        view.set_skin_for_mode(skin, s.renderer.mode());
                    }
                    view
                };
                if std::env::var_os("TOOLBOX_REPLAY_SHARING").is_some() {
                    eprintln!(
                        "View {i} init_us={} atlas_bytes={}",
                        start.elapsed().as_micros(),
                        if reuse { 0 } else { view.atlas_bytes() }
                    );
                }
                self.views.push(view);
            }
            let texture = Self::encode_view(
                &mut self.views[i],
                &mut encoder,
                s,
                t,
                i,
                cfg,
                hud.as_deref(),
            )?;
            images.push(texture);
        }
        let converted = images
            .into_iter()
            .map(slint::Image::try_from)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        self.queue.submit([encoder.finish()]);
        Some(converted)
    }
}
pub(crate) fn dimensions(i: usize) -> (u32, u32) {
    static SIZE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    if i != 0 {
        return (960, 540);
    }
    *SIZE.get_or_init(|| {
        let size = std::env::args_os()
            .find_map(|s| {
                let (w, h) = s.to_str()?.strip_prefix("--playfield=")?.split_once('x')?;
                let w = w.parse::<u32>().ok()?;
                let h = h.parse::<u32>().ok()?;
                ((320..=3840).contains(&w) && (180..=2160).contains(&h)).then_some((w, h))
            })
            .unwrap_or((1122, 631));
        eprintln!("Main playfield {}x{}", size.0, size.1);
        size
    })
}

type Buffer = SharedPixelBuffer<Rgba8Pixel>;

// Keep static HUD art out of the five GPU playfield atlases. Construct images
// once on a skin change and clone their handles on subsequent HUD updates.
fn load_scorebar(out: &mut PlayReadout, skin: &skin::Skin) {
    let image = |sprite: &skin::Sprite| {
        slint::Image::from_rgba8(Buffer::clone_from_slice(
            &sprite.rgba,
            sprite.width,
            sprite.height,
        ))
    };
    if out.catcher
        && let Some(key) = skin.image("inputoverlay-key")
    {
        out.key_art = image(key);
        let density = f32::from(key.density.max(1));
        out.key_w = key.width as f32 / density;
        out.key_h = key.height as f32 / density;
    }
    let Some(bg) = skin.images.get("scorebar-bg") else {
        return;
    };
    out.bar_background = image(bg);
    out.bar_density = f32::from(bg.density);
    out.bar_fixed = skin.images.contains_key("scorebar-marker");
    let marker = |name: &str| {
        skin.images
            .get(name)
            .map(|sprite| (image(sprite), f32::from(sprite.density)))
            .unwrap_or_default()
    };
    (out.bar_marker, out.marker_density) = marker(if out.bar_fixed {
        "scorebar-marker"
    } else {
        "scorebar-ki"
    });
    if !out.bar_fixed {
        (out.danger, out.danger_density) = marker("scorebar-kidanger");
        (out.critical, out.critical_density) = marker("scorebar-kidanger2");
    }
    if let Some(fill) = skin
        .images
        .get("scorebar-colour-0")
        .or_else(|| skin.images.get("scorebar-colour"))
    {
        out.bar_fill = image(fill);
        out.fill_density = f32::from(fill.density);
    }
}
// Same fallback ellipse as ReplayWorkspace when there is no beatmap
// background. Generate it once at load, independently of the moving scene.
fn stage_backdrop() -> slint::Image {
    let mut layer = Buffer::new(640, 360);
    for (index, p) in layer.make_mut_slice().iter_mut().enumerate() {
        let x = (index % 640) as f32 / 640. - 0.5;
        let y = (index / 640) as f32 / 360. - 1.2;
        let distance = ((x / 0.5).powi(2) + (y / 1.2).powi(2)).sqrt() / std::f32::consts::SQRT_2;
        let f = (1. - distance / 0.76).clamp(0., 1.);
        *p = Rgba8Pixel::new(
            (9. + 34. * f).round() as u8,
            (13. + 12. * f).round() as u8,
            (31. + 18. * f).round() as u8,
            255,
        );
    }
    slint::Image::from_rgba8(layer)
}
type Frames = Vec<(f64, f32, f32, u32)>;
struct Session {
    columns: i32,
    art: Art,
    renderer: ReplayRenderer,
    hash: String,
    frames: Frames,
    offsets: [i32; 4],
    others: Option<[Frames; 3]>,
    title: String,
}

impl Session {
    fn refresh_standard_input(&mut self) {
        let player = &self.art.players[0];
        self.renderer
            .set_recorded_input(0, &self.frames, player.lazer, Some(&player.live));
    }

    // A recording can continue well after the final object. Apply the inverse
    // of the per-view sampling offset when converting its end to chart time.
    fn duration(&self) -> f32 {
        let slots = if self.others.is_some() { 4 } else { 1 };
        (0..slots)
            .map(|slot| {
                let end = self
                    .input(slot + 1)
                    .last()
                    .map_or_else(|| self.renderer.duration_ms(), |frame| frame.0);
                end - f64::from(self.offsets[slot])
            })
            .fold(1.0, f64::max) as f32
    }

    fn stage_shade(&self) -> bool {
        self.art.background.is_none()
    }

    fn stable_field(&self, i: usize) -> bool {
        let slot = i.saturating_sub(1);
        self.renderer.mode() == 0
            && if self.input(i).is_empty() {
                self.art
                    .skins
                    .get(slot)
                    .is_some_and(|skin| matches!(skin.source, skin::Source::Stable))
            } else {
                !self.art.players[slot].lazer
            }
    }

    fn input(&self, i: usize) -> &[(f64, f32, f32, u32)] {
        match (i, &self.others) {
            (0 | 1, _) => &self.frames,
            (2..=4, Some(pair)) => &pair[i - 2],
            _ => &[],
        }
    }
    fn compare(&mut self, paths: &[std::path::PathBuf]) -> Result<(), &'static str> {
        let [a, b, c] = paths else {
            return Err("Choose exactly three recordings.");
        };
        self.assign([Some(a), Some(b), Some(c), None], [0; 4])
    }
    fn assign(
        &mut self,
        paths: [Option<&PathBuf>; 4],
        offsets: [i32; 4],
    ) -> Result<(), &'static str> {
        let read = |path: &std::path::Path| {
            let bytes = osu_media::read_file(path, osu_replay::MAX_REPLAY_BYTES)
                .map_err(|_| "Cannot read this recording.")?;
            let mut r = osu_replay::decode(&bytes).map_err(|_| "Invalid recording.")?;
            if r.hash != self.hash
                || r.mode != self.renderer.mode()
                || r.mods != 0
                || r.rate != 1.
                || r.frames.is_empty()
            {
                return Err("Choose NM recordings matching the exact beatmap revision.");
            }
            Ok((Details::new(&mut r, &self.renderer), r))
        };
        // Validate all four sources before replacing any active recording.
        let mut players: [Details; 4] = Default::default();
        let mut recordings: [Option<osu_replay::Replay>; 4] = Default::default();
        for (index, path) in paths.into_iter().enumerate() {
            if let Some(path) = path {
                let (player, replay) = read(path)?;
                players[index] = player;
                recordings[index] = Some(replay);
            }
        }
        self.art.saved_play = None;
        for (slot, (recording, player)) in recordings.iter().zip(&mut players).enumerate() {
            player.install(&mut self.renderer, slot, recording.as_ref());
        }
        let [first, b, c, d] = recordings.map(|r| r.map(|v| v.frames).unwrap_or_default());
        self.frames = first;
        self.art.players = players;
        self.others = Some([b, c, d]);
        self.offsets = offsets;
        Ok(())
    }
}
fn pick(ext: &str, limit: usize) -> Result<Vec<u8>, &'static str> {
    let path = rfd::FileDialog::new()
        .add_filter(ext, &[ext])
        .pick_file()
        .ok_or("Open cancelled.")?;
    let file = osu_media::open_file(&path).map_err(|_| "Cannot open this file.")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= limit as u64)
    {
        return Err("Choose a regular file within the size limit.");
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read file.")?;
    if bytes.len() > limit {
        return Err("File exceeds the size limit.");
    }
    Ok(bytes)
}
fn input_mask(mode: u8, f: &[(f64, f32, f32, u32)], n: usize) -> i32 {
    match mode {
        2 => {
            let delta = f
                .get(n + 1)
                .filter(|next| next.0 > f[n].0)
                .map_or(0., |next| next.1 - f[n].1);
            i32::from(f[n].3 == 1)
                | if delta < 0. {
                    2
                } else if delta > 0. {
                    4
                } else {
                    0
                }
        }
        3 => (f[n].1 as u32 & 0x3ffff) as i32,
        _ => (f[n].3 & 15) as i32,
    }
}
fn open(session: &mut Option<Session>, action: &str) -> Result<(String, f32), &'static str> {
    match action {
        "solo" => {
            let s = session.as_mut().ok_or("Open a replay first.")?;
            s.others = None;
            for slot in 1..4 {
                s.art.players[slot] = Details::default();
                s.offsets[slot] = 0;
            }
            s.art.mix = None;
        }
        "grid" => {
            let s = session.as_mut().ok_or("Open a replay first.")?;
            if let Some(saved) = s.art.saved_play.take() {
                (s.art.players[0], s.frames) = *saved;
                s.art.mix = None;
            }
            s.others.get_or_insert_with(Default::default);
        }
        "file-b" | "file-c" | "file-d" => {
            let slot = match action {
                "file-b" => 1,
                "file-c" => 2,
                _ => 3,
            };
            let bytes = pick("osr", osu_replay::MAX_REPLAY_BYTES)?;
            return library::local_track(&bytes, slot)?.apply(session);
        }
        "auto-b" | "auto-c" | "auto-d" => {
            let s = session.as_mut().ok_or("Open a replay first.")?;
            let others = s.others.as_mut().ok_or("Open a comparison first.")?;
            let slot = match action {
                "auto-b" => 1,
                "auto-c" => 2,
                _ => 3,
            };
            others[slot - 1] = Vec::new();
            s.art.players[slot] = Details::default();
            s.offsets[slot] = 0;
            s.art.mix = None;
        }
        "toggle-auto" => {
            let s = session.as_mut().ok_or("Open a recording first.")?;
            if s.others.is_some() || s.renderer.mode() != 0 {
                return Err("Auto preview requires a single standard replay.");
            }
            if let Some(saved) = s.art.saved_play.take() {
                (s.art.players[0], s.frames) = *saved;
            } else if !s.frames.is_empty() {
                s.art.saved_play = Some(Box::new((
                    std::mem::take(&mut s.art.players[0]),
                    std::mem::take(&mut s.frames),
                )));
            } else {
                return Err("Open a recording first.");
            }
            // Watch Auto applies to a single standard recording. Restore
            // its real visibility and grade history when returning to it.
            s.refresh_standard_input();
            s.art.mix = None;
        }
        "sample" => {
            *session = Some(Session {
                art: Art::default(),
                columns: 0,
                renderer: ReplayRenderer::demo().map_err(|_| "Cannot load sample.")?,
                hash: String::new(),
                frames: vec![],
                offsets: [0; 4],
                others: None,
                title: "Replay Viewer · Sample".into(),
            })
        }
        "map" => {
            let path = rfd::FileDialog::new()
                .add_filter("Beatmap", &["osu"])
                .pick_file()
                .ok_or("Open cancelled.")?;
            let bytes = osu_media::read_file(&path, 8 << 20).map_err(|_| "Unreadable beatmap.")?;
            let map = osu_replay::beatmap(&bytes).map_err(|_| "Cannot decode this beatmap.")?;
            let title = format!("{} [{}]", map.title, map.version);
            let artist = map.artist.clone();
            let columns = map.cs.round_ties_even().clamp(1., 18.) as i32;
            let renderer =
                ReplayRenderer::new(map).ok_or("This preview requires a valid difficulty.")?;
            *session = Some(Session {
                art: Art {
                    artist,
                    ..artwork(&path, &bytes)
                },
                renderer,
                columns,
                hash: format!("{:x}", md5::compute(bytes)),
                frames: vec![],
                offsets: [0; 4],
                others: None,
                title,
            });
        }
        "audio" => {
            let s = session.as_mut().ok_or("Open a map first.")?;
            s.art.song = Some(
                rfd::FileDialog::new()
                    .add_filter("Audio", &["mp3", "ogg", "wav", "flac"])
                    .pick_file()
                    .ok_or("Open cancelled.")?
                    .into(),
            );
        }
        "hits-a" | "hits-b" | "hits-c" | "hits-d" => {
            let s = session.as_mut().ok_or("Open a map first.")?;
            let prior = s.art.sound_source;
            s.art.sound_source = match action {
                "hits-b" => 1,
                "hits-c" => 2,
                "hits-d" => 3,
                _ => 0,
            };
            if !s.art.playable[s.art.sound_source] {
                s.art.sound_source = prior;
                return Err("No recorded hitsounds available in this slot.");
            }
            match prepare_mix(s, false) {
                Ok(m) => s.art.mix = Some(m),
                Err(e) => {
                    s.art.sound_source = prior;
                    return Err(e);
                }
            }
        }
        "skin" => {
            let s = session.as_mut().ok_or("Open a beatmap first.")?;
            let mut skins = Vec::new();
            for slot in ["A", "B", "C", "D"]
                .into_iter()
                .take(if s.others.is_some() { 4 } else { 1 })
            {
                let dir = rfd::FileDialog::new()
                    .set_title(format!("Choose skin folder for {slot}"))
                    .pick_folder()
                    .ok_or("Skin selection cancelled.")?;
                skins.push(skin::stable(&dir)?);
            }
            s.art.skins = skins;
        }
        "compare" => {
            let s = session.as_mut().ok_or("Open a map first.")?;
            let mut paths = Vec::new();
            for slot in ["A", "B", "C"] {
                paths.push(
                    rfd::FileDialog::new()
                        .set_title(format!("Choose recording {slot} · D uses Auto"))
                        .add_filter("Recording", &["osr"])
                        .pick_file()
                        .ok_or("Comparison cancelled.")?,
                );
            }
            s.compare(&paths)?;
        }
        "replay" => {
            let bytes = pick("osr", osu_replay::MAX_REPLAY_BYTES)?;
            return open_recording(session, &bytes);
        }
        _ => return Err("Unknown action."),
    }
    let current = session.as_ref().ok_or("No difficulty loaded.")?;
    Ok((current.title.clone(), current.duration()))
}
fn watch_file(
    session: &mut Option<Session>,
    path: &std::path::Path,
    expected: &str,
) -> Result<(String, f32), &'static str> {
    let bytes = osu_media::read_file(path, osu_replay::MAX_REPLAY_BYTES)
        .map_err(|_| "Recording unavailable.")?;
    use sha2::{Digest, Sha256};
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err("Recording changed. Refresh and choose again.");
    }
    open_recording(session, &bytes)
}

fn open_recording(
    session: &mut Option<Session>,
    bytes: &[u8],
) -> Result<(String, f32), &'static str> {
    let mut r = osu_replay::decode(bytes).map_err(|_| "Invalid recording.")?;
    if r.mods != 0 || r.rate != 1. || r.frames.is_empty() {
        return Err("Choose a NM recording.");
    }
    if !session.as_ref().is_some_and(|s| s.hash == r.hash) {
        let mut next = library::installed_chart(&r.hash).ok();
        if next.is_none() {
            open(&mut next, "map")?;
        }
        if !next.as_ref().is_some_and(|s| s.hash == r.hash) {
            return Err("Select the exact matching revision.");
        }
        if next.as_ref().is_none_or(|s| s.renderer.mode() != r.mode) {
            return Err("Replay and chart modes differ.");
        }
        *session = next;
    }
    let s = session.as_mut().ok_or("No map.")?;
    if s.renderer.mode() != r.mode {
        return Err("Replay and chart modes differ.");
    }
    s.art.players = [
        Details::new(&mut r, &s.renderer),
        Details::default(),
        Details::default(),
        Details::default(),
    ];
    s.art.saved_play = None;

    for (slot, player) in s.art.players.iter_mut().enumerate() {
        player.install(&mut s.renderer, slot, (slot == 0).then_some(&r));
    }
    s.frames = r.frames;
    s.others = None;
    s.offsets = [0; 4];
    Ok((s.title.clone(), s.duration()))
}

thread_local! {
    static HANDOFF: RefCell<Option<std::sync::mpsc::SyncSender<Request>>> = const { RefCell::new(None) };
}

fn confirm_replace(ui: &Toolbox, description: &str) -> Result<(), &'static str> {
    let p = ui.global::<Player>();
    if p.get_loading() {
        return Err("Viewer is busy. Retry.");
    }
    if p.get_duration() > 0.
        && rfd::MessageDialog::new()
            .set_title("Replace the current replay?")
            .set_description(description)
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            != rfd::MessageDialogResult::Ok
    {
        return Err("Opening cancelled.");
    }
    Ok(())
}

fn handoff(ui: &Toolbox, request: Request, status: &str) -> Result<(), &'static str> {
    let p = ui.global::<Player>();
    if p.get_loading()
        || !HANDOFF.with_borrow(|tx| tx.as_ref().is_some_and(|tx| tx.try_send(request).is_ok()))
    {
        return Err("Viewer is busy. Retry.");
    }
    p.set_loading(true);
    p.set_playing(false);
    p.set_status(status.into());
    if p.get_library_visible() {
        p.invoke_library(3, 0);
    }
    p.set_skin_picker(false);
    if p.get_immersive() {
        p.invoke_fullscreen(false);
    }
    ui.set_viewer_section("viewer".into());
    ui.set_return_route(ui.get_route());
    ui.set_route("replay-viewer".into());
    Ok(())
}

pub(crate) fn watch(ui: &Toolbox, path: std::path::PathBuf, key: String) {
    if confirm_replace(ui, "Open this recording in Replay Viewer?").is_ok()
        && let Err(message) = handoff(
            ui,
            Request::Watch(path, key),
            "Looking for the matching beatmap revision…",
        )
    {
        ui.global::<Player>().set_status(message.into());
    }
}

pub(crate) struct Preview(Box<Session>);

impl Preview {
    pub(crate) fn confirm(ui: &Toolbox) -> Result<(), &'static str> {
        confirm_replace(
            ui,
            "Preview this difficulty in Auto? Your collection draft will stay open.",
        )
    }

    pub(crate) fn prepare(revision: &str) -> Result<Self, &'static str> {
        library::installed_chart(&revision.to_ascii_lowercase()).map(|s| Self(Box::new(s)))
    }

    pub(crate) fn open(self, ui: &Toolbox) -> Result<(), &'static str> {
        handoff(
            ui,
            Request::Library(Box::new(library::Selection::Play(self.0))),
            "Opening Auto preview…",
        )
    }
}

pub(crate) fn fixture(
    ui: &Toolbox,
    map: std::path::PathBuf,
    plays: Vec<std::path::PathBuf>,
) -> Result<(), &'static str> {
    HANDOFF.with_borrow(|tx| {
        tx.as_ref()
            .ok_or("No viewer")?
            .try_send(Request::Fixture(map, plays))
            .map_err(|_| "Viewer busy")
    })?;
    ui.global::<Player>().set_loading(true);
    Ok(())
}
fn load_fixture(
    session: &mut Option<Session>,
    map: std::path::PathBuf,
    plays: &[std::path::PathBuf],
) -> Result<(String, f32), &'static str> {
    let bytes = osu_media::read_file(&map, 8 << 20).map_err(|_| "Unreadable beatmap")?;
    let chart = osu_replay::beatmap(&bytes).map_err(|_| "Invalid beatmap")?;
    let title = format!("{} [{}]", chart.title, chart.version);
    let mut s = Session {
        art: Art {
            artist: chart.artist.clone(),
            ..artwork(&map, &bytes)
        },
        columns: chart.cs.round_ties_even().clamp(1., 18.) as i32,
        renderer: ReplayRenderer::new(chart).ok_or("Unsupported replay chart")?,
        title,
        hash: format!("{:x}", md5::compute(bytes)),
        frames: Vec::new(),
        offsets: [0; 4],
        others: Some(Default::default()),
    };
    // The ordinary three-path trace is a roster. UI comparisons opt in
    // explicitly to a single recording, skin and matching background.
    let single =
        matches!(plays.len(), 2 | 3) && std::env::args_os().any(|a| a == "--snapshot-single");
    let background_path = if single { plays.get(2) } else { plays.get(7) };
    let plays = if single { &plays[..2] } else { plays };
    if let [one, snapshot] = plays {
        s.assign([Some(one), None, None, None], [0; 4])?;
        if single {
            s.others = None;
            s.art.players[0].label = "Local".into();
        }
        let skin = skin::snapshot(snapshot)?;
        eprintln!(
            "Mode skin sprites={} rejected={} mania layouts={}",
            skin.images.len(),
            skin.rejected.len(),
            skin.mania.len()
        );
        s.art.skins.push(skin);
    } else if let [one] = plays {
        s.assign([Some(one), None, None, None], [0; 4])?;
    } else if !plays.is_empty() {
        s.compare(plays.get(..3).ok_or("Missing recordings")?)?;
        for (index, path) in plays[3..].iter().take(4).enumerate() {
            let skin = skin::snapshot(path)?;
            eprintln!(
                "Skin {} sprites={} sounds={} rejected={} head={} overlay={} cursor={} ball={}",
                index,
                skin.images.len(),
                skin.sounds.len(),
                skin.rejected.len(),
                skin.image("hitcircle").is_some(),
                skin.image("hitcircleoverlay").is_some(),
                skin.image("cursor").is_some(),
                skin.image("sliderb").is_some()
            );
            if !["hitcircle", "hitcircleoverlay", "cursor", "sliderb"]
                .iter()
                .all(|stem| skin.image(stem).is_some())
            {
                return Err("Missing skin sprites.");
            }
            s.art.skins.push(skin);
        }
    }
    if let Some(path) = background_path {
        let image = background::selected(path).ok_or("Could not decode background")?;
        s.art.background = Some(Buffer::clone_from_slice(
            image.as_raw(),
            image.width(),
            image.height(),
        ));
    }
    if plays.len() == 9 {
        s.art.song = Some(plays[8].clone().into());
        s.art.sound_source = 1;
        s.art.mix = Some(prepare_mix(&s, true)?);
    }
    eprintln!(
        "Input mode={} frame counts={:?}",
        s.renderer.mode(),
        [1, 2, 3, 4].map(|i| s.input(i).len())
    );
    eprintln!("Background loaded={}", s.art.background.is_some());
    let result = (s.title.clone(), s.duration());
    *session = Some(s);
    Ok(result)
}

pub(crate) fn roster(ui: &Toolbox, map: PathBuf, slots: [Option<PathBuf>; 4], offsets: [i32; 4]) {
    let p = ui.global::<Player>();
    if p.get_loading() {
        return;
    }
    if HANDOFF.with_borrow(|tx| {
        tx.as_ref()
            .is_some_and(|t| t.try_send(Request::Roster(map, slots, offsets)).is_ok())
    }) {
        p.set_loading(true);
        p.set_playing(false);
        ui.set_viewer_section("viewer".into());
    } else {
        p.set_status("Busy. Try again.".into());
    }
}
fn load_roster(
    session: &mut Option<Session>,
    map: PathBuf,
    slots: [Option<PathBuf>; 4],
    offsets: [i32; 4],
) -> Result<(String, f32), &'static str> {
    let mut pending = None;
    load_fixture(&mut pending, map, &[])?;
    let s = pending.as_mut().ok_or("No map")?;
    s.assign(slots.each_ref().map(Option::as_ref), offsets)?;
    if let Some(previous) = session.as_mut().filter(|old| old.hash == s.hash) {
        s.art.song = previous.art.song.take();
        s.art.skins = std::mem::take(&mut previous.art.skins);
        s.art.sound_source = previous.art.sound_source;
    }
    let result = (s.title.clone(), s.duration());
    *session = pending;
    Ok(result)
}
struct InstalledSkins {
    root: PathBuf,
    entries: Vec<osu_lazer::SkinInfo>,
}

impl InstalledSkins {
    fn scan(folder: &std::path::Path) -> Result<Self, &'static str> {
        let root = osu_media::selected_directory(folder)
            .map_err(|_| "Cannot access the selected folder.")?;
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut entries = osu_lazer::skins(&root, || Instant::now() >= deadline)
            .map_err(|_| "Choose the lazer data folder containing client.realm.")?;
        if entries.is_empty() {
            return Err("No custom skins found here.");
        }
        entries.sort_by_cached_key(|skin| skin.name.to_lowercase());
        Ok(Self { root, entries })
    }
    fn apply(&self, s: &mut Session, slots: [i32; 4]) -> Result<(String, f32), &'static str> {
        let count = if s.others.is_some() { 4 } else { 1 };
        let mut selected = Vec::with_capacity(count);
        for index in slots.into_iter().take(count) {
            let entry = self
                .entries
                .get(index as usize)
                .ok_or("Select a skin for each player.")?;
            let mut skin = skin::lazer(&self.root, &entry.id)?;
            skin.name.clone_from(&entry.name);
            selected.push(skin);
        }
        s.art.skins = selected;
        Ok((s.title.clone(), s.duration()))
    }
}

enum Request {
    Library(Box<library::Selection>),
    Installed([i32; 4]),
    Roster(PathBuf, [Option<PathBuf>; 4], [i32; 4]),
    Fixture(std::path::PathBuf, Vec<std::path::PathBuf>),
    Watch(std::path::PathBuf, String),
    Open(String),
    Draw(u64, f32, bool, RenderSettings),
}
enum Reply {
    Catalog(Vec<String>),
    Opened(Result<(String, f32), &'static str>),
    Frame(u64, f32, bool, Vec<Buffer>),
}

// Never reenter the renderer from its own notification. Let a fresh UI event
// consume the latest clock after both surfaces finish this frame.
type Callback = RefCell<Option<Box<dyn FnMut()>>>;
type Tick = Rc<Callback>;
type RenderSamples = Rc<[Cell<(u32, Option<wgpu::PresentMode>)>; 2]>;
#[derive(Clone)]
struct Pump {
    tick: std::rc::Weak<Callback>,
    main: Rc<Cell<bool>>,
    grid: Rc<Cell<bool>>,
    queued: Rc<Cell<bool>>,
    rates: RenderSamples,
    enabled: bool,
}
impl Pump {
    fn rendered(&self, grid: bool) {
        let sample = &self.rates[usize::from(grid)];
        let (n, old) = sample.get();
        let mode = i_slint_renderer_femtovg::wgpu::current_present_mode();
        if old != Some(mode) {
            eprintln!("Replay surface grid={grid} present={mode:?}");
        }
        sample.set((n.saturating_add(1), Some(mode)));
        self.ready();
    }

    fn ready(&self) {
        if !self.enabled || self.main.get() || self.grid.get() || self.queued.replace(true) {
            return;
        }
        let next = self.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            next.queued.set(false);
            if !next.main.get()
                && !next.grid.get()
                && let Some(tick) = next.tick.upgrade()
                && let Ok(mut task) = tick.try_borrow_mut()
                && let Some(f) = task.as_mut()
            {
                f();
            }
        });
    }
}
struct Link(Option<LinkedViewer>);
impl Drop for Link {
    fn drop(&mut self) {
        if let Some(window) = self.0.take() {
            let remote = window.global::<Player>();
            remote.set_tile_a(Default::default());
            remote.set_tile_b(Default::default());
            remote.set_tile_c(Default::default());
            remote.set_tile_d(Default::default());
            let _ = window.hide();
        }
    }
}
fn open_link(
    ui: &Toolbox,
    waiting: &Rc<Cell<bool>>,
    pump: Pump,
    trace: &crate::trace::Trace,
) -> Result<LinkedViewer, slint::PlatformError> {
    let linked = LinkedViewer::new()?;
    let remote = linked.as_weak();
    linked.global::<Player>().on_fullscreen(move |enabled| {
        if let Some(window) = remote.upgrade() {
            window.window().set_fullscreen(enabled);
            window.global::<Player>().set_immersive(enabled);
        }
    });
    let main = ui.as_weak();
    linked.window().on_close_requested(move || {
        if let Some(ui) = main.upgrade() {
            ui.global::<Player>().set_linked(false);
        }
        slint::CloseRequestResponse::HideWindow
    });
    let main = ui.as_weak();
    linked.global::<Player>().on_seek(move |t| {
        if let Some(ui) = main.upgrade() {
            ui.global::<Player>().invoke_seek(t);
        }
    });
    let main = ui.as_weak();
    linked.global::<Player>().on_open(move |action| {
        if matches!(action.as_str(), "grid-pair" | "grid-four")
            && let Some(ui) = main.upgrade()
        {
            ui.global::<Player>().set_paired(action == "grid-pair");
        } else if action == "metrics"
            && let Some(ui) = main.upgrade()
        {
            let prefs = ui.global::<crate::bindings::Preferences>();
            prefs.set_overlay(!prefs.get_overlay());
        } else if matches!(action.as_str(), "toggle-unlimited" | "toggle-uncapped")
            && let Some(ui) = main.upgrade()
        {
            let options = ui.global::<ViewerOptions>();
            if options.get_gpu_available() {
                if action == "toggle-uncapped" {
                    options.set_uncapped(!options.get_uncapped());
                } else {
                    options.set_unlimited(!options.get_unlimited());
                }
            }
        } else if action == "toggle"
            && let Some(ui) = main.upgrade()
        {
            let p = ui.global::<Player>();
            if !p.get_loading() {
                if p.get_time() >= p.get_duration() {
                    p.invoke_seek(0.);
                }
                p.set_playing(!p.get_playing());
            }
        }
    });
    let done = waiting.clone();
    let linked_trace = trace.clone();
    let metrics = crate::metrics::connect_linked(ui, &linked);
    let notifier = linked.window().set_rendering_notifier(move |state, _| {
        metrics(&state);
        if matches!(
            state,
            slint::RenderingState::AfterRendering | slint::RenderingState::RenderingTeardown
        ) && done.replace(false)
            && matches!(state, slint::RenderingState::AfterRendering)
        {
            linked_trace.rendered(true);
            pump.rendered(true);
        }
    });

    if trace.active() && !trace.raster_still() && notifier.is_err() {
        return Err(slint::PlatformError::Other(
            "No linked rendering notifier".into(),
        ));
    }
    trace.link(&linked);
    linked.show()?;
    if std::env::args_os().any(|arg| arg == "--viewer-pages") {
        crate::workflows::observe_grid(&linked);
    }
    Ok(linked)
}

fn keeps_position(action: &str) -> bool {
    matches!(
        action,
        "grid"
            | "solo"
            | "file-b"
            | "file-c"
            | "file-d"
            | "auto-b"
            | "auto-c"
            | "auto-d"
            | "toggle-auto"
            | "skin"
            | "audio"
            | "lazer-list"
            | "lazer-apply"
    ) || action.starts_with("hits-")
}

pub(crate) fn connect(
    ui: &Toolbox,
    trace: crate::trace::Trace,
) -> Result<Timer, slint::PlatformError> {
    // All imported wgpu images on this UI thread are rendered replay
    // targets. Alpha blending over the clear color premultiplies RGB.
    i_slint_renderer_femtovg::wgpu::premultiplied_imports(true);
    let host = ui.as_weak();
    ui.global::<Player>().on_fullscreen(move |enabled| {
        if let Some(window) = host.upgrade() {
            window.window().set_fullscreen(enabled);
            window.global::<Player>().set_immersive(enabled);
        }
    });
    let waiting = Rc::new(Cell::new(false));
    let mut link = Link(None);
    let (tx, rx) = sync_channel(1);
    let (out, results) = sync_channel(1);
    HANDOFF.set(Some(tx.clone()));
    library::connect(ui, tx.clone());
    let shared = Arc::new(RwLock::new(None::<Session>));
    let version = Arc::new(AtomicU64::new(0));
    let changing = version.clone();
    let worker = shared.clone();
    std::thread::spawn(move || {
        let mut installed: Option<InstalledSkins> = None;
        while let Ok(job) = rx.recv() {
            let Ok(mut session) = worker.write() else {
                break;
            };
            if !matches!(&job, Request::Draw(..)) {
                changing.fetch_add(1, Ordering::AcqRel);
            }
            let keep = matches!(&job, Request::Library(item) if !matches!(item.as_ref(),library::Selection::Play(..)))
                || matches!(&job, Request::Installed(_))
                || matches!(&job,Request::Open(action) if keeps_position(action));
            let reply = match job {
                Request::Library(item) => Reply::Opened(item.apply(&mut session)),
                Request::Fixture(map, plays) => {
                    Reply::Opened(load_fixture(&mut session, map, &plays))
                }
                Request::Roster(map, slots, offsets) => {
                    Reply::Opened(load_roster(&mut session, map, slots, offsets))
                }
                Request::Watch(path, key) => Reply::Opened(watch_file(&mut session, &path, &key)),
                Request::Open(action) if action == "lazer-list" => {
                    let selected = rfd::FileDialog::new()
                        .set_title("Choose lazer data folder containing client.realm")
                        .pick_folder()
                        .ok_or("Skin selection cancelled.")
                        .and_then(|path| InstalledSkins::scan(&path));
                    match selected {
                        Ok(catalog) => {
                            let labels = catalog
                                .entries
                                .iter()
                                .map(|s| format!("{} · {}", s.name, s.author))
                                .collect();
                            installed = Some(catalog);
                            Reply::Catalog(labels)
                        }
                        Err(message) => Reply::Opened(Err(message)),
                    }
                }
                Request::Installed(slots) => Reply::Opened(match (&installed, session.as_mut()) {
                    (Some(catalog), Some(s)) => catalog.apply(s, slots),
                    _ => Err("Choose a lazer installation first."),
                }),
                Request::Open(action) => Reply::Opened(open(&mut session, &action)),
                Request::Draw(epoch, t, grid, cfg) => {
                    let Some(s) = session.as_mut() else { continue };
                    s.renderer.set_options(cfg.cursor, cfg.trails, cfg.mania);
                    s.renderer.set_flying_notes(cfg.flying_notes);
                    let mut buffers = Vec::new();
                    for i in cfg.views(grid) {
                        let (w, h) = cfg.size(i);
                        let mut buffer = Buffer::new(w, h);
                        let input: &[(f64, f32, f32, u32)] = match (i, &s.others) {
                            (0 | 1, _) => &s.frames,
                            (2..=4, Some(pair)) => &pair[i - 2],
                            _ => &[],
                        };
                        s.renderer.select_recording(i.saturating_sub(1));
                        s.renderer.set_stable_field(s.stable_field(i));
                        if !s.renderer.render_skinned(
                            f64::from(t) + f64::from(s.offsets[i.saturating_sub(1)]),
                            input,
                            Strategy::Cached,
                            (w, h),
                            buffer.make_mut_bytes(),
                            (
                                s.art.skins.get(i.saturating_sub(1)),
                                s.art.background.is_some() || s.stage_shade(),
                            ),
                        ) {
                            break;
                        }
                        buffers.push(buffer);
                    }
                    Reply::Frame(epoch, t, grid, buffers)
                }
            };
            if matches!(&reply, Reply::Opened(Ok(_)))
                && let Some(s) = session.as_mut()
            {
                s.art.keep_position = keep;
                if s.renderer.mode() == 0 {
                    let mut auto = None;
                    for slot in 0..if s.others.is_some() { 4 } else { 1 } {
                        if s.input(slot + 1).is_empty() && s.art.players[slot].analysis.is_none() {
                            if s.art.auto_frames.is_empty() {
                                s.art.auto_frames = s.renderer.auto_input();
                            }
                            if auto.is_none() && !s.art.auto_frames.is_empty() {
                                auto = s
                                    .renderer
                                    .analyze_auto_hud(&s.art.auto_frames)
                                    .map(|(a, h)| (Arc::new(a), h));
                            }
                            if let Some((a, h)) = &auto {
                                s.art.players[slot].analysis = Some(a.clone());
                                s.renderer.set_recorded_input(
                                    slot,
                                    &s.art.auto_frames,
                                    false,
                                    Some(h),
                                );
                                s.art.players[slot].live = h.clone();
                            }
                        }
                    }
                }
                if s.others.is_none() {
                    s.art.sound_source = 0;
                }
                s.art.playable = std::array::from_fn(|slot| {
                    s.art.skins.get(slot).is_some_and(|skin| {
                        s.art.players[slot]
                            .sound_plan
                            .playable(skin, s.offsets[slot])
                    })
                });
                if !s.art.playable[s.art.sound_source] {
                    s.art.sound_source = s
                        .art
                        .playable
                        .iter()
                        .position(|&available| available)
                        .unwrap_or(0);
                }
                if s.art.mix.is_none() && s.art.playable[s.art.sound_source] {
                    s.art.mix = prepare_mix(s, false).ok();
                }
                let duration = s.duration();
                let steps = if s.frames.is_empty() && s.renderer.mode() == 0 {
                    &s.art.auto_frames
                } else {
                    &s.frames
                };
                let frames = if s.renderer.mode() == 0 {
                    steps.as_slice()
                } else {
                    &[]
                };
                s.art.timeline = crate::timeline::build(
                    frames,
                    s.art.players[0].analysis.as_deref(),
                    duration,
                    s.offsets[0],
                )
                .with_steps(steps, s.offsets[0], duration)
                .with_object_times(s.renderer.objects().iter().map(|o| o.time), duration);
            }
            drop(session);
            if out.send(reply).is_err() {
                break;
            }
        }
    });
    let epoch = Rc::new(Cell::new(0u64));
    let weak = ui.as_weak();
    let audio = Rc::new(crate::audio::AudioController::default());
    let explicit = Rc::new(Cell::new(false));
    let seek_audio = explicit.clone();
    let commands = tx.clone();
    ui.global::<Player>()
        .on_parse_clock(|s| crate::editor::clock_ms(s.as_str()).unwrap_or(-1));
    ui.global::<Player>().on_open(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Player>();
        if p.get_loading() {
            return;
        }
        let keep = keeps_position(action.as_str());
        let job = if action == "lazer-apply" {
            Request::Installed([
                p.get_skin_a(),
                p.get_skin_b(),
                p.get_skin_c(),
                p.get_skin_d(),
            ])
        } else {
            Request::Open(action.into())
        };
        if commands.try_send(job).is_ok() {
            // Loading freezes the clock. Keep the latest transport intent through cancellation.
            if !keep {
                p.set_playing(false);
            }
            p.set_loading(true);
            p.set_status("Opening…".into());
        } else {
            p.set_status("Busy. Try again.".into());
        }
    });
    let weak = ui.as_weak();
    let revision = epoch.clone();
    ui.global::<Player>().on_seek(move |t| {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Player>();
        p.set_time(t.clamp(0., p.get_duration()));
        seek_audio.set(true);
        revision.set(revision.get().wrapping_add(1));
    });
    let timer = Timer::default();
    let weak = ui.as_weak();
    let gpu = Rc::new(RefCell::new(None));
    let active = gpu.clone();
    let outstanding = Rc::new(Cell::new(false));
    let pending = outstanding.clone();
    let tick: Tick = Rc::new(RefCell::new(None));
    let pump = Pump {
        tick: Rc::downgrade(&tick),
        main: pending.clone(),
        grid: waiting.clone(),
        queued: Rc::default(),
        rates: Rc::default(),
        // Traces opt in so the timer remains a reproducible control. Keep the
        // periodic tick as a fallback when either surface stops sending events.
        enabled: if trace.active() {
            std::env::args_os().any(|a| a == "--frame-pump")
        } else {
            !std::env::args_os().any(|a| a == "--timer-only" || a == "--software")
        },
    };
    let notify = pump.clone();
    let reset = Rc::new(Cell::new(false));
    let invalidate = reset.clone();
    let primary_trace = trace.clone();
    let _ = ui
        .window()
        .set_rendering_notifier(move |state, api| match (state, api) {
            (
                slint::RenderingState::RenderingSetup,
                slint::GraphicsAPI::WGPU30 { device, queue, .. },
            ) => {
                invalidate.set(true);
                active.replace(Some(Batch {
                    sharing: Sharing::configured(),
                    device: device.clone(),
                    queue: queue.clone(),
                    views: Vec::new(),
                    stream: None,
                    overlay: None,
                    checked_hud: false,
                }));
                eprintln!("WGPU 30 rendering initialized");
            }
            (slint::RenderingState::BeforeRendering, _) => crate::metrics::rendering(),
            (slint::RenderingState::AfterRendering, _) => {
                crate::metrics::rendered();
                if pending.replace(false) {
                    primary_trace.rendered(false);
                    notify.rendered(false);
                }
            }
            (slint::RenderingState::RenderingTeardown, _) => {
                invalidate.set(true);
                active.replace(None);
            }
            _ => {}
        });
    let mut accuracy_fonts: [Option<digits::SlintFont>; 4] = Default::default();
    let mut combo_fonts: [Option<digits::SlintFont>; 4] = Default::default();
    let mut captions: [PlayReadout; 4] = Default::default();
    let mut hud_indices = [None; 4];
    let mut fallback_song = None;
    let mut mix_warning = None;
    let mut last_audio = Instant::now();
    let mut rate_start = Instant::now();
    let mut rate_state = None;
    let mut raster_active = false;
    let widget_hud = trace.active() && std::env::args_os().any(|a| a == "--slint-hud");
    let disable_flight = trace.active() && std::env::args_os().any(|a| a == "--no-flying-notes");
    let mailbox = std::env::args_os().any(|a| a == "--mailbox");
    let use_stream = trace.active() && std::env::args_os().any(|a| a == "--gpu-stream");
    let mut previous_sets = 0u64;
    let mut failed_stream = None;
    let direct_sync = std::env::var_os("TOOLBOX_REPLAY_DIRECT_SYNC").is_some();
    ui.global::<ViewerOptions>()
        .set_uncapped(std::env::args_os().any(|a| a == "--uncapped"));
    let mut visible = false;
    let mut rendered_views = 0..1;
    let mut last_preview = (false, None);
    let mut busy = false;
    let mut last = Instant::now();
    let mut requested = None;
    let mut playing = false;
    let bookmarks = crate::bookmarks::Store::new(ui);
    let mut selected_chart = None;
    let mut position = 0_f64;
    let mut deferred_reply = None;
    *tick.borrow_mut() = Some(Box::new(move || {
        if trace.finished() {
            return;
        }
        let pumped = Instant::now();
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Player>();
        if ui.get_route() != "replay-viewer"
            && !visible
            && !busy
            && !playing
            && !p.get_playing()
            && !p.get_loading()
        {
            return;
        }
        let options = ui.global::<ViewerOptions>();
        let mut cfg = RenderSettings {
            solo_view: 0,
            cursor: options.get_cursor_size(),
            trails: options.get_trails(),
            flying_notes: options.get_flying_notes() && !disable_flight,
            mania: options.get_mania_speed(),
            quality: options.get_quality(),
            gpu_hud: !widget_hud
                && options.get_quality() == 1.
                && options.get_show_hud()
                && options.get_show_keys()
                && options.get_show_score()
                && p.get_standard(),
        };
        let section = ui.get_viewer_section();
        let managing = matches!(section.as_str(), "compare" | "inputs")
            && ui.get_route() == "replay-viewer"
            && !ui.get_settings_open();
        let in_viewer = section == "viewer" || managing;
        let show = in_viewer
            && p.get_linked()
            && p.get_compare()
            && ui.get_route() == "replay-viewer"
            && !ui.get_settings_open();
        if show != visible {
            hud_indices = [None; 4];
            let result = if show {
                open_link(&ui, &waiting, pump.clone(), &trace).map(|w| link.0 = Some(w))
            } else if let Some(l) = link.0.take() {
                l.hide()
            } else {
                Ok(())
            };
            if result.is_err() {
                p.set_status("Could not change the linked window.".into());
                p.set_linked(false);
                return;
            }
            visible = show;
            waiting.set(false);
            epoch.set(epoch.get().wrapping_add(1));
        }
        let linked_grid = link.0.as_ref().is_some_and(|l| !l.window().is_minimized());
        let preview = (managing && section == "compare" && p.get_compare())
            .then(|| p.get_preview_slot().clamp(0, 3) as usize);
        if (managing, preview) != last_preview {
            last_preview = (managing, preview);
            p.set_tile_a(Default::default());
            hud_indices = [None; 4];
            requested = None;
            epoch.set(epoch.get().wrapping_add(1));
        }
        // With no visible grid only encode the selected playfield. View 0
        // is the main window and 1..=4 are linked A through D.
        let grid = linked_grid;
        if !grid && let Some(slot @ 1..=3) = preview {
            cfg.solo_view = slot + 1;
        }
        if rendered_views != cfg.views(grid) {
            rendered_views = cfg.views(grid);
            if let Some(batch) = gpu.borrow_mut().as_mut() {
                batch.stream = None;
            }
            previous_sets = 0;
            epoch.set(epoch.get().wrapping_add(1));
            requested = None;
        }
        let owner_visible = !ui.window().is_minimized();
        if linked_grid && !owner_visible {
            // The grid remains the presentation clock while the owner is minimized.
            outstanding.set(false);
        }
        if !linked_grid {
            waiting.set(false);
        }
        if let Some(linked) = &link.0 {
            let remote = linked.global::<Player>();
            let other = linked.global::<ViewerOptions>();
            let shown = grid && ui.global::<crate::bindings::Preferences>().get_overlay();
            if linked.get_show_metrics() != shown {
                linked.set_show_metrics(shown);
            }
            other.set_gpu_available(gpu.borrow().is_some());
            other.set_show_hud(options.get_show_hud());
            other.set_show_keys(options.get_show_keys());
            other.set_show_score(options.get_show_score());
            other.set_dim(options.get_dim());
            remote.set_paired(p.get_paired());
            remote.set_offsets(p.get_offsets());
            remote.set_standard(p.get_standard());
            remote.set_ruleset(p.get_ruleset());
            remote.set_backdrop(p.get_backdrop());
            remote.set_stage_shade(p.get_stage_shade());
            linked.global::<Palette>().set_index(ui.get_palette_index());
            remote.set_playing(p.get_playing());
            remote.set_loading(p.get_loading());
            remote.set_title(p.get_title());
            remote.set_duration(p.get_duration());
        }
        let publish = |at: f32, images: Vec<slint::Image>, baked: bool| {
            p.set_gpu_hud(baked);
            if let Some(slot @ 1..=3) = preview
                && let Some(frame) = images.get(if grid { slot + 1 } else { 0 })
            {
                p.set_tile_a(frame.clone());
            }
            if let [main, a, b, c, d] = images.as_slice()
                && let Some(linked) = &link.0
            {
                let remote = linked.global::<Player>();
                remote.set_gpu_hud(baked);
                remote.set_tile_a(a.clone());
                remote.set_tile_b(b.clone());
                remote.set_tile_c(c.clone());
                remote.set_tile_d(d.clone());
                remote.set_clock(
                    format!(
                        "{} / {}",
                        crate::lyrics::clock(at as i32),
                        crate::lyrics::clock(p.get_duration() as i32)
                    )
                    .into(),
                );
                remote.set_time(at);
                remote.set_card_clock(crate::lyrics::clock(at as i32).into());
                p.set_frame(main.clone());
                linked.window().request_redraw();
            } else if cfg.solo_view == 0
                && let Some(main) = images.into_iter().next()
            {
                p.set_frame(main);
            }
            if owner_visible {
                ui.window().request_redraw();
            }
        };
        if reset.replace(false) {
            outstanding.set(false);
            requested = None;
            epoch.set(epoch.get().wrapping_add(1));
            p.set_frame(slint::Image::default());
        }
        let now = Instant::now();
        let dt = if playing && p.get_playing() && !p.get_loading() {
            now.duration_since(last).as_secs_f64() * 1000.
        } else {
            0.
        };
        last = now;
        playing = p.get_playing();
        if let Some(reply) = deferred_reply.take().or_else(|| results.try_recv().ok()) {
            match reply {
                Reply::Catalog(names) => {
                    p.set_loading(false);
                    p.set_skin_names(slint::ModelRc::new(slint::VecModel::from(
                        names
                            .into_iter()
                            .map(slint::SharedString::from)
                            .collect::<Vec<_>>(),
                    )));
                    p.set_skin_a(0);
                    p.set_skin_b(0);
                    p.set_skin_c(0);
                    p.set_skin_d(0);
                    p.set_skin_picker(true);
                    p.set_status("Choose installed skins".into());
                }
                Reply::Opened(result) => {
                    p.set_loading(false);
                    match result {
                        Ok((title, duration)) => {
                            p.set_skin_picker(false);
                            audio.clear();
                            hud_indices = [None; 4];
                            p.set_stats_a(Default::default());
                            if let Some(linked) = &link.0 {
                                let remote = linked.global::<Player>();
                                remote.set_stats_a(Default::default());
                                remote.set_stats_b(Default::default());
                                remote.set_stats_c(Default::default());
                                remote.set_stats_d(Default::default());
                            }
                            p.set_audio_status("".into());
                            if let Some(batch) = gpu.borrow_mut().as_mut() {
                                batch.stream = None;
                                batch.views.clear();
                                batch.overlay = None;
                                batch.checked_hud = false;
                            }
                            let Ok(mut loaded) = shared.try_write() else {
                                // A retiring stream may still be releasing its last read.
                                deferred_reply = Some(Reply::Opened(Ok((title, duration))));
                                p.set_loading(true);
                                return;
                            };
                            let Some(session) = loaded.as_mut() else {
                                return;
                            };
                            fallback_song = None;
                            mix_warning = None;
                            let mut mixing = false;
                            if let Some(mix) = session.art.mix.take() {
                                if let Err(message) =
                                    audio.open_with_hitsounds(mix.song, mix.waves, mix.events)
                                {
                                    mix_warning = Some(message);
                                    if let Some(song) = &session.art.song {
                                        audio.open(song.clone());
                                    }
                                    p.set_audio_status(
                                        format!("Hitsounds unavailable · {message}").into(),
                                    );
                                } else {
                                    mixing = true;
                                    fallback_song = session.art.song.clone();
                                    p.set_audio_status("Loading audio…".into());
                                }
                            } else if let Some(path) = &session.art.song {
                                audio.open(path.clone());
                                p.set_audio_status("Loading audio…".into());
                            }
                            let slot = session.art.sound_source;
                            p.set_sound_slot(if mixing && session.art.playable[slot] {
                                slot as i32
                            } else {
                                -1
                            });
                            p.set_playable(slint::ModelRc::from(&session.art.playable[..]));
                            let backdrop = session
                                .art
                                .background
                                .clone()
                                .map(slint::Image::from_rgba8)
                                .unwrap_or_else(stage_backdrop);
                            p.set_stage_shade(session.stage_shade());
                            p.set_backdrop(backdrop.clone());

                            crate::timeline::publish(&ui, &session.art.timeline);
                            let name = |i: usize| {
                                let raw = &session.art.players[i].label;
                                let player = if raw.is_empty() { "Auto" } else { raw.as_str() };
                                let offset = session.offsets[i];
                                if offset == 0 {
                                    slint::SharedString::from(player)
                                } else {
                                    format!("{player} ({offset:+} ms)").into()
                                }
                            };
                            // Allocate Slint strings and badge models only when the session changes.
                            let font = |i: usize, combo: bool| {
                                digits::Font::load(session.art.skins.get(i)?, combo, |sprite| {
                                    Some(slint::Image::from_rgba8(Buffer::clone_from_slice(
                                        &sprite.rgba,
                                        sprite.width,
                                        sprite.height,
                                    )))
                                })
                            };
                            accuracy_fonts = std::array::from_fn(|i| font(i, false));
                            combo_fonts = std::array::from_fn(|i| {
                                if matches!(session.renderer.mode(), 2 | 3) {
                                    None
                                } else {
                                    font(i, true)
                                }
                            });
                            captions = std::array::from_fn(|i| {
                                let player = &session.art.players[i];
                                let mods = player
                                    .mods
                                    .iter()
                                    .map(|code| slint::SharedString::from(code.as_str()))
                                    .collect::<Vec<_>>();
                                let mut readout = PlayReadout {
                                    mania: session.renderer.mode() == 3,
                                    taiko: session.renderer.mode() == 1,
                                    catcher: session.renderer.mode() == 2,
                                    player: if session.input(i + 1).is_empty() {
                                        "Auto".into()
                                    } else if player.label.trim().is_empty() {
                                        "—".into()
                                    } else {
                                        player.label.trim().into()
                                    },
                                    skin: session
                                        .art
                                        .skins
                                        .get(i)
                                        .map(|skin| {
                                            skin.name
                                                .split_whitespace()
                                                .collect::<Vec<_>>()
                                                .join(" ")
                                        })
                                        .unwrap_or_default()
                                        .into(),
                                    mods: slint::ModelRc::new(slint::VecModel::from(mods)),
                                    ..Default::default()
                                };
                                if session.renderer.mode() != 0 && !player.mode_hud {
                                    readout.score = player.score.as_str().into();
                                    readout.combo = player.combo.as_str().into();
                                }
                                if let Some(skin) = session.art.skins.get(i) {
                                    load_scorebar(&mut readout, skin);
                                }
                                readout
                            });
                            p.set_offsets(slint::ModelRc::new(slint::VecModel::from(
                                session.offsets.to_vec(),
                            )));
                            let results = session
                                .art
                                .players
                                .iter()
                                .enumerate()
                                .map(|(i, play)| {
                                    let mods = if play.mods.is_empty() {
                                        "NM".to_owned()
                                    } else {
                                        play.mods.join("")
                                    };
                                    let accuracy = play
                                        .accuracy
                                        .map(|value| format!(" · {value:.2}% final"))
                                        .unwrap_or_default();
                                    slint::SharedString::from(format!(
                                        "{mods} · {} ms{accuracy}",
                                        session.offsets[i]
                                    ))
                                })
                                .collect::<Vec<_>>();
                            p.set_results(slint::ModelRc::new(slint::VecModel::from(results)));
                            p.set_label_a(name(0));
                            p.set_label_b(name(1));
                            p.set_label_c(name(2));
                            p.set_label_d(name(3));
                            let first = &session.art.players[0];
                            p.set_name(if first.label.is_empty() {
                                "Auto".into()
                            } else {
                                first.label.clone().into()
                            });
                            p.set_recorded_final(
                                format!(
                                    "{} points · {} · {} {}",
                                    first.score.trim_start_matches("Final score "),
                                    first.combo.trim_start_matches("Max combo "),
                                    first.misses,
                                    if first.misses == 1 { "miss" } else { "misses" }
                                )
                                .into(),
                            );
                            p.set_score(first.score.clone().into());
                            p.set_combo(first.combo.clone().into());
                            p.set_lazer(first.lazer);
                            p.set_artist(session.art.artist.clone().into());
                            p.set_music_loaded(session.art.song.is_some());
                            p.set_mod_label(if first.mods.is_empty() {
                                "NM".into()
                            } else {
                                first.mods.join("").into()
                            });
                            ui.global::<ViewerOptions>()
                                .set_mode(i32::from(session.renderer.mode()));
                            p.set_standard(session.renderer.mode() == 0);
                            p.set_automatic(session.frames.is_empty());
                            p.set_can_return(session.art.saved_play.is_some());

                            let compare = session.others.is_some();
                            let first_comparison = compare && !p.get_compare();
                            p.set_compare(compare);
                            if !session.art.keep_position || !compare {
                                p.set_preview_slot(0);
                            }
                            p.set_tile_a(Default::default());
                            p.set_stats_b(captions[1].clone());
                            p.set_stats_c(captions[2].clone());
                            p.set_stats_d(captions[3].clone());
                            p.set_next_track(
                                (1..=3)
                                    .find(|i| session.input(i + 1).is_empty())
                                    .unwrap_or(0) as i32,
                            );
                            if !compare {
                                p.set_linked(false);
                            } else if first_comparison && !trace.active() {
                                p.set_linked(true);
                            }
                            if !session.art.keep_position {
                                p.set_looping(false);
                                p.set_loop_start(0.);
                                p.set_loop_end(0.);
                                p.set_linked(compare && !trace.active());
                            } else if p.get_loop_start() >= duration || p.get_loop_end() > duration
                            {
                                p.set_looping(false);
                                p.set_loop_start(0.);
                                p.set_loop_end(0.);
                            }
                            if selected_chart.as_ref() != Some(&session.hash) {
                                bookmarks.select(&ui, &session.hash, session.renderer.mode());
                                selected_chart = Some(session.hash.clone());
                            }
                            p.set_difficulty(
                                title
                                    .rsplit_once(" [")
                                    .map_or(title.as_str(), |(_, version)| {
                                        version.strip_suffix(']').unwrap_or(version)
                                    })
                                    .into(),
                            );
                            p.set_title(title.into());
                            p.set_duration(duration);
                            p.invoke_seek(if session.art.keep_position {
                                p.get_time()
                            } else {
                                0.
                            });
                            let mode = ["osu!standard", "osu!taiko", "osu!catch", "osu!mania"]
                                [session.renderer.mode() as usize];
                            p.set_ruleset(mode.into());
                            p.set_library_hash(session.hash.clone().into());
                            p.set_columns(session.columns);
                            let label = session
                                .art
                                .skins
                                .first()
                                .map_or("Default", |skin| skin.name.trim());
                            p.set_focused_title(
                                format!("{} · {label}", session.renderer.title()).into(),
                            );
                            p.set_status(format!("{mode} · {label}{}", first.review).into());
                        }
                        Err(e) => p.set_status(e.into()),
                    }
                }
                Reply::Frame(version, at, tiles, buffer) => {
                    busy = false;
                    if version == epoch.get() && grid == tiles {
                        if buffer.len() != if tiles { 5 } else { 1 } {
                            p.set_playing(false);
                            p.set_status(
                                "Could not draw the complete replay. Try another skin or size."
                                    .into(),
                            );
                            return;
                        }
                        trace.raster_published(at, tiles);
                        publish(
                            at,
                            buffer
                                .into_iter()
                                .map(slint::Image::from_rgba8_premultiplied)
                                .collect(),
                            false,
                        );
                    }
                }
            }
        }
        let paused = !in_viewer
            || ui.get_settings_open()
            || (!owner_visible && !linked_grid)
            || ui.get_route() != "replay-viewer"
            || p.get_skin_picker()
            || p.get_library_visible()
            || p.get_loading();
        let accelerated = gpu.borrow().is_some();
        options.set_gpu_available(accelerated);
        let live = accelerated && !paused && p.get_playing();
        let fast = live && options.get_uncapped() && !raster_active;
        let streaming = live && !raster_active;
        if !streaming {
            if let Some(batch) = gpu.borrow_mut().as_mut() {
                batch.stream = None;
            }
            previous_sets = 0;
            failed_stream = None;
        }
        i_slint_renderer_femtovg::wgpu::observe_only(live);
        i_slint_renderer_femtovg::wgpu::request_mailbox(mailbox && live && !raster_active);
        i_slint_renderer_femtovg::wgpu::request_uncapped(fast);
        let display = live && (options.get_uncapped() || options.get_show_fps());
        let grid_display = grid && live && options.get_show_fps();
        let next_state = Some((
            display,
            fast,
            grid,
            raster_active,
            grid_display,
            options.get_unlimited(),
        ));
        if next_state != rate_state {
            rate_state = next_state;
            rate_start = pumped;
            // A worker may have been running while the counter was hidden.
            // Reset both numerator and clock at the same sample boundary.
            previous_sets = gpu
                .borrow()
                .as_ref()
                .and_then(|batch| batch.stream.as_ref())
                .map_or(0, stream::Producer::count);
            for cell in &*pump.rates {
                cell.set((0, cell.get().1));
            }
            if let Some(linked) = &link.0 {
                linked
                    .global::<ViewerOptions>()
                    .set_fps_text(if grid_display && raster_active {
                        "Grid · Software fallback".into()
                    } else {
                        "".into()
                    });
            }
            options.set_fps_text(if display && raster_active {
                "Software fallback · VSync".into()
            } else if display {
                "Measuring render FPS…".into()
            } else {
                "".into()
            });
        } else if (display || grid_display)
            && !raster_active
            && pumped.duration_since(rate_start) >= Duration::from_millis(500)
        {
            let seconds = pumped.duration_since(rate_start).as_secs_f64();
            let describe = |index: usize| {
                let cell = &pump.rates[index];
                let (n, mode) = cell.replace((0, cell.get().1));
                let label = match mode {
                    Some(wgpu::PresentMode::Immediate) => "Immediate",
                    Some(wgpu::PresentMode::Mailbox) => "Mailbox",
                    Some(_) if fast => "VSync fallback",
                    Some(_) => "VSync",
                    None => "Waiting",
                };
                format!("{:.0} FPS · {label}", f64::from(n) / seconds)
            };
            let mut text = format!("Render {}", describe(0));
            if grid {
                let rate = describe(1);
                if grid_display && let Some(linked) = &link.0 {
                    linked
                        .global::<ViewerOptions>()
                        .set_fps_text(format!("Grid {rate}").into());
                }
                text.push_str(&format!("  /  Grid {rate}"));
            }
            if let Some(batch) = gpu.borrow().as_ref()
                && let Some(worker) = &batch.stream
            {
                let n = worker.count();
                text.push_str(&format!(
                    "  /  GPU {:.0} sets/s",
                    n.saturating_sub(previous_sets) as f64 / seconds
                ));
                previous_sets = n;
            }
            if display {
                options.set_fps_text(text.into());
            }
            rate_start = pumped;
        }
        if !playing || paused || explicit.get() {
            position = f64::from(p.get_time());
        } else {
            position += dt * f64::from(p.get_speed());
            p.set_time((position as f32).min(p.get_duration()));
            let end = if p.get_looping() && p.get_loop_end() > p.get_loop_start() {
                p.get_loop_end()
            } else {
                p.get_duration()
            };
            if p.get_time() >= end {
                if p.get_looping() {
                    p.invoke_seek(p.get_loop_start());
                    position = f64::from(p.get_time());
                } else {
                    p.set_playing(false);
                }
            }
        }
        audio.levels(
            options.get_master() * options.get_music(),
            options.get_master() * options.get_hits(),
        );
        let telemetry = audio.sync(
            p.get_time().into(),
            p.get_speed().into(),
            p.get_playing() && !paused,
            p.get_muted(),
            explicit.replace(false),
        );
        trace.audio(telemetry);
        if last_audio.elapsed() >= Duration::from_millis(200) {
            use crate::audio::AudioStatus;
            if let AudioStatus::Failed(message) = telemetry.status
                && p.get_sound_slot() >= 0
            {
                p.set_sound_slot(-1);
                mix_warning = Some(message);
                if let Some(song) = fallback_song.take() {
                    audio.open(song);
                    explicit.set(true);
                }
            }
            p.set_audio_status(match telemetry.status {
                AudioStatus::Failed(e) => e.into(),
                _ if mix_warning.is_some() => format!(
                    "Hitsounds unavailable · {}",
                    mix_warning.unwrap_or_default()
                )
                .into(),
                AudioStatus::Idle => "".into(),
                AudioStatus::Loading => "Loading audio…".into(),
                AudioStatus::Ready => format!(
                    "Audio {:.1} / {:.1} s · {:+.0} ms · {} corrections",
                    telemetry.position_ms / 1000.,
                    telemetry.duration_ms / 1000.,
                    telemetry.drift_ms,
                    telemetry.corrections
                )
                .into(),
            });
            last_audio = Instant::now();
        }
        if paused || p.get_duration() <= 0. {
            return;
        }
        let mut key = (epoch.get(), p.get_time(), grid, cfg);
        if !busy && !waiting.get() && !outstanding.get() && requested != Some(key) {
            p.set_clock(
                format!(
                    "{} / {}",
                    crate::lyrics::clock(key.1 as i32),
                    crate::lyrics::clock(p.get_duration() as i32)
                )
                .into(),
            );
            let loaded = shared.try_read();
            let mut ready = None;
            if cfg.gpu_hud
                && grid
                && let Ok(session) = &loaded
                && let Some(s) = session.as_ref()
                && let Some(batch) = gpu.borrow_mut().as_mut()
                && !batch.checked_hud
            {
                batch.overlay = overlay::Overlay::new(&batch.device, &batch.queue, s);
                batch.checked_hud = true;
                batch.stream = None;
                if trace.active() {
                    eprintln!("Replay GPU HUD active={}", batch.overlay.is_some());
                }
            }
            if streaming
                && loaded.as_ref().is_ok_and(|guard| guard.is_some())
                && p.get_playing()
                && failed_stream != Some(key.0)
                && let Some(batch) = gpu.borrow_mut().as_mut()
                && batch.views.len() >= rendered_views.end
            {
                let end = if p.get_looping() && p.get_loop_end() > p.get_loop_start() {
                    p.get_loop_end()
                } else {
                    p.get_duration()
                };
                let clock = stream::Clock {
                    continuous: options.get_unlimited() || use_stream,
                    epoch: key.0,
                    chart: key.1,
                    end,
                    rate: p.get_speed(),
                    at: now,
                    cfg,
                };
                if batch
                    .stream
                    .as_ref()
                    .is_some_and(stream::Producer::finished)
                {
                    batch.stream = None;
                    failed_stream = Some(key.0);
                } else {
                    // Let the previous worker finish asynchronously after a
                    // pause, resize or grid transition. Retry on the next draw.
                    if batch.stream.is_none() && !stream::Producer::retiring() {
                        previous_sets = 0;
                        batch.stream = stream::Producer::start(
                            batch,
                            shared.clone(),
                            version.clone(),
                            clock,
                            grid,
                            trace.active(),
                        );
                        if batch.stream.is_none() {
                            failed_stream = Some(key.0);
                        }
                    }
                    let minimum = requested
                        .filter(|old| old.0 == key.0)
                        .map_or(-1., |old| old.1);
                    if let Some((sample, images)) = batch
                        .stream
                        .as_ref()
                        .and_then(|worker| worker.take(clock, minimum))
                    {
                        key.1 = sample;
                        ready = Some(images);
                    } else if failed_stream != Some(key.0) {
                        // Keep the last complete images and their HUD while
                        // the worker renders or retires. Never wait for it
                        // or issue a duplicate submission on the UI thread.
                        waiting.set(grid);
                        outstanding.set(owner_visible);
                        if owner_visible {
                            ui.window().request_redraw();
                        }
                        if grid && let Some(linked) = &link.0 {
                            linked.window().request_redraw();
                        }
                        return;
                    }
                }
            }
            let mut hardware = false;
            if let Ok(loaded) = loaded
                && let Some(s) = loaded.as_ref()
            {
                let keys = |i| {
                    let recorded = s.input(i);
                    let f = if recorded.is_empty() {
                        s.art.auto_frames.as_slice()
                    } else {
                        recorded
                    };
                    f.partition_point(|r| {
                        r.0 <= f64::from(key.1) + f64::from(s.offsets[i.saturating_sub(1)])
                    })
                    .checked_sub(1)
                    .map_or(-1, |n| input_mask(s.renderer.mode(), f, n))
                };
                p.set_inputs(keys(0));
                if managing && s.others.is_some() {
                    p.set_inputs_b(keys(2));
                    p.set_inputs_c(keys(3));
                    p.set_inputs_d(keys(4));
                    p.set_lazer_b(s.art.players[1].lazer);
                    p.set_lazer_c(s.art.players[2].lazer);
                    p.set_lazer_d(s.art.players[3].lazer);
                }
                let baked = grid
                    && cfg.gpu_hud
                    && gpu.borrow().as_ref().is_some_and(|g| g.overlay.is_some());
                if baked {
                    hud_indices = [None; 4];
                }
                for (slot, last) in hud_indices.iter_mut().enumerate().take(if baked {
                    0
                } else if grid || (managing && s.others.is_some()) {
                    4
                } else {
                    1
                }) {
                    let player = &s.art.players[slot];
                    let t = f64::from(key.1) + f64::from(s.offsets[slot]);
                    let health = player.health_at(t);
                    let index = (
                        player.live.index(t),
                        if player.analysis.is_some() || player.mode_hud {
                            (t / 32.).floor() as i64
                        } else {
                            0
                        },
                        health,
                    );
                    if *last == Some(index) {
                        continue;
                    }
                    *last = Some(index);
                    let base = PlayReadout {
                        has_health: health.is_some(),
                        health: health.unwrap_or_default(),
                        ..captions[slot].clone()
                    };
                    let text = if player.analysis.is_some() || player.mode_hud {
                        let f = player.live.frame(t);
                        let marks = f
                            .marks()
                            .iter()
                            .map(|m| TimingMark {
                                position: m.position,
                                opacity: m.opacity,
                                grade: i32::from(m.grade),
                            })
                            .collect::<Vec<_>>();
                        let counts = f
                            .keys
                            .iter()
                            .map(|c| slint::SharedString::from(c.to_string()))
                            .collect::<Vec<_>>();
                        let (catch_results, catch_pressed) = if base.catcher {
                            (
                                slint::ModelRc::new(slint::VecModel::from(
                                    player.live.catch_grades(t).collect::<Vec<_>>(),
                                )),
                                slint::ModelRc::from(&f.active[..3]),
                            )
                        } else {
                            Default::default()
                        };
                        PlayReadout {
                            catch_results,
                            catch_pressed,
                            score_digits: if player.mode_hud {
                                Default::default()
                            } else {
                                accuracy_fonts[slot]
                                    .as_ref()
                                    .and_then(|font| font.model(&f.score, 0))
                                    .unwrap_or_default()
                            },
                            estimated: f.estimated,
                            combo_digits: combo_fonts[slot]
                                .as_ref()
                                .and_then(|font| font.model(&f.combo, 2))
                                .unwrap_or_default(),
                            score: if player.mode_hud {
                                player.score.as_str().into()
                            } else if f.score == "—" {
                                Default::default()
                            } else if f.estimated {
                                format!("≈ {}", f.score).into()
                            } else {
                                f.score.into()
                            },
                            digits: accuracy_fonts[slot]
                                .as_ref()
                                .and_then(|font| font.model(&f.accuracy, 1))
                                .unwrap_or_default(),
                            accuracy: f.accuracy.into(),
                            combo: f.combo.into(),
                            ur: f.ur.into(),
                            great: f.great,
                            ok: f.ok,
                            mean: f.mean.unwrap_or(-1.),
                            counts: slint::ModelRc::new(slint::VecModel::from(counts)),
                            marks: slint::ModelRc::new(slint::VecModel::from(marks)),
                            ..base
                        }
                    } else {
                        base
                    };
                    if slot == 0 {
                        if player.analysis.is_some() || player.mode_hud {
                            p.set_combo(text.combo.clone());
                            p.set_score(text.score.clone());
                        }
                        p.set_stats_a(text.clone());
                    }
                    if managing {
                        match slot {
                            1 => p.set_stats_b(text.clone()),
                            2 => p.set_stats_c(text.clone()),
                            3 => p.set_stats_d(text.clone()),
                            _ => {}
                        }
                    }
                    if grid && let Some(linked) = &link.0 {
                        let remote = linked.global::<Player>();
                        match slot {
                            0 => remote.set_stats_a(text),
                            1 => remote.set_stats_b(text),
                            2 => remote.set_stats_c(text),
                            _ => remote.set_stats_d(text),
                        }
                    }
                }
                if grid && let Some(linked) = &link.0 {
                    let remote = linked.global::<Player>();
                    remote.set_label_a(p.get_label_a());
                    remote.set_label_b(p.get_label_b());
                    remote.set_label_c(p.get_label_c());
                    remote.set_label_d(p.get_label_d());
                    remote.set_inputs(keys(1));
                    remote.set_inputs_b(keys(2));
                    remote.set_inputs_c(keys(3));
                    remote.set_inputs_d(keys(4));
                    remote.set_lazer_d(s.art.players[3].lazer);
                    remote.set_lazer(s.art.players[0].lazer);
                    remote.set_lazer_b(s.art.players[1].lazer);
                    remote.set_lazer_c(s.art.players[2].lazer);
                }
                let encoding = Instant::now();
                if let Some(g) = gpu.borrow_mut().as_mut()
                    && let Some(image) = ready.or_else(|| g.render(s, key.1, grid, cfg))
                {
                    trace.submit(key.1, grid, pumped, encoding);
                    waiting.set(linked_grid);
                    outstanding.set(owner_visible);
                    publish(key.1, image, cfg.gpu_hud && grid && g.overlay.is_some());
                    // Slint marks both windows dirty above. For immediate playback,
                    // wake winit directly instead of waiting for its refresh timer.
                    // The two AfterRendering callbacks still gate the next batch.
                    if fast || ((mailbox || direct_sync) && live) {
                        use slint::winit_030::WinitWindowAccessor;
                        if owner_visible {
                            let _ = ui.window().with_winit_window(|w| w.request_redraw());
                        }
                        if grid && let Some(linked) = &link.0 {
                            let _ = linked.window().with_winit_window(|w| w.request_redraw());
                        }
                    }
                    hardware = true;
                }
            }
            if !hardware {
                if tx.try_send(Request::Draw(key.0, key.1, grid, cfg)).is_err() {
                    return;
                }
                if trace.active() && gpu.borrow().is_some() {
                    eprintln!("Replay raster fallback at {} ms", key.1);
                }
                busy = true;
            }
            if raster_active == hardware {
                ui.global::<crate::bindings::MetricsState>()
                    .set_replay_raster(!hardware);
            }
            raster_active = !hardware;
            requested = Some(key);
        }
    }));
    timer.start(TimerMode::Repeated, Duration::from_millis(4), move || {
        if let Ok(mut task) = tick.try_borrow_mut()
            && let Some(f) = task.as_mut()
        {
            f();
        }
    });
    Ok(timer)
}
#[cfg(test)]
#[path = "viewer_checks.rs"]
mod viewer_checks;

#[cfg(test)]
mod hud_tests {
    use super::Details;

    #[test]
    fn recorded_health_follows_seeks_and_duplicate_samples() {
        assert_eq!(Details::default().health_at(100.), None);
        let play = Details {
            life: vec![(10., 1.), (30., 0.5), (30., 0.)],
            ..Default::default()
        };
        assert_eq!(play.health_at(30.), Some(0.));
        assert_eq!(play.health_at(29.), Some(1.));
        assert_eq!(play.health_at(9.), None);
        assert_eq!(play.health_at(100.), Some(0.));
    }
}
