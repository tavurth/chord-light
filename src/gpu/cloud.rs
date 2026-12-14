//! Integrate three independent lighting responses in one filtered texture.
//! The volume and conservative row bounds stay resident across views.
use super::Timer;
use crate::{
    benchmarks::strip::Shot,
    cpu::streams::{Grid, Response},
};
use glam::Vec3;
use half::f16;
use rayon::prelude::*;
use std::{error::Error, time::Instant};
use wgpu::{util::DeviceExt, *};

fn cloud_shader() -> String {
    [rayloom::TRANSPORT_WGSL, include_str!("cloud.wgsl")].join("\n")
}

#[test]
fn validate_cloud_transport_without_a_device() {
    use wgpu::naga::{
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };
    let module = wgsl::parse_str(&cloud_shader()).unwrap();
    Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module).unwrap();
}

pub(crate) struct Cloud {
    timer: Timer,
    size: u32,
    camera: Buffer,
    result: Buffer,
    pipeline: ComputePipeline,
    group: BindGroup,
}

// The camera never changes Y along a ray. Each floor(Y) bound includes
// both height layers plus the horizontal support of trilinear filtering.
fn row_bounds(side: usize, data: &[glam::Vec4]) -> Vec<[f32; 4]> {
    let mut bounds = vec![[side as f32, side as f32, -1., -1.]; side];
    for (j, row) in data.chunks_exact(side).enumerate() {
        let y = j % side;
        let z = (j / side) as f32;
        let Some(first) = row.iter().position(|v| v.w > 0.) else { continue };
        let last = row.iter().rposition(|v| v.w > 0.).unwrap();
        for b in &mut bounds[y.saturating_sub(1)..=y] {
            b[0] = b[0].min(first as f32 - 1.);
            b[1] = b[1].min(z - 1.);
            b[2] = b[2].max(last as f32 + 1.);
            b[3] = b[3].max(z + 1.);
        }
    }
    bounds
}

// Write the same texture for the arena. Omit vacuum without changing
// the stored bits, then check the runtime decoder against the dense data.
pub(crate) fn pack(data: &[glam::Vec4]) -> Vec<[u16; 4]> {
    data.par_iter().map(|v| v.to_array().map(|x| f16::from_f32(x).to_bits())).collect()
}

pub(crate) fn save_volume(out: &std::path::Path, texels: &[[u16; 4]]) -> std::io::Result<()> {
    let mut bytes = vec![0u8; texels.len() / 8];
    for (i, texel) in texels.iter().enumerate() {
        if *texel != [0; 4] {
            bytes[i / 8] |= 1 << (i % 8);
            for channel in texel {
                bytes.extend(channel.to_le_bytes());
            }
        }
    }
    let (dense, _) = crate::game::clouds::unpack(&bytes).expect("invalid cloud encoding");
    assert!(dense.chunks_exact(8).zip(texels).all(|(a, b)| a == b.map(u16::to_le_bytes).as_flattened()));
    std::fs::write(out.join("stanford-bunny.cloud"), bytes)
}

impl Cloud {
    pub fn new(grid: &Grid, response: &Response, size: u32) -> Result<Self, Box<dyn Error>> {
        let timer = Timer::new()?;
        let device = &timer.device;
        if u64::from(size).pow(2) > u64::from(device.limits().max_storage_buffer_binding_size) / 16 {
            return Err("image exceeds device storage buffer limit".into());
        }
        if !matches!(response, Response::Scalar(fields) if fields.len() == 3) {
            return Err("cloud camera requires three scalar sky responses".into());
        }
        let start = Instant::now();
        let data = grid.rgba(&response.relight(&[Vec3::X, Vec3::Y, Vec3::Z]));
        let slabs = row_bounds(grid.side, &data);
        let texels = pack(&data);
        let bounds = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("cloud XZ bounds"),
            usage: BufferUsages::STORAGE,
            contents: bytemuck::cast_slice(&slabs),
        });
        let side = grid.side as u32;
        let extent = Extent3d { width: side, height: side, depth_or_array_layers: side };
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("cloud responses"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        timer.queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&texels),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 8), rows_per_image: Some(side) },
            extent,
        );
        timer.queue.submit([]);
        device.poll(PollType::wait_indefinitely())?;
        println!(
            "cloud packing and upload {:.3} ms, {} texture bytes",
            start.elapsed().as_secs_f64() * 1e3,
            texels.len() * 8
        );
        let view = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let camera = device.create_buffer(&BufferDescriptor {
            label: Some("cloud camera"),
            size: 96,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let result = device.create_buffer(&BufferDescriptor {
            label: Some("cloud output"),
            size: u64::from(size).pow(2) * 16,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("cloud"),
            source: ShaderSource::Wgsl(cloud_shader().into()),
        });
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("cloud"),
            layout: None,
            module: &module,
            entry_point: Some("draw"),
            compilation_options: Default::default(),
            cache: None,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("cloud"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry { binding: 0, resource: camera.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&view) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&sampler) },
                BindGroupEntry { binding: 3, resource: bounds.as_entire_binding() },
                BindGroupEntry { binding: 4, resource: result.as_entire_binding() },
            ],
        });
        Ok(Self { timer, size, camera, result, pipeline, group })
    }

    fn update(&self, yaw: f32, width: f32, sky: [Vec3; 2], weights: [Vec3; 3]) {
        let (s, c) = yaw.sin_cos();
        let vec = |v: Vec3| v.extend(0.).to_array();
        let params = [
            [c, s, self.size as f32, width],
            vec(sky[0]),
            vec(sky[1]),
            vec(weights[0]),
            vec(weights[1]),
            vec(weights[2]),
        ];
        self.timer.queue.write_buffer(&self.camera, 0, bytemuck::cast_slice(&params));
    }

    fn encode(&self, encoder: &mut CommandEncoder, first: Option<&QuerySet>, end: Option<&QuerySet>) {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("cloud"),
            timestamp_writes: first.or(end).map(|query_set| ComputePassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: first.map(|_| 0),
                end_of_pass_write_index: end.map(|_| 1),
            }),
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        let groups = self.size.div_ceil(8);
        pass.dispatch_workgroups(groups, groups, 1);
    }

    // One submission per changing view. Include uniform writes and the
    // synchronization with the device. Only read back for verification.
    pub fn orbit(
        &self,
        width: f32,
        lighting: impl Fn(f32) -> ([Vec3; 2], [Vec3; 3]),
        mut verify: impl FnMut(f32, f32, &[Vec3]),
    ) -> Result<(), Box<dyn Error>> {
        let mut times = Vec::new();
        for j in 0..36 {
            let phase = j as f32 / 32.;
            let yaw = phase * std::f32::consts::TAU;
            let dusk = 0.5 + 0.5 * yaw.sin();
            let start = Instant::now();
            let (sky, weights) = lighting(dusk);
            self.update(yaw, width, sky, weights);
            let mut encoder = self.timer.device.create_command_encoder(&Default::default());
            self.encode(&mut encoder, None, None);
            self.timer.queue.submit([encoder.finish()]);
            self.timer.device.poll(PollType::wait_indefinitely())?;
            if j >= 4 {
                times.push(start.elapsed().as_secs_f64() * 1e3);
                if j % 4 == 0 {
                    verify(yaw, dusk, &self.pixels());
                }
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "32 changing views including uniform write + submit + wait, median {:.4} ms, max {:.4} ms",
            (times[15] + times[16]) * 0.5,
            times[31]
        );
        Ok(())
    }

    pub fn draw(&self, yaw: f32, width: f32, sky: [Vec3; 2], weights: [Vec3; 3]) -> Shot {
        self.update(yaw, width, sky, weights);
        let ms = self.timer.measure_batch("cloud", 8, |encoder, first, end| self.encode(encoder, first, end));
        Shot { pixels: self.pixels(), ms }
    }

    fn pixels(&self) -> Vec<Vec3> {
        self.timer.read::<[f32; 4]>(&self.result).iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect()
    }
}
