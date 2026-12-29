//! CPU raster in an opaque RGBA buffer. The map uses the media palette in
//! packages/ui/src/tokens.css across both app themes.

use super::Atlas;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, PixmapMut, Stroke, Transform};

const WATER: u32 = 0x0b0d14;
const LAND: [u32; 8] = [
    0x133070, 0x074880, 0x07556b, 0x344692, 0x39277d, 0x23377e, 0x103f79, 0x2d2478,
];
const DOT: [u32; 8] = [
    0x7aafff, 0x58bcf7, 0x5bd1e4, 0x97a9fc, 0xa28eff, 0x8097fe, 0x40acfb, 0x858aff,
];

fn color(rgb: u32, alpha: u8) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::from_rgba8(r, g, b, alpha)
}

fn paint(rgb: u32, alpha: u8) -> Paint<'static> {
    let mut ink = Paint::default();
    ink.set_color(color(rgb, alpha));
    ink
}

impl Atlas {
    pub(super) fn paint(&self) -> SharedPixelBuffer<Rgba8Pixel> {
        let mut output = SharedPixelBuffer::new(self.width, self.height);
        let Some(mut pixmap) =
            PixmapMut::from_bytes(output.make_mut_bytes(), self.width, self.height)
        else {
            return output;
        };
        pixmap.fill(color(WATER, 255));
        let scale = self.scale();
        let (left, top) = self.project(0., 0.);
        let transform = Transform::from_row(scale, 0., 0., scale, left, top);
        let edge = paint(WATER, 115);
        let stroke = Stroke {
            width: 0.55 / scale,
            ..Stroke::default()
        };
        for district in &self.districts {
            let active = self.groups[district.group].count > 0;
            let path = &district.path;
            let bounds = path.bounds();
            if left + bounds.left() * scale > self.width as f32
                || top + bounds.top() * scale > self.height as f32
                || left + bounds.right() * scale < 0.
                || top + bounds.bottom() * scale < 0.
            {
                continue;
            }
            let fill = paint(LAND[district.tone], if active { 255 } else { 56 });
            pixmap.fill_path(path, &fill, FillRule::Winding, transform, None);
            pixmap.stroke_path(path, &edge, &stroke, transform, None);
        }

        let pixels = pixmap.data_mut();
        let density = ((super::WIDTH * super::HEIGHT) / (11. * self.count().max(1) as f32))
            .sqrt()
            .clamp(0.4, 3.4);
        let base = if scale <= 2. { 1.28 } else { 1. };
        let radius = (base * scale.sqrt() * density).clamp(0.62, 5.);
        let width = self.width as usize;
        let height = self.height as usize;
        let marker = self.selected.and_then(|i| self.position(i));
        let related = self
            .selected
            .filter(|&i| self.zoom_level() >= 3. && self.present.get(i) == Some(&true))
            .map(|i| self.points[i].attempt);
        for &index in &self.visible {
            let point = self.points[index];
            let x = left + point.x * scale;
            let y = top + point.y * scale;
            let edge = radius * 1.16;
            if x < -edge
                || x > self.width as f32 + edge
                || y < -edge
                || y > self.height as f32 + edge
            {
                continue;
            }
            let highlighted = Some(point.attempt) == related
                && marker.is_none_or(|(px, py)| (px - x).hypot(py - y) >= 6.);
            let tier = (((index as u32).wrapping_mul(2_654_435_761) >> 16) % 3) as f32;
            let opacity = (0.4 + tier * 0.24 + (density - 1.) * 0.12).min(1.);
            let r = if highlighted {
                4.875
            } else {
                radius * (0.76 + tier * 0.2)
            };
            // Draw directly into the opaque frame. Work per point is bounded
            // by the five-pixel dot radius, even for 100k retries at fit.
            let [_, red, green, blue] = DOT[point.tone].to_be_bytes();
            let y_end = ((y + r + 1.) as usize).min(height);
            let x_end = ((x + r + 1.) as usize).min(width);
            for row in (y - r - 0.5) as usize..y_end {
                let dy = row as f32 + 0.5 - y;
                for col in (x - r - 0.5) as usize..x_end {
                    let dx = col as f32 + 0.5 - x;
                    let distance = (dx * dx + dy * dy).sqrt();
                    let coverage = (r + 0.5 - distance).clamp(0., 1.);
                    let (red, green, blue, mix) = if highlighted {
                        if distance < 3.125 {
                            (239, 132, 179, coverage)
                        } else {
                            (255, 255, 255, coverage)
                        }
                    } else {
                        (red, green, blue, coverage * opacity)
                    };
                    let at = (row * width + col) * 4;
                    let blend = |from: u8, to: u8| {
                        (f32::from(from) * (1. - mix) + f32::from(to) * mix + 0.5) as u8
                    };
                    pixels[at] = blend(pixels[at], red);
                    pixels[at + 1] = blend(pixels[at + 1], green);
                    pixels[at + 2] = blend(pixels[at + 2], blue);
                }
            }
        }
        if let Some((x, y)) = marker {
            for (r, rgb, alpha) in [
                (14., 0xff88b9, 255),
                (12., 0xf978b2, 96),
                (7., 0xffffff, 255),
                (5., 0xef84b3, 255),
            ] {
                if let Some(path) = PathBuilder::from_circle(x, y, r) {
                    let ink = paint(rgb, alpha);
                    if r == 14. {
                        pixmap.stroke_path(
                            &path,
                            &ink,
                            &Stroke {
                                width: 1.8,
                                ..Stroke::default()
                            },
                            Transform::identity(),
                            None,
                        );
                    } else {
                        pixmap.fill_path(
                            &path,
                            &ink,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
        }
        output
    }
}
