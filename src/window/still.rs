//! Upload only newly rendered rows. The sRGB texture and sRGB surface
//! use the same display encoding as the offline PNG writer.
use super::worker::Band;
use wgpu::*;

pub(super) struct Still {
    image: Texture,
    group: BindGroup,
    pub ready: bool,
    pub finished: usize,
}

impl Still {
    pub fn new(device: &Device, pipeline: &RenderPipeline, size: u32) -> Self {
        let image = device.create_texture(&TextureDescriptor {
            label: Some("CPU comparison"),
            size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&image.create_view(&Default::default())),
            }],
        });
        Self { image, group, ready: false, finished: 0 }
    }
    pub fn update(&mut self, queue: &Queue, band: Band, full: usize) {
        let width = self.image.width();
        let height = band.pixels.len() as u32 / width;
        let mut dst = self.image.as_image_copy();
        dst.origin.y = band.first as u32;
        queue.write_texture(
            dst,
            bytemuck::cast_slice(&band.pixels),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.ready = true;
        if band.samples == full {
            self.finished = band.first + height as usize;
        }
    }
    pub fn draw(&self, device: &Device, queue: &Queue, pipeline: &RenderPipeline, target: &TextureView) {
        crate::gpu::screen::draw(device, queue, pipeline, &self.group, target);
    }
}
