use glam::{Vec2, Vec3};
use std::f32::consts::TAU;
pub const BOUNCES: usize = 6;
const PRIME: [u32; 2 + 4 * BOUNCES] =
    [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97, 101];
pub type Sample = [Vec2; PRIME.len() / 2];

pub fn halton(mut n: u32, base: u32) -> f32 {
    let mut weight = 1.;
    let mut value = 0.;
    while n != 0 {
        weight /= base as f32;
        value += (n % base) as f32 * weight;
        n /= base;
    }
    value
}

// Rotate the low-discrepancy sequence independently per pixel. No shared
// RNG state, so worker count and scheduling do not change the image.
pub fn rotation(pixel: usize) -> Sample {
    let mut next = generator(pixel);
    std::array::from_fn(|_| Vec2::new(next(), next()))
}

pub fn film_shift(pixel: usize) -> Vec2 {
    let mut next = generator(pixel);
    Vec2::new(next(), next())
}

fn generator(pixel: usize) -> impl FnMut() -> f32 {
    let mut seed = pixel as u32;
    move || {
        seed = seed.wrapping_add(0x9e3779b9);
        let mut h = seed;
        h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
        ((h ^ (h >> 16)) >> 8) as f32 / 16777216.
    }
}

pub fn hemisphere(n: Vec3, uv: Vec2) -> Vec3 {
    let (s, c) = (TAU * uv.y).sin_cos();
    let u = n.any_orthonormal_vector();
    n * (1. - uv.x).sqrt() + (c * u + s * n.cross(u)) * uv.x.sqrt()
}

pub fn sequence(samples: u32) -> Vec<Sample> {
    (1..=samples)
        .map(|n| std::array::from_fn(|j| Vec2::new(halton(n, PRIME[2 * j]), halton(n, PRIME[2 * j + 1]))))
        .collect()
}
