//! Closed, outward wound triangle meshes. Scalar paths and footprints
//! visit the same flattened BVH and use the same facet planes.
use crate::shared::shells::{Footprint, Ray, Step};
use glam::Vec3;

const EDGE: f32 = 0.000002;
pub(crate) const PAD: f32 = 0.00002;

pub(crate) struct Face {
    a: Vec3,
    pub normal: Vec3,
    u: Vec3,
    v: Vec3,
}

impl Face {
    fn new([a, b, c]: [Vec3; 3]) -> Self {
        let (x, y) = (b - a, c - a);
        let z = x.cross(y);
        let dual = z / z.length_squared();
        assert!(dual.is_finite());
        Self { a, normal: z.normalize(), u: y.cross(dual), v: dual.cross(x) }
    }

    pub fn distance(&self, ray: Ray) -> f32 {
        (self.a - ray.p).dot(self.normal) / ray.d.dot(self.normal)
    }

    pub(crate) fn facing(&self, d: Vec3, inside: bool) -> bool {
        let cosine = d.dot(self.normal);
        if inside {
            cosine > 0.
        } else {
            cosine < 0.
        }
    }

    pub(crate) fn hit(&self, ray: Ray, limit: f32) -> Option<f32> {
        let t = self.distance(ray);
        if !(t > 0. && t < limit) {
            return None;
        }
        let q = ray.at(t) - self.a;
        let (u, v) = (q.dot(self.u), q.dot(self.v));
        (u >= -EDGE && v >= -EDGE && u + v <= 1. + EDGE).then_some(t)
    }

    // A parallel bundle remains affine on a facet. Test all three
    // barycentric half spaces over the entire projected parallelogram.
    fn project(&self, beam: Footprint) -> Option<Crossing> {
        let ray = beam.ray;
        let denom = ray.d.dot(self.normal);
        if denom.abs() < 0.0001 {
            return Some(Crossing::uncertain());
        }
        let t = self.distance(ray);
        let slope = |v: Vec3| -self.normal.dot(v) / denom;
        let (du, dv) = (slope(beam.u), slope(beam.v));
        let error = (beam.error + PAD) / denom.abs();
        let spread = du.abs() + dv.abs() + error;
        if t + spread <= 0. {
            return None;
        }
        let p = ray.at(t);
        let u = beam.u + du * ray.d;
        let v = beam.v + dv * ray.d;
        let mut full = t > spread;
        for (axis, bias) in [(self.u, 0.), (self.v, 0.), (-self.u - self.v, 1.)] {
            let a = (p - self.a).dot(axis) + bias;
            let r = u.dot(axis).abs() + v.dot(axis).abs() + (error + beam.error) * axis.length() + EDGE;
            if a < -r {
                return None;
            }
            full &= a > r;
        }
        Some(Crossing {
            near: t - spread,
            far: t + spread,
            full,
            point: Footprint { ray: Ray { p, ..ray }, u, v, error: beam.error + error },
        })
    }
}

struct Crossing {
    near: f32,
    far: f32,
    full: bool,
    point: Footprint,
}

impl Crossing {
    fn uncertain() -> Self {
        Self { near: 0., far: f32::INFINITY, full: false, point: Footprint::default() }
    }
}

struct Node {
    lo: Vec3,
    hi: Vec3,
    end: usize,
    faces: std::ops::Range<usize>,
}

pub(crate) struct Mesh {
    nodes: Vec<Node>,
    pub faces: Vec<Face>,
}

impl Mesh {
    pub fn new(triangles: &mut [[Vec3; 3]]) -> Self {
        let mut mesh = Self { nodes: vec![], faces: Vec::with_capacity(triangles.len()) };
        mesh.build(triangles);
        mesh
    }

    fn build(&mut self, triangles: &mut [[Vec3; 3]]) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for &p in triangles.iter().flatten() {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let at = self.nodes.len();
        self.nodes.push(Node { lo: lo - PAD, hi: hi + PAD, end: 0, faces: 0..0 });
        if triangles.len() <= 4 {
            let first = self.faces.len();
            self.faces.extend(triangles.iter().copied().map(Face::new));
            self.nodes[at].faces = first..self.faces.len();
        } else {
            let size = hi - lo;
            let k = if size.x == size.max_element() { 0 } else { usize::from(size.y < size.z) + 1 };
            let key = |t: &[Vec3; 3]| t[0][k] + t[1][k] + t[2][k];
            triangles.sort_by(|a, b| key(a).total_cmp(&key(b)));
            let (l, r) = triangles.split_at_mut(triangles.len() / 2);
            self.build(l);
            self.build(r);
        }
        self.nodes[at].end = self.nodes.len();
    }

    fn visit(&self, ray: Ray, pad: Vec3, mut visit: impl FnMut(usize, &Face)) {
        let inv = ray.d.recip();
        let parallel = ray.d.cmpeq(Vec3::ZERO);
        let mut i = 0;
        while i < self.nodes.len() {
            let node = &self.nodes[i];
            let a = node.lo - pad - ray.p;
            let b = node.hi + pad - ray.p;
            let (x, y) = (a * inv, b * inv);
            let near = Vec3::select(parallel, Vec3::splat(f32::NEG_INFINITY), x.min(y));
            let far = Vec3::select(parallel, Vec3::splat(f32::INFINITY), x.max(y));
            let outside = a.cmpgt(Vec3::ZERO) | b.cmplt(Vec3::ZERO);
            if (parallel & outside).any() || near.max_element().max(0.) > far.min_element() {
                i = node.end;
                continue;
            }
            for id in node.faces.clone() {
                visit(id, &self.faces[id]);
            }
            i += 1;
        }
    }

    pub fn nearest(&self, ray: Ray, inside: bool, skip: usize) -> Option<(usize, f32)> {
        let mut limit = f32::INFINITY;
        let mut hit = None;
        self.visit(ray, Vec3::ZERO, |id, face| {
            if id != skip && face.facing(ray.d, inside) {
                if let Some(t) = face.hit(ray, limit) {
                    limit = t;
                    hit = Some((id, t));
                }
            }
        });
        hit
    }

    // Preserve BVH visitation order, including ties at shared edges.
    pub fn nearest_in(&self, ray: Ray, ids: &[u32; 8]) -> Option<(usize, f32)> {
        let mut hit = None;
        let mut limit = f32::INFINITY;
        for &id in ids {
            if id == u32::MAX {
                break;
            }
            if let Some(t) = self.faces[id as usize].hit(ray, limit) {
                limit = t;
                hit = Some((id as usize, t));
            }
        }
        hit
    }

    // Save candidate facets even when the beam straddles an edge.
    // Overflow always falls back to a fresh traversal.
    pub fn bound(&self, beam: Footprint, inside: bool, skip: usize, tests: &mut u64) -> (Step, Option<Footprint>) {
        let mut ids = [u32::MAX; 8];
        let mut count = 0;
        let mut best = None;
        let mut far = f32::INFINITY;
        let mut other = f32::INFINITY;
        let mut near = f32::INFINITY;
        self.visit(beam.ray, beam.u.abs() + beam.v.abs() + beam.error, |id, face| {
            if id == skip || !face.facing(beam.ray.d, inside) {
                return;
            }
            *tests += 1;
            let Some(hit) = face.project(beam) else { return };
            if count < ids.len() {
                ids[count] = id as u32;
            }
            count += 1;
            if hit.full && hit.far < far {
                other = other.min(near);
                best = Some((id, hit.point));
                near = hit.near;
                far = hit.far;
            } else {
                other = other.min(hit.near);
            }
        });
        if let Some((id, point)) = best {
            if far < other {
                return (Step::Face(id), Some(point));
            }
        }
        let step = if count == 0 && !inside {
            Step::Studio
        } else if count > 0 && count <= ids.len() {
            Step::Candidates(ids)
        } else {
            Step::Search
        };
        (step, None)
    }
}
