//! Bracket a whole batch. Avoid attributing adjacent overlapping
//! render/compute stage timestamps to individual passes on Metal.
use super::pipeline::Passes;
use std::{error::Error, time::Instant};
use wgpu::*;

pub struct Timer {
    pub device: Device,
    pub queue: Queue,
    stamps: Option<(QuerySet, Buffer)>,
}

impl Timer {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        let features = adapter.features() & Features::TIMESTAMP_QUERY;
        println!("adapter {} {:?} {:?} {features:?}", info.name, info.backend, info.device_type);
        let (device, queue) = pollster::block_on(
            adapter.request_device(&DeviceDescriptor { required_features: features, ..Default::default() }),
        )?;
        let stamps = features.contains(Features::TIMESTAMP_QUERY).then(|| {
            let set = device.create_query_set(&QuerySetDescriptor { label: None, ty: QueryType::Timestamp, count: 2 });
            let buffer = device.create_buffer(&BufferDescriptor {
                label: None,
                size: 16,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            (set, buffer)
        });
        Ok(Self { device, queue, stamps })
    }

    pub fn read<T: bytemuck::Pod>(&self, source: &Buffer) -> Vec<T> {
        let staging = self.device.create_buffer(&BufferDescriptor {
            label: Some("benchmark readback"),
            size: source.size(),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(source, 0, &staging, 0, source.size());
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        staging.slice(..).map_async(MapMode::Read, move |r| sender.send(r).unwrap());
        self.device.poll(PollType::wait_indefinitely()).unwrap();
        receiver.recv().unwrap().unwrap();
        let mapped = staging.slice(..).get_mapped_range().unwrap();
        bytemuck::cast_slice(&mapped).to_vec()
    }

    pub fn measure(&self, name: &str, passes: &Passes, full: bool) -> f64 {
        self.measure_batch(name, if full { 8 } else { 32 }, |encoder, first, end| {
            passes.encode(encoder, full, first, end)
        })
    }

    pub fn measure_batch(
        &self,
        name: &str,
        count: usize,
        encode: impl Fn(&mut CommandEncoder, Option<&QuerySet>, Option<&QuerySet>),
    ) -> f64 {
        let mut gpu = Vec::new();
        let mut wall = Vec::new();
        let mut singles = Vec::new();
        let set = self.stamps.as_ref().map(|(set, _)| set);
        for batch in 0..11 {
            let start = Instant::now();
            let mut encoder = self.device.create_command_encoder(&Default::default());
            for i in 0..count {
                encode(&mut encoder, set.filter(|_| i == 0), set.filter(|_| i == count - 1));
            }
            if let Some((set, buffer)) = &self.stamps {
                encoder.resolve_query_set(set, 0..2, buffer, 0);
            }
            self.queue.submit([encoder.finish()]);
            self.device.poll(PollType::wait_indefinitely()).unwrap();
            let elapsed = start.elapsed().as_secs_f64() * 1e3 / count as f64;
            if batch < 2 {
                continue;
            }
            wall.push(elapsed);
            if let Some((_, buffer)) = &self.stamps {
                let t = self.read::<u64>(buffer);
                if t[0] > 0 && t[1] > t[0] {
                    gpu.push((t[1] - t[0]) as f64 * self.queue.get_timestamp_period() as f64 * 1e-6 / count as f64);
                }
            }
        }
        // Also measure one submission and wait per invocation. This
        // includes the CPU and driver cost paid without batching.
        for _ in 0..9 {
            let start = Instant::now();
            let mut encoder = self.device.create_command_encoder(&Default::default());
            encode(&mut encoder, None, None);
            self.queue.submit([encoder.finish()]);
            self.device.poll(PollType::wait_indefinitely()).unwrap();
            singles.push(start.elapsed().as_secs_f64() * 1e3);
        }
        singles.sort_by(f64::total_cmp);
        gpu.sort_by(f64::total_cmp);
        wall.sort_by(f64::total_cmp);
        let ms = wall[wall.len() / 2];
        println!(
            "{name} median single {:.5} ms, batch wall {ms:.5} ms/pass ({count}/batch), GPU ms {gpu:.5?}",
            singles[4]
        );
        // Use the same statistic on adapters with and without timestamps.
        singles[4]
    }
}
