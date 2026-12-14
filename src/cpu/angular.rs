//! A bounded 3D origin and two angular coordinates address one mask.
//! Each ray bundle keeps a conservative set of potential intersections.
//! A clear parent settles all descendants. No tree walk in the renderer.
use crate::scene::gallery::Gallery;
use glam::Vec3;
use rayon::prelude::*;

const SIDE: usize = 8;
const ANGLE: usize = 8;
const CELLS: usize = SIDE * SIDE * SIDE;

pub trait RayIndex {
    fn candidates(&self, p: Vec3, d: Vec3) -> u32;
}

// All objects in this gallery lie in the unit box. A ray stops at its
// first wall, even when the wall itself is a mirror.
impl RayIndex for crate::shared::segments::Tree {
    fn candidates(&self, p: Vec3, d: Vec3) -> u32 {
        let far = Vec3::select(d.cmpeq(Vec3::ZERO), Vec3::splat(f32::INFINITY), (d.signum() - p) / d);
        let mut ids = 0;
        self.visit(p, p + d * far.min_element(), &mut |id| ids |= 1u32 << id);
        ids
    }
}

pub struct Index {
    masks: Vec<u32>,
}

struct Bundle {
    axis: usize,
    sign: f32,
    slopes: [(f32, f32); 2],
}

impl Bundle {
    fn fill(&self, scene: &Gallery, start: [usize; 3], side: usize, mut mask: u32, dst: &mut [u32]) {
        let scale = 2. / SIDE as f32;
        let lo = Vec3::from_array(start.map(|v| v as f32 * scale - 1.));
        let hi = lo + side as f32 * scale;
        let mut todo = mask;
        while todo != 0 {
            let j = todo.trailing_zeros();
            todo &= todo - 1;
            let object = &scene.objects[j as usize];
            let half = object.extent() + 0.0001;
            let a = object.centre - half - hi;
            let b = object.centre + half - lo;
            let t0 = (if self.sign > 0. { a[self.axis] } else { -b[self.axis] }).max(0.);
            let t1 = if self.sign > 0. { b[self.axis] } else { -a[self.axis] };
            // The dominant axis travels one metre per unit t. For a
            // transverse slope interval the extrema are at its corners.
            let miss = t1 < t0
                || self.slopes.iter().enumerate().any(|(k, &(u, v))| {
                    let ax = (self.axis + 1 + k) % 3;
                    (u * t0).min(u * t1) > b[ax] || (v * t0).max(v * t1) < a[ax]
                });
            if miss {
                mask &= !(1 << j);
            }
        }
        if mask == 0 {
            return;
        }
        if side == 1 {
            dst[start[0] + SIDE * (start[1] + SIDE * start[2])] = mask;
            return;
        }
        for child in 0..8 {
            let sub = std::array::from_fn(|k| start[k] + ((child >> k) & 1) * (side / 2));
            self.fill(scene, sub, side / 2, mask, dst);
        }
    }
}

impl Index {
    pub fn build(scene: &Gallery) -> Self {
        assert!(scene.objects.len() < 32);
        let mut masks = vec![0; 6 * ANGLE * ANGLE * CELLS];
        masks.par_chunks_mut(CELLS).enumerate().for_each(|(tile, dst)| {
            let face = tile / (ANGLE * ANGLE);
            let range = |i: usize| (2. * i as f32 / ANGLE as f32 - 1., 2. * (i + 1) as f32 / ANGLE as f32 - 1.);
            let bundle = Bundle {
                axis: face / 2,
                sign: if face % 2 == 0 { 1. } else { -1. },
                slopes: [range(tile % ANGLE), range(tile / ANGLE % ANGLE)],
            };
            bundle.fill(scene, [0; 3], SIDE, (1 << scene.objects.len()) - 1, dst);
        });
        Self { masks }
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self) + self.masks.capacity() * size_of::<u32>()
    }
}

impl RayIndex for Index {
    #[inline]
    fn candidates(&self, p: Vec3, d: Vec3) -> u32 {
        let coord = |v: f32, n: usize| (((v + 1.) * (n as f32 * 0.5)) as u32).min(n as u32 - 1) as usize;
        let norm = d.abs().max_element();
        let axis = if d.x.abs() == norm {
            0
        } else if d.y.abs() == norm {
            1
        } else {
            2
        };
        let face = axis * 2 + usize::from(d[axis] < 0.);
        let u = coord(d[(axis + 1) % 3] / norm, ANGLE);
        let v = coord(d[(axis + 2) % 3] / norm, ANGLE);
        let page = u + ANGLE * (v + ANGLE * face);
        self.masks[page * CELLS + coord(p.x, SIDE) + SIDE * (coord(p.y, SIDE) + SIDE * coord(p.z, SIDE))]
    }
}
