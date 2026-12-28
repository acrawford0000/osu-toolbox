//! Composite rendered replay textures directly on the presenting device.
use wgpu::*;
const SHADER: &str = r#"
@group(0) @binding(0) var field: texture_2d<f32>;
struct Vertex {
 @builtin(position) position: vec4f,
 @location(0) uv: vec2f,
}
@vertex fn vs(@builtin(vertex_index) index:u32) -> Vertex {
 let uv=vec2f(f32((index << 1u) & 2u), f32(index & 2u));
 return Vertex(vec4f(uv * vec2f(2.,-2.) + vec2f(-1.,1.),0.,1.),uv);
}
@fragment fn fs(vertex:Vertex) -> @location(0) vec4f {
 let size=textureDimensions(field);
 let p=min(vec2u(vertex.uv * vec2f(size)),size-1u);
 return textureLoad(field,vec2i(p),0);
}"#;

pub struct Composite {
    pipeline: RenderPipeline,
    sources: Vec<(Texture, BindGroup)>,
}
impl Composite {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Grid composite"),
            source: ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Grid composite"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            sources: vec![],
        }
    }
    pub fn draw(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        target: &Texture,
        tiles: &[Texture],
    ) {
        assert!(matches!(tiles.len(), 1 | 4));
        let cols = if tiles.len() == 1 { 1 } else { 2 };
        for (i, t) in tiles.iter().enumerate() {
            if self.sources.get(i).is_some_and(|(old, _)| old == t) {
                continue;
            }
            self.sources.truncate(i);
            let view = t.create_view(&Default::default());
            let binding = device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                }],
            });
            self.sources.push((t.clone(), binding));
        }
        let dest = target.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &dest,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        for (i, (_, binding)) in self.sources.iter().take(tiles.len()).enumerate() {
            let x = i as u32 % cols;
            let y = i as u32 / cols;
            let w = target.width();
            let h = target.height();
            let left = x * w / cols;
            let top = y * h / cols;
            pass.set_viewport(
                left as f32,
                top as f32,
                ((x + 1) * w / cols - left) as f32,
                ((y + 1) * h / cols - top) as f32,
                0.,
                1.,
            );
            pass.set_bind_group(0, binding, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
