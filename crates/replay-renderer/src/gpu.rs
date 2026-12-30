//! One ordered instance stream per replay tile, on the host's device and queue.
use super::skin::{Palette, Skin, Sprite};
use super::{Field, Frame, Point, RenderOptions, ReplayRenderer, position};
use crate::wgpu;
use std::{collections::HashMap, ops::Range, sync::Arc};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
// Two Float32x4 attributes, Unorm8x4 tint and Uint16x4 atlas bounds.
// The fixed-size record needs just one capacity check per instance.
type Instance = [[u8; 4]; 11];
const STRIDE: usize = size_of::<Instance>();
const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4, 3 => Uint16x4];
// These are packed vertex attributes. Only the vec4f storage array uses
// WGSL host-shareable layout. Both upload streams need four-byte copies.
const _: () = {
    assert!(STRIDE == 44 && size_of::<Segment>() == 16);
    assert!(ATTRIBUTES[0].offset == 0 && ATTRIBUTES[1].offset == 16);
    assert!(ATTRIBUTES[2].offset == 32 && ATTRIBUTES[3].offset == 36);
    assert!((STRIDE as u64).is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT));
    assert!((size_of::<Segment>() as u64).is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT));
};
// Limit staging and vertex storage to 2.75 MiB each. Reject a whole oversized
// frame before submission so the host can use the software renderer.
const MAX_INSTANCES: usize = 65_536;
const HIT_RING_MS: f64 = 90.;

impl ReplayRenderer {
    pub(super) fn scene(
        &self,
        time_ms: f64,
        frames: &[Frame],
        width: u32,
        height: u32,
    ) -> (Field, Range<usize>, f64, Option<Point>) {
        let ar = self.map.ar.clamp(0., 10.);
        let (radius, approach) = self.modes.standard.unwrap_or((
            (54.4 - 4.48 * self.map.cs.clamp(0., 10.) as f32) * 1.00041,
            1200. + (5. - ar) * if ar > 5. { 150. } else { 120. },
        ));
        let scale = (width as f32 / 640.).min(height as f32 / 480.);
        let field = Field {
            scale,
            dx: width as f32 * 0.5 - 256. * scale,
            dy: height as f32 * 0.5 - 192. * scale,
            radius: radius * scale,
        };
        let objects = &self.map.objects;
        let left = self
            .ends
            .partition_point(|&end| end + HIT_RING_MS < time_ms);
        let right = objects.partition_point(|o| o.time <= time_ms + approach);
        let cursor = self.cursor_at(time_ms, frames);
        (field, left..right, approach, cursor)
    }
}

// A tightly cropped shelf atlas, at most 16 MiB per viewport. Only the
// selected images are uploaded. The default pipeline binds a 1x1 placeholder.
const MAX_SIDE: u32 = 2048;

#[derive(Clone, Copy, Debug)]
struct Region {
    origin: [u32; 2],
    size: [u32; 2],
    density: f32,
}

impl Region {
    fn cropped(mut self, logical_limit: u32) -> Self {
        let limit = logical_limit * self.density as u32;
        for (origin, size) in self.origin.iter_mut().zip(&mut self.size) {
            *origin += size.saturating_sub(limit) / 2;
            *size = (*size).min(limit);
        }
        self
    }
}

#[derive(Default)]
struct Shelf {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Shelf {
    fn place(&mut self, image: &Sprite, limit: u32) -> Option<Region> {
        let (w, h) = (image.width, image.height);
        if !(1..=limit).contains(&w)
            || !(1..=limit).contains(&h)
            || !matches!(image.density, 1 | 2)
            || image.rgba.len() != (w * h * 4) as usize
        {
            return None;
        }
        let (x, y) = if self.x + w <= limit {
            (self.x, self.y)
        } else {
            (0, self.height)
        };
        if y + h > limit {
            return None;
        }
        self.x = x + w;
        self.y = y;
        self.width = self.width.max(self.x);
        self.height = self.height.max(y + h);
        Some(Region {
            origin: [x, y],
            size: [w, h],
            density: f32::from(image.density),
        })
    }
}

#[derive(Clone, Default)]
struct Art {
    modes: super::modes::ModeArt,
    mode_regions: Vec<Option<Region>>,
    head: Option<Region>,
    overlay: Option<Region>,
    approach: Option<Region>,
    imported: bool,
    end: Option<Region>,
    end_overlay: Option<Region>,
    start: Option<Region>,
    start_overlay: Option<Region>,
    digits: [Option<Region>; 10],
    digit_overlap: f32,
    overlay_above: bool,
    cursor: Option<Region>,
    middle: Option<Region>,
    trail: Option<Region>,
    ball: Option<Region>,
    ball_frames: Vec<Region>,
    ball_flip: bool,
    viewer_balls: bool,
    missing_follow: bool,
    viewer_flat: Option<bool>,
    follow: Option<Region>,
    colors: Vec<Tint>,
    track: Option<Tint>,
    border: Option<Tint>,
    ball_color: Option<Tint>,
    ball_tint: bool,
    cursor_corner: bool,
    cursor_rotate: bool,
}

impl Art {
    fn tint(&self, renderer: &ReplayRenderer, index: usize) -> Tint {
        let combo = renderer.combo_index[index] as usize;
        self.colors
            .get(combo % self.colors.len().max(1))
            .copied()
            .unwrap_or(if index.is_multiple_of(2) {
                [91, 181, 237]
            } else {
                [231, 100, 159]
            })
    }
}

// Only the upload path writes texels. Cloning these handles shares the
// allocation, while replacing a skin leaves existing siblings untouched.
#[derive(Clone)]
struct Atlas {
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

fn upload_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    skin: Option<&Skin>,
    mode: Option<u8>,
) -> (Art, Atlas) {
    // Some mania sets contain several 1600 px stage textures. Bound
    // the packed atlas separately from the per-sprite decode limit.
    let side = if mode == Some(0) { MAX_SIDE } else { 4096 };
    let limit = side.min(device.limits().max_texture_dimension_2d);
    let mut shelf = Shelf::default();
    let mut uploads = Vec::new();
    let mut add = |name: &str| {
        if matches!(mode, Some(1..=3)) {
            return None;
        }
        let image = skin?.image(name)?;
        let region = shelf.place(image, limit)?;
        uploads.push((region, image));
        Some(region)
    };
    let mut art = Art {
        cursor: add("cursor"),
        head: add("hitcircle"),
        overlay: add("hitcircleoverlay"),
        ball: add("sliderb"),
        approach: add("approachcircle"),
        middle: add("cursormiddle"),
        start: add("sliderstartcircle"),
        start_overlay: add("sliderstartcircleoverlay"),
        trail: add("cursortrail"),
        digits: std::array::from_fn(|n| add(&format!("{}-{n}", skin?.hit_circle_prefix))),
        end: add("sliderendcircle"),
        end_overlay: add("sliderendcircleoverlay"),
        follow: add("sliderfollowcircle").map(|region| region.cropped(super::FOLLOW_SIZE)),
        digit_overlap: skin.map_or(-2., |s| s.hit_circle_overlap),
        overlay_above: skin.is_some_and(|s| s.overlay_above_number),
        ..Default::default()
    };
    if let Some(skin) = skin {
        if skin.palette != Palette::Toolbox {
            art.colors.extend(skin.colors.iter().take(8).copied());
        }
        art.imported = skin.source != super::skin::Source::Toolbox
            || art.head.is_some()
            || art.approach.is_some();
        art.track = skin.slider_track;
        art.border = skin.slider_border;
        art.ball_color = skin.slider_ball;
        art.ball_tint = skin.slider_ball_tint;
        if mode == Some(0) {
            // Pack optional frames last. A partial sequence must never change
            // the animation speed. The host can still use the original images.
            art.missing_follow =
                skin.images.contains_key("sliderfollowcircle") && art.follow.is_none();
            art.ball_flip = skin.slider_ball_flip;
            // Ping-pong animations repeat decoded frames. Keep every time slot
            // while sharing atlas rectangles for byte-identical sprites.
            let mut packed = HashMap::new();
            for i in 0..skin.images.len() {
                let name = format!("sliderb{i}");
                let Some(image) = skin.images.get(&name) else {
                    break;
                };
                let key = (
                    image.width,
                    image.height,
                    image.density,
                    image.rgba.as_slice(),
                );
                if let Some(&frame) = packed.get(&key) {
                    art.ball_frames.push(frame);
                    continue;
                }
                let frame = if i == 0 && !skin.images.contains_key("sliderb") {
                    art.ball
                } else {
                    add(&name)
                };
                let Some(frame) = frame else { break };
                packed.insert(key, frame);
                art.ball_frames.push(frame);
            }
        }
        art.cursor_corner = !skin.cursor_centre;
        art.cursor_rotate = skin.cursor_rotate;
        if mode == Some(0) && skin.images.keys().any(|k| super::modes::result_sprite(k)) {
            art.modes = super::modes::ModeArt::new(skin);
            art.mode_regions.resize(skin.images.len(), None);
            // First frames for every grade precede optional animation frames.
            let mut frames = skin
                .images
                .iter()
                .enumerate()
                .filter(|(_, (key, _))| super::modes::result_sprite(key))
                .collect::<Vec<_>>();
            frames.sort_unstable_by_key(|(index, (key, _))| {
                (
                    key.rsplit_once('-')
                        .and_then(|(_, n)| n.parse::<u16>().ok())
                        .unwrap_or(0),
                    *index,
                )
            });
            for (i, (name, _)) in frames {
                art.mode_regions[i] = add(name);
            }
        }
        if mode != Some(0) {
            art.modes = super::modes::ModeArt::new(skin);
            art.mode_regions.resize(skin.images.len(), None);
            if mode.is_none()
                && let Some((index, _)) = skin
                    .images
                    .iter()
                    .enumerate()
                    .find(|(_, (name, _))| name.as_str() == "approachcircle")
            {
                art.mode_regions[index] = art.approach;
            }
            // Preserve sorted image indices even when packing by height. Keep the
            // standard atlas untouched for hosts that know the chart is standard.
            let references = super::skin::mania_references(skin);
            let mut entries = skin
                .images
                .iter()
                .enumerate()
                .filter(|(_, (key, _))| {
                    let taiko = key.starts_with("taiko")
                        || key.as_str() == "spinner-circle"
                        || (key.as_str() == "approachcircle" && mode == Some(1));
                    let fruit = key.starts_with("fruit-");
                    let mania = key.starts_with("mania-")
                        || matches!(
                            super::skin::mode_rank(key, &references),
                            Some(11000 | 11002)
                        );
                    match mode {
                        Some(1) => taiko,
                        Some(2) => fruit,
                        Some(3) => mania,
                        _ => taiko || fruit || mania || super::modes::result_sprite(key),
                    }
                })
                .collect::<Vec<_>>();
            entries.sort_unstable_by_key(|(index, (_, image))| {
                (std::cmp::Reverse(image.height), *index)
            });
            for (index, (_, image)) in entries {
                if let Some(region) = shelf.place(image, limit) {
                    uploads.push((region, image));
                    art.mode_regions[index] = Some(region);
                }
            }
        }
    }
    if matches!(mode, None | Some(0)) && !art.mode_regions.is_empty() {
        art.modes
            .uploaded_results(|i| art.mode_regions[i].is_some());
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Replay skin"),
        size: wgpu::Extent3d {
            width: shelf.width.max(1),
            height: shelf.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (region, image) in uploads {
        let [x, y] = region.origin;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d { x, y, z: 0 },
                ..texture.as_image_copy()
            },
            &image.rgba,
            wgpu::TexelCopyBufferLayout {
                bytes_per_row: Some(image.width * 4),
                ..Default::default()
            },
            wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
        );
    }
    let view = texture.create_view(&Default::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    (art, Atlas { view, sampler })
}

// WebGL2 has no fragment storage buffers. On the web each segment is one
// RGBA32F texel, fetched at integer coordinates without filtering.
#[cfg(target_arch = "wasm32")]
type SegmentStore = wgpu::TextureView;
mod tile_cache;
mod tile_slots;
#[cfg(not(target_arch = "wasm32"))]
type SegmentStore = wgpu::Buffer;
impl Atlas {
    fn sprite_bindings(&self) -> [wgpu::BindGroupEntry<'_>; 2] {
        [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&self.view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        segments: &SegmentStore,
    ) -> wgpu::BindGroup {
        let [texture, sampler] = self.sprite_bindings();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Replay skin"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                texture,
                sampler,
                wgpu::BindGroupEntry {
                    binding: 2,
                    #[cfg(not(target_arch = "wasm32"))]
                    resource: segments.as_entire_binding(),
                    #[cfg(target_arch = "wasm32")]
                    resource: wgpu::BindingResource::TextureView(segments),
                },
            ],
        })
    }
}

// A tile blends once per slider. Its list only contains nearby segments.
// At most 1 MiB each for segment staging and GPU storage, plus 512 KiB
// for linked segment indices. Bin heads are bounded by the viewport tile count.
const TILE: u32 = 32;
type Segment = [[u8; 4]; 4];

// Only the tiled distance shader uses this path. A connected run on the
// same line has exactly the coverage of its two extreme points, even if
// it doubles back. Retain every bend. Ball positions, ticks and grading
// always sample the original curve. No second vertex buffer is needed.
fn body_segments<'a>(
    field: &'a Field,
    path: &'a [Point],
) -> impl Iterator<Item = (Pixel, Pixel)> + 'a {
    let mut points = path.iter().map(|&p| field.screen(p)).peekable();
    let mut previous = points.next();
    std::iter::from_fn(move || {
        let origin = previous?;
        let mut end = points.next()?;
        while end == origin && points.peek().is_some() {
            end = points.next()?;
        }
        let (mut lo, mut hi) = (origin, end);
        let dx = f64::from(end.0) - f64::from(origin.0);
        let dy = f64::from(end.1) - f64::from(origin.1);
        let coordinate = |p: Pixel| if dx.abs() >= dy.abs() { p.0 } else { p.1 };
        if coordinate(lo) > coordinate(hi) {
            std::mem::swap(&mut lo, &mut hi);
        }
        while let Some(&p) = points.peek() {
            // Projected f32 coordinates widened before the determinant. A
            // tolerance here would turn near-straight curves into chords.
            let x = f64::from(p.0) - f64::from(origin.0);
            let y = f64::from(p.1) - f64::from(origin.1);
            if x * dy != y * dx {
                break;
            }
            let a = if coordinate(p) < coordinate(lo) {
                p
            } else {
                lo
            };
            let b = if coordinate(p) > coordinate(hi) {
                p
            } else {
                hi
            };
            // Keep the shorter side of a merged diagonal's bin rectangle
            // within one tile. Otherwise joining can increase candidate work.
            if (b.0 - a.0).abs().min((b.1 - a.1).abs()) > TILE as f32 {
                break;
            }
            (lo, hi) = (a, b);
            end = points.next()?;
        }
        previous = Some(end);
        Some(if coordinate(origin) <= coordinate(end) {
            (lo, hi)
        } else {
            (hi, lo)
        })
    })
}

#[derive(Default)]
struct Tracks {
    // Each link points to the previous segment in that tile. Zero ends a list.
    bins: Vec<(u32, u32)>,
    heads: Vec<u32>,
    touched: Vec<u32>,
    segments: Vec<Segment>,
    uploaded: usize,
    owner: Option<Arc<()>>,
    transform: (u32, u32, bool),
    ranges: HashMap<usize, Range<usize>>,
    templates: Vec<Instance>,
    distances: HashMap<usize, Vec<f64>>,
}

impl Tracks {
    // An append-only atlas lets adjacent frames reuse both the tile list
    // and GPU segment storage. Rebuild from visible objects on exhaustion.
    fn reset(&mut self) {
        self.segments.clear();
        self.uploaded = 0;
        self.templates.clear();
        self.distances.clear();
        self.ranges.clear();
    }
}

#[derive(Default)]
struct Batch {
    glow: Option<std::ops::Range<u32>>,
    tracks: Tracks,
    options: RenderOptions,
    art: Art,
    instances: Vec<Instance>,
    scale: [[u8; 4]; 2],
}

type Pixel = (f32, f32);
type Tint = [u8; 3];

impl Batch {
    fn viewer_style(&mut self, frames: Option<usize>, flat: bool, trail_rotate: bool) -> bool {
        let art = &mut self.art;
        art.cursor_rotate = trail_rotate;
        art.viewer_flat = Some(flat);
        // Leave incomplete fonts to the viewer, including its text fallback.
        for image in [
            &mut art.head,
            &mut art.overlay,
            &mut art.start,
            &mut art.start_overlay,
            &mut art.end,
            &mut art.end_overlay,
            &mut art.approach,
        ]
        .into_iter()
        .flatten()
        {
            *image = image.cropped(256);
        }
        for image in art.digits.iter_mut().flatten() {
            *image = image.cropped(320);
        }
        if art.digits.iter().any(Option::is_none) {
            art.digits.fill(None);
        }
        art.viewer_balls = !art.missing_follow
            && frames.is_some_and(|n| n == art.ball_frames.len())
            && art.ball.is_some();
        self.tracks.reset();
        art.viewer_balls
    }

    /// Whether every combo digit is available for in-order GPU drawing.
    fn has_combo_font(&self) -> bool {
        self.art.digits.iter().all(Option::is_some)
    }

    // Attribute order must match the vertex buffer layout in new().
    fn capsule(&mut self, a: Pixel, b: Pixel, outer: f32, inner: f32, tint: Tint) -> Option<()> {
        if self.instances.len() >= MAX_INSTANCES {
            return None;
        }
        self.instances.push([
            a.0.to_le_bytes(),
            a.1.to_le_bytes(),
            b.0.to_le_bytes(),
            b.1.to_le_bytes(),
            outer.to_le_bytes(),
            inner.to_le_bytes(),
            self.scale[0],
            self.scale[1],
            [tint[0], tint[1], tint[2], 255],
            [0; 4],
            [0; 4],
        ]);
        Some(())
    }

    fn sprite(
        &mut self,
        region: Region,
        center: Pixel,
        scale: f32,
        tint: Tint,
        rotation: f32,
        corner: bool,
    ) -> Option<()> {
        let [w, h] = region.size.map(|n| n as f32 * scale * 0.5 / region.density);
        let (sin, cos) = rotation.sin_cos();
        let center = if corner {
            (center.0 + w * cos - h * sin, center.1 + w * sin + h * cos)
        } else {
            center
        };
        // For sprites the endpoint fields hold center and half-size. The
        // radii become a rotation vector. A nonzero atlas width tags a sprite.
        self.capsule(center, (w, h), cos, sin, tint)?;
        self.set_region(region)
    }

    fn set_region(&mut self, region: Region) -> Option<()> {
        let instance = self.instances.last_mut()?;
        let pack = |[a, b]: [u32; 2]| (a | (b << 16)).to_le_bytes();
        instance[9] = pack(region.origin);
        instance[10] = pack(region.size);
        Some(())
    }

    fn number(&mut self, mut n: u32, head: Pixel, scale: f32) -> Option<()> {
        let mut images = [None; 10];
        let overlap = self.art.digit_overlap;
        let mut width = 0.;
        let glyph_width = |image: Region| (image.size[0] as f32 / image.density).min(320.);
        for slot in &mut images {
            let Some(image) = self.art.digits[(n % 10) as usize] else {
                return Some(());
            };
            *slot = Some(image);
            width += glyph_width(image);
            n /= 10;
            if n == 0 {
                break;
            }
            width -= overlap;
        }
        let mut x = head.0 - width * scale * 0.5;
        for image in images.into_iter().rev().flatten() {
            let w = glyph_width(image);
            let limit = (320. * image.density / image.size[0].max(image.size[1]) as f32).min(1.);
            self.sprite(
                image,
                (x + w * scale * 0.5, head.1),
                scale * limit,
                [255; 3],
                0.,
                false,
            )?;
            x += (w - overlap) * scale;
        }
        Some(())
    }

    fn disc(&mut self, center: Pixel, radius: f32, tint: Tint) -> Option<()> {
        self.capsule(center, center, radius, -1., tint)
    }

    fn ring(&mut self, center: Pixel, radius: f32, stroke: f32, tint: Tint) -> Option<()> {
        self.capsule(
            center,
            center,
            radius + stroke * 0.5,
            radius - stroke * 0.5,
            tint,
        )
    }

    fn track(&mut self, field: &Field, path: &[Point], tint: Tint, size: [u32; 2]) -> Option<()> {
        if self.art.head.is_none() {
            return self.flat_track(field, path, tint);
        }
        let pad = field.radius + 0.5;
        let tiles = |a: f32, b: f32, limit: u32| {
            let lo = ((a.min(b) - pad).max(0.) as u32 / TILE).min(limit.div_ceil(TILE));
            let hi = ((a.max(b) + pad).ceil() as u32).min(limit).div_ceil(TILE);
            lo as u16..hi as u16
        };
        self.tracks.bins.clear();
        self.tracks.touched.clear();
        let columns = size[0].div_ceil(TILE);
        self.tracks
            .heads
            .resize((columns * size[1].div_ceil(TILE)) as usize, 0);
        self.tracks.heads.fill(0);
        // Project each segment once. A tile can usually address a contiguous
        // slice of this path, even when dozens of other tiles see the same line.
        let base = self.tracks.segments.len();
        for (i, (a, b)) in body_segments(field, path).enumerate() {
            if self.tracks.segments.len() >= MAX_INSTANCES {
                return None;
            }
            self.tracks
                .segments
                .push([a.0, a.1, b.0 - a.0, b.1 - a.1].map(f32::to_le_bytes));
            let xs = tiles(a.0, b.0, size[0]);
            // Reject corner tiles outside the padded segment rectangle.
            // Distances to the rectangle are lower bounds on line distance.
            let gap = |i: u16, a: f32, b: f32| {
                let start = f32::from(i) * TILE as f32;
                (start - a.max(b))
                    .max(a.min(b) - (start + TILE as f32))
                    .max(0.)
            };
            for y in tiles(a.1, b.1, size[1]) {
                let dy = gap(y, a.1, b.1);
                for x in xs.clone() {
                    let dx = gap(x, a.0, b.0);
                    if dx * dx + dy * dy > pad * pad {
                        continue;
                    }
                    if self.tracks.bins.len() >= MAX_INSTANCES {
                        return None;
                    }
                    let tile = u32::from(y) * columns + u32::from(x);
                    let head = &mut self.tracks.heads[tile as usize];
                    if *head == 0 {
                        self.tracks.touched.push(tile);
                    }
                    self.tracks.bins.push((i as u32, *head));
                    *head = self.tracks.bins.len() as u32;
                }
            }
        }
        let [red, green, blue] = self.art.border.unwrap_or([255; 3]);
        for n in 0..self.tracks.touched.len() {
            let tile = self.tracks.touched[n];
            let head = self.tracks.heads[tile as usize];
            let mut link = head;
            let hi = self.tracks.bins[head as usize - 1].0;
            let mut lo = hi;
            let mut count = 0;
            while link != 0 {
                (lo, link) = self.tracks.bins[link as usize - 1];
                count += 1;
                if count > 256 {
                    return None;
                }
            }
            let span = hi - lo + 1;
            // A skipped segment outside the padded tile cannot change the
            // minimum distance. Allow short gaps but cap shader work per pixel.
            let first = if span <= 256 && span <= count + 16 {
                count = span;
                base + lo as usize
            } else {
                let start = self.tracks.segments.len();
                if count as usize > MAX_INSTANCES - start {
                    return None;
                }
                link = head;
                while link != 0 {
                    let (index, previous) = self.tracks.bins[link as usize - 1];
                    self.tracks
                        .segments
                        .push(self.tracks.segments[base + index as usize]);
                    link = previous;
                }
                start
            };
            let x = ((tile % columns) * TILE) as f32;
            let y = ((tile / columns) * TILE) as f32;
            let count = count as u16;
            self.capsule(
                (x, y),
                (TILE as f32, TILE as f32),
                field.radius,
                first as f32,
                self.art.track.unwrap_or(tint),
            )?;
            let instance = self.instances.last_mut()?;
            // Zero atlas width and positive height tag a track tile.
            instance[9] = [red, green, blue, 0];
            let [lo, hi] = count.to_le_bytes();
            instance[10] = [0, 0, lo, hi];
        }
        Some(())
    }

    fn opacity(&mut self, from: usize, alpha: f64) {
        let alpha = (alpha.clamp(0., 1.) * 255.).round() as u8;
        for instance in &mut self.instances[from..] {
            instance[8][3] = alpha;
        }
    }

    fn flat_track(&mut self, field: &Field, path: &[Point], tint: Tint) -> Option<()> {
        let mut layers = [
            (field.radius, self.art.border.unwrap_or([210, 222, 246])),
            (field.radius * 0.9, self.art.track.unwrap_or([43, 50, 67])),
            (0., [0; 3]),
        ];
        let count = if let Some(flat) = self.art.viewer_flat {
            let ink = [12, 22, 42];
            let accent = self.art.track.unwrap_or(tint);
            let weight = if flat { 0.42 } else { 0.23 };
            let fill = std::array::from_fn(|i| {
                (f32::from(ink[i]) * (1. - weight) + f32::from(accent[i]) * weight).round() as u8
            });
            layers = [
                (field.radius, self.art.border.unwrap_or([242, 248, 255])),
                (field.radius * 0.91, ink),
                (field.radius * 0.78, fill),
            ];
            3
        } else {
            2
        };
        let strokes = &layers[..count];
        let count = path.len().saturating_sub(1) * count;
        if count > MAX_INSTANCES - self.instances.len() {
            return None;
        }
        self.instances.reserve(count);
        // Stroke the whole outline before the inset, including self-crossings.
        for &(radius, color) in strokes {
            let mut points = path.iter().map(|&p| field.screen(p));
            let mut start = points.next()?;
            for end in points {
                self.capsule(start, end, radius, -1., color)?;
                start = end;
            }
        }
        Some(())
    }

    fn sprite_trail(
        &mut self,
        image: Region,
        center: Pixel,
        scale: f32,
        rotation: f32,
        time: f64,
        sample: impl Fn(f64) -> Option<Pixel>,
    ) -> Option<()> {
        let separated = self.art.middle.is_none();
        let duration = if separated { 150. } else { 500. };
        let step = 1000. / 60.;
        let start = ((time - duration) / step).floor() * step;
        let unit = scale / self.options.cursor_size;
        let interval =
            (image.size[0] as f32 * scale / image.density / self.options.cursor_size.max(1.) / 4.)
                .max(unit);
        // Bound both time samples and stamps across abrupt cursor jumps.
        for i in 0..31 {
            let t = start + f64::from(i) * step;
            if t >= time {
                break;
            }
            let Some(a) = sample(t) else { continue };
            let b = if separated {
                a
            } else {
                let Some(b) = sample((t + step).min(time)) else {
                    continue;
                };
                b
            };
            let delta = (b.0 - a.0, b.1 - a.1);
            let count = if separated {
                1
            } else {
                (delta.0.hypot(delta.1) / interval).ceil().min(32.) as u32
            };
            for j in 0..count {
                let f = j as f32 / count as f32;
                let p = (a.0 + f * delta.0, a.1 + f * delta.1);
                if !separated && (p.0 - center.0).hypot(p.1 - center.1) < interval {
                    continue;
                }
                self.sprite(
                    image,
                    p,
                    scale / 1.6,
                    [255; 3],
                    rotation,
                    separated && self.art.cursor_corner,
                )?;
                self.instances.last_mut()?[8][3] =
                    ((1. - (time - t) / duration) * 255.).round() as u8;
            }
        }
        Some(())
    }

    fn primitive(&mut self, p: super::modes::Primitive) -> Option<()> {
        if p.additive {
            let n = self.instances.len() as u32;
            let run = self.glow.get_or_insert(n..n);
            if run.end != n {
                return None;
            }
            run.end += 1;
        }
        if let Some(index) = p.sprite {
            let region = (*self.art.mode_regions.get(index)?)?;
            let (sin, cos) = p.rotation.sin_cos();
            self.capsule(p.a, (p.b.0 * 0.5, p.b.1 * 0.5), cos, sin, p.tint)?;
            self.set_region(region)?;
        } else {
            self.capsule(p.a, p.b, p.outer, p.inner, p.tint)?;
        }
        self.instances.last_mut()?[8][3] = p.alpha;
        Some(())
    }

    fn prepare(
        &mut self,
        renderer: &ReplayRenderer,
        time: f64,
        frames: &[Frame],
        width: u32,
        height: u32,
    ) -> Option<()> {
        let key = (width, height, self.options.stable_field);
        if self.tracks.transform != key
            || self
                .tracks
                .owner
                .as_ref()
                .is_none_or(|id| !Arc::ptr_eq(id, &renderer.chart_identity))
        {
            self.tracks.reset();
            self.tracks.transform = key;
            self.tracks.owner = Some(renderer.chart_identity.clone());
        }
        let retry = !self.tracks.ranges.is_empty();
        if self
            .prepare_frame(renderer, time, frames, width, height)
            .is_some()
        {
            return Some(());
        }
        self.tracks.reset();
        if retry
            && self
                .prepare_frame(renderer, time, frames, width, height)
                .is_some()
        {
            return Some(());
        }
        self.tracks.reset();
        None
    }

    // Viewer animation follows chart time, including seeks and reverse spans.
    fn animated_ball(
        &mut self,
        index: usize,
        o: &super::HitObject,
        time: f64,
        field: &Field,
        tint: Tint,
        held: Option<Point>,
    ) -> Option<()> {
        let distances = self
            .tracks
            .distances
            .entry(index)
            .or_insert_with(|| super::auto::path_distance(o));
        let elapsed = time - o.time;
        let duration = (o.end - o.time).max(1.);
        let spans = f64::from(o.spans.max(1));
        let phase = spans * (elapsed / duration).clamp(0., 1.);
        let reverse = (phase.floor().min(spans - 1.) as u32) % 2 == 1;
        let t = 1. - (phase % 2. - 1.).abs();
        let at = |u| super::auto::path_at(o, distances, u);
        let (x, y) = at(t);
        let (a, b) = at(if t > 0.999 { t - 0.001 } else { t + 0.001 });
        let mut angle = (b - y).atan2(a - x);
        if reverse != (t > 0.999) {
            angle += std::f64::consts::PI;
        }
        let speed = distances.last().copied().unwrap_or(0.) * spans / duration;
        let delay = (0.15 / speed.max(1e-6)).max(1.) * 1000. / 60.;
        let frames = &self.art.ball_frames;
        let image = frames
            .get((elapsed / delay) as usize % frames.len().max(1))
            .copied()
            .or(self.art.ball)?
            .cropped(384);
        let ball = field.screen((x, y));
        let r = field.radius;
        if let Some(radius) = field.follow_radius(held, ball) {
            if let Some(image) = self.art.follow {
                self.sprite(image, ball, r / 64., [255; 3], 0., false)?;
            } else {
                let [red, green, blue, fill] = super::FOLLOW_FILL;
                self.disc(ball, radius, [red, green, blue])?;
                self.instances.last_mut()?[8][3] = fill;
                let [red, green, blue, edge] = super::FOLLOW_EDGE;
                self.ring(
                    ball,
                    radius,
                    super::FOLLOW_STROKE * field.scale,
                    [red, green, blue],
                )?;
                self.instances.last_mut()?[8][3] = edge;
            }
        }
        let color = if self.art.ball_tint {
            tint
        } else {
            self.art.ball_color.unwrap_or([255; 3])
        };
        self.sprite(image, ball, r / 64., color, angle as f32, false)?;
        if reverse && self.art.ball_flip {
            let width = &mut self.instances.last_mut()?[2];
            *width = (-f32::from_le_bytes(*width)).to_le_bytes();
        }
        Some(())
    }

    fn prepare_frame(
        &mut self,
        renderer: &ReplayRenderer,
        time: f64,
        frames: &[Frame],
        width: u32,
        height: u32,
    ) -> Option<()> {
        self.instances.clear();
        self.glow = None;
        self.scale = [2. / width as f32, -2. / height as f32].map(f32::to_le_bytes);
        if renderer.map.mode != 0 {
            let art = self.art.modes.clone();
            return renderer.modes.draw_skinned(
                &renderer.map,
                time,
                frames,
                (width, height),
                self.options,
                &art,
                |p| self.primitive(p),
            );
        }
        let (mut field, visible, approach, cursor) = renderer.scene(time, frames, width, height);
        field.align(self.options.stable_field);
        let r = field.radius;
        let viewer = renderer.modes.standard.is_some();
        let held_cursor = cursor.filter(|_| renderer.is_held(time, frames));
        let hidden = renderer.modes.hidden;
        let fade_ms = if viewer && !self.art.imported {
            (approach * 0.85).min(400.)
        } else {
            400. * (approach / 450.).min(1.)
        };
        let decay = if self.art.imported { 240. } else { 175. };
        let objects = &renderer.map.objects;
        let timings = renderer.modes.outcomes(self.options.recording);
        let history = if timings.is_empty() { decay } else { 700. };
        let left = renderer.ends.partition_point(|&end| end + history < time);
        let visible = left..visible.end;
        for index in visible.clone().rev() {
            let o = &objects[index];
            let head = field.screen((o.x, o.y));
            let until = o.time - time;
            let lead = (until / approach).clamp(0., 1.) as f32;
            let fade =
                ((approach - until) / if hidden { 0.4 * approach } else { fade_ms }).clamp(0., 1.);
            let mut alpha = fade * (1. + (o.end - time) / decay).clamp(0., 1.);
            if hidden && !o.path.is_empty() {
                alpha *= ((o.end - time) / (o.end - o.time + 0.6 * approach)).clamp(0., 1.);
            }
            let judgement = timings.get(index).and_then(|t| t.head);
            let (reaction_alpha, head_scale, burst) =
                super::head_reaction(judgement, time, until, decay);
            if fade <= 0. || (alpha <= 0. && (o.kind == "spinner" || reaction_alpha <= 0.)) {
                continue;
            }
            let tint = self.art.tint(renderer, index);
            let start = self.instances.len();
            if alpha > 0. && !o.path.is_empty() {
                if let Some(range) = self.tracks.ranges.get(&index) {
                    if self.instances.len() + range.len() > MAX_INSTANCES {
                        return None;
                    }
                    self.instances
                        .extend_from_slice(&self.tracks.templates[range.clone()]);
                } else {
                    self.track(&field, &o.path, tint, [width, height])?;
                    let offset = self.tracks.templates.len();
                    if self.instances.len() - start > MAX_INSTANCES - offset
                        || self.tracks.ranges.len() >= MAX_INSTANCES
                    {
                        return None;
                    }
                    self.tracks
                        .templates
                        .extend_from_slice(&self.instances[start..]);
                    self.tracks
                        .ranges
                        .insert(index, offset..self.tracks.templates.len());
                }
                if time < o.end
                    && let Some(image) = self.art.end.or(self.art.head)
                {
                    let phase =
                        (time - o.time).max(0.) * f64::from(o.spans) / (o.end - o.time).max(1.);
                    let tail = if phase as u32 % 2 == 1 {
                        head
                    } else {
                        field.screen(*o.path.last()?)
                    };
                    self.sprite(image, tail, r / 64., tint, 0., false)?;
                    let overlay = if self.art.end.is_some() {
                        self.art.end_overlay
                    } else {
                        self.art.overlay
                    };
                    if let Some(image) = overlay {
                        self.sprite(image, tail, r / 64., [255; 3], 0., false)?;
                    }
                }
            }
            if !viewer && o.kind == "spinner" {
                self.ring(
                    field.screen((256., 192.)),
                    field.scale * (60. + 90. * lead),
                    3. * field.scale,
                    tint,
                )?;
            }
            // Hidden fades the path, never the tracking ball or follow ring.
            if alpha < 1. {
                self.opacity(start, alpha);
            }
            if viewer
                && self.art.viewer_balls
                && !o.path.is_empty()
                && time >= o.time
                && time <= o.end
            {
                self.animated_ball(index, o, time, &field, tint, held_cursor)?;
            }
            if !viewer && !o.path.is_empty() && time >= o.time && time <= o.end {
                let ball = field.screen(position(o, time));
                if let Some(radius) = field.follow_radius(held_cursor, ball) {
                    if let Some(image) = self.art.follow {
                        self.sprite(image, ball, r / 64., [255; 3], 0., false)?;
                    } else {
                        let [red, green, blue, fill] = super::FOLLOW_FILL;
                        self.disc(ball, radius, [red, green, blue])?;
                        self.instances.last_mut()?[8][3] = fill;
                        let [red, green, blue, edge] = super::FOLLOW_EDGE;
                        self.ring(ball, radius, super::FOLLOW_STROKE, [red, green, blue])?;
                        self.instances.last_mut()?[8][3] = edge;
                    }
                }
                let color = if self.art.ball_tint {
                    Some(tint)
                } else {
                    self.art.ball_color
                };
                if let Some(image) = self.art.ball {
                    self.sprite(image, ball, r / 64., color.unwrap_or([255; 3]), 0., false)?;
                } else {
                    self.disc(ball, r * 0.88, color.unwrap_or(tint))?;
                    self.ring(ball, r * 0.88, r * 0.12, [255; 3])?;
                }
            }

            let head_alpha = if hidden {
                ((until / approach - 0.3) / 0.3).clamp(0., 1.)
            } else {
                reaction_alpha
            };
            if o.kind != "spinner" && head_alpha > 0. {
                let r = r * head_scale;
                let start = self.instances.len();
                let slider = !o.path.is_empty();
                let base = if slider {
                    self.art.start.or(self.art.head)
                } else {
                    self.art.head
                };
                let overlay = if slider && self.art.start.is_some() {
                    self.art.start_overlay
                } else {
                    self.art.overlay
                };
                if let Some(image) = base {
                    self.sprite(image, head, r / 64., tint, 0., false)?;
                } else {
                    self.disc(head, r, tint)?;
                    if overlay.is_none() {
                        self.ring(head, r, r * 0.09, [250, 250, 255])?;
                    }
                }
                if !self.art.overlay_above
                    && let Some(image) = overlay
                {
                    self.sprite(image, head, r / 64., [255; 3], 0., false)?;
                }
                if !burst {
                    self.number(renderer.combo_number[index], head, r / 80.)?;
                }
                if self.art.overlay_above
                    && let Some(image) = overlay
                {
                    self.sprite(image, head, r / 64., [255; 3], 0., false)?;
                }
                self.opacity(start, fade * head_alpha);
            }
        }
        // Approach circles sit above all notes, even across stacked sliders.
        for index in visible.clone().rev() {
            let o = &objects[index];
            let until = o.time - time;
            if (hidden && index != 0)
                || until < 0.
                || o.kind == "spinner"
                || timings
                    .get(index)
                    .and_then(|t| t.head)
                    .is_some_and(|j| j.time <= time)
            {
                continue;
            }
            let alpha = if self.art.imported {
                0.9 * ((approach - until) / approach.min(2. * fade_ms)).clamp(0., 1.)
            } else {
                0.79 * ((1. - until / approach) * 2.).clamp(0., 1.)
            };
            if alpha <= 0. {
                continue;
            }
            let start = self.instances.len();
            let tint = self.art.tint(renderer, index);
            let head = field.screen((o.x, o.y));
            let radius = r * (1. + 3. * (until / approach) as f32);
            if let Some(image) = self.art.approach {
                self.sprite(image, head, radius / 64., tint, 0., false)?;
            } else {
                self.ring(
                    head,
                    radius,
                    if viewer { 1.9 * field.scale } else { 1.9 },
                    tint,
                )?;
            }
            self.opacity(start, alpha);
        }
        let results = renderer.modes.standard_results(self.options.recording);
        if !results.is_empty() {
            for i in visible {
                if let Some(hit) = results.get(i).copied().flatten()
                    && let Some(p) = self.art.modes.popup(&objects[i], hit, time, &field)
                {
                    let Some(region) = p
                        .image
                        .and_then(|n| self.art.mode_regions.get(n).copied().flatten())
                    else {
                        p.fallback(|primitive| self.primitive(primitive))?;
                        continue;
                    };
                    let start = self.instances.len();
                    self.sprite(
                        region.cropped(super::modes::RESULT_SIZE),
                        p.center,
                        p.scale,
                        [255; 3],
                        0.,
                        false,
                    )?;
                    self.opacity(start, p.opacity);
                }
            }
        }
        if let Some(point) = cursor
            && (!viewer || frames.last().is_some_and(|f| time <= f.0))
        {
            let center = field.screen(point);
            let scale = field.scale * self.options.cursor_size;
            let rotation = if self.art.cursor_rotate {
                (time % 10000. / 10000.) as f32 * std::f32::consts::TAU
            } else {
                0.
            };
            if self.options.trails {
                let sample = |t| renderer.cursor_at(t, frames).map(|p| field.screen(p));
                if let Some(image) = self.art.trail {
                    self.sprite_trail(image, center, scale, rotation, time, sample)?;
                } else {
                    super::modes::trail(time, scale, [255, 193, 53], sample, |p| {
                        self.primitive(p)
                    })?;
                }
            }
            if viewer {
                return Some(());
            }
            if let Some(image) = self.art.cursor {
                let scale = scale / 1.6;
                self.sprite(
                    image,
                    center,
                    scale,
                    [255; 3],
                    rotation,
                    self.art.cursor_corner,
                )?;
                if let Some(middle) = self.art.middle {
                    self.sprite(middle, center, scale, [255; 3], 0., self.art.cursor_corner)?;
                }
            } else {
                self.disc(center, 10. * scale, [255, 193, 53])?;
                self.disc(center, 5. * scale, [255, 255, 240])?;
            }
        }
        Some(())
    }
}

/// A reusable playfield target. Hosts retain the displayed slot until the
/// consumers have submitted their draws on this renderer's queue.
#[derive(Default)]
pub struct RenderSlot(Option<Target>);

struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

#[derive(Clone)]
struct Pipelines {
    render: wgpu::RenderPipeline,
    format: wgpu::TextureFormat,
    compute: Option<wgpu::ComputePipeline>,
}

mod beam;
pub use beam::{BeamRenderer, BeamView};

impl Pipelines {
    fn pipeline(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        shader: &wgpu::ShaderModule,
        blend: wgpu::BlendState,
        fragment: &str,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Replay shapes"),
            layout: None,
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRIBUTES,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Replay shapes"),
            source: wgpu::ShaderSource::Wgsl(tile_cache::shader(device).into()),
        });
        let pipeline = Self::pipeline(
            device,
            format,
            &shader,
            wgpu::BlendState::ALPHA_BLENDING,
            "fragment",
        );
        Pipelines {
            render: pipeline,
            format,
            compute: tile_cache::pipeline(device, &shader),
        }
    }
}

fn segment_store(device: &wgpu::Device) -> SegmentStore {
    #[cfg(target_arch = "wasm32")]
    let segments = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Replay slider segments"),
            size: wgpu::Extent3d {
                width: 256,
                height: MAX_INSTANCES.div_ceil(256) as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
        .create_view(&Default::default());
    #[cfg(not(target_arch = "wasm32"))]
    let segments = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Replay slider segments"),
        size: (MAX_INSTANCES * size_of::<Segment>()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    segments
}

fn upload_tracks(queue: &wgpu::Queue, segments: &SegmentStore, tracks: &mut Tracks) {
    if tracks.uploaded < tracks.segments.len() {
        #[cfg(target_arch = "wasm32")]
        {
            // Preserve the logical length for cached ranges. Upload only the changed
            // suffix, splitting partial rows at each end of the segment texture.
            let mut pos = tracks.uploaded;
            while pos < tracks.segments.len() {
                let x = pos % 256;
                let left = tracks.segments.len() - pos;
                let width = left.min(256 - x);
                let height = if width == 256 { left / 256 } else { 1 };
                let end = pos + width * height;
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        origin: wgpu::Origin3d {
                            x: x as u32,
                            y: (pos / 256) as u32,
                            z: 0,
                        },
                        ..segments.texture().as_image_copy()
                    },
                    tracks.segments[pos..end].as_flattened().as_flattened(),
                    wgpu::TexelCopyBufferLayout {
                        bytes_per_row: Some((width * size_of::<Segment>()) as u32),
                        ..Default::default()
                    },
                    wgpu::Extent3d {
                        width: width as u32,
                        height: height as u32,
                        depth_or_array_layers: 1,
                    },
                );
                pos = end;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        queue.write_buffer(
            segments,
            (tracks.uploaded * size_of::<Segment>()) as u64,
            tracks.segments[tracks.uploaded..]
                .as_flattened()
                .as_flattened(),
        );
        tracks.uploaded = tracks.segments.len();
    }
}

/// Owns a reusable GPU texture and instance buffer for one replay viewport.
pub struct GpuRenderer {
    glow: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    instances: wgpu::Buffer,
    segments: SegmentStore,
    cache: Option<tile_cache::Cache>,
    batch: Batch,
    atlas: Atlas,
    binding: wgpu::BindGroup,
    transparent: bool,
    target: Option<Target>,
}

impl GpuRenderer {
    /// Exchange this view's current target with a slot owned by the same
    /// renderer. Store the result back after encoding, before selecting another.
    pub fn swap_slot(&mut self, slot: &mut RenderSlot) {
        std::mem::swap(&mut self.target, &mut slot.0);
    }

    /// Check the limits actually granted on the device before creating resources.
    /// Hosts can select raster rendering if the fragment storage stream is unavailable.
    #[must_use]
    pub fn supports(limits: &wgpu::Limits) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let segment_support = limits.max_storage_buffers_per_shader_stage >= 1
            && limits.max_storage_buffer_binding_size
                >= (MAX_INSTANCES * size_of::<Segment>()) as u64;
        #[cfg(target_arch = "wasm32")]
        let segment_support = limits.max_sampled_textures_per_shader_stage >= 2
            && limits.max_texture_dimension_2d >= 256;
        segment_support
            && limits.max_buffer_size >= (MAX_INSTANCES * STRIDE) as u64
            && limits.max_vertex_buffer_array_stride >= STRIDE as u32
            && limits.max_vertex_attributes >= ATTRIBUTES.len() as u32
            && limits.max_vertex_buffers >= 1
            && limits.max_bind_groups >= 1
            && limits.max_bindings_per_bind_group >= 3
            && limits.max_samplers_per_shader_stage >= 1
            && limits.max_sampled_textures_per_shader_stage >= 1
    }

    /// Create with the device and queue used for presentation by the host.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self::with_format(device, queue, FORMAT)
    }

    /// Match the host's linear, eight-bit presentation format. The skin atlas stays RGBA.
    /// Siblings and offscreen textures created by this renderer use the same output format.
    pub fn for_surface(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Option<Self> {
        matches!(format, FORMAT | wgpu::TextureFormat::Bgra8Unorm)
            .then(|| Self::with_format(device, queue, format))
    }

    fn with_format(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        Self::viewport(
            device,
            queue,
            Pipelines::new(device, format),
            upload_atlas(device, queue, None, None),
        )
    }

    /// Share this pipeline and current skin with a new, independently configured viewport.
    /// Later calls to [`Self::set_skin`] affect only the receiving viewport.
    #[must_use]
    pub fn sibling(&self) -> Self {
        Self::viewport(
            &self.device,
            &self.queue,
            self.pipelines.clone(),
            (self.batch.art.clone(), self.atlas.clone()),
        )
    }

    /// Share only the pipeline and upload a separate skin, or use procedural art for None.
    #[must_use]
    pub fn sibling_with_skin(&self, skin: Option<&Skin>) -> Self {
        Self::viewport(
            &self.device,
            &self.queue,
            self.pipelines.clone(),
            upload_atlas(&self.device, &self.queue, skin, None),
        )
    }

    /// Share the pipeline while packing only the active ruleset's artwork.
    #[must_use]
    pub fn sibling_for_mode(&self, skin: Option<&Skin>, mode: u8) -> Self {
        Self::viewport(
            &self.device,
            &self.queue,
            self.pipelines.clone(),
            upload_atlas(&self.device, &self.queue, skin, Some(mode)),
        )
    }

    /// Logical RGBA bytes excluding driver padding. Count shared atlases once per allocation.
    #[must_use]
    pub fn atlas_bytes(&self) -> u64 {
        let size = self.atlas.view.texture().size();
        u64::from(size.width) * u64::from(size.height) * 4
    }

    fn viewport(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: Pipelines,
        (art, atlas): (Art, Atlas),
    ) -> Self {
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Replay instances"),
            size: (STRIDE * MAX_INSTANCES) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let segments = segment_store(device);
        let binding = atlas.bind(device, &pipelines.render, &segments);
        let cache = pipelines
            .compute
            .as_ref()
            .map(|compute| tile_cache::Cache::new(device, &pipelines.render, compute, &segments));
        Self {
            atlas,
            binding,
            glow: None,
            device: device.clone(),
            queue: queue.clone(),
            pipelines,
            cache,
            segments,
            instances,
            batch: Batch {
                art,
                instances: Vec::with_capacity(MAX_INSTANCES),
                ..Default::default()
            },
            transparent: false,
            target: None,
        }
    }

    /// Select this view's precomputed native replay feedback.
    pub fn select_recording(&mut self, slot: usize) {
        self.batch.options.recording = slot.min(3);
    }

    /// Set cursor scale (0.4 to 2), trails and mania speed (1 to 40, zero follows replay).
    pub fn set_options(&mut self, cursor_size: f32, trails: bool, mania_speed: i32) {
        self.batch.options = RenderOptions::new(cursor_size, trails, mania_speed);
    }

    /// Set after options to suppress only successful taiko note flights.
    pub fn set_flying_notes(&mut self, enabled: bool) {
        self.batch.options.flying_notes = enabled;
    }

    /// Apply the same standard playfield origin as the raster renderer.
    pub fn set_stable_field(&mut self, stable: bool) {
        self.batch.options.stable_field = stable;
    }

    /// Leave unpainted pixels transparent for a shared background.
    pub fn set_transparent(&mut self, enabled: bool) {
        self.transparent = enabled;
    }

    /// Upload once when the selected skin changes, before encoding a frame.
    /// Passing the default skin restores the original procedural renderer.
    pub fn set_skin(&mut self, skin: &super::skin::Skin) {
        self.install_skin(skin, None);
    }

    /// Upload a skin for a known chart mode. Call again when switching modes.
    pub fn set_skin_for_mode(&mut self, skin: &Skin, mode: u8) {
        self.install_skin(skin, Some(mode));
    }

    /// Bind the viewer's presentation choices after uploading a standard skin.
    /// Returns true only if the complete requested ball animation fits the atlas.
    pub fn viewer_style(&mut self, frames: Option<usize>, flat: bool, trail_rotate: bool) -> bool {
        self.batch.viewer_style(frames, flat, trail_rotate)
    }

    /// Whether every combo digit is available for in-order GPU drawing.
    pub fn has_combo_font(&self) -> bool {
        self.batch.has_combo_font()
    }

    fn install_skin(&mut self, skin: &Skin, mode: Option<u8>) {
        self.glow = None;
        self.batch.tracks.reset();
        (self.batch.art, self.atlas) = upload_atlas(&self.device, &self.queue, Some(skin), mode);
        self.binding = self
            .atlas
            .bind(&self.device, &self.pipelines.render, &self.segments);
    }

    /// Render one absolute chart time. Returns None for invalid input or a frame
    /// exceeding the device or instance budget. The next draw reuses this texture.
    pub fn draw(
        &mut self,
        renderer: &ReplayRenderer,
        time_ms: f64,
        frames: &[Frame],
        width: u32,
        height: u32,
    ) -> Option<wgpu::Texture> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let image = self.encode(&mut encoder, renderer, time_ms, frames, width, height)?;
        self.queue.submit([encoder.finish()]);
        Some(image)
    }

    /// Append one view to a shared frame. Use a distinct renderer for each
    /// view because queue writes precede all passes in the submission. Submit
    /// on the host's queue before presenting the images or reusing a renderer.
    pub fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        renderer: &ReplayRenderer,
        time_ms: f64,
        frames: &[Frame],
        width: u32,
        height: u32,
    ) -> Option<wgpu::Texture> {
        self.prepare(renderer, time_ms, frames, width, height)?;
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        if self
            .target
            .as_ref()
            .is_none_or(|t| t.texture.size() != size)
        {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Replay playfield"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.pipelines.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | if cfg!(test) {
                        wgpu::TextureUsages::COPY_SRC
                    } else {
                        wgpu::TextureUsages::empty()
                    },
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.target = Some(Target { texture, view });
        }
        let target = self.target.as_ref()?;
        let view = target.view.clone();
        let image = target.texture.clone();
        // A caller can abandon this encoder if a later view fails. Fill new
        // slots on our queue before advertising a hit in a subsequent frame.
        // Warm frames need neither a second encoder nor a second submission.
        if let (Some(cache), Some(compute)) = (&mut self.cache, &self.pipelines.compute)
            && !self.batch.tracks.segments.is_empty()
        {
            upload_tracks(&self.queue, &self.segments, &mut self.batch.tracks);
            cache.prepare_owned(
                compute,
                &self.device,
                &self.queue,
                &mut self.batch.instances,
            );
        }
        self.record(encoder, &view);
        Some(image)
    }

    /// Render directly into a single-sample, single-layer texture on this device.
    /// Submit immediately so cache updates and the frame that uses them stay together.
    /// Invalid targets and over-budget frames return None without scheduling uploads.
    pub fn draw_into(
        &mut self,
        renderer: &ReplayRenderer,
        time_ms: f64,
        frames: &[Frame],
        target: &wgpu::Texture,
    ) -> Option<()> {
        if target.format() != self.pipelines.format
            || target.dimension() != wgpu::TextureDimension::D2
            || target.depth_or_array_layers() != 1
            || target.sample_count() != 1
            || target.mip_level_count() != 1
            || !target
                .usage()
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            return None;
        }
        self.prepare(renderer, time_ms, frames, target.width(), target.height())?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let (Some(cache), Some(compute)) = (&mut self.cache, &self.pipelines.compute)
            && !self.batch.tracks.segments.is_empty()
        {
            cache.prepare(
                compute,
                &self.queue,
                &mut encoder,
                &mut self.batch.instances,
            );
        }
        self.record(&mut encoder, &target.create_view(&Default::default()));
        self.queue.submit([encoder.finish()]);
        Some(())
    }

    fn prepare(
        &mut self,
        renderer: &ReplayRenderer,
        time_ms: f64,
        frames: &[Frame],
        width: u32,
        height: u32,
    ) -> Option<()> {
        let limit = self.device.limits().max_texture_dimension_2d.min(8192);
        if !time_ms.is_finite()
            || !(1..=limit).contains(&width)
            || !(1..=limit).contains(&height)
            || width * height > 16_777_216
        {
            return None;
        }
        self.batch
            .prepare(renderer, time_ms, frames, width, height)?;
        // Geometry is append-only between resets. Invalidate before either
        // presentation path can upload a replacement under the same indices.
        if self.batch.tracks.uploaded == 0
            && !self.batch.tracks.segments.is_empty()
            && let Some(cache) = &mut self.cache
        {
            cache.invalidate();
        }
        Some(())
    }

    fn record(&mut self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        upload_tracks(&self.queue, &self.segments, &mut self.batch.tracks);
        #[cfg(not(target_arch = "wasm32"))]
        if self.batch.glow.is_some() && self.glow.is_none() {
            // Lighting emits premultiplied colour and peak-based coverage.
            // No slider cache bindings are needed for this run of sprites.
            let shader = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Replay lighting"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("gpu.wgsl").into()),
                });
            let add = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            let pipeline = Pipelines::pipeline(
                &self.device,
                self.pipelines.format,
                &shader,
                wgpu::BlendState {
                    color: add,
                    alpha: add,
                },
                "lighting",
            );
            // This entry point samples only the sprite atlas. Its inferred
            // layout excludes the standard slider segment storage.
            let binding = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Replay lighting"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &self.atlas.sprite_bindings(),
            });
            self.glow = Some((pipeline, binding));
        }
        let instances = &self.batch.instances;
        if !instances.is_empty() {
            self.queue
                .write_buffer(&self.instances, 0, instances.as_flattened().as_flattened());
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Replay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if self.transparent {
                            wgpu::Color::TRANSPARENT
                        } else {
                            wgpu::Color {
                                r: 13. / 255.,
                                g: 15. / 255.,
                                b: 23. / 255.,
                                a: 1.,
                            }
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if !instances.is_empty() {
                pass.set_pipeline(&self.pipelines.render);
                pass.set_bind_group(0, &self.binding, &[]);
                if let Some(cache) = &self.cache {
                    pass.set_bind_group(1, &cache.read, &[]);
                }
                pass.set_vertex_buffer(0, self.instances.slice(..));
                let end = instances.len() as u32;
                if let (Some(range), Some((pipeline, binding))) = (&self.batch.glow, &self.glow) {
                    pass.draw(0..4, 0..range.start);
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, binding, &[]);
                    pass.draw(0..4, range.clone());
                    if range.end < end {
                        pass.set_pipeline(&self.pipelines.render);
                        pass.set_bind_group(0, &self.binding, &[]);
                        if let Some(cache) = &self.cache {
                            pass.set_bind_group(1, &cache.read, &[]);
                        }
                        pass.draw(0..4, range.end..end);
                    }
                } else {
                    pass.draw(0..4, 0..end);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(size: u32, color: [u8; 4]) -> Sprite {
        Sprite {
            width: size,
            height: size,
            density: 1,
            rgba: color.repeat((size * size) as usize),
        }
    }

    #[test]
    fn atlas_rejections_leave_space_for_later_sprites() {
        let mut shelf = Shelf::default();
        let large = solid(3, [255; 4]);
        let small = solid(1, [255; 4]);
        assert!(shelf.place(&large, 2).is_none());
        let mut malformed = solid(2, [255; 4]);
        malformed.rgba.pop();
        assert!(shelf.place(&malformed, 4).is_none());
        malformed.width = u32::MAX;
        assert!(shelf.place(&malformed, 4).is_none());
        assert_eq!(shelf.place(&large, 4).expect("first").origin, [0, 0]);
        assert!(shelf.place(&large, 4).is_none());
        assert_eq!(shelf.place(&small, 4).expect("beside").origin, [3, 0]);
        assert_eq!(shelf.place(&small, 4).expect("below").origin, [0, 3]);
        assert_eq!((shelf.width, shelf.height), (4, 4));
    }

    #[test]
    fn hit_circle_digits_center_with_signed_logical_overlap() {
        let mut batch = Batch::default();
        batch.art.digits[1] = Some(Region {
            origin: [0, 0],
            size: [80, 96],
            density: 2.,
        });
        batch.art.digits[2] = Some(Region {
            origin: [80, 0],
            size: [50, 48],
            density: 1.,
        });
        for (overlap, expected) in [
            (25., [75., 115.]),
            (0., [50., 140.]),
            (3., [53., 137.]),
            (-2., [48., 142.]),
        ] {
            batch.art.digit_overlap = overlap;
            batch.instances.clear();
            batch.number(12, (100., 30.), 2.).expect("digits");
            let centers: Vec<_> = batch
                .instances
                .iter()
                .map(|i| f32::from_le_bytes(i[0]))
                .collect();
            assert_eq!(centers, expected);
        }
        batch.instances.clear();
        batch.number(32, (100., 30.), 2.).expect("missing glyph");
        assert!(batch.instances.is_empty());
    }

    #[test]
    fn viewer_crops_oversized_sprites_at_their_declared_density() {
        let region = Region {
            origin: [12, 17],
            size: [960, 128],
            density: 2.,
        }
        .cropped(320);
        assert_eq!(region.origin, [172, 17]);
        assert_eq!(region.size, [640, 128]);
    }

    #[test]
    fn projected_standard_geometry_and_reversing_ball_are_seek_stable() {
        let mut demo = ReplayRenderer::demo().expect("demo");
        assert!(demo.set_viewer_standard(f32::NAN, 450.).is_err());
        assert!(demo.set_viewer_standard(20., f64::INFINITY).is_err());
        demo.set_viewer_standard(20., 450.).expect("field");
        let (field, visible, preempt, _) = demo.scene(940., &[], 1280, 960);
        assert_eq!((field.radius, preempt, visible.end), (40., 450., 1));
        let mut slider = demo.map.objects.remove(2);
        slider.time = 0.;
        slider.end = 1000.;
        slider.spans = 2;
        let mut batch = Batch::default();
        batch.art.ball_flip = true;
        batch.art.ball_frames = (0..3)
            .map(|i| Region {
                origin: [128 * i, 0],
                size: [128; 2],
                density: 1.,
            })
            .collect();
        let mut sample = |time| {
            batch
                .animated_ball(0, &slider, time, &field, [255; 3], None)
                .expect("ball");
            batch.instances.pop().expect("sprite")
        };
        let a = sample(120.);
        let b = sample(880.);
        assert_eq!(a[0], b[0]);
        assert_eq!(a[1], b[1]);
        assert!(f32::from_le_bytes(a[2]) > 0. && f32::from_le_bytes(b[2]) < 0.);
        assert_ne!(a[9], sample(145.)[9]);
        assert_eq!(a, sample(120.));
    }

    #[test]
    fn replay_head_bursts_on_early_hit_and_miss_fades_from_judgement() {
        use crate::{Judgement, ViewerTiming};
        let mut demo = ReplayRenderer::demo().expect("demo");
        // Isolate the two circles from a later slider crossing the same x coordinate.
        demo.map.objects.truncate(2);
        let mut demo = ReplayRenderer::new(demo.map).expect("two circles");
        let mut timings = vec![ViewerTiming::default(); demo.objects().len()];
        timings[0].head = Some(Judgement {
            time: 900.,
            hit: true,
        });
        timings[1].head = Some(Judgement {
            time: 1450.,
            hit: false,
        });
        demo.set_viewer_timings(timings.clone())
            .expect("valid timings");
        timings[0].head.as_mut().expect("early hit").time = f64::NAN;
        assert!(demo.set_viewer_timings(timings).is_err());
        assert!(demo.set_viewer_timings(vec![]).is_err());
        let mut batch = Batch::default();
        let img = Region {
            origin: [0, 0],
            size: [128; 2],
            density: 1.,
        };
        batch.art.head = Some(img);
        batch.art.approach = Some(Region {
            origin: [128, 0],
            ..img
        });
        batch.art.imported = true;
        let mut layers = |time, x| {
            batch
                .prepare(&demo, time, &[(3000., 0., 0., 0)], 640, 480)
                .expect("batch");
            batch
                .instances
                .iter()
                .filter(|i| f32::from_le_bytes(i[0]) == x)
                .map(|i| (f32::from_le_bytes(i[2]), i[8][3]))
                .collect::<Vec<_>>()
        };
        let before = layers(899., 179.);
        assert_eq!(before.len(), 2);
        let burst = layers(960., 179.);
        assert_eq!(burst.len(), 1);
        assert!(burst[0].0 > before[0].0);
        assert_eq!(burst[0].1, 191);
        assert!(layers(1140., 179.).is_empty());
        assert_eq!(layers(1450., 256.)[0].1, 255);
        assert_eq!(layers(1480., 256.)[0].1, 153);
        assert!(layers(1525., 256.).is_empty());
        assert_eq!(layers(899., 179.), before);
    }

    #[test]
    fn hidden_toggle_removes_late_heads_and_all_but_first_approach() {
        let mut demo = ReplayRenderer::demo().expect("demo");
        let mut batch = Batch::default();
        let img = Region {
            origin: [0; 2],
            size: [128; 2],
            density: 1.,
        };
        batch.art.head = Some(img);
        batch.art.approach = Some(Region {
            origin: [128, 0],
            ..img
        });
        let frames = [(3000., 0., 0., 0)];
        batch
            .prepare(&demo, 800., &frames, 640, 480)
            .expect("normal");
        let normal = batch.instances.clone();
        demo.set_viewer_hidden(true);
        batch
            .prepare(&demo, 800., &frames, 640, 480)
            .expect("hidden");
        let first: Vec<_> = batch
            .instances
            .iter()
            .filter(|i| f32::from_le_bytes(i[0]) == 179.)
            .collect();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0][9][0], 128);
        assert_eq!(batch.instances.iter().filter(|i| i[9][0] == 128).count(), 1);
        demo.set_viewer_hidden(false);
        batch
            .prepare(&demo, 800., &frames, 640, 480)
            .expect("restored");
        assert_eq!(batch.instances, normal);
    }

    #[test]
    fn approach_layer_fades_independently_above_both_heads() {
        let demo = ReplayRenderer::demo().expect("demo");
        let mut batch = Batch::default();
        let image = Region {
            origin: [0, 0],
            size: [128; 2],
            density: 1.,
        };
        batch.art.head = Some(image);
        batch.art.imported = true;
        batch.art.approach = Some(Region {
            origin: [128, 0],
            ..image
        });
        // Before the first recorded input there is no cursor. The two notes
        // have been visible for 600 and 200 ms respectively.
        let frames = [(1000., 0., 0., 0)];
        batch
            .prepare(&demo, 550., &frames, 640, 480)
            .expect("batch");
        let order: Vec<_> = batch
            .instances
            .iter()
            .map(|instance| {
                (
                    f32::from_le_bytes(instance[0]),
                    instance[9][0],
                    instance[8][3],
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                (256., 0, 128),
                (179., 0, 255),
                (256., 128, 57),
                (179., 128, 172)
            ]
        );
        batch.prepare(&demo, 350., &frames, 640, 480).expect("seek");
        assert_eq!(batch.instances.len(), 2);
    }

    #[test]
    fn track_templates_survive_seeks_but_do_not_cross_charts_or_transforms() {
        let mut batch = Batch::default();
        batch.art.head = Some(Region {
            origin: [0; 2],
            size: [128; 2],
            density: 1.,
        });
        let chart = ReplayRenderer::demo().expect("chart");
        batch.prepare(&chart, 2050., &[], 640, 480).expect("first");
        let first = batch.instances.clone();
        let segments = batch.tracks.segments.clone();
        assert!(!segments.is_empty());
        batch.tracks.uploaded = segments.len();
        batch.prepare(&chart, 0., &[], 640, 480).expect("seek");
        batch.prepare(&chart, 2050., &[], 640, 480).expect("return");
        assert_eq!(first, batch.instances);
        assert_eq!(segments, batch.tracks.segments);
        assert_eq!(batch.tracks.uploaded, segments.len());
        batch.options.stable_field = true;
        batch.prepare(&chart, 2050., &[], 640, 480).expect("stable");
        assert_ne!(segments, batch.tracks.segments);
        assert_eq!(batch.tracks.uploaded, 0);
        batch.tracks.uploaded = batch.tracks.segments.len();
        let other = ReplayRenderer::demo().expect("second chart");
        batch
            .prepare(&other, 2050., &[], 640, 480)
            .expect("replace");
        assert_eq!(batch.tracks.uploaded, 0);
        batch.prepare(&other, 2050., &[], 320, 240).expect("resize");
        let mut fresh = Batch {
            art: batch.art.clone(),
            options: batch.options,
            ..Default::default()
        };
        fresh.prepare(&other, 2050., &[], 320, 240).expect("cold");
        assert_eq!(fresh.instances, batch.instances);
        assert_eq!(fresh.tracks.segments, batch.tracks.segments);
    }

    #[test]
    fn reject_devices_that_cannot_bind_the_complete_streams() {
        let mut limits = wgpu::Limits::default();
        assert!(GpuRenderer::supports(&limits));
        limits.max_buffer_size = (MAX_INSTANCES * STRIDE) as u64 - 1;
        assert!(!GpuRenderer::supports(&limits));
        limits.max_buffer_size += 1;
        #[cfg(not(target_arch = "wasm32"))]
        {
            limits.max_storage_buffer_binding_size =
                (MAX_INSTANCES * size_of::<Segment>()) as u64 - 1;
            assert!(!GpuRenderer::supports(&limits));
            limits.max_storage_buffer_binding_size += 1;
            assert!(GpuRenderer::supports(&limits));
            limits.max_storage_buffers_per_shader_stage = 0;
            assert!(!GpuRenderer::supports(&limits));
        }
        #[cfg(target_arch = "wasm32")]
        {
            limits.max_sampled_textures_per_shader_stage = 1;
            assert!(!GpuRenderer::supports(&limits));
            limits.max_sampled_textures_per_shader_stage = 2;
            limits.max_texture_dimension_2d = 255;
            assert!(!GpuRenderer::supports(&limits));
            limits.max_texture_dimension_2d = 256;
            assert!(GpuRenderer::supports(&limits));
        }
    }

    #[test]
    fn stacked_straight_tracks_upload_one_segment_per_body() {
        let mut batch = Batch::default();
        batch.art.head = Some(Region {
            origin: [0, 0],
            size: [128; 2],
            density: 1.,
        });
        let field = Field {
            dx: 0.,
            dy: 0.,
            scale: 1.,
            radius: 44.,
        };
        let path: Vec<_> = (0..=200).map(|x| (100. + f64::from(x), 128.)).collect();
        // The old per-tile duplication exhausted the entire frame budget.
        for _ in 0..32 {
            batch
                .track(&field, &path, [50; 3], [960, 540])
                .expect("stacked track");
        }
        assert_eq!(batch.tracks.segments.len(), 32);
        for quad in &batch.instances {
            let first = f32::from_le_bytes(quad[5]) as usize;
            let count = u16::from_le_bytes([quad[10][2], quad[10][3]]) as usize;
            assert_eq!(count, 1);
            assert!(first < 32);
        }
    }

    #[test]
    fn slider_body_merging_preserves_backtracks_turns_and_motion() {
        let path = [
            (0., 0.),
            (0., 0.),
            (35., 0.),
            (5., 0.),
            (5., 10.),
            (5., 10.),
            (5., 20.),
            (5.001, 30.),
        ];
        for scale in [0.75, 1., 1.5] {
            let field = Field {
                dx: 7.,
                dy: 9.,
                scale,
                radius: 4.,
            };
            let actual: Vec<_> = body_segments(&field, &path).collect();
            let p = |i| field.screen(path[i]);
            assert_eq!(actual, [(p(0), p(2)), (p(3), p(6)), (p(6), p(7))]);
            let chart = ReplayRenderer::demo().expect("demo");
            let mut slider = chart.objects()[0].clone();
            slider.path = path[..7].to_vec();
            slider.time = 0.;
            slider.end = 85.;
            slider.spans = 1;
            // The ball travels 35 right, 30 back, then 10 down at 75 ms.
            assert_eq!(position(&slider, 75.), (5., 10.));
        }
    }

    #[test]
    fn crossing_segments_share_one_tile_per_slider_and_respect_work_limit() {
        let mut batch = Batch::default();
        batch.art.head = Some(Region {
            origin: [0, 0],
            size: [128; 2],
            density: 1.,
        });
        let field = Field {
            dx: 0.,
            dy: 0.,
            scale: 1.,
            radius: 4.,
        };
        let path = [(6., 6.), (26., 26.), (26., 6.), (6., 26.)];
        for _ in 0..2 {
            batch
                .track(&field, &path, [50; 3], [64; 2])
                .expect("crossing");
        }
        assert_eq!(batch.instances.len(), 2);
        assert_eq!(batch.instances[0][10], [0, 0, 3, 0]);
        assert_eq!(f32::from_le_bytes(batch.instances[1][5]), 3.);
        assert_eq!(batch.tracks.segments.len(), 6);
        batch
            .track(&field, &[(10., 10.); 258], [50; 3], [64; 2])
            .expect("one point");
        let dense: Vec<_> = [(6., 6.), (16., 24.), (24., 6.)]
            .into_iter()
            .cycle()
            .take(258)
            .collect();
        assert!(batch.track(&field, &dense, [50; 3], [64; 2]).is_none());
    }

    #[test]
    fn follow_circle_tracks_held_input_and_auto_at_slider_ball() {
        let demo = ReplayRenderer::demo().expect("demo");
        let mut batch = Batch::default();
        // At 2050 ms the demo ball is at chart (326,192), radius 36.5.
        let cases: &[(&[Frame], bool)] = &[
            (&[], true),
            (&[(2000., 226., 192., 8), (2100., 426., 192., 0)], true),
            (&[(2050., 413., 192., 1)], true),
            (&[(2050., 414., 192., 1)], false),
            (&[(2050., 326., 192., 16)], false),
            (&[(2050., 326., 192., 2), (2050., 326., 192., 0)], false),
        ];
        for &(frames, visible) in cases {
            batch
                .prepare(&demo, 2050., frames, 640, 480)
                .expect("frame");
            let fill = batch
                .instances
                .iter()
                .position(|i| i[8] == [208, 249, 255, 33]);
            assert_eq!(fill.is_some(), visible);
            if let Some(index) = fill {
                let layers = &batch.instances[index..];
                assert_eq!(layers[1][8], [228, 250, 255, 186]);
                assert_eq!(layers[2][8][3], 255);
                for layer in &layers[..3] {
                    assert_eq!(f32::from_le_bytes(layer[0]), 390.);
                    assert_eq!(f32::from_le_bytes(layer[1]), 240.);
                }
            }
        }
        batch.art.follow = Some(Region {
            origin: [8, 12],
            size: [640, 640],
            density: 2.,
        });
        batch
            .prepare(&demo, 2550., &[], 640, 480)
            .expect("reverse span");
        let sprite = batch
            .instances
            .iter()
            .find(|i| i[9] == [8, 0, 12, 0])
            .expect("follow sprite");
        assert_eq!(f32::from_le_bytes(sprite[0]), 390.);
        assert!((f32::from_le_bytes(sprite[2]) - 91.24).abs() < 0.1);
        assert_eq!(sprite[8], [255; 4]);
    }

    #[test]
    fn skinned_trail_fades_and_scales_with_cursor() {
        let image = Region {
            origin: [0, 0],
            size: [32, 32],
            density: 2.,
        };
        let mut batch = Batch {
            art: Art {
                cursor: Some(image),
                trail: Some(image),
                ..Art::default()
            },
            options: RenderOptions::new(2., true, 0),
            ..Default::default()
        };
        let demo = ReplayRenderer::demo().expect("demo");
        let frames = [(0., 10., 10., 0), (200., 210., 10., 0)];
        batch
            .prepare(&demo, 190., &frames, 640, 480)
            .expect("trail");
        let cursor = batch.instances.pop().expect("cursor");
        assert_eq!(f32::from_le_bytes(cursor[2]), 10.);
        let newest = batch.instances.pop().expect("latest trail stamp");
        let older = batch.instances.pop().expect("previous trail stamp");
        assert!(older[8][3] < newest[8][3] && newest[8][3] < cursor[8][3]);
        assert_eq!(newest[2], cursor[2]);
    }

    #[test]
    fn options_change_paused_pixels_and_gpu_instances() {
        let mut demo = ReplayRenderer::demo().expect("demo");
        let frames = [(0., 10., 10., 0), (180., 190., 10., 0)];
        let mut batch = Batch::default();
        let mut render = |size, trails| {
            demo.set_options(size, trails, 0);
            let mut rgba = vec![0; 640 * 480 * 4];
            assert!(demo.render_into(
                180.,
                &frames,
                super::super::Strategy::Direct,
                640,
                480,
                &mut rgba
            ));
            batch.options = demo.options;
            batch
                .prepare(&demo, 180., &frames, 640, 480)
                .expect("batch");
            let pixel = |x: usize| rgba[(58 * 640 + x) * 4];
            (
                pixel(150),
                pixel(269),
                batch.instances.len(),
                f32::from_le_bytes(batch.instances.last().expect("cursor")[4]),
            )
        };
        let plain = render(1., false);
        let trail = render(1., true);
        assert!(trail.0 > plain.0);
        assert_eq!(trail.2, plain.2 + 18);
        let large = render(2., false);
        assert_eq!(large.1, 255);
        assert_ne!(plain.1, large.1);
        assert_eq!(large.3, 10.);
        assert_eq!(render(1., false), plain);
    }

    #[test]
    #[ignore = "requires a native WGPU adapter"]
    fn repeating_ball_frames_share_regions_without_shortening_the_animation()
    -> Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let instance = wgpu::Instance::default();
        let adapter = runtime.block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = runtime.block_on(adapter.request_device(&Default::default()))?;
        let mut gpu = GpuRenderer::new(&device, &queue);
        let mut skin = Skin::default();
        for (i, value) in [100, 200, 100].into_iter().enumerate() {
            skin.images
                .insert(format!("sliderb{i}"), solid(64, [value; 4]));
        }
        gpu.set_skin_for_mode(&skin, 0);
        assert!(!gpu.viewer_style(Some(4), false, true));
        assert!(gpu.viewer_style(Some(3), false, true));
        let frames = &gpu.batch.art.ball_frames;
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].origin, frames[2].origin);
        assert_ne!(frames[0].origin, frames[1].origin);
        assert!(!gpu.has_combo_font());
        Ok(())
    }

    #[test]
    #[ignore = "requires a native WGPU adapter"]
    fn siblings_share_only_immutable_resources() -> Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let instance = wgpu::Instance::default();
        let adapter = runtime.block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = runtime.block_on(adapter.request_device(&Default::default()))?;
        let mut first = GpuRenderer::new(&device, &queue);
        let mut skin = Skin::default();
        skin.images.insert("cursor".into(), solid(32, [255; 4]));
        first.set_skin(&skin);
        first.set_transparent(true);
        let mut second = first.sibling();
        let separate = first.sibling_with_skin(Some(&skin));
        assert_eq!(first.atlas.view, second.atlas.view);
        assert_ne!(first.atlas.view.texture(), separate.atlas.view.texture());
        for sibling in [&second, &separate] {
            assert_eq!(first.pipelines.render, sibling.pipelines.render);
            assert_ne!(first.instances, sibling.instances);
            assert_ne!(first.segments, sibling.segments);
            assert_ne!(first.binding, sibling.binding);
            assert!(!sibling.transparent);
            assert_eq!(sibling.atlas_bytes(), 32 * 32 * 4);
        }

        let demo = ReplayRenderer::demo()?;
        let mut encoder = device.create_command_encoder(&Default::default());
        let large = first
            .encode(&mut encoder, &demo, 2050., &[], 640, 480)
            .ok_or("large")?;
        let small = second
            .encode(&mut encoder, &demo, 2050., &[], 320, 240)
            .ok_or("small")?;
        queue.submit([encoder.finish()]);
        assert_ne!(large, small);
        assert_eq!((large.width(), large.height()), (640, 480));
        assert_eq!((small.width(), small.height()), (320, 240));
        first.set_skin(&Skin::default());
        assert_eq!(first.atlas_bytes(), 4);
        assert_eq!(second.atlas_bytes(), 32 * 32 * 4);
        assert!(second.batch.art.cursor.is_some());
        Ok(())
    }

    #[test]
    #[ignore = "requires a native WGPU adapter"]
    fn gpu_replay_pixels() -> Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let instance = wgpu::Instance::default();
        let adapter = runtime.block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = runtime.block_on(adapter.request_device(&Default::default()))?;
        // Exercise the dedicated lighting pipeline, whose bind group
        // intentionally has no slider buffer.
        let mut mania = ReplayRenderer::new(osu_replay::beatmap(
            b"osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,2,1,50,1,0\n[HitObjects]\n64,192,1000,1,0\n64,192,1500,128,0,1800:0:0:0:0:\n"
        )?).ok_or("test chart")?;
        let keys = [
            (0., 0., 0., 0),
            (1025., 1., 0., 0),
            (1070., 0., 0., 0),
            (2000., 0., 0., 0),
        ];
        mania.set_recorded_input(0, &keys, false, None);
        let mut lights = Skin::default();
        for name in [
            "mania-key1",
            "lightingn",
            "lightingl",
            "mania-hit300",
            "mania-hit300g",
        ] {
            lights
                .images
                .insert(name.to_owned(), solid(48, [0, 80, 180, 255]));
        }
        let mut stage = GpuRenderer::new(&device, &queue);
        stage.set_skin(&lights);
        stage.set_transparent(true);
        stage
            .draw(&mania, 1050., &keys, 800, 480)
            .ok_or("mania hit")?;
        assert!(stage.glow.is_some());

        let mut gpu = GpuRenderer::new(&device, &queue);
        let mut demo = ReplayRenderer::demo()?;
        // At 2050 ms use 1450 ms preempt so the next head has faded in fully.
        demo.map.ar = 5. - 250. / 120.;
        // Sample right at a segment join to catch accumulated opacity.
        demo.map.objects[2].path = vec![(256., 192.), (271., 192.), (396., 192.)];
        assert!(gpu.draw(&demo, 0., &[], 0, 480).is_none());
        let first = gpu.draw(&demo, 5400., &[], 320, 240).ok_or("first frame")?;
        let frames = [(2000., 10., 10., 0), (2100., 30., 50., 0)];
        let image = gpu
            .draw(&demo, 2050., &frames, 640, 480)
            .ok_or("recorded frame")?;
        let texture = image;
        assert_ne!(first, texture);
        let auto = gpu.draw(&demo, 2050., &[], 640, 480).ok_or("auto frame")?;
        assert_eq!(auto, texture);
        let mut second = GpuRenderer::new(&device, &queue);
        let mut skin = Skin {
            palette: Palette::Ini,
            colors: vec![[80, 120, 160]],
            slider_track: Some([23, 45, 67]),
            slider_ball: Some([45, 67, 89]),
            ..Default::default()
        };
        for (stem, size, color) in [
            ("cursor", 32, [20, 90, 170, 255]),
            ("hitcircle", 128, [255; 4]),
            ("hitcircleoverlay", 128, [240, 80, 40, 128]),
            ("sliderb0", 128, [255; 4]),
        ] {
            skin.images.insert(stem.into(), solid(size, color));
        }
        second.set_skin(&skin);
        gpu.set_skin(&skin);
        gpu.set_skin(&Skin::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        gpu.encode(&mut encoder, &demo, 2050., &frames, 640, 480)
            .ok_or("seek")?;
        let other = second
            .encode(&mut encoder, &demo, 2050., &frames, 640, 480)
            .ok_or("second view")?;
        assert_ne!(other, texture);

        // Compare presentation targets with the original sampleable texture,
        // including a rejected target before a valid BGRA frame.
        use wgpu::TextureFormat::{Bgra8Unorm, Rgba8UnormSrgb};
        assert!(GpuRenderer::for_surface(&device, &queue, Rgba8UnormSrgb).is_none());
        let mut direct = GpuRenderer::for_surface(&device, &queue, Bgra8Unorm).ok_or("BGRA")?;
        direct.set_skin(&skin);
        assert!(direct.draw_into(&demo, 2050., &frames, &other).is_none());
        let surface = |format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Test surface"),
                size: texture.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let bgra = surface(Bgra8Unorm);
        direct
            .draw_into(&demo, 2050., &frames, &bgra)
            .ok_or("direct")?;
        let mut alpha = second.sibling();
        alpha.set_transparent(true);
        let rgba = surface(FORMAT);
        alpha
            .draw_into(&demo, 2050., &frames, &rgba)
            .ok_or("overlay")?;
        assert!(alpha.target.is_none() && direct.target.is_none());

        // Read back only in this test, after the final submission.
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Replay test pixels"),
            size: 4 * 640 * 480 * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for (index, source) in [&texture, &other, &bgra, &rgba].into_iter().enumerate() {
            let offset = index as u64 * 640 * 480 * 4;
            encoder.copy_texture_to_buffer(
                source.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(640 * 4),
                        ..Default::default()
                    },
                },
                texture.size(),
            );
        }
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |status| {
            let _ = tx.send(status);
        });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.try_recv()??;
        let pixels = buffer.get_mapped_range(..)?;
        let pixel = |x: usize, y: usize| {
            let start = (640 * y + x) * 4;
            &pixels[start..start + 4]
        };
        assert_eq!(pixel(0, 0), [13, 15, 23, 255]);
        assert_eq!(pixel(0, 3 * 480), [0; 4]);
        assert_eq!(pixel(84, 3 * 480 + 78), [20, 90, 170, 255]);
        let bytes = 640 * 480 * 4;
        let (original, _) = pixels[bytes..2 * bytes].as_chunks::<4>();
        let (direct, _) = pixels[2 * bytes..3 * bytes].as_chunks::<4>();
        for (&[r, g, b, a], &bgra) in original.iter().zip(direct) {
            assert_eq!(bgra, [b, g, r, a]);
        }
        assert_eq!(pixel(84, 78), [255, 255, 240, 255]); // interpolated cursor
        assert_eq!(pixel(390, 240), [91, 181, 237, 255]); // slider ball
        assert_eq!(pixel(335, 240), [43, 50, 67, 255]); // track
        assert_eq!(pixel(196, 172), [231, 100, 159, 255]); // next head
        assert_eq!(pixel(84, 480 + 78), [20, 90, 170, 255]);
        assert_eq!(pixel(390, 480 + 240), [45, 67, 89, 255]);
        // Brightest band at 70% opacity over the clear color, once.
        let center = pixel(335, 480 + 240);
        for (&actual, expected) in center.iter().zip([67, 84, 104, 255]) {
            assert!(actual.abs_diff(expected) <= 1, "track {center:?}");
        }
        assert!(pixel(335, 480 + 260)[0] < center[0]);
        assert_eq!(pixel(335, 480 + 271), [255; 4]);
        let overlay = pixel(196, 480 + 172);
        for (&actual, expected) in overlay.iter().zip([160, 100, 100, 255]) {
            assert!(actual.abs_diff(expected) <= 1, "overlay {overlay:?}");
        }
        Ok(())
    }
}
