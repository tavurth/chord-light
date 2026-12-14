//! The lookup directory for diffuse endpoints. Faces have distinct addresses
//! even where their samples share the same spatial voxel at a corner.
use crate::scene::cornell::{wall_colour, Hit, Room, CENTRE, WHITE};
use glam::{Mat3, Vec2, Vec3, Vec4};
use rayon::prelude::*;

#[derive(Clone, Copy, Default)]
pub struct Face {
    pub n: Vec3,
    pub albedo: Vec3,
    pub start: usize,
    pub width: usize,
    pub height: usize,
    origin: Vec3,
    u: Vec3,
    v: Vec3,
}

#[derive(Clone, Copy)]
pub struct Address {
    pub base: usize,
    pub stride: usize,
    pub f: Vec2,
}

impl Address {
    pub fn read(self, values: &[Vec4]) -> Vec3 {
        let row = |i: usize| values[i].lerp(values[i + 1], self.f.x);
        // Buried corners have zero weight. Including their black RGB as
        // real light would draw a stair-step outline around rotated feet.
        let v = row(self.base).lerp(row(self.base + self.stride), self.f.y);
        v.truncate() / v.w.max(1e-8)
    }
}

impl Face {
    fn coords(self, p: Vec3) -> Vec2 {
        let d = p - self.origin;
        Vec2::new(d.dot(self.u), d.dot(self.v))
    }

    pub fn nearest(self, p: Vec3) -> usize {
        let uv = self.coords(p);
        self.start + (uv.x as usize).min(self.width - 1) + self.width * (uv.y as usize).min(self.height - 1)
    }

    pub fn address(self, p: Vec3) -> Address {
        let last = Vec2::new((self.width - 1) as f32, (self.height - 1) as f32);
        let xy = (self.coords(p) - 0.5).clamp(Vec2::ZERO, last);
        let x = (xy.x as usize).min(self.width - 2);
        let y = (xy.y as usize).min(self.height - 2);
        Address { base: self.start + x + y * self.width, stride: self.width, f: xy - Vec2::new(x as f32, y as f32) }
    }
}

pub struct Directory {
    faces: [Face; 18],
    pub positions: Vec<Vec3>,
    pub tags: Vec<u8>,
    pub solid: Vec<bool>,
}

fn tag(object: usize, n: Vec3) -> usize {
    let axis = if n.x.abs() > 0.5 {
        0
    } else if n.y.abs() > 0.5 {
        1
    } else {
        2
    };
    object * 6 + axis * 2 + usize::from(n[axis] < 0.)
}

impl Directory {
    pub(super) fn same_layout(&self, other: &Self) -> bool {
        self.faces.iter().zip(&other.faces).all(|(a, b)| (a.start, a.width, a.height) == (b.start, b.width, b.height))
    }

    pub fn build(room: &Room, side: usize) -> Self {
        let mut result =
            Self { faces: [Face::default(); 18], positions: Vec::new(), tags: Vec::new(), solid: Vec::new() };
        for object in 0..=room.blocks.len() {
            let (centre, half, rotation) = if object == 0 {
                (CENTRE, Vec3::ONE, Mat3::IDENTITY)
            } else {
                let b = room.blocks[object - 1];
                (b.centre, b.half, b.rotation)
            };
            for local in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
                // Open room front and flush undersides have no exposed surface.
                if object == 0 && local == Vec3::NEG_Z {
                    continue;
                }
                if object != 0 && local == Vec3::NEG_Y && centre.y == half.y {
                    continue;
                }
                let id = tag(object, local);
                let a = if local.x != 0. { Vec3::Y } else { Vec3::X };
                let b = local.cross(a).abs();
                let u = rotation * a;
                let v = rotation * b;
                let size = Vec2::new(half.dot(a), half.dot(b)) * 2.;
                let dim = (size * (side as f32 * 0.5)).ceil().max(Vec2::splat(2.));
                let step = size / dim;
                let sign = if object == 0 { -1. } else { 1. };
                let origin = centre + sign * (rotation * (local * half)) - 0.5 * (u * size.x + v * size.y);
                let n = rotation * local;
                let face = Face {
                    start: result.positions.len(),
                    width: dim.x as usize,
                    height: dim.y as usize,
                    origin,
                    n,
                    u: u / step.x,
                    v: v / step.y,
                    albedo: if object == 0 { wall_colour(n) } else { WHITE },
                };
                result.faces[id] = face;
                for y in 0..face.height {
                    for x in 0..face.width {
                        let p = origin + (x as f32 + 0.5) * step.x * u + (y as f32 + 0.5) * step.y * v;
                        result.positions.push(p + n * 0.00001);
                        result.tags.push(id as u8);
                    }
                }
            }
        }
        result.solid = result.positions.iter().map(|&p| room.in_solid(p)).collect();
        result
    }

    pub fn face(&self, index: usize) -> Face {
        self.faces[self.tags[index] as usize]
    }

    pub fn hit(&self, room: &Room, hit: Hit) -> Face {
        let local =
            if hit.object == 0 { hit.normal } else { room.blocks[hit.object - 1].rotation.transpose() * hit.normal };
        self.faces[tag(hit.object, local)]
    }

    pub fn ceiling(&self) -> Face {
        self.faces[tag(0, Vec3::NEG_Y)]
    }

    // Separable tent reconstruction. End each span at the face boundary
    // or at the first buried receiver so energy cannot cross a footprint.
    pub fn filter(&self, input: &[Vec3], radius: usize) -> Vec<Vec3> {
        let solid = &self.solid;
        let pass = |src: &[Vec3], vertical: bool| {
            src.par_iter()
                .enumerate()
                .map(|(i, &value)| {
                    if solid[i] {
                        return Vec3::ZERO;
                    }
                    let f = self.face(i);
                    let (stride, len) = if vertical { (f.width, f.height) } else { (1, f.width) };
                    let at = (i - f.start) / stride % len;
                    let mut total = (radius + 1) as f32;
                    let mut sum = total * value;
                    for (back, limit) in [(true, at), (false, len - 1 - at)] {
                        for j in 1..=radius.min(limit) {
                            let k = if back { i - j * stride } else { i + j * stride };
                            if solid[k] {
                                break;
                            }
                            let weight = (radius + 1 - j) as f32;
                            sum += src[k] * weight;
                            total += weight;
                        }
                    }
                    sum / total
                })
                .collect::<Vec<_>>()
        };
        pass(&pass(input, false), true)
    }
}
