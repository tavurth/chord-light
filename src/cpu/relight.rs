//! Four RGB lighting circuits. A path can hit a blend (e.g. the halo).
//! At a fixed view, integrate the response to each circuit separately.
//! Only the lamp powers and colours can change after integration.
use crate::benchmarks::strip::{self, Caption, Shot};
use crate::cpu::angular::Index;
use crate::scene::gallery::Gallery;
use glam::{Vec3, Vec4};
use rayon::prelude::*;
use std::{error::Error, hint::black_box, path::Path, time::Instant};

pub type Lights = [Vec3; 4]; // left, right, key, fill
pub const STUDIO: Lights =
    [Vec3::new(3.9, 0.85, 0.19), Vec3::new(0.032, 1.72, 2.8), Vec3::ONE, Vec3::new(0.08, 0.126, 0.22)];
const DUSK: Lights = [
    Vec3::new(0.26, 0.057, 2.7),
    Vec3::new(3.6, 0.09, 0.27),
    Vec3::new(0.71, 0.31, 0.15),
    Vec3::new(0.03, 0.023, 0.11),
];
const DAY: Lights = [Vec3::splat(0.2), Vec3::ZERO, Vec3::new(2.1, 1.9, 1.64), Vec3::new(0.79, 0.96, 1.35)];

pub struct Beam {
    pub gain: Vec3,
    pub weights: Vec4,
}

impl Beam {
    pub fn rgb(self, lamps: Lights) -> Vec3 {
        let w = self.weights;
        self.gain * (lamps[0] * w.x + lamps[1] * w.y + lamps[2] * w.z + lamps[3] * w.w)
    }
}

#[derive(Default)]
struct Response([Vec3; 4]);

impl Response {
    fn add(&mut self, beam: Beam) {
        for (dst, weight) in self.0.iter_mut().zip(beam.weights.to_array()) {
            *dst += beam.gain * weight;
        }
    }

    fn rgb(&self, lamps: Lights) -> Vec3 {
        self.0[0] * lamps[0] + self.0[1] * lamps[1] + self.0[2] * lamps[2] + self.0[3] * lamps[3]
    }
}

impl std::ops::Div<f32> for Response {
    type Output = Self;
    fn div(self, samples: f32) -> Self {
        Self(self.0.map(|rgb| rgb / samples))
    }
}

fn relight(field: &[Response], lamps: Lights) -> Vec<Vec3> {
    field.par_iter().map(|p| p.rgb(lamps)).collect()
}

fn measure(field: &[Response], lamps: Lights) -> Shot {
    Shot::median(|| relight(field, black_box(lamps)))
}

pub fn compare(scene: &Gallery, index: &Index, out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    let field = scene.integrate(Some(index), size as usize, samples, false, Response::add);
    let bake = start.elapsed().as_secs_f64() * 1e3;
    let full = Shot::time(|| scene.lit(None, size as usize, samples, false, DUSK));
    let studio = measure(&field, STUDIO);
    let dusk = measure(&field, DUSK);
    let day = measure(&field, DAY);
    let mut peak = 0f32;
    let mut total = 0f64;
    for (a, b) in full.pixels.iter().zip(&dusk.pixels) {
        let delta = (*a - *b).abs();
        peak = peak.max(delta.max_element());
        total += delta.element_sum() as f64;
    }
    println!("gallery response bake {bake:.3} ms after index, {} bytes, full dusk {:.3} ms, median studio {:.4} ms, dusk {:.4} ms, day {:.4} ms, linear RGB MAE {:.9}, max {peak:.9}",
        size_of_val(&field) + field.capacity() * size_of::<Response>(), full.ms, studio.ms, dusk.ms, day.ms,
        total / (3 * field.len()) as f64);
    let detail = format!("{samples} spp    /    median of 11 updates");
    strip::write(
        &out.join("gallery-relight-strip.png"),
        size,
        &[
            Caption {
                shot: &studio,
                title: "Studio",
                detail: format!("{samples} spp    /    bake {bake:.2} ms after index"),
            },
            Caption { shot: &full, title: "Dusk, retraced", detail: format!("{samples} spp    /    full scan") },
            Caption { shot: &dusk, title: "Dusk, relit", detail: detail.clone() },
            Caption { shot: &day, title: "Day, relit", detail },
        ],
    )
}

#[test]
fn light_changes_match_retracing() {
    let scene = Gallery::default();
    let index = Index::build(&scene);
    // Exercise a partial tile at the film edges too.
    let field = scene.integrate(Some(&index), 73, 32, false, Response::add);
    for lamps in [DAY, DUSK, STUDIO, [Vec3::ZERO; 4]] {
        let full = scene.lit(None, 73, 32, false, lamps);
        for (a, b) in full.iter().zip(relight(&field, lamps)) {
            assert!(a.abs_diff_eq(b, 0.000005), "{a:?} vs {b:?}");
        }
    }
}
