//! The WebGPU path retains the closest segment index at each pixel of a dense
//! slider tile. Fades, colour, coverage and ordering still use the live draw.
use super::tile_slots::{BYTES, JOBS, Slots};
use super::{Instance, wgpu};

fn supported(device: &wgpu::Device) -> bool {
    let l = device.limits();
    l.max_storage_buffers_per_shader_stage >= 2
        && l.max_storage_buffer_binding_size >= BYTES
        && l.max_buffer_size >= BYTES
        && l.max_bind_groups >= 2
        && l.max_bindings_per_bind_group >= 5
        && l.max_compute_invocations_per_workgroup >= 64
        && l.max_compute_workgroup_size_x >= 8
        && l.max_compute_workgroup_size_y >= 8
        && l.max_compute_workgroups_per_dimension >= JOBS as u32
}

pub(super) fn shader(device: &wgpu::Device) -> String {
    let mut code = include_str!("../gpu.wgsl")
        .replace(
            "var<storage, read> segments: array<vec4f>",
            "var segments: texture_2d<f32>",
        )
        .replace(
            "segments[index]",
            "textureLoad(segments,vec2i(vec2u(index%256u,index/256u)),0)",
        );
    if supported(device) {
        // Keep the fallback callable. A missing hook fails shader validation
        // instead of treating a cache slot as an unbounded segment count.
        code = code.replace("fn tile_span(", "fn uncached_span(");
        code.push_str(include_str!("tile_cache.wgsl"));
    }
    code
}

pub(super) struct Cache {
    write: wgpu::BindGroup,
    pub(super) read: wgpu::BindGroup,
    jobs: wgpu::Buffer,
    slots: Slots,
}

pub(super) fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
) -> Option<wgpu::ComputePipeline> {
    supported(device).then(|| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Replay closest segment"),
            layout: None,
            module,
            entry_point: Some("cache_tiles"),
            compilation_options: Default::default(),
            cache: None,
        })
    })
}

impl Cache {
    pub(super) fn new(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        compute: &wgpu::ComputePipeline,
        segments: &wgpu::TextureView,
    ) -> Self {
        let indices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Replay segment indices"),
            size: BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let jobs = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Replay tile updates"),
            size: (JOBS * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let write = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Replay tile updates"),
            layout: &compute.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(segments),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: jobs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: indices.as_entire_binding(),
                },
            ],
        });
        let read = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Replay cached indices"),
            layout: &pipeline.get_bind_group_layout(1),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: indices.as_entire_binding(),
            }],
        });
        Self {
            write,
            read,
            jobs,
            slots: Slots::new(),
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.slots.invalidate();
    }

    pub(super) fn prepare(
        &mut self,
        compute: &wgpu::ComputePipeline,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        instances: &mut [Instance],
    ) {
        let pending = self.slots.assign(instances);
        if pending.is_empty() {
            return;
        }
        queue.write_buffer(&self.jobs, 0, pending.as_flattened().as_flattened());
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Cache replay tiles"),
            timestamp_writes: None,
        });
        pass.set_pipeline(compute);
        pass.set_bind_group(0, &self.write, &[]);
        pass.dispatch_workgroups(1, 4, pending.len() as u32);
    }
}
