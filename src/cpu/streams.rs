//! Discrete directions on a cubic grid. Each voxel receives light from
//! many lines, mixes it locally, and sends it down all lines on the next pass.
use glam::{IVec3, Vec3};
use rayon::prelude::*;

#[derive(Clone, Copy)]
struct Direction {
    step: IVec3,
    weight: f32,
}

fn directions(count: usize) -> Vec<Direction> {
    // Axis, edge and corner weights respectively. Each set integrates
    // constants and the second moments of the unit sphere.
    let weights = match count {
        6 => [1. / 6., 0., 0.],
        14 => [1. / 15., 0., 3. / 40.],
        26 => [1. / 21., 4. / 105., 9. / 280.],
        _ => panic!("expected 6, 14 or 26 streams"),
    };
    let mut directions = Vec::new();
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                let step = IVec3::new(x, y, z);
                if step == IVec3::ZERO {
                    continue;
                }
                let weight = weights[step.length_squared() as usize - 1];
                if weight > 0. {
                    directions.push(Direction { step, weight });
                }
            }
        }
    }
    directions
}

const VACUUM: u32 = u32::MAX;
const FIRST: u32 = 1 << 31;

pub(crate) struct Grid {
    pub side: usize,
    ids: Vec<u32>,
    // Half-cell transmittance for lines of length 1, sqrt(2), sqrt(3).
    half: Vec<[f32; 3]>,
}

impl Grid {
    pub fn new(side: usize, density: impl Iterator<Item = f32>) -> Self {
        assert!(side > 0 && side.pow(3) < FIRST as usize);
        let mut half = Vec::new();
        let ids: Vec<_> = density
            .map(|sigma| {
                assert!(sigma.is_finite() && sigma >= 0.);
                if sigma == 0. {
                    return VACUUM;
                }
                let id = half.len() as u32;
                half.push(std::array::from_fn(|i| (-0.5 * sigma * ((i + 1) as f32).sqrt()).exp()));
                id
            })
            .collect();
        assert_eq!(ids.len(), side.pow(3));
        Self { side, ids, half }
    }

    pub fn active(&self) -> usize {
        self.half.len()
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self.ids.as_slice()) + size_of_val(self.half.as_slice())
    }

    // Launch from each upstream face, assigning ties to the first face.
    // Empty voxels preserve radiance. Even across disconnected components
    // the stream resets only at the actual outer boundary.
    fn line_order(&self, step: IVec3) -> Vec<u32> {
        let n = self.side as i32;
        let entry = |axis: usize| if step[axis] < 0 { n - 1 } else { 0 };
        let mut order = Vec::with_capacity(self.active());
        for axis in 0..3 {
            if step[axis] == 0 {
                continue;
            }
            for a in 0..n {
                for b in 0..n {
                    let mut p = IVec3::ZERO;
                    p[axis] = entry(axis);
                    p[(axis + 1) % 3] = a;
                    p[(axis + 2) % 3] = b;
                    if (0..axis).any(|k| step[k] != 0 && p[k] == entry(k)) {
                        continue;
                    }
                    let mut flag = FIRST;
                    while p.min_element() >= 0 && p.max_element() < n {
                        let id = self.ids[(p.x + n * (p.y + n * p.z)) as usize];
                        if id != VACUUM {
                            order.push(id | flag);
                            flag = 0;
                        }
                        p += step;
                    }
                }
            }
        }
        assert_eq!(order.len(), self.active());
        order
    }

    // Premultiplied one-voxel colour and opacity for the camera pass.
    pub fn rgba(&self, source: &[Vec3]) -> Vec<glam::Vec4> {
        assert_eq!(source.len(), self.active());
        self.ids
            .par_iter()
            .map(|&id| {
                if id == VACUUM {
                    return glam::Vec4::ZERO;
                }
                let h = self.half[id as usize][0];
                source[id as usize].extend(1.) * (1. - h * h)
            })
            .collect()
    }
}

struct Stream {
    direction: Direction,
    order: Vec<u32>,
}

pub(crate) struct Solver<'a> {
    grid: &'a Grid,
    streams: Vec<Stream>,
    albedo: Vec3,
    orders: usize,
}

impl<'a> Solver<'a> {
    pub fn new(grid: &'a Grid, count: usize, albedo: Vec3, orders: usize) -> Self {
        assert!(orders > 0 && albedo.min_element() >= 0. && albedo.max_element() <= 1.);
        let streams = directions(count)
            .into_par_iter()
            .map(|direction| Stream { order: grid.line_order(direction.step), direction })
            .collect();
        Self { grid, streams, albedo, orders }
    }

    pub fn incident(&self, sky: impl Fn(Vec3) -> Vec3) -> Vec<Vec3> {
        self.streams.iter().map(|s| sky(-s.direction.step.as_vec3().normalize())).collect()
    }

    pub fn order_bytes(&self) -> usize {
        self.streams.iter().map(|s| size_of_val(s.order.as_slice())).sum()
    }

    // Formal solution in a homogeneous voxel. A half step gives the
    // incoming intensity at its centre, a second one reaches its far face.
    // The previous iterate's isotropic source includes all lower orders.
    pub fn solve(&self, incoming: &[Vec3]) -> Vec<Vec3> {
        let n = self.grid.active();
        assert_eq!(incoming.len(), self.streams.len());
        let mut source = vec![Vec3::ZERO; n];
        let mut planes = vec![vec![Vec3::ZERO; n]; incoming.len()];
        for _ in 0..self.orders {
            planes.par_iter_mut().zip(&self.streams).zip(incoming).for_each(|((out, stream), &boundary)| {
                let axis = stream.direction.step.length_squared() as usize - 1;
                let mut ray = boundary;
                for &word in &stream.order {
                    if word & FIRST != 0 {
                        ray = boundary;
                    }
                    let i = (word & !FIRST) as usize;
                    let h = self.grid.half[i][axis];
                    let s = source[i];
                    let centre = s + (ray - s) * h;
                    out[i] = centre * stream.direction.weight;
                    ray = s + (centre - s) * h;
                }
            });
            source.par_chunks_mut(512).enumerate().for_each(|(chunk, out)| {
                let start = chunk * 512;
                out.fill(Vec3::ZERO);
                for plane in &planes {
                    for (dst, &v) in out.iter_mut().zip(&plane[start..]) {
                        *dst += v;
                    }
                }
                for v in out {
                    *v *= self.albedo;
                }
            });
        }
        source
    }

    // Solve on one incident direction at a time. The spatial scattering
    // between directions remains fully coupled in each of these solves.
    pub fn bake(&self) -> Response {
        self.bake_basis((0..self.streams.len()).map(|i| {
            let mut unit = vec![Vec3::ZERO; self.streams.len()];
            unit[i] = Vec3::ONE;
            unit
        }))
    }

    // If lighting is known to lie in a smaller span, solve only its basis.
    // Each vector still illuminates the full set of discrete directions.
    pub fn bake_basis(&self, inputs: impl IntoIterator<Item = Vec<Vec3>>) -> Response {
        let inputs: Vec<_> = inputs.into_iter().collect();
        assert!(!inputs.is_empty());
        assert!(inputs.iter().all(|b| b.len() == self.streams.len()));
        // Identical transport in each channel lets one vector sweep carry
        // three independent scalar skies. The RGB mixing happens at lookup.
        let grey = |v: &Vec3| v.x == v.y && v.y == v.z;
        if grey(&self.albedo) && inputs.iter().flatten().all(grey) {
            let mut fields = Vec::with_capacity(inputs.len());
            for chunk in inputs.chunks(3) {
                let mut packed = vec![Vec3::ZERO; self.streams.len()];
                for (lane, sky) in chunk.iter().enumerate() {
                    for (v, light) in packed.iter_mut().zip(sky) {
                        v[lane] = light.x;
                    }
                }
                let result = self.solve(&packed);
                for lane in 0..chunk.len() {
                    fields.push(result.par_iter().map(|v| v[lane]).collect());
                }
            }
            Response::Scalar(fields)
        } else {
            Response::Rgb(inputs.iter().map(|basis| self.solve(basis)).collect())
        }
    }
}

pub(crate) enum Response {
    Scalar(Vec<Vec<f32>>),
    Rgb(Vec<Vec<Vec3>>),
}

impl Response {
    pub fn bytes(&self) -> usize {
        match self {
            Self::Scalar(fields) => fields.len() * size_of_val(fields[0].as_slice()),
            Self::Rgb(fields) => fields.len() * size_of_val(fields[0].as_slice()),
        }
    }

    pub fn relight(&self, incoming: &[Vec3]) -> Vec<Vec3> {
        match self {
            Self::Scalar(fields) => mix(fields, incoming),
            Self::Rgb(fields) => mix(fields, incoming),
        }
    }
}

fn mix<T: Copy + Sync + std::ops::Mul<Vec3, Output = Vec3>>(fields: &[Vec<T>], incoming: &[Vec3]) -> Vec<Vec3> {
    assert_eq!(fields.len(), incoming.len());
    let mut result = vec![Vec3::ZERO; fields[0].len()];
    result.par_chunks_mut(512).enumerate().for_each(|(chunk, out)| {
        for (field, &light) in fields.iter().zip(incoming) {
            for (dst, &v) in out.iter_mut().zip(&field[chunk * 512..]) {
                *dst += v * light;
            }
        }
    });
    result
}

#[cfg(test)]
mod tests;
