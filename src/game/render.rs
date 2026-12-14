use super::{
    frame::{shader, Uniforms},
    Game,
};
use crate::gpu::screen;
use wgpu::*;

pub(crate) struct Court {
    pipeline: RenderPipeline,
    group: BindGroup,
    state: Buffer,
}

impl Court {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let pipeline = screen::pipeline(device, format, &shader());
        let state = device.create_buffer(&BufferDescriptor {
            label: Some("arena state"),
            size: size_of::<Uniforms>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: state.as_entire_binding() }],
        });
        Self { pipeline, group, state }
    }
    pub fn draw(&self, device: &Device, queue: &Queue, target: &TextureView, size: u32, game: &Game) {
        queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&game.uniforms(size, size)));
        screen::draw(device, queue, &self.pipeline, &self.group, target);
    }
}
