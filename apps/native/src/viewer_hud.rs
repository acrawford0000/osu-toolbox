//! Native full-resolution replay HUD for the standard five-view GPU stream.
//! One atlas per loaded session, one small upload for all five views. A
//! view that cannot be represented here keeps the regular Slint overlay.
use super::{Session, digits::Font, wgpu};
use crate::replay_native::skin::Sprite;
use std::fmt::Write as _;

const WIDTH: u32 = 4096;
const HEIGHT: u32 = 2048;
const ROW: u32 = 80;
const CELL: u32 = 64;
const FONT: f32 = 48.;
const ALPHABET: &str = "0123456789.×%≈— URKMLefight";
const MAX: usize = 2048;
const WHITE: u32 = 0xffffffff;
const LIGHT: u32 = 0xf2f8ffff;
const INK: u32 = 0x061022ff;

#[derive(Clone, Copy, Default)]
struct Region {
    rect: [f32; 4],
    density: f32,
}

#[derive(Clone, Default)]
struct Bar {
    base: Region,
    fill: Region,
    marker: Option<Region>,
    danger: Option<Region>,
    critical: Option<Region>,
    fixed: bool,
    score: Option<Font<Region>>,
    combo: Option<Font<Region>>,
}

struct Atlas<'a> {
    queue: &'a wgpu::Queue,
    texture: wgpu::Texture,
    y: u32,
    x: u32,
    bottom: u32,
}

impl Atlas<'_> {
    fn upload(&mut self, width: u32, height: u32, pixels: &[u8], density: f32) -> Option<Region> {
        if self.x.saturating_add(width) > WIDTH {
            self.y = self.bottom;
            self.x = 0;
        }
        if width > WIDTH
            || height > HEIGHT - self.y
            || width == 0
            || height == 0
            || pixels.len() != (width * height * 4) as usize
        {
            return None;
        }
        let at = self.y;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: self.x,
                    y: at,
                    z: 0,
                },
                ..self.texture.as_image_copy()
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                bytes_per_row: Some(width * 4),
                ..Default::default()
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let x = self.x;
        self.x += width + 2;
        self.bottom = self.bottom.max((at + height + 2).min(HEIGHT));
        Some(Region {
            rect: [x as f32, at as f32, width as f32, height as f32],
            density,
        })
    }

    fn sprite(&mut self, image: &Sprite) -> Option<Region> {
        // Convert the source once. Interpolating transparent black against
        // straight-alpha sprites darkens the edge of the health fill.
        let mut pixels = image.rgba.clone();
        for p in pixels.as_chunks_mut::<4>().0 {
            for n in 0..3 {
                p[n] = ((u16::from(p[n]) * u16::from(p[3]) + 127) / 255) as u8;
            }
        }
        self.upload(
            image.width,
            image.height,
            &pixels,
            f32::from(image.density.max(1)),
        )
    }

    fn lettering(&mut self) -> Option<()> {
        use resvg::usvg;
        // Shape the numeric glyphs once, including the dark outline.
        // All SVG inputs are constants from the native HUD, never filenames
        // or player-supplied markup.
        let mut svg = String::from(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="2048" height="240" font-family="Inter" font-size="48" font-weight="600" fill="#f2f8ff" text-anchor="middle">"##,
        );
        for (i, ch) in ALPHABET.chars().enumerate() {
            let x = i as u32 * CELL + CELL / 2;
            // The bundled Inter subset omits U+2248. Keep the estimated
            // score marker legible even without a system fallback font.
            if ch == '≈' {
                for y in [40, 120] {
                    write!(svg, r##"<path transform="translate({x},{y})" fill="none" stroke="#f2f8ff" stroke-width="4" stroke-linecap="round" d="M-14 -4 C-6 -14 6 4 14 -6 M-14 6 C-6 -4 6 14 14 4"/>"##).ok()?;
                }
                continue;
            }
            write!(svg,r##"<text x="{x}" y="57" stroke="#061022" stroke-width="5" paint-order="stroke">{ch}</text><text x="{x}" y="137" fill="#ffffff">{ch}</text>"##).ok()?;
        }
        svg.push_str(r##"<g transform="translate(0,160)" fill="#f2f8ff">
        <g transform="translate(0,8) scale(4)"><path d="M3 8Q5 5 12 6L9 2Q9 0 14 4L13 1Q14 0 16 5Q22 8 16 9L20 12L13 10L8 11L1 15L4 11Q0 11 1 8Z"/></g>
        <g transform="translate(80,8) scale(4)"><path d="M1 10Q2 2 8 2Q14 2 16 8Q20 5 20 9Q19 12 15 11L15 14L12 14L11 11H6L4 14H2L3 11Z"/></g>
        <path transform="translate(160,0) scale(5)" fill="none" stroke="#d5dfef" d="M1 8a7 7 0 1 0 14 0a7 7 0 1 0 -14 0M1 8h14M8 1C4 4 4 12 8 15C12 12 12 4 8 1"/>
        <path transform="translate(240,10) scale(8)" fill="none" stroke="#f2f8ff" stroke-width="1.7" d="M1 1L4.5 4.5L8 1"/>
        <text x="390" y="56" fill="#b4edff">— pp</text>
        </g></svg>"##);
        let mut opts = usvg::Options::default();
        opts.fontdb_mut()
            .load_font_data(include_bytes!("../../../packages/ui/native/inter.ttf").to_vec());
        let tree = usvg::Tree::from_str(&svg, &opts).ok()?;
        let mut pix = tiny_skia::Pixmap::new(2048, 240)?;
        resvg::render(&tree, tiny_skia::Transform::identity(), &mut pix.as_mut());
        if !pix.data()[..2048 * 80 * 4].iter().any(|&p| p != 0) {
            return None;
        }
        self.upload(2048, 240, pix.data(), 1.)?;
        Some(())
    }

    fn bar(&mut self, skin: &crate::replay_native::skin::Skin) -> Option<Bar> {
        let images = &skin.images;
        let fixed = images.contains_key("scorebar-marker");
        let base = self.sprite(images.get("scorebar-bg")?)?;
        let fill = self.sprite(
            images
                .get("scorebar-colour-0")
                .or_else(|| images.get("scorebar-colour"))?,
        )?;
        let mut optional = |name: &str| match images.get(name) {
            None => Some(None),
            Some(s) => self.sprite(s).map(Some),
        };
        Some(Bar {
            base,
            fill,
            fixed,
            marker: optional(if fixed {
                "scorebar-marker"
            } else {
                "scorebar-ki"
            })?,
            danger: optional("scorebar-kidanger")?,
            critical: optional("scorebar-kidanger2")?,
            score: Font::load(skin, false, |s| self.sprite(s)),
            combo: Font::load(skin, true, |s| self.sprite(s)),
        })
    }
}

type Quad = [[u8; 4]; 16];
// An Overlay owns a single session's atlas. Keep one immutable layout per
// viewport between discrete changes, never a frame history. Main and A use
// different sizes and alignments even though their recording is the same.
#[derive(Clone, Copy, PartialEq)]
struct LayoutKey {
    size: [u32; 2],
    state: (usize, usize, bool),
    has_input: bool,
    linked: bool,
}

#[derive(Default)]
struct Layout {
    owner: std::sync::Weak<crate::replay_native::Analysis>,
    key: Option<LayoutKey>,
    quads: Vec<Quad>,
    progress: usize,
    marks: Option<usize>,
}

struct Draw<'a> {
    quads: &'a mut Vec<Quad>,
    w: f32,
    h: f32,
}

fn rgba(color: u32, alpha: f32) -> [f32; 4] {
    let [r, g, b, a] = color.to_be_bytes();
    let a = f32::from(a) / 255. * alpha;
    [
        f32::from(r) * a / 255.,
        f32::from(g) * a / 255.,
        f32::from(b) * a / 255.,
        a,
    ]
}

impl Draw<'_> {
    fn quad(
        &mut self,
        rect: [f32; 4],
        source: [f32; 4],
        color: [f32; 4],
        radius: f32,
        progress: f32,
    ) {
        let [x, y, w, h] = rect;
        let [r, g, b, a] = color;
        let [u, v, s, t] = source;
        self.quads.push(
            [
                x / self.w,
                y / self.h,
                w / self.w,
                h / self.h,
                u,
                v,
                s,
                t,
                r,
                g,
                b,
                a,
                w,
                h,
                radius,
                progress,
            ]
            .map(f32::to_ne_bytes),
        );
    }

    fn rect(&mut self, rect: [f32; 4], color: u32, radius: f32) {
        self.quad(rect, [0.; 4], rgba(color, 1.), radius, -1.);
    }

    fn image(&mut self, img: Region, x: f32, y: f32, scale: f32, fraction: f32) {
        let mut source = img.rect;
        source[2] *= fraction;
        self.quad(
            [
                x,
                y,
                source[2] * scale / img.density,
                source[3] * scale / img.density,
            ],
            source,
            [1.; 4],
            -1.,
            -1.,
        );
    }

    fn text(
        &mut self,
        text: &str,
        anchor: [f32; 2],
        size: f32,
        align: f32,
        spacing: f32,
        ink: Option<u32>,
    ) -> Option<()> {
        let advance = |c| {
            size * (spacing
                + match c {
                    '.' | ' ' => 0.29,
                    '%' => 0.93,
                    '×' | '≈' => 0.74,
                    '—' => 1.,
                    'i' => 0.25,
                    't' | 'f' => 0.38,
                    '1' => 0.47,
                    _ => 0.64,
                })
        };
        let width = text.chars().map(advance).sum::<f32>();
        let mut left = anchor[0] - align * width;
        let scale = size / FONT;
        let row = if ink.is_some() { ROW as f32 } else { 0. };
        for c in text.chars() {
            let dx = advance(c);
            if c != ' ' {
                let index = ALPHABET.chars().position(|k| k == c)?;
                self.quad(
                    [
                        left + (dx - scale * CELL as f32) * 0.5,
                        anchor[1] - scale * 40.,
                        scale * CELL as f32,
                        scale * 80.,
                    ],
                    [(index as u32 * CELL) as f32, row, CELL as f32, 80.],
                    rgba(ink.unwrap_or(WHITE), 1.),
                    -1.,
                    -1.,
                );
            }
            left += dx;
        }
        Some(())
    }

    fn paint(
        &mut self,
        player: &super::Details,
        key: LayoutKey,
        bar: &Bar,
        at: f64,
        progress: f32,
        layout: &mut Layout,
    ) -> Option<bool> {
        let (w, h) = (self.w, self.h);
        let unit = (h / 540.).clamp(0.8, 1.5);
        let px = h / 768.;
        self.image(bar.base, 0., 0., px, 1.);
        if let Some(hp) = player.health_at(at) {
            let x = if bar.fixed { 12. } else { 4.8 } * px;
            let y = if bar.fixed { 12.48 } else { 16. } * px;
            let ratio = hp.clamp(0., 1.);
            if ratio > 0. {
                self.image(bar.fill, x, y, px, ratio);
            }
            let marker = if bar.fixed || hp >= 0.5 {
                bar.marker
            } else if hp < 0.2 {
                bar.critical
            } else {
                bar.danger
            };
            if let Some(m) = marker {
                let cx = x + px * bar.fill.rect[2] / bar.fill.density * ratio;
                let cy = y + if bar.fixed {
                    px * bar.fill.rect[3] / bar.fill.density * 0.5
                } else {
                    0.
                };
                self.image(
                    m,
                    cx - px * m.rect[2] / m.density * 0.5,
                    cy - px * m.rect[3] / m.density * 0.5,
                    px,
                    1.,
                );
            }
        }
        let linked = key.linked;
        let owner = player.analysis.as_ref()?;
        let reused =
            layout.key == Some(key) && layout.owner.as_ptr() == std::sync::Arc::as_ptr(owner);
        if !reused {
            layout.key = None;
            layout.quads.clear();
            layout.marks = None;
            let mut staging = Draw {
                quads: &mut layout.quads,
                w,
                h,
            };
            let (progress_index, marks_index) =
                staging.prepare(player, key.has_input, bar, at, linked)?;
            layout.progress = progress_index;
            layout.marks = marks_index;
            layout.owner = std::sync::Arc::downgrade(owner);
            layout.key = Some(key);
        }
        // Leave the cached geometry immutable. Patch the radial progress
        // and insert the current marks before the average indicator and keys.
        let base = self.quads.len();
        let split = layout.marks.unwrap_or(layout.quads.len());
        self.quads.extend_from_slice(&layout.quads[..split]);
        self.quads[base + layout.progress][15] = progress.to_ne_bytes();
        if layout.marks.is_some() {
            let bw = w * if linked { 0.184 } else { 0.26 };
            let bh = (h * if linked { 0.023 } else { 0.03 }).max(8.);
            let x = (w - bw) * 0.5;
            for mark in player.live.marks_at(at) {
                let color = match mark.grade {
                    3 => 0x5accffff,
                    2 => 0x98eb53ff,
                    _ => 0xffaa44ff,
                };
                self.quad(
                    [x + bw * mark.position - 2. * unit, h - bh, 4. * unit, bh],
                    [0.; 4],
                    rgba(color, mark.opacity),
                    0.,
                    -1.,
                );
            }
            self.quads.extend_from_slice(&layout.quads[split..]);
        }
        Some(reused)
    }

    fn prepare(
        &mut self,
        player: &super::Details,
        has_input: bool,
        bar: &Bar,
        at: f64,
        linked: bool,
    ) -> Option<(usize, Option<usize>)> {
        let (w, h) = (self.w, self.h);
        let unit = (h / 540.).clamp(0.8, 1.5);
        let px = h / 768.;
        let label = (h / 48.).clamp(8., 20.);
        let f = player.live.frame(at);
        let mut marks = None;
        let top = label * 3.7 + 2.;
        self.rect([label * 0.4, top, label * 2., label * 1.45], 0x27374add, 3.);
        self.quad(
            [label * 0.9, top + label * 0.225, label, label],
            [160., 160., 80., 80.],
            [1.; 4],
            -1.,
            -1.,
        );
        self.quad(
            [label * 3.8, top - label * 0.525, label * 4.38, label * 2.5],
            [320., 160., 140., 80.],
            [0.55; 4],
            -1.,
            -1.,
        );
        let glyphs = |draw: &mut Self, font: &Option<Font<Region>>, text: &str, kind: usize| {
            font.as_ref()?.layout(text, kind, |image, [x, y, iw, ih]| {
                let (ox, oy) = if kind == 2 { (0., h) } else { (w, 0.) };
                draw.quad(
                    [ox + x * px, oy + y * px, iw * px, ih * px],
                    image.rect,
                    [1.; 4],
                    -1.,
                    -1.,
                );
            })
        };
        if f.score != "—" {
            if let Some(x) = glyphs(self, &bar.score, &f.score, 0) {
                if f.estimated {
                    self.text("≈", [w + (x - 10.) * px, 19. * px], 18. * px, 0.5, 0., None)?;
                }
            } else {
                let score = if f.estimated {
                    format!("≈ {}", f.score)
                } else {
                    f.score.clone()
                };
                let size = (36. * px).clamp(12., 44.);
                self.text(&score, [w - 6., size * 0.5], size, 1., 0.07, None)?;
            }
        }
        if glyphs(self, &bar.score, &f.accuracy, 1).is_none() {
            self.text(
                &f.accuracy,
                [w - 8., h * 0.081],
                (h * 0.035).max(12.),
                1.,
                0.,
                None,
            )?;
        }
        if (f.combo != "0×" || bar.combo.is_none())
            && glyphs(self, &bar.combo, &f.combo, 2).is_none()
        {
            let size = (46. * px).clamp(16., 50.);
            self.text(&f.combo, [0., h - size * 0.5], size, 0., 0.06, None)?;
        }
        let progress = self.quads.len();
        let d = 22. * unit;
        self.quad(
            [w - d - 8., (h * 0.12).max(32.), d, d],
            [0.; 4],
            rgba(0x06102280, 1.),
            d * 0.5,
            0.,
        );
        if f.ur != "—" {
            let size = (h * if linked { 0.02 } else { 0.026 }).max(11.);
            let (x, y, align) = if linked {
                (w * 0.408 - label - 6., h - size * 0.6, 1.)
            } else {
                (w * 0.23, h - size * 0.6 - 22. * px - 2., 0.)
            };
            self.text(&format!("{} UR", f.ur), [x, y], size, align, 0., None)?;
        }
        if f.great > 0. {
            let bw = w * if linked { 0.184 } else { 0.26 };
            let bh = (h * if linked { 0.023 } else { 0.03 }).max(8.);
            let x = (w - bw) * 0.5;
            let mid = h - bh * 0.5;
            let icon = label * if linked { 1. } else { 1.28 };
            for (left, u) in [(x - icon - 3., 0.), (x + bw + 3., 80.)] {
                self.quad(
                    [left, mid - icon * 0.4, icon, icon * 0.8],
                    [u, 168., 80., 64.],
                    [1.; 4],
                    -1.,
                    -1.,
                );
            }
            self.rect([x, mid - 1., bw, 2.], 0x88a723ae, 0.);
            for (ratio, c) in [
                (if player.lazer { 0. } else { f.ok }, 0x699e3bff),
                (f.great, 0x4ab1e6ff),
            ] {
                if ratio > 0. {
                    self.rect([(w - bw * ratio) * 0.5, mid - 1.5, bw * ratio, 3.], c, 0.);
                }
            }
            for (r, c) in [(4. * unit, 0x6cd2ffff), (2. * unit, 0x2d9ecbff)] {
                self.rect([w * 0.5 - r, mid - r, 2. * r, 2. * r], c, r);
            }
            marks = Some(self.quads.len());
            if let Some(avg) = f.mean {
                self.quad(
                    [
                        x + bw * avg - 4.5 * unit,
                        h - bh - 6. * unit,
                        9. * unit,
                        6. * unit,
                    ],
                    [240., 170., 72., 48.],
                    [1.; 4],
                    -1.,
                    -1.,
                );
            }
        }
        if !has_input {
            return Some((progress, marks));
        }
        let kh = 19. * unit;
        let kw = if player.lazer { 34. } else { 20. } * unit;
        for (i, &key) in f.labels.iter().enumerate() {
            let x = (22. * px).clamp(6., 22.) + i as f32 * (kw + 5. * unit);
            let y = h * 0.85 - kh * 0.1;
            let down = f.active[i];
            if down {
                self.rect([x, y, kw, kh], LIGHT, 3.);
                self.rect([x + 1., y + 1., kw - 2., kh - 2.], 0x55c9ffff, 2.);
            } else {
                self.rect([x, y, kw, kh], 0x27374abb, 3.);
            }
            let count = f.keys[i].to_string();
            let label = if f.keys[i] == 0 { key } else { &count };
            let size = (kh * 0.45).max(8.).min(kw / (0.64 * label.len() as f32));
            self.text(
                label,
                [x + kw * 0.5, y + kh * 0.5],
                size,
                0.5,
                0.,
                Some(if down { INK } else { LIGHT }),
            )?;
        }
        Some((progress, marks))
    }
}

pub(super) struct Overlay {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    buffer: wgpu::Buffer,
    bars: [Bar; 4],
    layouts: [Layout; 5],
    quads: Vec<Quad>,
    duration: f32,
    verify_layout: bool,
    verified_views: u8,
}

impl Overlay {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue, s: &Session) -> Option<Self> {
        // This path handles the standard custom-bar HUD. In particular do
        // not hide a player label, mod badge, missing skin or unsupported
        // recording by selecting a renderer without that variant.
        if s.renderer.mode() != 0
            || s.art
                .players
                .iter()
                .any(|p| p.analysis.is_none() || !p.mods.is_empty())
            || s.art.skins.len() != 4
            || s.art.skins.iter().any(|skin| {
                !skin.images.contains_key("scorebar-bg")
                    || !(skin.images.contains_key("scorebar-colour-0")
                        || skin.images.contains_key("scorebar-colour"))
            })
            || device.limits().max_texture_dimension_2d < WIDTH
        {
            return None;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Replay HUD atlas"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut atlas = Atlas {
            queue,
            texture,
            y: 0,
            x: 0,
            bottom: 0,
        };
        atlas.lettering()?;
        let mut bars = std::array::from_fn(|_| Bar::default());
        for (bar, skin) in bars.iter_mut().zip(&s.art.skins) {
            *bar = atlas.bar(skin)?;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Replay HUD"),
            source: wgpu::ShaderSource::Wgsl(include_str!("viewer_hud.wgsl").into()),
        });
        let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
            label:Some("Replay HUD"),layout:None,
            vertex:wgpu::VertexState{module:&shader,entry_point:Some("vertex"),compilation_options:Default::default(),
                buffers:&[Some(wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Quad>() as u64,
                    step_mode:wgpu::VertexStepMode::Instance,attributes:&wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4,3=>Float32x4]})]},
            primitive:wgpu::PrimitiveState{topology:wgpu::PrimitiveTopology::TriangleStrip,..Default::default()},
            depth_stencil:None,multisample:Default::default(),fragment:Some(wgpu::FragmentState{
                module:&shader,entry_point:Some("fragment"),compilation_options:Default::default(),
                targets:&[Some(wgpu::ColorTargetState{format:wgpu::TextureFormat::Rgba8Unorm,blend:Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask:wgpu::ColorWrites::ALL})]}),multiview_mask:None,cache:None
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Replay HUD"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &atlas.texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Replay HUD"),
            size: (MAX * std::mem::size_of::<Quad>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(Self {
            pipeline,
            group,
            buffer,
            bars,
            layouts: Default::default(),
            quads: Vec::with_capacity(MAX),
            duration: s.duration(),
            verify_layout: std::env::args_os().any(|arg| arg == "--check-hud-layout"),
            verified_views: 0,
        })
    }

    pub(super) fn fork(&self, device: &wgpu::Device) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Worker HUD"),
            size: self.buffer.size(),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline: self.pipeline.clone(),
            group: self.group.clone(),
            buffer,
            bars: self.bars.clone(),
            layouts: Default::default(),
            quads: Vec::with_capacity(MAX),
            duration: self.duration,
            verify_layout: self.verify_layout,
            verified_views: 0,
        }
    }

    pub(super) fn encode(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        s: &Session,
        time: f32,
        images: &[wgpu::Texture],
    ) -> Option<()> {
        if images.len() != 5 {
            return None;
        }
        self.quads.clear();
        let mut first = 0;
        for (i, image) in images.iter().enumerate() {
            let slot = i.saturating_sub(1);
            let player = &s.art.players[slot];
            let at = f64::from(time) + f64::from(s.offsets[slot]);
            let mut draw = Draw {
                quads: &mut self.quads,
                w: image.width() as f32,
                h: image.height() as f32,
            };
            let input = s.input(i);
            let frames = if input.is_empty() {
                s.art.auto_frames.as_slice()
            } else {
                input
            };
            let key = LayoutKey {
                size: [image.width(), image.height()],
                state: player.live.index(at),
                linked: i > 0,
                has_input: frames.first().is_some_and(|frame| frame.0 <= at),
            };
            let progress = (time / self.duration).clamp(0., 1.);
            let reused = draw.paint(
                player,
                key,
                &self.bars[slot],
                at,
                progress,
                &mut self.layouts[i],
            )?;
            if self.verify_layout && reused {
                let mut reference = Vec::new();
                Draw {
                    quads: &mut reference,
                    w: draw.w,
                    h: draw.h,
                }
                .paint(
                    player,
                    key,
                    &self.bars[slot],
                    at,
                    progress,
                    &mut Layout::default(),
                )?;
                if &draw.quads[first as usize..] != reference.as_slice() {
                    eprintln!("Replay HUD layout mismatch in view {i}");
                    return None;
                }
                if self.verified_views != 0b11111 {
                    self.verified_views |= 1 << i;
                    if self.verified_views == 0b11111 {
                        eprintln!("Replay HUD layout reuse checked in all five views");
                    }
                }
            }
            if self.quads.len() > MAX {
                return None;
            }
            let view = image.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Replay HUD"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            let end = self.quads.len() as u32;
            pass.draw(0..4, first..end);
            first = end;
        }
        queue.write_buffer(&self.buffer, 0, self.quads.as_flattened().as_flattened());
        Some(())
    }
}
