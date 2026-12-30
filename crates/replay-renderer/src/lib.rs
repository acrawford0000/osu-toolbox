//! Standard replay preview on an absolute chart clock. No I/O or window ownership.
use osu_replay::{Beatmap, HitObject};
use std::collections::{HashMap, VecDeque, hash_map::Entry};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapMut, Stroke,
    Transform,
};

mod auto;
/// Native GPU types shared with the host.
pub use wgpu;
/// GPU texture backend for a host-owned device.
pub mod gpu;
mod judgments;
/// Per-recording HUD prefixes shared by the CPU and GPU viewers.
pub mod live_hud;
mod modes;
pub use modes::ViewerFruit;
mod raster_skin;

/// A recording's judgment times and the skin samples requested at those times.
pub struct Analysis {
    /// Per-object hit data, sorted by the exported replay clock.
    pub events: Vec<(f64, u8, i8, bool)>,
    /// Absolute time, chosen sample stem and linear gain in layer order.
    pub sounds: Vec<(f64, Option<&'static str>, f32)>,
    /// Times the combo broke.
    pub breaks: Vec<f64>,
    /// Times of missed objects.
    pub misses: Vec<f64>,
    /// Number of objects with a head and tail result respectively.
    pub judged: (usize, usize),
}
/// Cached source sound requests. Resolve against the selected skin on the loading thread.
#[derive(Clone, Default)]
pub struct SoundPlan(Vec<judgments::Sound>);
impl SoundPlan {
    /// Whether any scheduled sample can actually play after the slot offset.
    pub fn playable(&self, skin: &skin::Skin, offset: i32) -> bool {
        self.0.iter().any(|sound| {
            sound.time >= f64::from(offset)
                && sound.volume > 0
                && sound
                    .layers(skin.layered_sounds)
                    .any(|(primary, fallback)| {
                        skin.sounds.contains_key(primary) || skin.sounds.contains_key(fallback)
                    })
        })
    }
    /// Resolve requested layers in playback order without rejudging a recording.
    pub fn layers(&self, skin: &skin::Skin) -> Vec<(f64, Option<&'static str>, f32)> {
        let mut sounds = Vec::new();
        for sound in &self.0 {
            for (i, (primary, fallback)) in sound.layers(skin.layered_sounds).enumerate() {
                let name = [primary, fallback]
                    .into_iter()
                    .find(|k| skin.sounds.contains_key(*k));
                if (name.is_some() || i == 0) && sound.volume > 0 {
                    let gain = f32::from(sound.volume) / 100.;
                    sounds.push((
                        sound.time,
                        name,
                        if name.is_none() && sound.tick {
                            gain * 0.4
                        } else {
                            gain
                        },
                    ));
                }
            }
        }

        sounds
    }
}
impl Analysis {
    fn project(result: judgments::Review, skin: Option<&skin::Skin>) -> Self {
        Self::parts(result, skin).0
    }
    fn parts(result: judgments::Review, skin: Option<&skin::Skin>) -> (Self, SoundPlan) {
        let plan = SoundPlan(result.sounds);
        let sounds = skin.map(|s| plan.layers(s)).unwrap_or_default();
        (
            Self {
                events: result
                    .events
                    .iter()
                    .map(|e| (e.time, e.result, e.combo, e.counts))
                    .collect(),
                sounds,
                breaks: result.breaks,
                misses: result.misses,
                judged: (
                    result.heads.iter().flatten().count(),
                    result.tails.iter().flatten().count(),
                ),
            },
            plan,
        )
    }
}
impl ReplayRenderer {
    /// Apply the original storyboard alignment for a stable standard recording.
    pub fn set_stable_field(&mut self, stable: bool) {
        self.options.stable_field = stable;
    }
    /// Keep unresolved sound requests so later skin changes preserve recording timing.
    pub fn playback(&self, replay: &osu_replay::Replay) -> Option<(Analysis, SoundPlan)> {
        judgments::review_replay(&self.map, replay).map(|result| Analysis::parts(result, None))
    }
    /// Analyze a recorded unmodified standard play, preserving exported offsets.
    pub fn analyze(
        &self,
        replay: &osu_replay::Replay,
        skin: Option<&skin::Skin>,
    ) -> Option<Analysis> {
        judgments::review_replay(&self.map, replay).map(|r| Analysis::project(r, skin))
    }
    /// Review an explicit standard Auto frame stream.
    pub fn analyze_auto(&self, frames: &[Frame]) -> Option<Analysis> {
        judgments::review(&self.map, frames, 0, true).map(|r| Analysis::project(r, None))
    }
}
/// Local skin discovery and bounded asset decoding.
pub mod skin;
#[cfg(test)]
mod tests;

type Point = (f64, f64);
type Frame = (f64, f32, f32, u32);

/// CPU drawing strategy for replay comparison and software fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// Rasterize every visible slider on every frame.
    Direct,
    /// Reuse bounded raster layers for static geometry.
    Cached,
}

/// Work counts for one render, independent of the host clock and presentation.
#[derive(Default, Clone, Copy)]
pub struct RasterStats {
    /// Object heads drawn.
    pub heads: usize,
    /// Head cache hits.
    pub head_hits: usize,
    /// Tracks drawn.
    pub tracks: usize,
    /// Track cache hits.
    pub track_hits: usize,
    /// Track pixel count.
    pub track_pixels: usize,
    /// Path point count.
    pub path_points: usize,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct TrackStyle {
    size: (u32, u32, bool),
    border: skin::Rgb,
    body: skin::Rgb,
    shaded: bool,
}

struct Track {
    style: TrackStyle,
    index: usize,
    x: i32,
    y: i32,
    pixels: Pixmap,
}

impl Track {
    fn draw(&self, canvas: &mut PixmapMut<'_>, opacity: f32) {
        canvas.draw_pixmap(
            self.x,
            self.y,
            self.pixels.as_ref(),
            &tiny_skia::PixmapPaint {
                opacity,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }

    // Cropped layers are already in canvas pixels. Avoid a pattern transform
    // and texture lookup for each pixel of each overlapping slider.
    fn composite(&self, canvas: &mut PixmapMut<'_>, opacity: f32) {
        if opacity < 1. {
            self.draw(canvas, opacity);
            return;
        }
        let stride = canvas.width() as usize * 4;
        let width = self.pixels.width() as usize * 4;
        let start = self.y as usize * stride + self.x as usize * 4;
        let rows = canvas.data_mut()[start..].chunks_mut(stride);
        for (src, dst) in self
            .pixels
            .data()
            .as_chunks::<4>()
            .0
            .chunks(width / 4)
            .zip(rows)
        {
            for (pixel, target) in src.iter().zip(dst.as_chunks_mut::<4>().0) {
                match pixel[3] {
                    0 => {}
                    255 => *target = *pixel,
                    alpha => {
                        // Nearest pattern sampling uses tiny-skia's high precision
                        // source-over pipeline. Division by 255 has no halfway ties.
                        let inverse = u16::from(255 - alpha);
                        for (out, channel) in target.iter_mut().zip(pixel) {
                            *out = *channel + ((u16::from(*out) * inverse + 127) / 255) as u8;
                        }
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct Cache {
    size: (u32, u32, bool),
    tracks: VecDeque<Track>,
    pixels: usize,
    heads: HashMap<usize, Head>,
}

// Only the head is static. Keep the screen-space stroke outline alongside
// its fill so both still antialias against whatever was drawn underneath.
struct Head {
    fill: Path,
    border: Path,
}

impl Head {
    fn draw(&self, canvas: &mut PixmapMut<'_>, tint: [u8; 3]) {
        for (path, color) in [(&self.fill, tint), (&self.border, [250, 250, 255])] {
            canvas.fill_path(
                path,
                &paint(color),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

// Per tile, dividing the dense four-tile budget equally.
const MAX_PIXELS: usize = 5_000_000;
const MAX_TRACKS: usize = 128;
const MAX_HEADS: usize = 2048;

impl Cache {
    fn head(&mut self, index: usize, (x, y): (f32, f32), radius: f32) -> Option<(&Head, bool)> {
        let width = radius * 0.09;
        // Tiny-skia takes a different hairline path for strokes up to one pixel.
        if width <= 1. {
            return None;
        }
        let room = self.heads.len() < MAX_HEADS;
        match self.heads.entry(index) {
            Entry::Occupied(slot) => Some((slot.into_mut(), true)),
            Entry::Vacant(slot) if room => {
                let fill = PathBuilder::from_circle(x, y, radius)?;
                let border = fill.stroke(
                    &Stroke {
                        width,
                        ..Default::default()
                    },
                    1.,
                )?;
                Some((slot.insert(Head { fill, border }), false))
            }
            Entry::Vacant(_) => None,
        }
    }

    fn insert(&mut self, track: Track, visible: std::ops::Range<usize>) {
        let area = track.pixels.data().len() / 4;
        if area > MAX_PIXELS {
            return;
        }
        while self.tracks.len() >= MAX_TRACKS || self.pixels + area > MAX_PIXELS {
            // A FIFO smaller than the visible set misses on every frame.
            // Prefer the fitting subset over evicting another active track.
            let Some(slot) = self.tracks.iter().position(|t| !visible.contains(&t.index)) else {
                return;
            };
            if let Some(old) = self.tracks.remove(slot) {
                self.pixels -= old.pixels.data().len() / 4;
            }
        }
        self.pixels += area;
        self.tracks.push_back(track);
    }
}

#[derive(Clone, Copy)]
struct RenderOptions {
    recording: usize,
    stable_field: bool,
    cursor_size: f32,
    trails: bool,
    flying_notes: bool,
    mania_speed: Option<f64>,
}

impl RenderOptions {
    fn new(cursor_size: f32, trails: bool, mania_speed: i32) -> Self {
        Self {
            recording: 0,
            stable_field: false,
            cursor_size: if cursor_size.is_finite() {
                cursor_size.clamp(0.4, 2.)
            } else {
                1.
            },
            trails,
            flying_notes: true,
            mania_speed: (1..=40)
                .contains(&mania_speed)
                .then_some(f64::from(mania_speed)),
        }
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self::new(1., true, 0)
    }
}

/// One attempt's object-indexed outcomes. Missing events are not misses.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewerTiming {
    /// Tap or start of a long note.
    pub head: Option<Judgement>,
    /// End of a long note.
    pub tail: Option<Judgement>,
}

/// Resolved outcome from replay analysis.
#[derive(Clone, Copy, Debug)]
pub struct Judgement {
    /// Replay clock in milliseconds.
    pub time: f64,
    /// True for any successful grade.
    pub hit: bool,
}

// Resolve both the grow/fade and digit lifetime at the actual judgement.
fn head_reaction(
    judgement: Option<Judgement>,
    time: f64,
    until: f64,
    decay: f64,
) -> (f64, f32, bool) {
    let elapsed = judgement.map_or(-until, |j| time - j.time);
    let lifetime = if judgement.is_some_and(|j| !j.hit) {
        75.
    } else {
        decay
    };
    let burst = judgement.is_some_and(|j| j.hit) && elapsed > 0.;
    let scale = if burst {
        (1. + 0.4 * (1. - (1. - elapsed.min(decay) / decay).powi(2))) as f32
    } else {
        1.
    };
    ((1. - elapsed / lifetime).clamp(0., 1.), scale, burst)
}

/// Per-ruleset chart geometry and reusable raster layers.
pub struct ReplayRenderer {
    // A handle survives moves without retaining a previously rendered beatmap.
    chart_identity: std::sync::Arc<()>,
    map: Beatmap,
    modes: modes::Modes,
    auto: auto::Motion,
    options: RenderOptions,
    // Prefix maximum avoids dropping a long slider behind later short circles.
    ends: Vec<f64>,
    // Shared by the main view and every linked slot, independent of skin palette.
    combo_index: Vec<u32>,
    combo_number: Vec<u32>,
    cache: Cache,
    sprites: raster_skin::Sprites,
    stats: RasterStats,
}

impl ReplayRenderer {
    /// Bind the projected standard field. The viewer composites animated
    /// slider balls, spinner artwork and the cursor above the GPU playfield.
    ///
    /// # Errors
    /// Rejects incompatible charts or invalid logical dimensions.
    pub fn set_viewer_standard(&mut self, radius: f32, preempt: f64) -> Result<(), &'static str> {
        if self.map.mode != 0 || !(1.0..=64.).contains(&radius) || !(1.0..=3000.).contains(&preempt)
        {
            return Err("Invalid standard geometry");
        }
        self.modes.standard = Some((radius, preempt));
        self.chart_identity = Default::default();
        Ok(())
    }

    /// Supply the current mania speed in logical units per scroll millisecond.
    ///
    /// # Errors
    /// Rejects incompatible charts and non-positive or unbounded scales.
    pub fn set_viewer_scroll(&mut self, units: f64, constant: bool) -> Result<(), &'static str> {
        if self.map.mode != 3 || !units.is_finite() || units <= 0. || units > 1e6 {
            return Err("Invalid mania scroll scale");
        }
        self.modes.viewer_scroll = Some((units, constant));
        Ok(())
    }

    /// Toggle the recorded Hidden effect on a paused or playing viewer.
    pub fn set_viewer_hidden(&mut self, hidden: bool) {
        self.modes.hidden = hidden;
    }

    /// Supply the current viewer combo. Each visible taiko note samples its
    /// own tempo section, including notes beyond an upcoming tempo change.
    pub fn set_viewer_drum_combo(&mut self, combo: u32) {
        self.modes.viewer_drum_combo = combo;
    }

    /// Bind this instance to one viewer attempt. The host composites grades,
    /// drum controls and lighting. Native chart-only instances stay independent.
    ///
    /// # Errors
    /// Rejects a different object count or non-finite judgement times.
    pub fn set_viewer_timings(&mut self, timings: Vec<ViewerTiming>) -> Result<(), &'static str> {
        if timings.len() != self.map.objects.len()
            || timings.iter().any(|t| {
                [t.head, t.tail]
                    .into_iter()
                    .flatten()
                    .any(|j| !j.time.is_finite())
            })
        {
            return Err("Invalid viewer timings");
        }
        self.modes.timings = timings;
        Ok(())
    }

    /// Accept a decoded native map, in chart order.
    pub fn new(map: Beatmap) -> Option<Self> {
        Self::build(map, false)
    }

    /// Create a per-attempt renderer. Catch hosts supply their converted stream
    /// via [Self::set_viewer_catch] before drawing, avoiding a second conversion.
    pub fn for_viewer(map: Beatmap) -> Option<Self> {
        Self::build(map, true)
    }

    fn build(map: Beatmap, viewer: bool) -> Option<Self> {
        if map.mode > 3 || map.objects.is_empty() {
            return None;
        }
        let mut combo_index = Vec::new();
        let mut combo_number = Vec::new();
        if map.mode == 0 {
            combo_index.reserve_exact(map.objects.len());
            combo_number.reserve_exact(map.objects.len());
            let mut group = 0_u32;
            let mut number = 0_u32;
            for (i, object) in map.objects.iter().enumerate() {
                group += u32::from(i != 0 && object.combo);
                combo_index.push(group);
                number = if object.combo { 1 } else { number + 1 };
                combo_number.push(number);
            }
        }
        let mut end = 0.0_f64;
        let ends = map
            .objects
            .iter()
            .map(|o| {
                end = end.max(o.end);
                end
            })
            .collect();
        Some(Self {
            chart_identity: Default::default(),
            modes: if viewer && map.mode == 2 {
                modes::Modes::default()
            } else {
                modes::Modes::new(&map)
            },
            auto: auto::Motion::new(&map),
            options: RenderOptions::default(),
            map,
            combo_index,
            combo_number,
            ends,
            cache: Cache::default(),
            sprites: Default::default(),
            stats: RasterStats::default(),
        })
    }

    /// Counters from the last raster frame.
    pub fn stats(&self) -> RasterStats {
        self.stats
    }

    /// Set cursor scale (0.4 to 2), trails and mania speed (1 to 40, zero follows replay).
    pub fn set_options(&mut self, cursor_size: f32, trails: bool, mania_speed: i32) {
        self.options = RenderOptions::new(cursor_size, trails, mania_speed);
    }

    /// Set after options to suppress only successful taiko note flights.
    pub fn set_flying_notes(&mut self, enabled: bool) {
        self.options.flying_notes = enabled;
    }

    /// Synthetic chart, without any external files or recorded inputs.
    ///
    /// # Errors
    /// Returns the decoder error if the bundled chart cannot be parsed, or
    /// [`osu_replay::Error::Beatmap`] for an empty chart or unsupported mode.
    pub fn demo() -> Result<Self, osu_replay::Error> {
        Self::new(osu_replay::beatmap(include_bytes!("demo.osu"))?)
            .ok_or(osu_replay::Error::Beatmap)
    }

    /// Chart title without the difficulty suffix for compact player captions.
    pub fn title(&self) -> &str {
        &self.map.title
    }

    /// Native chart ruleset code.
    pub fn mode(&self) -> u8 {
        self.map.mode
    }
    /// Ordered object times for transport events.
    pub fn objects(&self) -> &[HitObject] {
        &self.map.objects
    }
    /// Last visible chart time in milliseconds.
    pub fn duration_ms(&self) -> f64 {
        self.ends.last().copied().unwrap_or_default()
    }

    /// Render synchronously into a premultiplied RGBA8 buffer.
    /// Supply sorted Replay::frames or an empty slice for Auto. Time already includes
    /// the host's playback rate and seek offset. False leaves the destination untouched.
    pub fn render_into(
        &mut self,
        time_ms: f64,
        frames: &[Frame],
        strategy: Strategy,
        width: u32,
        height: u32,
        rgba: &mut [u8],
    ) -> bool {
        self.render_skinned(
            time_ms,
            frames,
            strategy,
            (width, height),
            rgba,
            (None, false),
        )
    }

    /// Draw premultiplied RGBA. When the host supplies a background, leave gaps transparent.
    pub fn render_skinned(
        &mut self,
        time_ms: f64,
        frames: &[Frame],
        strategy: Strategy,
        (width, height): (u32, u32),
        rgba: &mut [u8],
        (skin, has_background): (Option<&skin::Skin>, bool),
    ) -> bool {
        if !time_ms.is_finite()
            || width > 8192
            || height > 8192
            || width * height > 16_777_216
            || rgba.len() != (width * height) as usize * 4
        {
            return false;
        }
        let Some(mut canvas) = PixmapMut::from_bytes(rgba, width, height) else {
            return false;
        };
        self.stats = RasterStats::default();
        canvas.fill(if has_background {
            Color::TRANSPARENT
        } else {
            Color::from_rgba8(13, 15, 23, 255)
        });
        if self.map.mode != 0 {
            if let Some(skin) = skin {
                let sprites: Vec<_> = skin.images.values().collect();
                let art = self.sprites.layout(skin);
                let mut scratch = raster_skin::FrameScratch::default();
                let complete = self
                    .modes
                    .draw_skinned(
                        &self.map,
                        time_ms,
                        frames,
                        (width, height),
                        self.options,
                        &art,
                        |p| {
                            if let Some(index) = p.sprite {
                                self.sprites.mode_sprite(
                                    &mut canvas,
                                    sprites.get(index)?,
                                    p,
                                    &mut scratch,
                                )
                            } else {
                                p.raster(&mut canvas)
                            }
                        },
                    )
                    .is_some();
                if complete {
                    return true;
                }
                // Never publish an incomplete layer when a skin exceeds the work budget.
                canvas.fill(if has_background {
                    Color::TRANSPARENT
                } else {
                    Color::from_rgba8(13, 15, 23, 255)
                });
            }
            return self
                .modes
                .raster(&self.map, time_ms, frames, self.options, &mut canvas);
        }
        // The procedural fallback for a recorded play also needs timed fades,
        // responsive circle sizes and the final approach pass.
        static DEFAULT_SKIN: std::sync::LazyLock<skin::Skin> =
            std::sync::LazyLock::new(skin::Skin::default);
        let timings = self.modes.outcomes(self.options.recording);
        let skin = if skin.is_none() && !timings.is_empty() {
            Some(&*DEFAULT_SKIN)
        } else {
            skin
        };
        let art = skin.map(raster_skin::Art::new);
        let size = (width, height, self.options.stable_field);
        if self.cache.size != size {
            self.cache.heads.clear();
            self.cache.size = size;
        }
        let shaded = skin.and_then(|s| s.image("hitcircle")).is_some();
        let (mut field, visible, approach, cursor) = self.scene(time_ms, frames, width, height);
        field.align(self.options.stable_field);
        let held_cursor = cursor.filter(|_| self.is_held(time_ms, frames));
        let scale = field.scale;
        let objects = &self.map.objects;
        let imported = skin.is_some_and(|s| {
            s.source != skin::Source::Toolbox || shaded || s.image("approachcircle").is_some()
        });
        let decay = if imported { 240. } else { 175. };
        let fade_ms = 400. * (approach / 450.).min(1.);
        let left = if art.is_some() {
            let history = if timings.is_empty() { decay } else { 700. };
            self.ends.partition_point(|end| end + history < time_ms)
        } else {
            visible.start
        };
        let tint_for = |index: usize| {
            skin.filter(|s| s.palette != skin::Palette::Toolbox)
                .and_then(|s| {
                    let colors = &s.colors[..s.colors.len().min(8)];
                    colors.get(self.combo_index[index] as usize % colors.len().max(1))
                })
                .copied()
                .unwrap_or(if index.is_multiple_of(2) {
                    [91, 181, 237]
                } else {
                    [231, 100, 159]
                })
        };
        let right = visible.end;
        const HIT_RING_MS: f64 = 90.;
        if strategy == Strategy::Cached && self.cache.heads.len() >= MAX_HEADS {
            self.cache
                .heads
                .retain(|&i, _| i < right && objects[i].time >= time_ms);
        }
        for index in (left..right).rev() {
            let o = &objects[index];
            if time_ms > o.end && art.is_none() {
                let age = ((time_ms - o.end) / HIT_RING_MS) as f32;
                if age < 1. && o.kind == "circle" {
                    circle(
                        &mut canvas,
                        field.screen((o.x, o.y)),
                        field.radius * (1. + age * 0.35),
                        Some(field.radius * 0.1 * (1. - age)),
                        [218, 225, 246],
                    );
                }
                continue;
            }
            let head = field.screen((o.x, o.y));
            let r = field.radius;
            let until = o.time - time_ms;
            let lead = (until / approach).clamp(0., 1.) as f32;
            let fade = ((approach - until) / fade_ms).clamp(0., 1.);
            let opacity = if art.is_some() {
                (fade * (1. + (o.end - time_ms) / decay).clamp(0., 1.)) as f32
            } else {
                1.
            };
            let (head_alpha, head_scale, burst) = head_reaction(
                timings.get(index).and_then(|t| t.head),
                time_ms,
                until,
                decay,
            );
            if opacity <= 0. && (o.kind == "spinner" || head_alpha <= 0.) {
                continue;
            }
            let tint = tint_for(index);
            if opacity > 0. && !o.path.is_empty() {
                let style = TrackStyle {
                    size,
                    shaded,
                    border: skin.and_then(|s| s.slider_border).unwrap_or(if shaded {
                        [255; 3]
                    } else {
                        [210, 222, 246]
                    }),
                    body: skin.and_then(|s| s.slider_track).unwrap_or(if shaded {
                        tint
                    } else {
                        [43, 50, 67]
                    }),
                };
                self.stats.tracks += 1;
                self.stats.path_points += o.path.len();
                let hit = if strategy == Strategy::Cached {
                    self.cache.tracks.iter().find(|track| {
                        track.style == style
                            && (index == track.index || objects[track.index].path == o.path)
                    })
                } else {
                    None
                };
                if let Some(track) = hit {
                    self.stats.track_hits += 1;
                    self.stats.track_pixels += track.pixels.data().len() / 4;
                    track.composite(&mut canvas, opacity);
                } else if let Some(track) = field.track(index, o, style) {
                    self.stats.track_pixels += track.pixels.data().len() / 4;
                    if strategy == Strategy::Cached {
                        track.composite(&mut canvas, opacity);
                        self.cache.insert(track, left..right);
                    } else {
                        track.draw(&mut canvas, opacity);
                    }
                }
            }
            if let Some(art) = &art
                && time_ms < o.end
                && let Some(&end) = o.path.last()
            {
                let phase = (-until).max(0.) * f64::from(o.spans) / (o.end - o.time).max(1.);
                let tail = if phase as u32 % 2 == 1 {
                    head
                } else {
                    field.screen(end)
                };
                art.tail(&mut self.sprites, &mut canvas, tail, r / 64., tint, opacity);
            }
            if time_ms >= o.time && time_ms <= o.end && !o.path.is_empty() {
                let ball = field.screen(self.auto.position(index, o, time_ms));
                if let Some(radius) = field.follow_radius(held_cursor, ball) {
                    if let Some(image) = art.as_ref().and_then(|a| a.follow) {
                        self.sprites.follow(&mut canvas, image, ball, r / 64.);
                    } else {
                        circle_rgba(&mut canvas, ball, radius, None, FOLLOW_FILL);
                        circle_rgba(&mut canvas, ball, radius, Some(FOLLOW_STROKE), FOLLOW_EDGE);
                    }
                }
                let color = skin.and_then(|s| {
                    if s.slider_ball_tint {
                        Some(tint)
                    } else {
                        s.slider_ball
                    }
                });
                if let Some(image) = art.as_ref().and_then(|a| a.ball) {
                    self.sprites.draw(
                        &mut canvas,
                        image,
                        ball,
                        r / 64.,
                        color.unwrap_or([255; 3]),
                        1.,
                    );
                } else {
                    circle(&mut canvas, ball, r * 0.88, None, color.unwrap_or(tint));
                    circle(&mut canvas, ball, r * 0.88, Some(r * 0.12), [255, 255, 255]);
                }
            }
            if o.kind == "spinner" {
                let [red, green, blue] = tint;
                circle_rgba(
                    &mut canvas,
                    field.screen((256., 192.)),
                    scale * (60. + 90. * lead),
                    Some(3. * scale),
                    [red, green, blue, (opacity * 255.).round() as u8],
                );
            } else if (art.is_none() && until >= 0.) || (art.is_some() && head_alpha > 0.) {
                self.stats.heads += 1;
                if let Some(art) = &art {
                    art.head(
                        &mut self.sprites,
                        &mut canvas,
                        raster_skin::Circle {
                            center: head,
                            radius: r * head_scale,
                            tint,
                            opacity: (fade * head_alpha) as f32,
                            slider: !o.path.is_empty(),
                            number: if burst { 0 } else { self.combo_number[index] },
                        },
                    );
                } else {
                    if strategy == Strategy::Cached
                        && let Some((geometry, hit)) = self.cache.head(index, head, r)
                    {
                        self.stats.head_hits += usize::from(hit);
                        geometry.draw(&mut canvas, tint);
                    } else {
                        circle(&mut canvas, head, r, None, tint);
                        circle(&mut canvas, head, r, Some(r * 0.09), [250, 250, 255]);
                    }
                    circle(
                        &mut canvas,
                        head,
                        r * (1. + 3. * lead),
                        Some(r * 0.065),
                        tint,
                    );
                }
            }
        }
        // Match the GPU's final approach pass above all heads and slider bodies.
        if let Some(art) = &art {
            for index in (left..right).rev() {
                let o = &objects[index];
                let until = o.time - time_ms;
                if until < 0.
                    || o.kind == "spinner"
                    || timings
                        .get(index)
                        .and_then(|t| t.head)
                        .is_some_and(|j| j.time <= time_ms)
                {
                    continue;
                }
                let alpha = if imported {
                    0.9 * ((approach - until) / approach.min(2. * fade_ms)).clamp(0., 1.)
                } else {
                    0.79 * ((1. - until / approach) * 2.).clamp(0., 1.)
                };
                if alpha > 0. {
                    art.approach(
                        &mut self.sprites,
                        &mut canvas,
                        field.screen((o.x, o.y)),
                        field.radius * (1. + 3. * (until / approach) as f32),
                        tint_for(index),
                        alpha as f32,
                    );
                }
            }
        }
        let results = self.modes.standard_results(self.options.recording);
        if !results.is_empty()
            && let Some(skin) = skin
        {
            let layout = self.sprites.layout(skin);
            for (i, object) in objects.iter().enumerate().take(right).skip(left) {
                if let Some(hit) = results.get(i).copied().flatten()
                    && let Some(p) = layout.popup(object, hit, time_ms, &field)
                {
                    if let Some(image) = p
                        .image
                        .and_then(|n| skin.images.values().nth(n))
                        .filter(raster_skin::valid)
                    {
                        self.sprites.cropped(
                            &mut canvas,
                            image,
                            p.center,
                            p.scale,
                            (modes::RESULT_SIZE, p.opacity as f32),
                        );
                    } else if p
                        .fallback(|primitive| primitive.raster(&mut canvas))
                        .is_none()
                    {
                        return false;
                    }
                }
            }
        }
        if let Some(point) = cursor {
            let scale = scale * self.options.cursor_size;
            let center = field.screen(point);
            let rotation = if skin.is_some_and(|s| s.cursor_rotate) {
                (time_ms % 10000. / 10000.) as f32 * std::f32::consts::TAU
            } else {
                0.
            };
            if self.options.trails
                && let Some(art) = &art
                && let Some(image) = art.trail
            {
                let samples = std::array::from_fn(|i| {
                    self.cursor_at(time_ms - (30 - i) as f64 * (1000. / 60.), frames)
                        .map(|p| field.screen(p))
                });
                art.trail(
                    &mut self.sprites,
                    &mut canvas,
                    image,
                    samples,
                    scale,
                    rotation,
                );
            } else if self.options.trails
                && modes::trail(
                    time_ms,
                    scale,
                    [255, 193, 53],
                    |t| self.cursor_at(t, frames).map(|p| field.screen(p)),
                    |p| p.raster(&mut canvas),
                )
                .is_none()
            {
                return false;
            }
            if let Some(art) = &art
                && art.cursor(&mut self.sprites, &mut canvas, center, scale, rotation)
            {
                return true;
            }
            circle(&mut canvas, center, 10. * scale, None, [255, 193, 53]);
            circle(&mut canvas, center, 5. * scale, None, [255, 255, 240]);
        }
        true
    }
}

fn mix(a: Point, b: Point, t: f64) -> Point {
    let t = t.clamp(0., 1.);
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn recorded(frames: &[Frame], time: f64) -> Option<Point> {
    let i = frames.partition_point(|f| f.0 <= time);
    let &(a, x, y, _) = frames.get(i.checked_sub(1)?)?;
    let from = (x as f64, y as f64);
    Some(match frames.get(i) {
        Some(&(b, u, v, _)) => mix(from, (u as f64, v as f64), (time - a) / (b - a)),
        None => from,
    })
}

fn position(o: &HitObject, time: f64) -> Point {
    if o.kind == "spinner" {
        let angle = (time - o.time) * std::f64::consts::PI / 85.;
        return (256. + 70. * angle.cos(), 192. + 70. * angle.sin());
    }
    if o.path.len() < 2 || o.end <= o.time {
        return (o.x, o.y);
    }
    let phase = ((time - o.time) / (o.end - o.time)).clamp(0., 1.) * f64::from(o.spans);
    let fraction = 1. - (phase % 2. - 1.).abs();
    let distance = |p: &[Point]| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
    let mut remaining = fraction * o.path.windows(2).map(distance).sum::<f64>();
    for segment in o.path.windows(2) {
        let length = distance(segment);
        if length > 0. && remaining <= length {
            return mix(segment[0], segment[1], remaining / length);
        }
        remaining -= length;
    }
    o.path.last().copied().unwrap_or((o.x, o.y))
}

struct Field {
    scale: f32,
    dx: f32,
    dy: f32,
    radius: f32,
}
const FOLLOW_SIZE: u32 = 384;
const FOLLOW_FILL: [u8; 4] = [208, 249, 255, 33];
const FOLLOW_EDGE: [u8; 4] = [228, 250, 255, 186];
const FOLLOW_STROKE: f32 = 1.7;

impl Field {
    fn follow_radius(&self, held_cursor: Option<Point>, ball: (f32, f32)) -> Option<f32> {
        let (x, y) = self.screen(held_cursor?);
        let radius = self.radius * 2.4;
        ((x - ball.0).hypot(y - ball.1) <= radius).then_some(radius)
    }

    fn align(&mut self, stable: bool) {
        if stable {
            self.dy += 8. * self.scale;
        }
    }

    fn screen(&self, p: Point) -> (f32, f32) {
        (
            self.dx + self.scale * p.0 as f32,
            self.dy + self.scale * p.1 as f32,
        )
    }

    fn track(&self, index: usize, o: &HitObject, style: TrackStyle) -> Option<Track> {
        let TrackStyle {
            size: (width, height, _),
            border,
            body,
            shaded,
        } = style;
        let mut path = PathBuilder::new();
        let mut points = o.path.iter().map(|&p| self.screen(p));
        let (x, y) = points.next()?;
        path.move_to(x, y);
        for (x, y) in points {
            path.line_to(x, y);
        }
        let path = path.finish()?;
        let b = path.bounds();
        let margin = self.radius + 2.;
        let x = (b.left() - margin).floor().max(0.) as u32;
        let y = (b.top() - margin).floor().max(0.) as u32;
        let w = width
            .min((b.right() + margin).ceil() as u32)
            .checked_sub(x)?;
        let h = height
            .min((b.bottom() + margin).ceil() as u32)
            .checked_sub(y)?;
        let mut pixels = Pixmap::new(w, h)?;
        let mut stroke_layer = |factor, color, alpha| {
            let mut ink = paint(color);
            if alpha < 255 {
                ink.set_color_rgba8(color[0], color[1], color[2], alpha);
                ink.blend_mode = tiny_skia::BlendMode::Source;
            }
            let stroke = Stroke {
                width: self.radius * factor,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            pixels.stroke_path(
                &path,
                &ink,
                &stroke,
                Transform::from_translate(-(x as f32), -(y as f32)),
                None,
            );
        };
        if shaded {
            // Each band replaces the previous layer, so self-crossings do not
            // repeatedly darken the body. Cache the resulting premultiplied art.
            stroke_layer(2., [0; 3], 52);
            stroke_layer(2. * 59. / 64., border, 255);
            for level in 0..13 {
                let t = level as f32 / 12.;
                let weight = t * t.sqrt();
                let color = body.map(|v| {
                    let v = f32::from(v);
                    (v / 1.1 * (1. - weight) + (v * 1.125 + 63.75) * weight).round() as u8
                });
                stroke_layer(2. * 52. / 64. * (1. - level as f32 / 13.), color, 179);
            }
        } else {
            stroke_layer(2., border, 255);
            stroke_layer(1.8, body, 255);
        }
        Some(Track {
            style,
            index,
            x: x as i32,
            y: y as i32,
            pixels,
        })
    }
}

fn paint([r, g, b]: [u8; 3]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, 255);
    p
}

fn circle(
    canvas: &mut PixmapMut<'_>,
    (x, y): (f32, f32),
    radius: f32,
    width: Option<f32>,
    color: [u8; 3],
) {
    let [r, g, b] = color;
    circle_rgba(canvas, (x, y), radius, width, [r, g, b, 255]);
}

fn circle_rgba(
    canvas: &mut PixmapMut<'_>,
    (x, y): (f32, f32),
    radius: f32,
    width: Option<f32>,
    [r, g, b, a]: [u8; 4],
) {
    let mut ink = Paint::default();
    ink.set_color_rgba8(r, g, b, a);
    let Some(path) = PathBuilder::from_circle(x, y, radius) else {
        return;
    };
    if let Some(width) = width {
        canvas.stroke_path(
            &path,
            &ink,
            &Stroke {
                width,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    } else {
        canvas.fill_path(&path, &ink, FillRule::Winding, Transform::identity(), None);
    }
}
