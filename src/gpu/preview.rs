//! View-dependent surface shading over the measured single-scatter lookup.
use super::{Field, Medium, Passes, Vec3, SIDE};
use std::collections::HashMap;
use wgpu::{util::DeviceExt, *};

fn vertices(triangles: &[[Vec3; 3]], field: &Field) -> Vec<[[f32; 3]; 3]> {
    let key = |p: Vec3| p.to_array().map(f32::to_bits);
    let area = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a);
    let mut sums = HashMap::new();
    for &tri in triangles {
        for p in tri {
            *sums.entry(key(p)).or_insert(Vec3::ZERO) += area(tri);
        }
    }
    let mut data = Vec::with_capacity(3 * triangles.len());
    for &tri in triangles {
        let face = area(tri).normalize();
        for p in tri {
            let smooth = sums[&key(p)].normalize_or_zero();
            let n = if smooth.dot(face) > 0.6 { smooth } else { face };
            // Estimate boundary radiance from the nearest safe probe along
            // the inward normal. Very thin shells use the studio irradiance.
            let light = (1..=4)
                .find_map(|k| field.sample(p - n * (2. * k as f32 / SIDE as f32), 1))
                .unwrap_or_else(|| crate::scene::shells::softboxes(crate::shared::shells::Ray { p, d: n }));
            data.push([p.to_array(), n.to_array(), light.to_array()]);
        }
    }
    data
}

pub(crate) struct Preview {
    passes: Passes,
    vertices: Buffer,
    count: u32,
    pipeline: RenderPipeline,
    group: BindGroup,
    depth: TextureView,
    clear: Color,
}

impl Preview {
    pub fn new(
        device: &Device,
        queue: &Queue,
        triangles: &[[Vec3; 3]],
        field: &Field,
        medium: &Medium,
        size: u32,
        format: TextureFormat,
    ) -> Self {
        let passes = Passes::new(device, queue, triangles, field, medium, size, true);
        let data = vertices(triangles, field);
        let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("smooth shell"),
            usage: BufferUsages::VERTEX,
            contents: bytemuck::cast_slice(&data),
        });
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("studio"),
            source: ShaderSource::Wgsl(concat!(include_str!("lookup.wgsl"), "\n", include_str!("preview.wgsl")).into()),
        });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("studio"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("surface"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 36,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3],
                })],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some(if format.is_srgb() { "display" } else { "linear" }),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: PrimitiveState { cull_mode: Some(Face::Back), ..Default::default() },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry { binding: 0, resource: passes.camera.as_entire_binding() },
                BindGroupEntry { binding: 5, resource: BindingResource::TextureView(&passes.volume) },
                BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&passes.sampler) },
                BindGroupEntry { binding: 8, resource: passes.points.as_entire_binding() },
            ],
        });
        let depth = device
            .create_texture(&TextureDescriptor {
                label: Some("studio depth"),
                size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Depth32Float,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let [r, g, b] = [0.012_f64, 0.022, 0.036].map(|v| if format.is_srgb() { 1. - (-1.6 * v).exp() } else { v });
        Self { passes, vertices, count: data.len() as u32, pipeline, group, depth, clear: Color { r, g, b, a: 1. } }
    }

    pub fn draw(&self, device: &Device, queue: &Queue, target: &TextureView, degrees: f32) {
        self.passes.rotate(queue, degrees);
        let mut encoder = device.create_command_encoder(&Default::default());
        self.passes.prepare(&mut encoder, None);
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("surface shading"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations { load: LoadOp::Clear(self.clear), store: StoreOp::Store },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.count, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

#[test]
#[ignore = "GPU preview benchmark, requires target/chordlight/bunny.ply"]
fn gpu_preview() {
    use super::{geometry, Timer, JADE};
    use crate::benchmarks::strip::{self, Caption, Shot};
    use std::{path::Path, time::Instant};
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    let timer = Timer::new().unwrap();
    let (device, queue) = (&timer.device, &timer.queue);
    let (_, bench, grid, triangles) = geometry(Some(&out.join("bunny.ply")), &out, 768, 256).unwrap();
    let (field, _) = Field::bake(&bench, &grid, JADE, 256);
    for size in [768u32, 1536] {
        let format = TextureFormat::Rgba16Float;
        let preview = Preview::new(device, queue, &triangles, &field, &bench.field, size, format);
        let extent = Extent3d { width: size, height: size, depth_or_array_layers: 1 };
        let image = device.create_texture(&TextureDescriptor {
            label: Some("preview image"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = image.create_view(&Default::default());
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(size).pow(2) * 8,
            usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut shots = Vec::new();
        for angle in [0., -20., -40.] {
            let mut times = [0.; 11];
            for time in &mut times {
                let start = Instant::now();
                preview.draw(device, queue, &target, angle);
                device.poll(PollType::wait_indefinitely()).unwrap();
                *time = start.elapsed().as_secs_f64() * 1e3;
            }
            times[2..].sort_by(f64::total_cmp);
            let ms = times[6];
            println!("{size} x {size} at {angle} degrees, preview wall {ms:.4} ms");
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                image.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size * 8),
                        rows_per_image: Some(size),
                    },
                },
                extent,
            );
            queue.submit([encoder.finish()]);
            let pixels: Vec<_> = timer
                .read::<[u16; 4]>(&buffer)
                .iter()
                .map(|&[r, g, b, _]| {
                    let p = Vec3::from_array([r, g, b].map(|v| half::f16::from_bits(v).to_f32()));
                    assert!(p.is_finite() && p.min_element() >= 0.);
                    p
                })
                .collect();
            let raw = timer.read::<[f32; 4]>(&preview.passes.points);
            let missing = raw.iter().filter(|p| p[3] < 0.).count();
            assert!(missing > 0);
            // Even the unprobed silhouette must follow the camera ray.
            // A jump to a cell centre (or the origin) produces grid steps.
            let (sin, cos) = angle.to_radians().sin_cos();
            let mut boundary_samples = 0;
            for (i, &[x, y, z, w]) in raw.iter().enumerate() {
                if w >= -1e-5 {
                    continue;
                }
                let px = (cos * x - sin * z + 1.) * 0.5 * size as f32;
                let py = (1. - y) * 0.5 * size as f32;
                assert!((px - (i as u32 % size) as f32 - 0.5).abs() < 0.002);
                assert!((py - (i as u32 / size) as f32 - 0.5).abs() < 0.002);
                boundary_samples += 1;
            }
            assert!(boundary_samples > 0);
            let black = raw.iter().zip(&pixels).filter(|(p, c)| p[3] != 0. && c.max_element() == 0.).count();
            println!("{missing} boundary pixels, {black} black foreground pixels");
            assert_eq!(black, 0);
            if angle == 0. {
                crate::benchmarks::save(&out.join(format!("mesh-preview-{size}.png")), size, pixels.iter().copied())
                    .unwrap();
            }
            shots.push(Shot { ms, pixels });
        }
        let panels: Vec<_> = shots
            .iter()
            .enumerate()
            .map(|(i, shot)| Caption {
                shot,
                title: ["Front", "20 degrees", "40 degrees"][i],
                detail: format!("{size} x {size}    /    scatter + surface    /    wall"),
            })
            .collect();
        strip::write(&out.join(format!("mesh-preview-{size}-strip.png")), size, &panels).unwrap();
    }
}
