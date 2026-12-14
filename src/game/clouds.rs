//! The same cloud texture is shared by all instances, including reflections.
//! These are media only. Neither the ball solver nor player contact sees them.
use super::gallery::{BYTES, SIZE};
use glam::Vec3;

pub(super) struct Cloud {
    pub centre: Vec3,
    pub size: f32,
    pub yaw: f32,
    pub dusk: f32,
}

pub(super) const CLOUDS: [Cloud; 5] = [
    Cloud { centre: Vec3::new(3.1, 1.94, -2.1), size: 3.55, yaw: -0.72, dusk: 0.05 },
    Cloud { centre: Vec3::new(-3.9, 2.05, 19.4), size: 3.75, yaw: 2.55, dusk: 0.89 },
    Cloud { centre: Vec3::new(3.65, 1.8, 21.1), size: 3.1, yaw: -2.4, dusk: 0.15 },
    Cloud { centre: Vec3::new(-2.13, 1.66, 33.1), size: 2.58, yaw: 2.46, dusk: 0.24 },
    Cloud { centre: Vec3::new(2.08, 1.8, 33.15), size: 2.87, yaw: -2.58, dusk: 0.79 },
];

const _: () = assert!(CLOUDS.len() <= 32);

// Project four horizontal bands onto XZ while decoding the shared asset.
// The extra texel on either side covers the trilinear footprint.
pub(super) type Support = [[f32; 4]; 5];
thread_local! {
    pub(crate) static SUPPORT: std::cell::Cell<Support> = const { std::cell::Cell::new([
        [0.;4], [1.;4], [0.;4], [1.;4], [0.;4]
    ]) };
}

fn support(bytes: &[u8]) -> Support {
    let mut bounds = [[1.; 4], [0.; 4], [1.; 4], [0.; 4], [1. / SIZE as f32; 4]];
    for (row, masks) in bytes.chunks_exact(SIZE / 8).enumerate() {
        let Some(a) = masks.iter().position(|&m| m != 0) else { continue };
        let b = masks.iter().rposition(|&m| m != 0).unwrap();
        let x0 = a * 8 + masks[a].trailing_zeros() as usize;
        let x1 = b * 8 + 7 - masks[b].leading_zeros() as usize;
        let band = (row % SIZE) * 4 / SIZE;
        let z = (row / SIZE) as f32;
        let n = SIZE as f32;
        bounds[0][band] = bounds[0][band].min((x0 as f32 - 0.5) / n);
        bounds[1][band] = bounds[1][band].max((x1 as f32 + 1.5) / n);
        bounds[2][band] = bounds[2][band].min((z - 0.5) / n);
        bounds[3][band] = bounds[3][band].max((z + 1.5) / n);
    }
    bounds
}

// One occupancy bit per voxel, then little-endian RGBA16F in set-bit order.
pub(crate) fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    let (masks, mut packed) = bytes.split_at_checked(BYTES / 8)?;
    let mut dense = vec![0; BYTES * 8];
    for (block, &bits) in dense.chunks_exact_mut(64).zip(masks) {
        let mut mask = bits;
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize * 8;
            let (texel, rest) = packed.split_at_checked(8)?;
            block[offset..offset + 8].copy_from_slice(texel);
            packed = rest;
            mask &= mask - 1;
        }
    }
    if !packed.is_empty() {
        return None;
    }
    SUPPORT.set(support(masks));
    Some(dense)
}
