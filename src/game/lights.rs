//! Analytic paths sampled on the simulation clock. Shuffle changes the seed.
use super::{BOUNDS, STEP};
use crate::scene::medium::Rng;
use glam::Vec3;

const COLORS: [Vec3; 3] = [Vec3::new(0.035, 0.65, 1.), Vec3::new(1., 0.18, 0.05), Vec3::new(0.55, 0.08, 1.)];
pub(super) const COUNT: usize = COLORS.len() * 2;

pub(super) fn sample(seed: u32, ticks: u64) -> [(Vec3, f32, Vec3); COUNT] {
    let mut rng = Rng(seed ^ 0x518acf34);
    let t = ticks as f64 * f64::from(STEP);
    std::array::from_fn(|i| {
        let color = COLORS[i % COLORS.len()];
        let radius = 1.15 + 0.4 * rng.next();
        let mut wave = |base: f64| {
            let phase = f64::from(rng.next()) * std::f64::consts::TAU;
            (phase + t * (base + 0.17 * f64::from(rng.next()))).sin() as f32
        };
        let side = (i % COLORS.len()) as f32 - 1.;
        let room = if i < COLORS.len() { 0. } else { 2. * BOUNDS.z };
        let p = Vec3::new(
            side * 3. + 3.3 * wave(0.29),
            BOUNDS.y * 0.5 + (BOUNDS.y * 0.5 - radius) * wave(0.51),
            room + (BOUNDS.z - radius) * wave(0.22),
        );
        (p, radius, color)
    })
}
