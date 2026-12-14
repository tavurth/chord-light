//! Delta tracking inside a closed mesh. Propose collisions at the
//! maximum rate, then accept using the voxel at the proposed point.
use crate::shared::shells::Ray;
use glam::Vec3;
use std::f32::consts::TAU;

pub(crate) const SIDE: usize = 64;

pub(crate) const SCALE: f32 = SIDE as f32 * 0.5;
pub(crate) const CELLS: usize = SIDE * SIDE * SIDE;

pub(crate) fn address(p: Vec3) -> [usize; 3] {
    ((p + 1.) * SCALE).to_array().map(|v| (v as usize).min(SIDE - 1))
}

pub(crate) fn index([x, y, z]: [usize; 3]) -> usize {
    (z * SIDE + y) * SIDE + x
}

pub(crate) struct Medium {
    extinction: Vec<f32>,
    maximum: f32,
}

impl Medium {
    pub fn new(density: impl Fn(Vec3) -> f32) -> Self {
        let mut maximum = 0f32;
        let extinction = (0..SIDE.pow(3))
            .map(|i| {
                let xyz = [i, i / SIDE, i / (SIDE * SIDE)].map(|x| (x % SIDE) as f32);
                let p = (Vec3::from_array(xyz) + 0.5) * (2. / SIDE as f32) - 1.;
                let rate = density(p);
                assert!(rate.is_finite() && rate >= 0.);
                maximum = maximum.max(rate);
                rate
            })
            .collect();
        Self { extinction, maximum }
    }

    pub fn rate(&self, cell: usize) -> f32 {
        self.extinction[cell]
    }

    pub fn collision(&self, ray: Ray, end: f32, rng: &mut Rng) -> Option<Vec3> {
        if self.maximum == 0. {
            return None;
        }
        let mut t = 0.;
        loop {
            t -= rng.next().ln() / self.maximum;
            if t >= end {
                return None;
            }
            let p = ray.at(t);
            if rng.next() * self.maximum < self.extinction[index(address(p))] {
                return Some(p);
            }
        }
    }
}

pub(crate) struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e3779b9);
        let mut x = self.0;
        x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
        x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
        (((x ^ (x >> 16)) >> 9) as f32 + 0.5) / 8388608.
    }

    pub fn isotropic(&mut self) -> Vec3 {
        let z = self.next() * 2. - 1.;
        let (s, c) = (TAU * self.next()).sin_cos();
        let r = (1. - z * z).sqrt();
        Vec3::new(c * r, s * r, z)
    }
}

#[test]
fn through_two_layers_matches_beer_lambert() {
    let m = Medium::new(|p| if p.x < 0. { 0. } else { 2. });
    let mut rng = Rng(142);
    let ray = Ray { p: Vec3::NEG_X, d: Vec3::X };
    let trials = 100000;
    let mut escaped = 0;
    let mut mean = Vec3::ZERO;
    for _ in 0..trials {
        if let Some(p) = m.collision(ray, 1.5, &mut rng) {
            assert!((0.0..=0.5).contains(&p.x));
        } else {
            escaped += 1;
        }
        let d = rng.isotropic();
        assert!(d.is_normalized());
        mean += d;
    }
    assert!((escaped as f32 / trials as f32 - (-1f32).exp()).abs() < 0.005);
    assert!(mean.length() / (trials as f32) < 0.01);
}
