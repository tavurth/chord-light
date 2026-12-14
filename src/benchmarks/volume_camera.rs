//! Orthographic yaw camera. All pixels down one screen column share the
//! same XZ path. Only the height and the background vary along the column.
use glam::{Vec3, Vec4};
use rayon::prelude::*;

pub(super) const SIDE: usize = 128;
const PLANE: usize = SIDE * SIDE;
const LAST: f32 = (SIDE - 1) as f32;

struct Step {
    rows: u128,
    base: usize,
    fx: f32,
    fz: f32,
}

impl Step {
    fn sample(&self, data: &[Vec4], y: usize, fy: f32) -> Vec4 {
        let i = self.base + y * SIDE;
        let row = |j: usize| data[j].lerp(data[j + 1], self.fx);
        let slice = |k| row(k).lerp(row(k + SIDE), fy);
        slice(i).lerp(slice(i + PLANE), self.fz)
    }
}

pub(super) fn render(
    data: &[Vec4],
    size: usize,
    direction: Vec3,
    depth: i32,
    origin: impl Fn(usize, usize) -> Vec3 + Sync,
    background: impl Fn(usize) -> Vec3,
) -> Vec<Vec3> {
    assert_eq!(data.len(), SIDE.pow(3));
    assert_eq!(direction.y, 0.);
    // One bit per height in each XZ column. The volume is premultiplied,
    // so zero opacity implies zero colour at every voxel.
    let mut masks = vec![0u128; PLANE];
    masks.par_chunks_mut(SIDE).zip(data.par_chunks(PLANE)).for_each(|(m, slice)| {
        for (y, row) in slice.chunks_exact(SIDE).enumerate() {
            for (bits, v) in m.iter_mut().zip(row) {
                if v.w > 0. {
                    *bits |= 1u128 << y;
                }
            }
        }
    });
    let rows: Vec<_> = (0..size).map(|j| (origin(0, j).y, background(j))).collect();
    let mut columns = vec![Vec3::ZERO; size * size];
    columns.par_chunks_mut(size).enumerate().for_each(|(x, column)| {
        let start = origin(x, 0);
        let mut steps = Vec::with_capacity((2 * depth) as usize);
        for t in -depth..depth {
            let p = start + direction * (t as f32 + 0.5);
            if !(0.0..=LAST).contains(&p.x) || !(0.0..=LAST).contains(&p.z) {
                continue;
            }
            let i = (p.x as usize).min(SIDE - 2);
            let k = (p.z as usize).min(SIDE - 2);
            let m = i + k * SIDE;
            // Include all eight corners of the trilinear footprint, even
            // where only a single neighbour touches a thin wisp.
            let bits = masks[m] | masks[m + 1] | masks[m + SIDE] | masks[m + SIDE + 1];
            if bits != 0 {
                steps.push(Step {
                    rows: bits | (bits >> 1),
                    base: i + k * PLANE,
                    fx: p.x - i as f32,
                    fz: p.z - k as f32,
                });
            }
        }
        for (pixel, &(height, sky)) in column.iter_mut().zip(&rows) {
            let mut through = 1.;
            let mut colour = Vec3::ZERO;
            if (0.0..=LAST).contains(&height) {
                let y = (height as usize).min(SIDE - 2);
                let fy = height - y as f32;
                let bit = 1u128 << y;
                for step in &steps {
                    if step.rows & bit != 0 {
                        let v = step.sample(data, y, fy);
                        colour += v.truncate() * through;
                        through *= 1. - v.w;
                    }
                }
            }
            *pixel = colour + sky * through;
        }
    });
    let mut pixels = vec![Vec3::ZERO; size * size];
    pixels.par_chunks_mut(size).enumerate().for_each(|(y, row)| {
        for (pixel, column) in row.iter_mut().zip(columns.chunks_exact(size)) {
            *pixel = column[y];
        }
    });
    pixels
}
