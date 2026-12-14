//! GPU resources are shared by every view. Only the camera uniform
//! changes during the orbit. No CPU visibility prepass.
use super::{Field, Medium, Vec3, JADE, SIDE};
use half::f16;
use std::time::Instant;
use wgpu::{util::DeviceExt, *};

pub struct Passes {
    pub camera: Buffer,
    pub volume: TextureView,
    pub sampler: Sampler,
    pub points: Buffer,

    pub size: u32,
    vertices: Buffer,
    count: u32,
    depths: [(RenderPipeline, BindGroup, TextureView); 2],
    prepare: (ComputePipeline, BindGroup),
    lookup: Option<(ComputePipeline, BindGroup, Buffer)>,
}

// Densify only the first-scatter budget. Each interior cell references
// the same eight original probes, including shared corners.
fn pack(field: &Field) -> (Vec<[u16; 4]>, Vec<u32>) {
    let w = SIDE + 1;
    let mut texels = vec![[0; 4]; w.pow(3)];
    let mut cells = vec![0; SIDE.pow(3)];
    for (i, cell) in cells.iter_mut().enumerate() {
        let Some(corners) = field.corners(i, 1) else { continue };
        *cell = 1;
        let base = i % SIDE + w * (i / SIDE % SIDE + w * (i / (SIDE * SIDE)));
        for (k, rgb) in corners.into_iter().enumerate() {
            let index = base + (k & 1) + w * ((k >> 1 & 1) + w * (k >> 2));
            texels[index] = rgb.extend(1.).to_array().map(|v| f16::from_f32(v).to_bits());
        }
    }
    (texels, cells)
}

impl Passes {
    pub fn new(
        device: &Device,
        queue: &Queue,
        triangles: &[[Vec3; 3]],
        field: &Field,
        medium: &Medium,
        size: u32,
        surface_view: bool,
    ) -> Self {
        let start = Instant::now();
        let (texels, cells) = pack(field);
        let density: Vec<_> = (0..SIDE.pow(3)).map(|i| f16::from_f32(medium.rate(i)).to_bits()).collect();
        let xyz: Vec<_> = triangles.iter().flatten().map(|p| p.to_array()).collect();
        println!(
            "pack {:.3} ms, texture {} bytes, cells {} bytes, vertices {} bytes",
            start.elapsed().as_secs_f64() * 1e3,
            texels.len() * 8,
            cells.len() * 4 + density.len() * 2,
            xyz.len() * 12
        );
        let start = Instant::now();
        let buffer = |label, usage, contents| {
            device.create_buffer_init(&util::BufferInitDescriptor { label: Some(label), usage, contents })
        };
        let vertices = buffer("triangles", BufferUsages::VERTEX, bytemuck::cast_slice(&xyz));
        let valid = buffer("probe validity", BufferUsages::STORAGE, bytemuck::cast_slice(&cells));
        let side = SIDE as u32;
        let volume_size = Extent3d { width: side, height: side, depth_or_array_layers: side };
        let rates = device.create_texture(&TextureDescriptor {
            label: Some("extinction"),
            size: volume_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: TextureFormat::R16Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            rates.as_image_copy(),
            bytemuck::cast_slice(&density),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 2), rows_per_image: Some(side) },
            volume_size,
        );
        let rates = rates.create_view(&Default::default());
        let width = SIDE as u32 + 1;
        let extent = Extent3d { width, height: width, depth_or_array_layers: width };
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("scattered light"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&texels),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(width) },
            extent,
        );
        queue.submit([]);
        device.poll(PollType::wait_indefinitely()).unwrap();
        println!("resource creation and upload {:.3} ms", start.elapsed().as_secs_f64() * 1e3);
        let volume = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let camera = device.create_buffer(&BufferDescriptor {
            label: Some("camera"),
            size: 32,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let storage = |label| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: u64::from(size).pow(2) * 16,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let points = storage("interior positions");

        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("volume lookup"),
            source: ShaderSource::Wgsl(include_str!("lookup.wgsl").into()),
        });
        let uniform = BindGroupEntry { binding: 0, resource: camera.as_entire_binding() };
        let depths = [Face::Back, Face::Front].map(|cull| {
            let view = device
                .create_texture(&TextureDescriptor {
                    label: Some("shell depth"),
                    size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: TextureFormat::Depth32Float,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            let pipe = device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("shell depths"),
                layout: None,
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[Some(VertexBufferLayout {
                        array_stride: 12,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &vertex_attr_array![0=>Float32x3],
                    })],
                },
                primitive: PrimitiveState { cull_mode: Some(cull), ..Default::default() },
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            });
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: std::slice::from_ref(&uniform),
            });
            (pipe, group, view)
        });
        let compute = |name, entries: &[BindGroupEntry]| {
            let pipe = device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            });
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some(name),
                layout: &pipe.get_bind_group_layout(0),
                entries,
            });
            (pipe, group)
        };
        let pos = BindGroupEntry { binding: 4, resource: points.as_entire_binding() };
        let prepare = compute(
            if surface_view { "prepare_surface" } else { "prepare" },
            &[
                uniform.clone(),
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&depths[0].2) },
                BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&depths[1].2) },
                BindGroupEntry { binding: 3, resource: valid.as_entire_binding() },
                BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&sampler) },
                BindGroupEntry { binding: 9, resource: BindingResource::TextureView(&rates) },
                pos.clone(),
            ],
        );
        // Surface shading reads the texture directly. Only the standalone
        // numerical comparison needs a second full-resolution buffer.
        let lookup = (!surface_view).then(|| {
            let result = storage("scattered RGB");
            let (pipe, group) = compute(
                "lookup",
                &[
                    uniform,
                    pos,
                    BindGroupEntry { binding: 5, resource: BindingResource::TextureView(&volume) },
                    BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&sampler) },
                    BindGroupEntry { binding: 7, resource: result.as_entire_binding() },
                ],
            );
            (pipe, group, result)
        });
        Self { camera, volume, sampler, points, size, vertices, count: xyz.len() as u32, depths, prepare, lookup }
    }

    pub fn result(&self) -> &Buffer {
        &self.lookup.as_ref().expect("lookup pass required").2
    }

    pub fn rotate(&self, queue: &Queue, degrees: f32) {
        let (s, c) = degrees.to_radians().sin_cos();
        queue.write_buffer(
            &self.camera,
            0,
            bytemuck::cast_slice(&[
                c,
                s,
                self.size as f32,
                SIDE as f32,
                JADE.x,
                JADE.y,
                JADE.z,
                crate::scene::shells::IOR,
            ]),
        );
    }

    pub fn prepare(&self, encoder: &mut CommandEncoder, begin: Option<&QuerySet>) {
        let groups = self.size.div_ceil(8);
        for (i, (pipe, group, depth)) in self.depths.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("nearest shell depths"),
                color_attachments: &[],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: begin.filter(|_| i == 0).map(|query_set| RenderPassTimestampWrites {
                    query_set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: None,
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.count, 0..1);
        }
        let mut pass =
            encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("prepare"), timestamp_writes: None });
        pass.set_pipeline(&self.prepare.0);
        pass.set_bind_group(0, &self.prepare.1, &[]);
        pass.dispatch_workgroups(groups, groups, 1);
    }

    pub fn encode(&self, encoder: &mut CommandEncoder, full: bool, begin: Option<&QuerySet>, end: Option<&QuerySet>) {
        let groups = self.size.div_ceil(8);
        if full {
            self.prepare(encoder, begin);
        }
        let first = begin.filter(|_| !full);
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("lookup"),
            timestamp_writes: first.or(end).map(|query_set| ComputePassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: first.map(|_| 0),
                end_of_pass_write_index: end.map(|_| 1),
            }),
        });
        let (pipe, group, _) = self.lookup.as_ref().expect("lookup pass required");
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
}
