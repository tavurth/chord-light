//! The nine refractive indices and sphere positions on the optical bench.
use super::studio::PITCH;
use glam::Vec3;
pub(crate) const INDICES: [f32; 9] = [1.00, 1.10, 1.33, 1.46, 1.52, 1.70, 1.90, 2.10, 2.42];
pub(crate) const R: f32 = 0.278;
pub(crate) fn centres() -> [Vec3; 9] {
    std::array::from_fn(|i| Vec3::new((i % 3) as f32 - 1., 1. - (i / 3) as f32, 0.) * PITCH)
}
