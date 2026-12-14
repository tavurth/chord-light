//! One signed distance volume, instanced for both collision and rendering.
use super::BOUNDS;
use glam::Vec3;

pub(crate) const SIZE: usize = 128;
pub(crate) const BYTES: usize = SIZE * SIZE * SIZE;
// Covers the scan plus a voxel diagonal for trilinear interpolation.
// The regression test in game::tests checks every texel that can produce a hit.
pub(super) const RADIUS: f32 = 0.65;
pub(super) const DOOR: f32 = 3. * BOUNDS.z;
pub(super) const BACK: f32 = 5. * BOUNDS.z;

// Keep Stanford's separately licensed data outside the executables.
thread_local! {
    pub(crate) static FIELD: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(load());
}

#[cfg(target_arch = "wasm32")]
fn load() -> Vec<u8> {
    // Filled once by arena.js before the first frame.
    vec![0; BYTES]
}

#[cfg(not(target_arch = "wasm32"))]
fn load() -> Vec<u8> {
    let path = "docs/models/stanford-bunny.sdf";
    let bytes = std::fs::read(path)
        .or_else(|_| std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)))
        .expect("Missing docs/models/stanford-bunny.sdf");
    assert_eq!(bytes.len(), BYTES, "Invalid distance field size");
    bytes
}

pub(super) struct Statue {
    pub centre: Vec3,
    pub size: f32,
    pub yaw: f32,
    pub finish: Finish,
}

#[derive(Clone, Copy)]
pub(super) enum Finish {
    Jade,
    Painted,
    Glass(f32),
}

use Finish::*;

const fn statue(x: f32, z: f32, size: f32, yaw: f32, finish: Finish) -> Statue {
    // The scan spans 118 of the 128 texels vertically. Seat the feet just below the floor.
    Statue { centre: Vec3::new(x, size * 0.45, DOOR + z), size, yaw, finish }
}

pub(super) const STATUES: [Statue; 7] = [
    statue(-4.85, 4.4, 4.6, -3.05, Jade),
    statue(4.9, 4.7, 4.9, -1.55, Glass(1.46)),
    statue(-5.15, 10., 4.4, -3.75, Glass(1.33)),
    statue(0., 10.7, 6.5, -2.82, Painted),
    statue(5.35, 10., 4.25, -0.8, Jade),
    statue(-4.2, 15.25, 4.5, -2.85, Jade),
    statue(4.1, 15.25, 4.65, -1.9, Glass(1.67)),
];

// Same texel centres and trilinear interpolation as textureSampleLevel.
// Outside the volume, extend the positive border by the distance to the box.
fn distance(field: &[u8], local: Vec3) -> f32 {
    let scale = SIZE as f32;
    let p = (local + Vec3::splat(0.5)) * scale - Vec3::splat(0.5);
    let q = p.clamp(Vec3::ZERO, Vec3::splat(scale - 1.));
    let [x, y, z] = q.as_uvec3().to_array().map(|v| (v as usize).min(SIZE - 2));
    let f = q - Vec3::new(x as f32, y as f32, z as f32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |i: usize| mix(field[i] as f32, field[i + 1] as f32, f.x);
    let plane = |k| {
        let i = x + SIZE * (y + SIZE * k);
        mix(row(i), row(i + SIZE), f.y)
    };
    ((mix(plane(z), plane(z + 1), f.z) - 127.5) / 8. + p.distance(q)) / scale
}

pub(super) fn contact(p: Vec3, radius: f32, horizontal: bool) -> Vec3 {
    if p.z < DOOR {
        return Vec3::ZERO;
    }
    FIELD.with_borrow(|field| {
        for s in &STATUES {
            let delta = p - s.centre;
            if delta.abs().max_element() > RADIUS * s.size + radius {
                continue;
            }
            let rotation = glam::Quat::from_rotation_y(s.yaw);
            let q = rotation.conjugate() * delta / s.size;
            let overlap = radius - distance(field, q) * s.size;
            if overlap > 0. {
                let gradient = |axis: Vec3| {
                    let h = axis / SIZE as f32;
                    distance(field, q + h) - distance(field, q - h)
                };
                let mut n = rotation * Vec3::new(gradient(Vec3::X), gradient(Vec3::Y), gradient(Vec3::Z));
                if horizontal {
                    n.y = 0.;
                }
                return n.normalize_or_zero() * overlap;
            }
        }
        Vec3::ZERO
    })
}
