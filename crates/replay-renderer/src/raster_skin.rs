//! Standard-mode software sprites, using the same logical sizes as the GPU atlas.
use super::{
    circle_rgba,
    skin::{Rgb, Skin, Sprite},
};
use std::collections::VecDeque;
use tiny_skia::{FilterQuality, Pixmap, PixmapMut, PixmapPaint, Transform};

type Pixel = (f32, f32);
const WHITE: Rgb = [255; 3];
const MAX_PIXELS: usize = 2048 * 2048;
const MAX_ENTRIES: usize = 128;

pub(super) fn valid(image: &&Sprite) -> bool {
    (1..=2048).contains(&image.width)
        && (1..=2048).contains(&image.height)
        && matches!(image.density, 1 | 2)
        && image.rgba.len() == (image.width * image.height * 4) as usize
}

// A slot may replace a skin in place, even with the same name and dimensions.
// Retain the source bytes for exact equality instead of trusting allocation addresses.
// Combined straight and premultiplied storage is at most 32 MiB per renderer.
struct Entry {
    source: Vec<u8>,
    additive: bool,
    tint: Rgb,
    pixels: Pixmap,
}

#[derive(Default)]
pub(super) struct Sprites {
    entries: VecDeque<Entry>,
    layouts: VecDeque<Layout>,
    pixels: usize,
}

// Sorted sprite indices identify immutable pixels only for this frame.
// A tiled long note can reuse the same large source hundreds of times.
#[derive(Default)]
pub(super) struct FrameScratch {
    last: Option<(usize, Rgb, bool, Pixmap)>,
    converted: u64,
}

// Layouts reference only sorted image indices, never pixels. A skin swap can
// reuse geometry when the names and sizes agree, even if every texel changed.
struct Layout {
    art: super::modes::ModeArt,
    images: Vec<(String, u32, u32, u8)>,
    colors: Vec<Rgb>,
    rate: f32,
    combo_prefix: Option<String>,
    combo_overlap: f32,
    mania: std::collections::BTreeMap<u8, std::collections::BTreeMap<String, String>>,
}

impl Layout {
    fn matches(&self, skin: &Skin) -> bool {
        self.rate == skin.frame_rate
            && self.combo_prefix == skin.combo_prefix
            && self.combo_overlap == skin.combo_overlap
            && self.colors == skin.colors
            && self.images.len() == skin.images.len()
            && self.mania == skin.mania
            && self
                .images
                .iter()
                .zip(&skin.images)
                .all(|((key, w, h, d), (name, image))| {
                    key == name && (*w, *h, *d) == (image.width, image.height, image.density)
                })
    }
}

impl Sprites {
    pub(super) fn layout(&mut self, skin: &Skin) -> super::modes::ModeArt {
        if let Some(i) = self.layouts.iter().position(|layout| layout.matches(skin)) {
            self.layouts.swap(0, i);
            return self.layouts[0].art.clone();
        }
        let art = super::modes::ModeArt::new(skin);
        self.layouts.truncate(3);
        self.layouts.push_front(Layout {
            art: art.clone(),
            colors: skin.colors.clone(),
            rate: skin.frame_rate,
            combo_prefix: skin.combo_prefix.clone(),
            combo_overlap: skin.combo_overlap,
            mania: skin.mania.clone(),
            images: skin
                .images
                .iter()
                .map(|(name, image)| (name.clone(), image.width, image.height, image.density))
                .collect(),
        });
        art
    }

    fn get(&mut self, image: &Sprite, tint: Rgb) -> Option<&Pixmap> {
        self.variant(image, tint, false)
    }

    fn variant(&mut self, image: &Sprite, tint: Rgb, additive: bool) -> Option<&Pixmap> {
        if let Some(i) = self.entries.iter().position(|e| {
            e.additive == additive
                && e.tint == tint
                && e.pixels.width() == image.width
                && e.source == image.rgba
        }) {
            self.entries.swap(0, i);
            return Some(&self.entries[0].pixels);
        }
        let area = image.rgba.len() / 4;
        while self.entries.len() >= MAX_ENTRIES || self.pixels + area > MAX_PIXELS {
            self.pixels -= self.entries.pop_back()?.source.len() / 4;
        }
        let pixels = Self::premultiply(image, tint, additive)?;
        self.pixels += area;
        self.entries.push_front(Entry {
            source: image.rgba.clone(),
            additive,
            tint,
            pixels,
        });
        Some(&self.entries[0].pixels)
    }

    fn premultiply(image: &Sprite, tint: Rgb, additive: bool) -> Option<Pixmap> {
        let mut pixels = Pixmap::new(image.width, image.height)?;
        for (src, dst) in image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pixels.data_mut().as_chunks_mut::<4>().0)
        {
            let a = u32::from(src[3]);
            for i in 0..3 {
                dst[i] = ((u32::from(src[i]) * u32::from(tint[i]) * a + 32512) / 65025) as u8;
            }
            dst[3] = if additive {
                dst[0].max(dst[1]).max(dst[2])
            } else {
                src[3]
            };
        }
        Some(pixels)
    }

    pub(super) fn mode_sprite(
        &mut self,
        canvas: &mut PixmapMut<'_>,
        image: &Sprite,
        p: super::modes::Primitive,
        scratch: &mut FrameScratch,
    ) -> Option<()> {
        // Stage strips may exceed the standard circle sprite width. Apply the
        // decoder's bounds, and never evict the entire cache for a giant strip.
        let area = u64::from(image.width) * u64::from(image.height);
        if !(1..=4096).contains(&image.width)
            || !(1..=4096).contains(&image.height)
            || area > 8_000_000
            || image.rgba.len() != area as usize * 4
            || !matches!(image.density, 1 | 2)
        {
            return None;
        }
        let pixels = if area as usize > MAX_PIXELS {
            let index = p.sprite?;
            if !matches!(&scratch.last, Some((i, tint, additive, _)) if *i == index && *tint == p.tint && *additive == p.additive)
            {
                scratch.converted += area;
                if scratch.converted > 24_000_000 {
                    return None;
                }
                scratch.last = None;
                scratch.last = Some((
                    index,
                    p.tint,
                    p.additive,
                    Self::premultiply(image, p.tint, p.additive)?,
                ));
            }
            &scratch.last.as_ref()?.3
        } else {
            self.variant(image, p.tint, p.additive)?
        };
        let (w, h) = p.b;
        let transform = Transform::from_row(
            w / image.width as f32,
            0.,
            0.,
            h / image.height as f32,
            p.a.0 - w * 0.5,
            p.a.1 - h * 0.5,
        );
        let paint = PixmapPaint {
            opacity: f32::from(p.alpha) / 255.,
            quality: FilterQuality::Bilinear,
            blend_mode: if p.additive {
                tiny_skia::BlendMode::Plus
            } else {
                tiny_skia::BlendMode::SourceOver
            },
        };
        canvas.draw_pixmap(0, 0, pixels.as_ref(), &paint, transform, None);
        Some(())
    }

    pub(super) fn follow(
        &mut self,
        canvas: &mut PixmapMut<'_>,
        image: &Sprite,
        (x, y): Pixel,
        scale: f32,
    ) {
        self.cropped(canvas, image, (x, y), scale, (super::FOLLOW_SIZE, 1.));
    }

    pub(super) fn cropped(
        &mut self,
        canvas: &mut PixmapMut<'_>,
        image: &Sprite,
        (x, y): Pixel,
        scale: f32,
        (limit, opacity): (u32, f32),
    ) {
        use tiny_skia::{Paint, Pattern, Rect, SpreadMode};
        let Some(pixels) = self.get(image, WHITE) else {
            return;
        };
        // Crop the source around its center without resizing oversized skin artwork.
        let limit = limit * u32::from(image.density);
        let w = image.width.min(limit);
        let h = image.height.min(limit);
        let Some(rect) = Rect::from_xywh(
            ((image.width - w) / 2) as f32,
            ((image.height - h) / 2) as f32,
            w as f32,
            h as f32,
        ) else {
            return;
        };
        let scale = scale / f32::from(image.density);
        let transform = Transform::from_row(
            scale,
            0.,
            0.,
            scale,
            x - (rect.left() + rect.width() * 0.5) * scale,
            y - (rect.top() + rect.height() * 0.5) * scale,
        );
        let paint = Paint {
            shader: Pattern::new(
                pixels.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bilinear,
                opacity,
                Transform::identity(),
            ),
            ..Default::default()
        };
        canvas.fill_rect(rect, &paint, transform, None);
    }

    pub(super) fn draw(
        &mut self,
        canvas: &mut PixmapMut<'_>,
        image: &Sprite,
        center: Pixel,
        scale: f32,
        tint: Rgb,
        opacity: f32,
    ) {
        if let Some(pixels) = self.get(image, tint) {
            stamp(
                canvas,
                pixels,
                center,
                scale / f32::from(image.density),
                0.,
                false,
                opacity,
            );
        }
    }
}

fn stamp(
    canvas: &mut PixmapMut<'_>,
    pixels: &Pixmap,
    (x, y): Pixel,
    scale: f32,
    angle: f32,
    corner: bool,
    opacity: f32,
) {
    let (sin, cos) = angle.sin_cos();
    let (s, c) = (scale * sin, scale * cos);
    let (w, h) = if corner {
        (0., 0.)
    } else {
        (pixels.width() as f32 * 0.5, pixels.height() as f32 * 0.5)
    };
    let transform = Transform::from_row(c, s, -s, c, x - c * w + s * h, y - s * w - c * h);
    let paint = PixmapPaint {
        opacity,
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    canvas.draw_pixmap(0, 0, pixels.as_ref(), &paint, transform, None);
}

pub(super) struct Circle {
    pub(super) center: Pixel,
    pub(super) radius: f32,
    pub(super) tint: Rgb,
    pub(super) opacity: f32,
    pub(super) slider: bool,
    pub(super) number: u32,
}

pub(super) struct Art<'a> {
    skin: &'a Skin,
    digits: [Option<&'a Sprite>; 10],
    pub(super) ball: Option<&'a Sprite>,
    pub(super) follow: Option<&'a Sprite>,
    pub(super) trail: Option<&'a Sprite>,
}

impl<'a> Art<'a> {
    pub(super) fn new(skin: &'a Skin) -> Self {
        let mut key = String::with_capacity(skin.hit_circle_prefix.len() + 2);
        key.push_str(&skin.hit_circle_prefix);
        key.push('-');
        let digits = std::array::from_fn(|i| {
            key.push(char::from(b'0' + i as u8));
            let image = skin.image(&key).filter(valid);
            key.pop();
            image
        });
        Self {
            skin,
            digits,
            ball: skin.image("sliderb").filter(valid),
            follow: skin.image("sliderfollowcircle").filter(valid),
            trail: skin.image("cursortrail").filter(valid),
        }
    }

    fn image(&self, stem: &str) -> Option<&Sprite> {
        self.skin.image(stem).filter(valid)
    }

    pub(super) fn head(&self, cache: &mut Sprites, canvas: &mut PixmapMut<'_>, object: Circle) {
        let Circle {
            center,
            radius,
            tint,
            opacity,
            slider,
            number,
        } = object;
        let (base, overlay) = if slider && let Some(start) = self.image("sliderstartcircle") {
            (Some(start), self.image("sliderstartcircleoverlay"))
        } else {
            (self.image("hitcircle"), self.image("hitcircleoverlay"))
        };
        let scale = radius / 64.;
        if let Some(image) = base {
            cache.draw(canvas, image, center, scale, tint, opacity);
        } else {
            let alpha = (opacity * 255.).round() as u8;
            let [r, g, b] = tint;
            circle_rgba(canvas, center, radius, None, [r, g, b, alpha]);
            if overlay.is_none() {
                circle_rgba(
                    canvas,
                    center,
                    radius,
                    Some(radius * 0.09),
                    [250, 250, 255, alpha],
                );
            }
        }
        if self.skin.overlay_above_number {
            self.number(cache, canvas, center, radius / 80., number, opacity);
        }
        if let Some(image) = overlay {
            cache.draw(canvas, image, center, scale, WHITE, opacity);
        }
        if !self.skin.overlay_above_number {
            self.number(cache, canvas, center, radius / 80., number, opacity);
        }
    }

    pub(super) fn tail(
        &self,
        cache: &mut Sprites,
        canvas: &mut PixmapMut<'_>,
        center: Pixel,
        scale: f32,
        tint: Rgb,
        opacity: f32,
    ) {
        let (base, overlay) = if let Some(end) = self.image("sliderendcircle") {
            (end, self.image("sliderendcircleoverlay"))
        } else if let Some(head) = self.image("hitcircle") {
            (head, self.image("hitcircleoverlay"))
        } else {
            return;
        };
        cache.draw(canvas, base, center, scale, tint, opacity);
        if let Some(image) = overlay {
            cache.draw(canvas, image, center, scale, WHITE, opacity);
        }
    }

    pub(super) fn approach(
        &self,
        cache: &mut Sprites,
        canvas: &mut PixmapMut<'_>,
        center: Pixel,
        radius: f32,
        tint: Rgb,
        opacity: f32,
    ) {
        if let Some(image) = self.image("approachcircle") {
            cache.draw(canvas, image, center, radius / 64., tint, opacity);
        } else {
            let [r, g, b] = tint;
            circle_rgba(
                canvas,
                center,
                radius,
                Some(1.9),
                [r, g, b, (opacity * 255.).round() as u8],
            );
        }
    }

    fn number(
        &self,
        cache: &mut Sprites,
        canvas: &mut PixmapMut<'_>,
        center: Pixel,
        scale: f32,
        mut n: u32,
        opacity: f32,
    ) {
        if n == 0 {
            return;
        }
        let mut glyphs = [None; 10];
        let mut width = 0.;
        let overlap = self.skin.hit_circle_overlap;
        for slot in &mut glyphs {
            let Some(image) = self.digits[(n % 10) as usize] else {
                return;
            };
            let density = f32::from(image.density);
            let w = (image.width as f32 / density).min(320.);
            let limit = (320. * density / image.width.max(image.height) as f32).min(1.);
            *slot = Some((image, w, limit));
            width += w;
            n /= 10;
            if n == 0 {
                break;
            }
            width -= overlap;
        }
        let mut x = center.0 - width * scale * 0.5;
        for (image, w, limit) in glyphs.into_iter().rev().flatten() {
            cache.draw(
                canvas,
                image,
                (x + w * scale * 0.5, center.1),
                scale * limit,
                WHITE,
                opacity,
            );
            x += (w - overlap) * scale;
        }
    }

    pub(super) fn cursor(
        &self,
        cache: &mut Sprites,
        canvas: &mut PixmapMut<'_>,
        center: Pixel,
        scale: f32,
        angle: f32,
    ) -> bool {
        let Some(cursor) = self.image("cursor") else {
            return false;
        };
        for (image, rotation) in [(Some(cursor), angle), (self.image("cursormiddle"), 0.)] {
            if let Some(image) = image
                && let Some(pixels) = cache.get(image, WHITE)
            {
                stamp(
                    canvas,
                    pixels,
                    center,
                    scale / 1.6 / f32::from(image.density),
                    rotation,
                    !self.skin.cursor_centre,
                    1.,
                );
            }
        }
        true
    }

    pub(super) fn trail(
        &self,
        cache: &mut Sprites,
        canvas: &mut PixmapMut<'_>,
        image: &Sprite,
        samples: [Option<Pixel>; 31],
        scale: f32,
        angle: f32,
    ) {
        let Some(pixels) = cache.get(image, WHITE) else {
            return;
        };
        let separated = self.image("cursormiddle").is_none();
        let count = if separated { 9 } else { 30 };
        let scale = scale / 1.6 / f32::from(image.density);
        for (i, pair) in samples[30 - count..].windows(2).enumerate() {
            if let [Some(a), Some(b)] = pair
                && (separated || a != b)
            {
                stamp(
                    canvas,
                    pixels,
                    *a,
                    scale,
                    angle,
                    separated && !self.skin.cursor_centre,
                    i as f32 / count as f32,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ReplayRenderer, Strategy, skin::Palette};
    use super::*;

    fn solid(size: u32, color: [u8; 4]) -> Sprite {
        Sprite {
            width: size,
            height: size,
            density: 1,
            rgba: color.repeat((size * size) as usize),
        }
    }

    fn frame(renderer: &mut ReplayRenderer, skin: &Skin, time: f64) -> Vec<u8> {
        let mut pixels = vec![255; 640 * 480 * 4];
        assert!(renderer.render_skinned(
            time,
            &[(0., 20., 30., 0)],
            Strategy::Cached,
            (640, 480),
            &mut pixels,
            (Some(skin), true)
        ));
        pixels
    }

    fn pixel(frame: &[u8], x: usize, y: usize) -> [u8; 4] {
        frame.as_chunks::<4>().0[y * 640 + x]
    }

    #[test]
    fn transparent_cursor_reuses_pixels_and_detects_in_place_replacement() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin {
            cursor_rotate: false,
            ..Default::default()
        };
        skin.images
            .insert("cursor".into(), solid(32, [200, 80, 60, 128]));
        let first = frame(&mut renderer, &skin, 0.);
        assert_eq!(pixel(&first, 0, 0), [0; 4]);
        assert_eq!(pixel(&first, 84, 78), [100, 40, 30, 128]);
        assert!(first == frame(&mut renderer, &skin, 0.));
        assert_eq!(renderer.sprites.entries.len(), 1);
        for p in skin
            .images
            .get_mut("cursor")
            .expect("cursor")
            .rgba
            .as_chunks_mut::<4>()
            .0
        {
            p.copy_from_slice(&[4, 5, 6, 255]);
        }
        assert_eq!(
            pixel(&frame(&mut renderer, &skin, 0.), 84, 78),
            [4, 5, 6, 255]
        );
    }

    #[test]
    fn combo_tint_custom_font_overlay_order_and_approach() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin {
            palette: Palette::Ini,
            colors: vec![[20, 80, 160]],
            hit_circle_prefix: "font".into(),
            ..Default::default()
        };
        skin.images.insert("hitcircle".into(), solid(128, [255; 4]));
        skin.images
            .insert("font-1".into(), solid(24, [10, 20, 30, 255]));
        skin.images
            .insert("hitcircleoverlay".into(), solid(32, [40, 50, 60, 255]));
        let first = frame(&mut renderer, &skin, 350.);
        assert_eq!(pixel(&first, 179, 172), [40, 50, 60, 255]);
        assert_eq!(pixel(&first, 200, 172), [20, 80, 160, 255]);
        skin.overlay_above_number = false;
        assert_eq!(
            pixel(&frame(&mut renderer, &skin, 350.), 179, 172),
            [10, 20, 30, 255]
        );
        skin.images
            .insert("approachcircle".into(), solid(64, [255, 0, 0, 255]));
        // AR6 has 1050 ms preempt. After 400 ms the head is opaque and
        // the red approach sprite covers 45% of the custom digit.
        let [r, g, b, a] = pixel(&frame(&mut renderer, &skin, 350.), 179, 172);
        assert!(r.abs_diff(15) <= 1 && g.abs_diff(11) <= 1 && b.abs_diff(17) <= 1);
        assert_eq!(a, 255);
    }

    #[test]
    fn cached_head_fades_in_and_out_without_baking_opacity() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin::default();
        skin.images.insert("hitcircle".into(), solid(128, [255; 4]));
        for (time, expected) in [
            (150., 128),
            (350., 255),
            (1120., 128),
            (1240., 0),
            (150., 128),
        ] {
            let alpha = pixel(&frame(&mut renderer, &skin, time), 179, 172)[3];
            assert!(alpha.abs_diff(expected) <= 1, "{time} ms: {alpha}");
        }
    }

    #[test]
    fn later_approach_is_visible_above_earlier_head() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        renderer.map.objects[1].x = 115.;
        renderer.map.objects[1].y = 124.;
        let mut skin = Skin {
            palette: Palette::Ini,
            colors: vec![WHITE],
            ..Default::default()
        };
        skin.images
            .insert("hitcircle".into(), solid(128, [0, 255, 0, 255]));
        skin.images
            .insert("approachcircle".into(), solid(32, [255, 0, 0, 255]));
        // Only the second approach sprite reaches 20 px off centre.
        let [r, g, b, a] = pixel(&frame(&mut renderer, &skin, 750.), 199, 172);
        assert!(r.abs_diff(115) <= 1 && g.abs_diff(140) <= 1);
        assert_eq!([b, a], [0, 255]);
    }

    #[test]
    fn slider_tail_overlay_switches_ends_on_reverse() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin::default();
        let color = [7, 23, 89, 255];
        skin.images
            .insert("sliderendcircle".into(), solid(64, [255; 4]));
        skin.images
            .insert("sliderendcircleoverlay".into(), solid(32, color));
        let outward = frame(&mut renderer, &skin, 2050.);
        assert_eq!(pixel(&outward, 460, 240), color);
        assert_ne!(pixel(&outward, 320, 240), color);
        let returning = frame(&mut renderer, &skin, 2500.);
        assert_eq!(pixel(&returning, 320, 240), color);
        assert_ne!(pixel(&returning, 460, 240), color);
    }

    #[test]
    fn follow_circle_respects_density_crop_and_invisible_overrides() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin::default();
        let mut pixels = vec![0; 640 * 480 * 4];
        let mut sample = |skin: &Skin, y| {
            assert!(renderer.render_skinned(
                2050.,
                &[(2000., 326., 192., 4)],
                Strategy::Cached,
                (640, 480),
                &mut pixels,
                (Some(skin), true)
            ));
            pixel(&pixels, 390, y)
        };
        // At CS4 the ball is at (390,240), with an 87.6 px follow radius.
        assert_eq!(sample(&skin, 300)[3], 33);
        let key = "sliderfollowcircle";
        skin.images.insert(key.into(), solid(1, [0; 4]));
        assert_eq!(sample(&skin, 300), [0; 4]);
        let color = [75, 25, 150, 255];
        let mut sprite = solid(320, color);
        sprite.density = 2;
        skin.images.insert(key.into(), sprite);
        assert_eq!(sample(&skin, 280), color);
        assert_eq!(sample(&skin, 300), [0; 4]);
        skin.images.insert(key.into(), solid(512, color));
        assert_eq!(sample(&skin, 340), color);
        assert_eq!(sample(&skin, 360), [0; 4]);
    }

    #[test]
    fn slider_start_numbered_ball_and_track_cache_follow_selection() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin {
            slider_track: Some([80, 90, 100]),
            ..Default::default()
        };
        skin.images
            .insert("sliderstartcircle".into(), solid(64, [0, 0, 0, 255]));
        skin.images
            .insert("sliderb2".into(), solid(32, [10, 20, 30, 255]));
        assert_eq!(
            pixel(&frame(&mut renderer, &skin, 1700.), 320, 240),
            [0, 0, 0, 255]
        );
        let first = frame(&mut renderer, &skin, 2050.);
        assert_eq!(pixel(&first, 390, 240), [10, 20, 30, 255]);
        assert_eq!(pixel(&first, 340, 240), [80, 90, 100, 255]);
        assert_eq!(renderer.stats().track_hits, 1);
        skin.slider_track = Some([1, 2, 3]);
        assert_eq!(
            pixel(&frame(&mut renderer, &skin, 2050.), 340, 240),
            [1, 2, 3, 255]
        );
    }

    #[test]
    fn shaded_body_keeps_transparency_across_different_viewports() {
        let mut renderer = ReplayRenderer::demo().expect("demo");
        let mut skin = Skin {
            slider_track: Some([25, 30, 40]),
            ..Default::default()
        };
        skin.images.insert("hitcircle".into(), solid(64, [255; 4]));
        let mut render = |width, color| {
            let mut rgba = vec![0; width as usize * 480 * 4];
            skin.slider_track = Some(color);
            assert!(renderer.render_skinned(
                2050.,
                &[],
                super::super::Strategy::Cached,
                (width, 480),
                &mut rgba,
                (Some(&skin), true)
            ));
            (renderer.stats().track_hits, rgba)
        };
        let (cold, first) = render(640, [25, 30, 40]);
        let (_, other) = render(800, [90, 10, 10]);
        let (warm, second) = render(640, [25, 30, 40]);
        assert_eq!(cold, 0);
        assert_eq!(warm, 1);
        assert_eq!(first.len(), 640 * 480 * 4);
        assert_eq!(other.len(), 800 * 480 * 4);
        assert!(first == second);
        assert!(
            first
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] == 179 && p[0] < p[2])
        );
    }

    #[test]
    fn combo_font_changes_invalidate_the_mode_layout() {
        let mut cache = Sprites::default();
        let mut skin = Skin::default();
        cache.layout(&skin);
        skin.combo_prefix = Some("combo".to_owned());
        assert!(!cache.layouts[0].matches(&skin));
        cache.layout(&skin);
        skin.combo_overlap = 2.;
        assert!(!cache.layouts[0].matches(&skin));
    }

    #[test]
    fn lighting_coverage_tracks_emitted_color_without_poisoning_the_sprite_cache() {
        let mut cache = Sprites::default();
        let image = solid(1, [0, 32, 96, 255]);
        assert_eq!(
            cache.variant(&image, WHITE, true).expect("glow").data(),
            &[0, 32, 96, 96]
        );
        assert_eq!(
            cache.get(&image, WHITE).expect("normal").data(),
            &[0, 32, 96, 255]
        );
        let black = solid(1, [0, 0, 0, 255]);
        assert_eq!(
            cache.variant(&black, WHITE, true).expect("black").data(),
            &[0; 4]
        );
    }

    #[test]
    fn invalid_assets_fall_back_and_cache_is_bounded() {
        let mut skin = Skin::default();
        let mut bad = solid(1, [255; 4]);
        bad.width = u32::MAX;
        skin.images.insert("cursor".into(), bad);
        let mut renderer = ReplayRenderer::demo().expect("demo");
        assert_eq!(
            pixel(&frame(&mut renderer, &skin, 0.), 84, 78),
            [255, 255, 240, 255]
        );
        let mut cache = Sprites::default();
        let sprite = solid(1, [255; 4]);
        for n in 0..=MAX_ENTRIES {
            assert!(cache.get(&sprite, [n as u8, 0, 0]).is_some());
        }
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        assert_eq!(cache.pixels, MAX_ENTRIES);
    }

    #[test]
    fn mode_strips_wider_than_standard_sprites_are_visible() {
        let mut cache = Sprites::default();
        let mut canvas = Pixmap::new(64, 16).expect("canvas");
        let image = Sprite {
            width: 2049,
            height: 256,
            density: 1,
            rgba: [120, 80, 40, 255].repeat(2049 * 256),
        };
        let p = crate::modes::Primitive {
            additive: false,
            rotation: 0.,
            sprite: Some(0),
            a: (32., 8.),
            b: (-64., 16.),
            tint: WHITE,
            alpha: 255,
            inner: -1.,
            outer: 0.,
        };
        cache
            .mode_sprite(
                &mut canvas.as_mut(),
                &image,
                p,
                &mut FrameScratch::default(),
            )
            .expect("wide taiko bar");
        assert_eq!(canvas.pixel(32, 8).expect("center").red(), 120);
        assert_eq!(cache.pixels, 2049 * 256);
        let large = Sprite {
            width: 4096,
            height: 1100,
            density: 1,
            rgba: [120, 80, 40, 255].repeat(4096 * 1100),
        };
        let mut scratch = FrameScratch::default();
        for _ in 0..50 {
            cache
                .mode_sprite(&mut canvas.as_mut(), &large, p, &mut scratch)
                .expect("repeated body");
        }
        assert_eq!(scratch.converted, 4096 * 1100);
        assert_eq!(cache.pixels, 2049 * 256);
    }
}
