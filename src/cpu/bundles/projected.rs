//! Factor a five-dimensional volume into two three-dimensional masks.
//! Each mask is an orthogonal projection onto (depth, transverse origin,
//! slope). Their intersection is conservative even when the two
//! projections would hit at different distances along the ray.
use crate::scene::gallery::{Gallery, Shape};
use glam::Vec3;
use rayon::prelude::*;

const BINS: usize = 32;
const PAGE: usize = BINS * BINS;
const TABLE: usize = PAGE * BINS;

pub(crate) struct Projected {
    masks: Vec<u32>,
}

// Support of a sphere or oriented box along the normal to a wedge edge.
fn reach(shape: Shape, normal: Vec3) -> f32 {
    match shape {
        Shape::Sphere(r) => r * normal.length(),
        Shape::Panel { rotation, half } => (rotation.transpose() * normal).abs().dot(half),
    }
}

impl Projected {
    pub fn build(scene: &Gallery) -> Self {
        Self::from_shapes(&scene.objects.iter().map(|o| (o.centre, o.shape)).collect::<Vec<_>>())
    }

    pub fn from_shapes(objects: &[(Vec3, Shape)]) -> Self {
        assert!(objects.len() < 32);
        let mut masks = vec![0; 12 * TABLE];
        let step = 2. / BINS as f32;
        masks.par_chunks_mut(PAGE).enumerate().for_each(|(page, dst)| {
            let table = page / BINS;
            let axis = table / 4;
            let forward = if table & 2 == 0 { 1. } else { -1. };
            let depth = Vec3::AXES[axis] * forward;
            let side = Vec3::AXES[(axis + 1 + table % 2) % 3];
            let slope = (page % BINS) as f32 * step - 1.;
            // The object must be in front of some origin, above
            // the lower boundary and below the upper boundary.
            let normals = [depth, side - slope * depth, (slope + step) * depth - side];
            for (id, &(centre, shape)) in objects.iter().enumerate() {
                let edges = normals.map(|n| {
                    let slack = 0.5 * step * n.abs().element_sum() + 0.0001;
                    (n.dot(depth) * forward, n.dot(side), n.dot(centre) + reach(shape, n) + slack)
                });
                for (row, line) in dst.chunks_mut(BINS).enumerate() {
                    let z = (row as f32 + 0.5) * step - 1.;
                    let mut lo = -1f32;
                    let mut hi = 1f32;
                    for &(a, b, c) in &edges {
                        let limit = c - a * z;
                        if b > 0. {
                            hi = hi.min(limit);
                        } else if b < 0. {
                            lo = lo.max(-limit);
                        } else if limit < 0. {
                            hi = -2.;
                        }
                    }
                    if hi < lo {
                        continue;
                    }
                    let start = (((lo + 1.) / step - 0.5).ceil() as usize).min(BINS);
                    let end = (((hi + 1.) / step + 0.5).floor() as usize).min(BINS);
                    for mask in &mut line[start..end] {
                        *mask |= 1 << id;
                    }
                }
            }
        });
        Self { masks }
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self) + self.masks.capacity() * size_of::<u32>()
    }
}

impl crate::cpu::angular::RayIndex for Projected {
    #[inline]
    fn candidates(&self, p: Vec3, d: Vec3) -> u32 {
        let bin = |x: f32| (((x + 1.) * (0.5 * BINS as f32)) as u32).min(BINS as u32 - 1) as usize;
        let norm = d.abs().max_element();
        let (axis, major, u, v, z, x, y) = if d.x.abs() == norm {
            (0, d.x, d.y, d.z, p.x, p.y, p.z)
        } else if d.y.abs() == norm {
            (1, d.y, d.z, d.x, p.y, p.z, p.x)
        } else {
            (2, d.z, d.x, d.y, p.z, p.x, p.y)
        };
        let face = axis * 2 + usize::from(major < 0.);
        let base = face * 2 * TABLE + BINS * bin(z);
        self.masks[base + PAGE * bin(u / norm) + bin(x)] & self.masks[base + TABLE + PAGE * bin(v / norm) + bin(y)]
    }
}

#[test]
fn projected_masks_include_hits_on_faces_edges_and_bin_boundaries() {
    use crate::cpu::angular::RayIndex;
    let scene = Gallery::default();
    let index = Projected::build(&scene);
    let check = |p: Vec3, d: Vec3| {
        let d = d.normalize();
        let mask = index.candidates(p, d);
        for (i, o) in scene.objects.iter().enumerate() {
            if o.hit(p, d, f32::INFINITY).is_some() {
                assert_ne!(mask & (1 << i), 0, "object {i}, origin {p:?}, direction {d:?}");
            }
        }
    };
    for j in 0..=BINS {
        let t = 2. * j as f32 / BINS as f32 - 1.;
        for s in [-1., 1.] {
            for k in 0..3 {
                let axis = Vec3::AXES[k];
                let u = Vec3::AXES[(k + 1) % 3];
                let v = Vec3::AXES[(k + 2) % 3];
                let p = s * axis + t * u;
                for b in [-1., 0., 1.] {
                    check(p, -s * axis - t * u + b * v);
                }
                for o in &scene.objects {
                    check(p, o.centre - p);
                }
            }
        }
    }
}
