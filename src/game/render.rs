use super::{
    frame::{shader, Uniforms},
    gallery, Game,
};
use crate::gpu::screen;
use wgpu::*;

pub(crate) struct Court {
    pipeline: RenderPipeline,
    group: BindGroup,
    state: Buffer,
}

impl Court {
    pub fn new(device: &Device, queue: &Queue, format: TextureFormat) -> Self {
        let pipeline = screen::pipeline(device, format, &shader());
        let state = device.create_buffer(&BufferDescriptor {
            label: Some("arena state"),
            size: size_of::<Uniforms>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        use wgpu::util::DeviceExt;
        let edge = gallery::SIZE as u32;
        let field = gallery::FIELD.with_borrow(|data| {
            device.create_texture_with_data(
                queue,
                &TextureDescriptor {
                    label: Some("Stanford Bunny distance field"),
                    size: Extent3d { width: edge, height: edge, depth_or_array_layers: edge },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D3,
                    format: TextureFormat::R8Unorm,
                    usage: TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                util::TextureDataOrder::LayerMajor,
                data,
            )
        });
        let view = field.create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry { binding: 0, resource: state.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&sampler) },
            ],
        });
        Self { pipeline, group, state }
    }
    pub fn draw(&self, device: &Device, queue: &Queue, target: &TextureView, size: u32, game: &Game) {
        queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&game.uniforms(size, size)));
        screen::draw(device, queue, &self.pipeline, &self.group, target);
    }
}
