//! Project osu!standard slider bodies into tiles for the shared GPU batch.
//! Keep visual coverage separate from gameplay path length and motion.
use super::{Batch, Field, MAX_INSTANCES, Pixel, Point, TILE, Tint};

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

impl Batch {
    pub(super) fn track(
        &mut self,
        field: &Field,
        path: &[Point],
        tint: Tint,
        size: [u32; 2],
    ) -> Option<()> {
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
            // This runs once when a template is built. Intersect the tile
            // with the padded bounds of just the segments that touch it.
            let mut min = [f32::INFINITY; 2];
            let mut max = [f32::NEG_INFINITY; 2];
            while link != 0 {
                (lo, link) = self.tracks.bins[link as usize - 1];
                let segment = self.tracks.segments[base + lo as usize].map(f32::from_le_bytes);
                for k in 0..2 {
                    let a = segment[k];
                    let b = a + segment[k + 2];
                    min[k] = min[k].min(a.min(b));
                    max[k] = max[k].max(a.max(b));
                }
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
            let crop = |k: usize, cell: u32| {
                let start = (cell * TILE) as f32;
                let low = start.max((min[k] - pad).floor());
                let high = (start + TILE as f32).min((max[k] + pad).ceil());
                (low, high - low)
            };
            let (x, w) = crop(0, tile % columns);
            let (y, h) = crop(1, tile / columns);
            if w <= 0. || h <= 0. {
                continue;
            }
            let count = count as u16;
            self.capsule(
                (x, y),
                (w, h),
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
}

#[cfg(test)]
mod tests {
    use super::super::{Region, ReplayRenderer};
    use super::*;
    use crate::position;

    #[test]
    #[ignore = "requires a native WGPU adapter with compute"]
    fn cropped_cache_survives_abandoned_frame() -> Result<(), Box<dyn std::error::Error>> {
        use super::super::{GpuRenderer, Skin, Sprite, wgpu};

        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let instance = wgpu::Instance::default();
        let adapter = runtime.block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = runtime.block_on(adapter.request_device(&Default::default()))?;
        let mut map = ReplayRenderer::demo()?.map;
        map.objects[2].path = (0..=24)
            .map(|i| (256. + f64::from(i) * 3., 191. + f64::from(i % 2) * 5.))
            .collect();
        let mut chart = ReplayRenderer::new(map).ok_or("chart")?;
        chart.set_viewer_standard(11., 1450.)?;
        let mut skin = Skin::default();
        skin.images.insert(
            "hitcircle".into(),
            Sprite {
                width: 2,
                height: 2,
                density: 1,
                rgba: vec![255; 16],
            },
        );
        let mut gpu = GpuRenderer::new(&device, &queue);
        gpu.set_skin(&skin);
        let mut abandoned = device.create_command_encoder(&Default::default());
        gpu.encode(&mut abandoned, &chart, 2050., &[], 640, 455)
            .ok_or("fill")?;
        assert!(gpu.batch.instances.iter().any(|q| {
            let [a, b, lo, hi] = q[10];
            a == 0
                && b == 0
                && u16::from_le_bytes([lo, hi]) > 256
                && (f32::from_le_bytes(q[0]) % 32. != 0. || f32::from_le_bytes(q[1]) % 32. != 0.)
        }));
        drop(abandoned);
        let mut encoder = device.create_command_encoder(&Default::default());
        let image = gpu
            .encode(&mut encoder, &chart, 2050., &[], 640, 455)
            .ok_or("retry")?;
        let bytes = 640 * 455 * 4;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Cropped tile comparison"),
            size: bytes * 2,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let copy = |encoder: &mut wgpu::CommandEncoder, offset| {
            encoder.copy_texture_to_buffer(
                image.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(640 * 4),
                        rows_per_image: None,
                    },
                },
                image.size(),
            );
        };
        copy(&mut encoder, 0);
        queue.submit([encoder.finish()]);
        // Recreate the reference from full cells and original segment spans.
        // Keep the same pipeline, skin, blend order, format and chart sample.
        gpu.prepare(&chart, 2050., &[], 640, 455)
            .ok_or("reference")?;
        for quad in &mut gpu.batch.instances {
            let [a, b, lo, hi] = quad[10];
            if a == 0 && b == 0 && (lo != 0 || hi != 0) {
                for k in 0..2 {
                    quad[k] = ((f32::from_le_bytes(quad[k]) / 32.).floor() * 32.).to_le_bytes();
                    quad[k + 2] = 32_f32.to_le_bytes();
                }
            }
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        gpu.record(
            &mut encoder,
            &image.create_view(&Default::default()),
            |_| {},
        );
        copy(&mut encoder, bytes);
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.try_recv()??;
        let data = readback.get_mapped_range(..)?;
        let (a, b) = data.split_at(bytes as usize);
        let delta = a
            .iter()
            .zip(b)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .ok_or("empty")?;
        assert!(delta <= 1, "max channel delta {delta}");
        Ok(())
    }

    #[test]
    fn cropped_tiles_cover_the_entire_antialiased_stroke_once() {
        let mut batch = Batch::default();
        batch.art.head = Some(Region {
            origin: [0; 2],
            size: [128; 2],
            density: 1.,
        });
        let field = Field {
            dx: 0.,
            dy: 0.,
            scale: 1.,
            radius: 5.25,
        };
        let path = [
            (-10., 30.25),
            (46.75, 48.),
            (42., 30.),
            (80., 80.),
            (15., 78.),
        ];
        batch.track(&field, &path, [50; 3], [96; 2]).expect("track");
        let mut area = 0;
        let mut covered = [false; 96 * 96];
        for quad in &batch.instances {
            let [x, y, w, h] = std::array::from_fn(|i| f32::from_le_bytes(quad[i]) as usize);
            area += w * h;
            for j in y..y + h {
                for i in x..x + w {
                    assert!(!std::mem::replace(&mut covered[j * 96 + i], true));
                }
            }
        }
        assert!(area < batch.instances.len() * 32 * 32);
        for (i, drawn) in covered.into_iter().enumerate() {
            let x = (i % 96) as f64 + 0.5;
            let y = (i / 96) as f64 + 0.5;
            for pair in path.windows(2) {
                let (a, b) = pair[0];
                let (u, v) = (pair[1].0 - a, pair[1].1 - b);
                let t = (((x - a) * u + (y - b) * v) / (u * u + v * v)).clamp(0., 1.);
                if (x - a - t * u).hypot(y - b - t * v) < 5.75 {
                    assert!(drawn, "missing at {x}, {y}");
                }
            }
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
}
