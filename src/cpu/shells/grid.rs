//! Invert surface queries once. Each cell lists every facet that could
//! touch it, including both neighbours at a grid plane. Scattering can
//! restart at any point and direction without rebuilding a beam.
use crate::{
    scene::{
        medium::{address, index, CELLS, SCALE, SIDE},
        mesh::{Mesh, PAD},
    },
    shared::counts::Counts,
    shared::shells::{Ray, NONE},
};
use glam::{Vec3, Vec3A};

// Separating axes for a triangle and an axis-aligned cell. The three
// coordinate axes are already handled by the loop over the triangle box.
fn stamp([a, b, c]: [Vec3; 3], mut emit: impl FnMut(usize)) {
    let lo = address(a.min(b).min(c) - PAD);
    let hi = address(a.max(b).max(c) + PAD);
    let edges = [b - a, c - b, a - c];
    let mut axes = [(Vec3::ZERO, 0., 0.); 10];
    for (k, entry) in axes.iter_mut().enumerate() {
        let axis = if k == 9 { edges[0].cross(edges[1]) } else { edges[k / 3].cross(Vec3::AXES[k % 3]) };
        let r = axis.abs().element_sum() * (0.5 / SCALE + PAD);
        let q = Vec3::new(axis.dot(a), axis.dot(b), axis.dot(c));
        *entry = (axis, q.min_element() - r, q.max_element() + r);
    }
    for z in lo[2]..=hi[2] {
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                let p = (Vec3::new(x as f32, y as f32, z as f32) + 0.5) / SCALE - 1.;
                if axes.iter().all(|&(n, l, h)| {
                    let v = n.dot(p);
                    v >= l && v <= h
                }) {
                    emit(index([x, y, z]));
                }
            }
        }
    }
}

pub(crate) struct Grid {
    offsets: Vec<u32>,
    ids: Vec<u32>,
    empty: Vec<[u8; 8]>,
}

// The largest surface-free cube extending from each cell into each
// direction octant. A cube of width n+1 consists of this cell plus
// the seven overlapping n-cubes starting one step further along any
// nonempty subset of the axes. Mirror the scan to visit those first.
fn empty_cubes(offsets: &[u32]) -> Vec<[u8; 8]> {
    const {
        assert!(SIDE.is_power_of_two() && SIDE <= u8::MAX as usize);
    }
    let mut empty = vec![[0; 8]; CELLS];
    let plane = SIDE * SIDE;
    for octant in 0..8 {
        let flip = index(std::array::from_fn(|k| if octant & (1 << k) == 0 { SIDE - 1 } else { 0 }));
        for j in 0..CELLS {
            let i = j ^ flip;
            if offsets[i] == offsets[i + 1] {
                let inner = if j % SIDE == 0 || (j / SIDE) % SIDE == 0 || j < plane {
                    0
                } else {
                    [1, SIDE, SIDE + 1, plane, plane + 1, plane + SIDE, plane + SIDE + 1]
                        .into_iter()
                        .map(|stride| empty[(j - stride) ^ flip][octant])
                        .min()
                        .unwrap()
                };
                empty[i][octant] = inner + 1;
            }
        }
    }
    empty
}

impl Grid {
    pub fn build(sorted: &[[Vec3; 3]]) -> Self {
        let mut offsets = vec![0u32; CELLS + 1];
        let mut pairs = Vec::new();
        // The BVH sorts the triangle slice in leaf visitation order.
        for (id, &triangle) in sorted.iter().enumerate() {
            stamp(triangle, |i| {
                offsets[i] += 1;
                pairs.push((i as u32, id as u32));
            });
        }
        let mut end = 0u32;
        for count in &mut offsets {
            end = end.checked_add(*count).expect("surface grid exceeds u32 indices");
            *count = end;
        }
        let mut ids = vec![0; pairs.len()];
        for (cell, id) in pairs.into_iter().rev() {
            let i = &mut offsets[cell as usize];
            *i -= 1;
            ids[*i as usize] = id;
        }
        Self { empty: empty_cubes(&offsets), offsets, ids }
    }

    pub fn surface_free(&self, i: usize) -> bool {
        self.empty[i][0] != 0
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self)
            + self.empty.capacity() * 8
            + (self.offsets.capacity() + self.ids.capacity()) * size_of::<u32>()
    }

    // All origins are inside the normalised scene cube, including
    // unresolved camera samples on the front plane.
    // Compare on the original ray to keep depth and RNG order identical.
    pub fn walk(&self, mesh: &Mesh, ray: Ray, inside: bool, skip: usize, counts: &mut Counts) -> Option<(usize, f32)> {
        counts.grid_walks += 1;
        let mut cell = address(ray.p);
        let origin = Vec3A::from(ray.p);
        let direction = Vec3A::from(ray.d);
        let negative = direction.cmplt(Vec3A::ZERO);
        let octant = negative.bitmask() as usize;
        let step = Vec3A::select(negative, Vec3A::NEG_ONE, Vec3A::ONE);
        let bias = Vec3A::select(negative, Vec3A::ONE, Vec3A::ZERO);
        let inv = direction.recip();
        let parallel = direction.cmpeq(Vec3A::ZERO);
        loop {
            let i = index(cell);
            let empty = self.empty[i][octant];
            let width = empty.max(1);
            let corner = Vec3A::from_array(cell.map(|v| v as f32)) + bias + step * width as f32;
            let t = (corner / SCALE - 1. - origin) * inv;
            let edges = Vec3A::select(parallel, Vec3A::splat(f32::INFINITY), t);
            let edge = edges.min_element();
            if empty == 0 {
                // Restrict the search to this cell. A later facet may
                // already be listed upstream of a shared edge. Resolve
                // equal depths in BVH order where the hit actually lies.
                let mut best = NONE;
                let mut distance = edge.next_up();
                for &id in &self.ids[self.offsets[i] as usize..self.offsets[i + 1] as usize] {
                    let id = id as usize;
                    let face = &mesh.faces[id];
                    if id == skip || !face.facing(ray.d, inside) {
                        continue;
                    }
                    if let Some(t) = face.hit(ray, distance) {
                        best = id;
                        distance = t;
                    }
                }
                if best != NONE {
                    return Some((best, distance));
                }
            }
            // Pin the crossed axis exactly, including parallel rays
            // on grid planes. Re-address the other two from the ray.
            let k = if edges.x == edge {
                0
            } else if edges.y == edge {
                1
            } else {
                2
            };
            let crossed = if ray.d[k] < 0. { cell[k].wrapping_sub(width as usize) } else { cell[k] + width as usize };
            if crossed >= SIDE {
                return None;
            }
            if width > 1 {
                counts.grid_jumps += 1;
                cell = address(ray.at(edge));
            }
            cell[k] = crossed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{medium::Rng, models::Model};

    #[test]
    fn largest_empty_cube_for_each_octant() {
        // With a single occupied cell the exact answer is the distance
        // to the first scene edge or the obstacle's Chebyshev distance.
        let block = [7, 29, 51];
        let mut offsets = vec![0; CELLS + 1];
        offsets[index(block) + 1..].fill(1);
        let cubes = empty_cubes(&offsets);
        for (i, widths) in cubes.iter().enumerate() {
            let p = [i % SIDE, (i / SIDE) % SIDE, i / (SIDE * SIDE)];
            for (octant, &width) in widths.iter().enumerate() {
                let mut edge = SIDE;
                let mut ahead = true;
                let mut dist = 0;
                for k in 0..3 {
                    let positive = octant & (1 << k) == 0;
                    edge = edge.min(if positive { SIDE - p[k] } else { p[k] + 1 });
                    ahead &= if positive { block[k] >= p[k] } else { block[k] <= p[k] };
                    dist = dist.max(block[k].abs_diff(p[k]));
                }
                assert_eq!(width as usize, if ahead { edge.min(dist) } else { edge });
            }
        }
    }

    #[test]
    fn grid_matches_bvh_across_edges_and_parallel_planes() {
        let mut triangles = Model::fixtures().triangles().unwrap();
        let mesh = Mesh::new(&mut triangles);
        let grid = Grid::build(&triangles);
        let check = |ray: Ray| {
            for inside in [true, false] {
                let expected = mesh.nearest(ray, inside, NONE);
                assert_eq!(
                    grid.walk(&mesh, ray, inside, NONE, &mut Counts::default()),
                    expected,
                    "at {:?} along {:?}, inside {inside}",
                    ray.p,
                    ray.d
                );
            }
        };
        for i in 0..=SIDE {
            let v = i as f32 / SCALE - 1.;
            for axis in Vec3::AXES {
                for s in [-1., 1.] {
                    check(Ray { p: Vec3::splat(v), d: s * axis });
                    check(Ray { p: axis * v, d: (Vec3::ONE - 2. * axis).normalize() * s });
                }
            }
        }
        let mut rng = Rng(743);
        for _ in 0..20000 {
            let p = Vec3::new(rng.next(), rng.next(), rng.next()) * 2. - 1.;
            check(Ray { p, d: rng.isotropic() });
        }
        for [a, b, _] in triangles {
            let p = (a + b) * 0.5;
            check(Ray { p: Vec3::new(p.x, p.y, 1.), d: Vec3::NEG_Z });
        }
    }
}
