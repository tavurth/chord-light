//! CPU renders never block the event loop. Each job owns a channel so
//! a late band from an old camera cannot enter a new frame.
use super::{scenes::Scene, Mode};
use crate::shared::film::TILE;
use crate::{cpu::shells as cpu, reference::shells as reference};
use glam::Mat3;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
    Arc,
};

pub(super) struct Band {
    pub first: usize,
    pub pixels: Vec<[u8; 4]>,
    pub samples: usize,
}

pub(super) struct Job {
    pub receiver: Receiver<Band>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Job {
    pub fn start(scene: Arc<Scene>, mode: Mode, angle: f32, size: usize, finished: usize, has_preview: bool) -> Self {
        let (sender, receiver) = mpsc::sync_channel(2);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let cancelled = || flag.load(Ordering::Relaxed);
            let mut bench = scene.bench.clone();
            bench.camera = Some(Mat3::from_rotation_y(angle.to_radians()));
            let full = bench.film.len();
            // Give immediate feedback, then replace the whole first pass
            // with the requested estimator, including its full per-pixel cache.
            let preview = (!has_preview && full > 1).then_some((1, 0, size));
            for (samples, start, rows) in
                preview.into_iter().chain([(full, finished, if full == 1 { size } else { 16 * TILE })])
            {
                let mut frame = bench.clone();
                frame.film.truncate(samples);
                for first in (start..size).step_by(rows) {
                    if cancelled() {
                        return;
                    }
                    let range = first..(first + rows).min(size);
                    let rgb = match mode {
                        Mode::Cpu => cpu::render_rows(&frame, &scene.grid, &scene.field, size, range, cancelled),
                        Mode::Reference => reference::render_rows(&frame, size, range, cancelled),
                        Mode::Gpu => unreachable!("GPU preview has no CPU job"),
                    };
                    if cancelled() {
                        return;
                    }
                    let pixels = rgb
                        .into_iter()
                        .map(|v| {
                            let [r, g, b] = v.to_array().map(crate::benchmarks::display);
                            [r, g, b, 255]
                        })
                        .collect();
                    if sender.send(Band { first, pixels, samples }).is_err() {
                        return;
                    }
                }
            }
        });
        Self { receiver, cancel }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cpu::shells::transfer::Method,
        scene::{models::Model, shells::JADE},
        shared::shells::View,
    };

    #[test]
    fn camera_bands_match_both_offline_renderers() {
        let scene = Scene::new("test".into(), Model::fixtures(), 3).unwrap();
        let size = 137;
        let mut bench = scene.bench.clone();
        bench.camera = Some(Mat3::from_rotation_y((-0.4_f32).to_degrees().to_radians()));
        for mode in [Mode::Cpu, Mode::Reference] {
            let job = Job::start(scene.clone(), mode, (-0.4_f32).to_degrees(), size, 0, false);
            let first = job.receiver.recv().unwrap();
            assert_eq!((first.samples, first.pixels.len()), (1, size * size));
            let mut result = Vec::new();
            for band in job.receiver.iter() {
                assert_eq!(band.first * size, result.len());
                assert_eq!(band.samples, 3);
                result.extend(band.pixels);
            }
            let view = View { bench: &bench, method: Method::Sample, grid: None, albedo: Some(JADE), light: None };
            let expected = if mode == Mode::Reference {
                view.scalar(size)
            } else {
                crate::cpu::bundles::draw(
                    &View { method: Method::Reuse, grid: Some(&scene.grid), light: Some(&scene.field), ..view },
                    size,
                )
                .0
            };
            assert_eq!(result.len(), expected.len());
            for (i, (actual, p)) in result.iter().zip(expected).enumerate() {
                assert_eq!(actual[..3], p.to_array().map(crate::benchmarks::display), "pixel {i}");
            }
        }
    }
}
