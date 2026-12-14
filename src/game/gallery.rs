//! Signed distance volumes, instanced for both collision and rendering.
use super::BOUNDS;
use glam::Vec3;

pub(crate) const SIZE: usize = 128;
pub(crate) const MODELS: usize = 3;
pub(crate) const BYTES: usize = SIZE * SIZE * SIZE;
// The shader accepts distances below 0.00065 (between codes 128
// and 129). Include one extra code and a full trilinear footprint.
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub bands: [[f32; 4]; 4],
    pub radius: f32,
}

impl Bounds {
    pub(super) fn scan(field: &[u8]) -> Self {
        assert_eq!(field.len(), BYTES);
        let half = SIZE as f32 * 0.5;
        let mut bands = [[half; 4], [-half; 4], [half; 4], [-half; 4]];
        let mut radius2 = 0f32;
        for (row, line) in field.chunks_exact(SIZE).enumerate() {
            let Some(first) = line.iter().position(|&d| d <= 129) else { continue };
            let last = line.iter().rposition(|&d| d <= 129).unwrap();
            let y = row % SIZE;
            let band = y * 4 / SIZE;
            let z = (row / SIZE) as f32 - half;
            let x0 = first as f32 - half;
            let x1 = last as f32 - half;
            bands[0][band] = bands[0][band].min(x0 - 1.);
            bands[1][band] = bands[1][band].max(x1 + 2.);
            bands[2][band] = bands[2][band].min(z - 1.);
            bands[3][band] = bands[3][band].max(z + 2.);
            // The farthest occupied centre in a row is an endpoint.
            let x = (x0 + 0.5).abs().max((x1 + 0.5).abs());
            radius2 = radius2.max(Vec3::new(x, y as f32 + 0.5 - half, z + 0.5).length_squared());
        }
        // Empty bands have zero width outside the cube.
        for i in 0..4 {
            if bands[0][i] > bands[1][i] {
                for row in &mut bands {
                    row[i] = half + 2.;
                }
            }
        }
        Self { bands, radius: (radius2.sqrt() + 3f32.sqrt() + 0.001) / SIZE as f32 }
    }
}

pub(super) const DOOR: f32 = 3. * BOUNDS.z;
pub(super) const BACK: f32 = 5. * BOUNDS.z;

// Keep Stanford's separately licensed data outside the executables.
thread_local! {
    static BOUNDS_CACHE: std::cell::Cell<Option<[Bounds; MODELS]>> = const { std::cell::Cell::new(None) };
    pub(crate) static FIELD: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(load());
}

pub(super) fn bounds() -> [Bounds; MODELS] {
    BOUNDS_CACHE.with(|cache| {
        if let Some(models) = cache.get() {
            return models;
        }
        let models =
            FIELD.with_borrow(|atlas| std::array::from_fn(|i| Bounds::scan(&atlas[i * BYTES..(i + 1) * BYTES])));
        cache.set(Some(models));
        models
    })
}

#[cfg(test)]
pub(crate) fn replace_fields(fields: Vec<u8>) -> Vec<u8> {
    assert_eq!(fields.len(), MODELS * BYTES);
    BOUNDS_CACHE.set(None);
    FIELD.replace(fields)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn upload_ptr() -> *mut u8 {
    BOUNDS_CACHE.set(None);
    FIELD.with_borrow_mut(|v| v.as_mut_ptr())
}

#[cfg(target_arch = "wasm32")]
fn load() -> Vec<u8> {
    // Filled once by arena.js before the first frame.
    vec![0; MODELS * BYTES]
}

#[cfg(not(target_arch = "wasm32"))]
fn load() -> Vec<u8> {
    let mut atlas = Vec::with_capacity(MODELS * BYTES);
    for path in ["docs/models/stanford-bunny.sdf", "docs/models/roman.sdf", "docs/models/bust.sdf"] {
        let bytes = std::fs::read(path)
            .or_else(|_| std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)))
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(bytes.len(), BYTES, "Invalid distance field size for {path}");
        atlas.extend(bytes);
    }
    atlas
}

#[derive(Clone, Copy)]
pub(super) struct Statue {
    pub model: usize,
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
    Statue { model: 0, centre: Vec3::new(x, size * 0.45, DOOR + z), size, yaw, finish }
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

pub(super) const DISPLAYS: [[Statue; 7]; MODELS] = {
    let mut roman = STATUES;
    roman[3].model = 1;
    roman[3].yaw = 0.2;
    let mut selene = STATUES;
    selene[3].model = 2;
    selene[3].yaw = 0.26;
    [STATUES, roman, selene]
};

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

pub(super) fn contact(p: Vec3, radius: f32, horizontal: bool, statues: &[Statue]) -> Vec3 {
    if p.z < DOOR {
        return Vec3::ZERO;
    }
    let models = bounds();
    FIELD.with_borrow(|atlas| {
        for s in statues {
            let delta = p - s.centre;
            if delta.abs().max_element() > models[s.model].radius * s.size + radius {
                continue;
            }
            let field = &atlas[s.model * BYTES..(s.model + 1) * BYTES];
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
