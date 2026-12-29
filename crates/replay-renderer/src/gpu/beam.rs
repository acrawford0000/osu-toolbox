//! Four independent scenes in one ordered stream and one transparent target.
//! Each quadrant starts on a cache tile. The fragment shader can therefore
//! index a cached 32x32 slider with the low bits of its framebuffer position.
use super::{
    Batch, Frame, GpuRenderer, Instance, MAX_INSTANCES, Pipelines, RenderOptions, ReplayRenderer,
    STRIDE, SegmentStore, Skin, TILE, segment_store, upload_atlas, upload_tracks,
};
use crate::wgpu;

/// One independently timed standard replay, sampled by the host at the same clock tick.
pub struct BeamView<'a> {
    /// Chart owning the immutable geometry and time index.
    pub chart: &'a ReplayRenderer,
    /// Ordered recorded inputs, or an empty slice for Auto.
    pub frames: &'a [Frame],
    /// Sample time including the player offset, in milliseconds.
    pub time_ms: f64,
    /// Cursor scale from the current display options.
    pub cursor: f32,
    /// Whether the cursor trail is visible.
    pub trails: bool,
    /// Whether to use the stable client field origin.
    pub stable: bool,
}

struct Layer {
    batch: Batch,
    segments: SegmentStore,
    binding: wgpu::BindGroup,
    cache: Option<super::tile_cache::Cache>,
}

/// Fixed four-way GPU renderer. Recreate on skin change. View size may change each frame.
pub struct BeamRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    layers: [Layer; 4],
    stream: Vec<Instance>,
    vertices: wgpu::Buffer,
}

fn pitch(side: u32) -> u32 {
    side.next_multiple_of(TILE)
}

impl BeamRenderer {
    /// Physical target size including the narrow gutters between quadrants.
    /// Visible rectangles have origins (0,0), (W-w,0), (0,H-h), (W-w,H-h).
    pub fn extent(width: u32, height: u32) -> Option<[u32; 2]> {
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return None;
        }
        let w = pitch(width) + width;
        let h = pitch(height) + height;
        (w * h <= 16_777_216).then_some([w, h])
    }

    /// Build one pipeline and four independent skin and slider bindings on this device.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        skins: [&Skin; 4],
    ) -> Option<Self> {
        if !GpuRenderer::supports(&device.limits())
            || device.limits().max_buffer_size < (4 * MAX_INSTANCES * STRIDE) as u64
            || !matches!(
                format,
                wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
            )
        {
            return None;
        }
        let pipelines = Pipelines::new(device, format);
        let layers = skins.map(|skin| {
            let (art, atlas) = upload_atlas(device, queue, Some(skin), Some(0));
            let segments = segment_store(device);
            let binding = atlas.bind(device, &pipelines.render, &segments);
            Layer {
                batch: Batch {
                    art,
                    ..Default::default()
                },
                cache: pipelines.compute.as_ref().map(|compute| {
                    super::tile_cache::Cache::new(device, &pipelines.render, compute, &segments)
                }),
                segments,
                binding,
            }
        });
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Beam ordered instances"),
            size: (4 * MAX_INSTANCES * STRIDE) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(Self {
            device: device.clone(),
            queue: queue.clone(),
            pipelines,
            layers,
            vertices,
            stream: Vec::with_capacity(4096),
        })
    }

    /// Configure one viewer skin after upload. The returned pair identifies
    /// which slider balls and combo digits are already drawn by this lane.
    pub fn viewer_style(
        &mut self,
        lane: usize,
        frames: Option<usize>,
        flat: bool,
        trail_rotate: bool,
    ) -> Option<(bool, bool)> {
        let batch = &mut self.layers.get_mut(lane)?.batch;
        let balls = batch.viewer_style(frames, flat, trail_rotate);
        Some((balls, batch.has_combo_font()))
    }

    /// Draw into the host's acquired linear surface. A rejected set issues no GPU work.
    pub fn draw(
        &mut self,
        views: [BeamView<'_>; 4],
        width: u32,
        height: u32,
        target: &wgpu::Texture,
    ) -> Option<()> {
        if Self::extent(width, height)? != [target.width(), target.height()]
            || target.format() != self.pipelines.format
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

        // Validate every lane before assigning GPU cache slots. Otherwise a
        // rejected fourth lane could leave unsubmitted slots live in the first.
        for (layer, view) in self.layers.iter_mut().zip(views) {
            if !view.time_ms.is_finite() || view.chart.mode() != 0 || !view.cursor.is_finite() {
                return None;
            }
            let batch = &mut layer.batch;
            batch.options = RenderOptions::new(view.cursor, view.trails, 0);
            batch.options.stable_field = view.stable;
            batch.prepare(view.chart, view.time_ms, view.frames, width, height)?;
            if batch.instances.len() > MAX_INSTANCES {
                return None;
            }
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Beam synchronized set"),
            });
        self.stream.clear();
        for layer in &mut self.layers {
            let batch = &mut layer.batch;
            if let (Some(cache), Some(compute)) = (&mut layer.cache, &self.pipelines.compute)
                && !batch.tracks.segments.is_empty()
            {
                if batch.tracks.uploaded == 0 {
                    cache.invalidate();
                }
                cache.prepare(compute, &self.queue, &mut encoder, &mut batch.instances);
            }
            upload_tracks(&self.queue, &layer.segments, &mut batch.tracks);
            self.stream.extend_from_slice(&batch.instances);
        }
        if !self.stream.is_empty() {
            self.queue
                .write_buffer(&self.vertices, 0, self.stream.as_flattened().as_flattened());
        }
        let view = target.create_view(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Beam four playfields"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines.render);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            let mut start = 0;
            for (index, layer) in self.layers.iter().enumerate() {
                let count = layer.batch.instances.len() as u32;
                if count == 0 {
                    continue;
                }
                let x = index as u32 % 2 * pitch(width);
                let y = index as u32 / 2 * pitch(height);
                pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0., 1.);
                pass.set_scissor_rect(x, y, width, height);
                pass.set_bind_group(0, &layer.binding, &[]);
                if let Some(cache) = &layer.cache {
                    pass.set_bind_group(1, &cache.read, &[]);
                }
                pass.draw(0..4, start..start + count);
                start += count;
            }
        }
        self.queue.submit([encoder.finish()]);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_quadrants_and_bounded_padding() {
        assert_eq!(BeamRenderer::extent(960, 540), Some([1920, 1084]));
        assert_eq!(BeamRenderer::extent(960, 455), Some([1920, 935]));
        assert_eq!(BeamRenderer::extent(511, 1), Some([1023, 33]));
        for size in [(0, 1), (u32::MAX, 16), (1, 0), (2048, 2049)] {
            assert_eq!(BeamRenderer::extent(size.0, size.1), None);
        }
    }
    #[test]
    #[ignore = "requires a native WGPU adapter"]
    fn packed_grid_matches_independent_draws_after_rejection_and_resize()
    -> Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let instance = wgpu::Instance::default();
        let adapter = runtime.block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = runtime.block_on(adapter.request_device(&Default::default()))?;
        let mut chart = ReplayRenderer::demo()?;
        chart.set_viewer_standard(24., 620.)?;
        let frames = [(1800., 10., 30., 0), (2100., 290., 70., 0)];
        let skins = [30, 90, 140, 210].map(|red| Skin {
            slider_track: Some([red, 50, 120]),
            ..Default::default()
        });
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut grid =
            BeamRenderer::new(&device, &queue, format, skins.each_ref()).ok_or("grid")?;
        assert_eq!(grid.viewer_style(4, None, false, false), None);
        for i in 0..4 {
            assert_eq!(
                grid.viewer_style(i, None, false, i % 2 == 0),
                Some((false, false))
            );
        }
        let mut reference = GpuRenderer::new(&device, &queue);
        reference.set_transparent(true);
        let views = |time: f64| {
            std::array::from_fn(|i| BeamView {
                chart: &chart,
                frames: if i == 3 { &[] } else { &frames },
                time_ms: time + i as f64 * 11.,
                cursor: 1.,
                trails: true,
                stable: i % 2 == 0,
            })
        };
        for (width, height, time) in [(640, 455, 2050.), (320, 191, 1330.), (640, 455, 2050.)] {
            let [w, h] = BeamRenderer::extent(width, height).ok_or("extent")?;
            let target = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Beam pixel test"),
                format,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let mut invalid = views(time);
            invalid[3].time_ms = f64::NAN;
            assert!(grid.draw(invalid, width, height, &target).is_none());
            grid.draw(views(time), width, height, &target)
                .ok_or("packed")?;
            let bytes = u64::from(width * height * 4);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Packed and independent pixels"),
                size: bytes * 8,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            for (i, view) in views(time).into_iter().enumerate() {
                reference.set_skin_for_mode(&skins[i], 0);
                assert!(!reference.viewer_style(None, false, i % 2 == 0));
                reference.set_options(view.cursor, view.trails, 0);
                reference.set_stable_field(view.stable);
                let single = reference
                    .draw(&chart, view.time_ms, view.frames, width, height)
                    .ok_or("single")?;
                let mut encoder = device.create_command_encoder(&Default::default());
                let mut region = target.as_image_copy();
                region.origin.x = (i % 2) as u32 * (w - width);
                region.origin.y = (i / 2) as u32 * (h - height);
                for (j, src) in [single.as_image_copy(), region].into_iter().enumerate() {
                    encoder.copy_texture_to_buffer(
                        src,
                        wgpu::TexelCopyBufferInfo {
                            buffer: &buffer,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset: bytes * (i * 2 + j) as u64,
                                bytes_per_row: Some(4 * width),
                                rows_per_image: None,
                            },
                        },
                        single.size(),
                    );
                }
                queue.submit([encoder.finish()]);
            }
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                let _ = tx.send(result);
            });
            device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.try_recv()??;
            let pixels = buffer.get_mapped_range(..)?;
            for (i, pair) in pixels.chunks_exact(2 * bytes as usize).enumerate() {
                let (a, b) = pair.split_at(bytes as usize);
                assert!(a.iter().any(|v| *v != 0));
                let diff = a
                    .iter()
                    .zip(b)
                    .map(|(x, y)| x.abs_diff(*y))
                    .max()
                    .unwrap_or_default();
                assert!(diff <= 1, "view {i}, max channel delta {diff}");
            }
        }
        Ok(())
    }
}
