use super::{
    frame::{shader, Uniforms},
    gallery, glaze, Game,
};
use crate::gpu::screen;
use wgpu::*;

pub(crate) struct Court {
    pipeline: RenderPipeline,
    group: BindGroup,
    state: Buffer,
    support: super::clouds::Support,
}

impl Court {
    pub fn new(device: &Device, queue: &Queue, format: TextureFormat) -> Self {
        Self::with_shader(device, queue, format, &shader())
    }

    pub(super) fn with_shader(device: &Device, queue: &Queue, format: TextureFormat, source: &str) -> Self {
        let packed =
            std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/models/stanford-bunny.cloud"))
                .expect("missing Stanford Bunny cloud");
        Self::build(device, queue, format, &packed, source)
    }

    #[cfg(test)]
    pub(crate) fn with_volume(device: &Device, queue: &Queue, format: TextureFormat, packed: &[u8]) -> Self {
        Self::build(device, queue, format, packed, &shader())
    }

    fn build(device: &Device, queue: &Queue, format: TextureFormat, packed: &[u8], source: &str) -> Self {
        let (volume, support) = super::clouds::unpack(packed).expect("invalid cloud volume");
        let pipeline = screen::pipeline(device, format, source);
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
                    label: Some("Gallery distance fields"),
                    size: Extent3d { width: edge, height: edge, depth_or_array_layers: edge * gallery::MODELS as u32 },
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
        let cloud = device.create_texture_with_data(
            queue,
            &TextureDescriptor {
                label: Some("Cloud sky responses"),
                size: Extent3d { width: edge, height: edge, depth_or_array_layers: edge },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D3,
                format: TextureFormat::Rgba16Float,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            util::TextureDataOrder::LayerMajor,
            &volume,
        );
        let cloud_view = cloud.create_view(&Default::default());
        let tile = device.create_texture_with_data(
            queue,
            &TextureDescriptor {
                label: Some("Cobalt glaze"),
                size: Extent3d { width: glaze::SIDE, height: glaze::SIDE, depth_or_array_layers: 1 },
                mip_level_count: glaze::LEVELS,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::R8Unorm,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            util::TextureDataOrder::LayerMajor,
            &glaze::tile(),
        );
        let tile_view = tile.create_view(&Default::default());
        let repeat = device.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry { binding: 0, resource: state.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&sampler) },
                BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&tile_view) },
                BindGroupEntry { binding: 4, resource: BindingResource::Sampler(&repeat) },
                BindGroupEntry { binding: 5, resource: BindingResource::TextureView(&cloud_view) },
            ],
        });
        Self { pipeline, group, state, support }
    }

    #[cfg(test)]
    pub(crate) fn draw_shadow_control(
        &self,
        device: &Device,
        queue: &Queue,
        target: &TextureView,
        size: u32,
        game: &Game,
        all: bool,
    ) {
        let mut frame = game.uniforms(size, size, &self.support);
        super::frame::shadow_control(&mut frame, game, all);
        queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&frame));
        screen::draw(device, queue, &self.pipeline, &self.group, target);
    }

    #[cfg(test)]
    pub(crate) fn draw_full_volume(
        &self,
        device: &Device,
        queue: &Queue,
        target: &TextureView,
        size: u32,
        game: &Game,
    ) {
        let frame = game.uniforms(size, size, &super::clouds::FULL);
        queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&frame));
        screen::draw(device, queue, &self.pipeline, &self.group, target);
    }

    pub fn draw(&self, device: &Device, queue: &Queue, target: &TextureView, size: u32, game: &Game) {
        queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&game.uniforms(size, size, &self.support)));
        screen::draw(device, queue, &self.pipeline, &self.group, target);
    }
}

#[cfg(test)]
#[path = "gallery_frames.rs"]
mod frame_tests;
