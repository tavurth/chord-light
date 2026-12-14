//! Headless compute comparison for the 128-cubed cloud. No presentation.
use super::{beams::camera_rays, motion::Grid, Volume};
use std::time::Instant;
use wgpu::{util::DeviceExt, *};

fn read(device: &Device, queue: &Queue, source: &Buffer) -> Vec<u32> {
    let staging = device.create_buffer(&BufferDescriptor {
        label: None,
        size: source.size(),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(source, 0, &staging, 0, source.size());
    queue.submit([encoder.finish()]);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device.poll(PollType::wait_indefinitely()).unwrap();
    let data = staging.slice(..).get_mapped_range().unwrap();
    bytemuck::cast_slice(&data).to_vec()
}
fn experiment(device: &Device, queue: &Queue, name: &str, v: Volume) {
    const COUNT: usize = 65536;
    assert_eq!(v.n, 128);
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(include_str!("beams.wgsl").into()),
    });
    let storage = |size| {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    };
    let rays = storage(48 * COUNT as u64);
    let output = storage(32 * COUNT as u64);
    let grid = device.create_buffer_init(&util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&Grid::build(&v).sums),
        usage: BufferUsages::STORAGE,
    });
    let raw: Vec<u16> = v.data.iter().flat_map(|s| s.to_array().map(|x| half::f16::from_f32(x).to_bits())).collect();
    let field = device.create_texture_with_data(
        queue,
        &TextureDescriptor {
            label: None,
            size: Extent3d { width: 128, height: 128, depth_or_array_layers: 128 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&raw),
    );
    let view = field.create_view(&Default::default());
    let sampler = device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..Default::default()
    });
    let passes = ["baseline", "beams", "replay", "coarse", "predict8", "predict4", "fine4"].map(|entry| {
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        });
        let mut entries = vec![
            BindGroupEntry { binding: 0, resource: rays.as_entire_binding() },
            BindGroupEntry { binding: 1, resource: output.as_entire_binding() },
            BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&view) },
            BindGroupEntry { binding: 3, resource: BindingResource::Sampler(&sampler) },
        ];
        if entry != "baseline" && entry != "replay" {
            entries.push(BindGroupEntry { binding: 4, resource: grid.as_entire_binding() });
        }
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        (pipeline, group)
    });
    let run = |which: usize, repeats: usize| {
        let start = Instant::now();
        let mut encoder = device.create_command_encoder(&Default::default());
        let (pipeline, group) = &passes[which];
        for _ in 0..repeats {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(COUNT as u32 / 64, 1, 1);
        }
        queue.submit([encoder.finish()]);
        device.poll(PollType::wait_indefinitely()).unwrap();
        start.elapsed().as_secs_f64() * 1e3 / repeats as f64
    };
    let bands = v.bands();
    for (width, inside) in [(256, false), (256, true), (1024, false)] {
        let batch = camera_rays(v.n, width, inside);
        assert_eq!(batch.len(), COUNT);
        let inputs = |full: bool| {
            batch
                .iter()
                .map(|&r| {
                    let (a, b) = if full { (0, r.len.ceil() as usize) } else { r.span(&bands) };
                    [
                        r.p.extend(r.len).to_array().map(f32::to_bits),
                        r.step.extend(0.).to_array().map(f32::to_bits),
                        [a as u32, b as u32, 0, 0],
                    ]
                })
                .collect::<Vec<_>>()
        };
        let mut samples = [0u64; 8];
        let mut misses = [0usize; 3];
        let mut reference = Vec::new();
        let mut clipped = inputs(false);
        for (i, mode) in [0, 0, 1, 2, 3, 4, 5, 6].into_iter().enumerate() {
            if i == 0 {
                queue.write_buffer(&rays, 0, bytemuck::cast_slice(&inputs(true)));
            } else {
                queue.write_buffer(&rays, 0, bytemuck::cast_slice(&clipped));
            }
            run(mode, 1);
            let result = read(device, queue, &output);
            if i == 2 {
                for (r, s) in clipped.iter_mut().zip(result.as_chunks::<8>().0) {
                    r[2][2] = s[6];
                }
            }
            let values: Vec<_> = result
                .as_chunks::<8>()
                .0
                .iter()
                .map(|s| {
                    samples[i] += s[5] as u64;
                    if i >= 5 {
                        misses[i - 5] += (s[6] >> 31) as usize;
                    }
                    [s[0], s[1], s[2], s[3], s[4]]
                })
                .collect();
            if i == 0 {
                reference = values;
            } else {
                let changed = values.iter().zip(&reference).filter(|(x, y)| x != y).count();
                assert_eq!(changed, 0, "{name} width={width} inside={inside} mode={i}");
            }
        }
        assert_eq!(samples[2], samples[3]);
        let mut times = [[0.; 15]; 7];
        for round in 0..18 {
            for j in 0..7 {
                let i = (round + j) % 7;
                let ms = run(i, 32);
                if round >= 3 {
                    times[i][round - 3] = ms;
                }
            }
        }
        let [a, b, c, d, e, f, g] = times.map(|mut t| {
            t.sort_by(f64::total_cmp);
            t[7]
        });
        println!(
            "{name} width={width} inside={inside} samples {samples:?} bands {a:.4} ms beams {b:.4} ms replay {c:.4} ms coarse {d:.4} ms predict8 {e:.4} ms predict4 {f:.4} ms fine4 {g:.4} ms misses {misses:?}"
        );
    }
}
pub(super) fn bench() {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
        power_preference: PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .unwrap();
    let info = adapter.get_info();
    println!("{} {:?}", info.name, info.backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor::default())).unwrap();
    experiment(&device, &queue, "bunny", super::bunny());
    experiment(&device, &queue, "sheets", super::synthetic(128, |x, _, _| x == 8 || x == 119));
    experiment(&device, &queue, "dense", super::synthetic(128, |_, _, _| true));
}
