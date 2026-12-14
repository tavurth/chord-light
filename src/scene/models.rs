//! Triangles only. Imported scans and the procedural fixtures go through
//! the same closure check before constructing the acceleration structure.
use glam::{Mat3, Vec3};
use std::{collections::HashSet, error::Error, f32::consts::TAU, path::Path};

#[derive(Default)]
pub(crate) struct Model {
    points: Vec<Vec3>,
    facets: Vec<[usize; 3]>,
}

impl Model {
    pub fn triangles(&self) -> Result<Vec<[Vec3; 3]>, Box<dyn Error>> {
        let mut edges = HashSet::new();
        let mut volume = 0.;
        let mut result = Vec::with_capacity(self.facets.len());
        for &[a, b, c] in &self.facets {
            if a.max(b).max(c) >= self.points.len() {
                return Err("vertex index out of range".into());
            }
            for pair in [(a, b), (b, c), (c, a)] {
                if !edges.insert(pair) {
                    return Err(format!("repeated directed edge {pair:?}").into());
                }
            }
            let [p, q, r] = [a, b, c].map(|i| self.points[i]);
            let normal = (q - p).cross(r - p);
            if normal.try_normalize().is_none() {
                return Err(format!("degenerate triangle {a} {b} {c}").into());
            }
            volume += p.as_dvec3().dot(q.as_dvec3().cross(r.as_dvec3()));
            result.push([p, q, r]);
        }
        for &(i, j) in &edges {
            if !edges.contains(&(j, i)) {
                return Err(format!("open shell at edge {i} to {j}").into());
            }
        }
        if !volume.is_finite() || volume <= 0. {
            return Err("expected an outward-wound solid".into());
        }
        Ok(result)
    }

    // Minimal binary little endian PLY subset. Reject other layouts
    // rather than interpreting extra properties as positions or indices.
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let bytes = std::fs::read(path)?;
        let end = bytes.windows(11).position(|w| w == b"end_header\n").ok_or("missing end_header")? + 11;
        let mut lines = std::str::from_utf8(&bytes[..end])?.lines().filter(|s| !s.starts_with("comment "));
        let mut field =
            |prefix: &str| lines.next().and_then(|s| s.strip_prefix(prefix)).ok_or("unsupported PLY layout");
        field("ply")?;
        field("format binary_little_endian 1.0")?;
        let n: usize = field("element vertex ")?.parse()?;
        for axis in ["property float x", "property float y", "property float z"] {
            field(axis)?;
        }
        let m: usize = field("element face ")?.parse()?;
        field("property list uchar int vertex_indices")?;
        field("end_header")?;
        let data = &bytes[end..];
        if n == 0 || n > data.len() / 12 || m > data.len() / 13 || n * 12 + m * 13 != data.len() {
            return Err("invalid mesh size".into());
        }
        let mut points = Vec::with_capacity(n);
        let mut facets = Vec::with_capacity(m);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for row in data[..12 * n].chunks_exact(12) {
            let f = |i: usize| f32::from_le_bytes(row[i..i + 4].try_into().unwrap());
            let p = Vec3::new(f(0), f(8), -f(4)); // Z up to Y up
            if !p.is_finite() {
                return Err("invalid vertex".into());
            }
            lo = lo.min(p);
            hi = hi.max(p);
            points.push(p);
        }
        let scale = 1.82 / (hi - lo).max_element();
        for p in &mut points {
            *p = (*p - (lo + hi) * 0.5) * scale;
        }
        for row in data[12 * n..].chunks_exact(13) {
            if row[0] != 3 {
                return Err("expected triangles".into());
            }
            facets.push([1, 5, 9].map(|i| u32::from_le_bytes(row[i..i + 4].try_into().unwrap()) as usize));
        }
        Ok(Self { points, facets })
    }

    fn loft(&mut self, centre: Vec3, rotation: Mat3, sides: usize, profile: &[(f32, f32, f32)], closed: bool) {
        let base = self.points.len();
        let id = |i: usize, j: usize| base + (i % profile.len()) * sides + j % sides;
        for &(radius, z, twist) in profile {
            for j in 0..sides {
                let (s, c) = (TAU * j as f32 / sides as f32 + twist).sin_cos();
                self.points.push(centre + rotation * Vec3::new(c * radius, s * radius, z));
            }
        }
        let last = profile.len() - 1;
        for i in 0..last + usize::from(closed) {
            for j in 0..sides {
                let (a, b, c, d) = (id(i, j), id(i, j + 1), id(i + 1, j + 1), id(i + 1, j));
                self.facets.extend([[a, b, c], [a, c, d]]);
            }
        }
        if !closed {
            for j in 1..sides - 1 {
                self.facets.extend([[id(0, 0), id(0, j + 1), id(0, j)], [id(last, 0), id(last, j), id(last, j + 1)]]);
            }
        }
    }

    #[cfg(feature = "gpu")]
    pub fn torus() -> Self {
        let mut model = Self::default();
        let profile: Vec<_> = (0..48)
            .map(|i| {
                let (s, c) = (TAU * i as f32 / 48.).sin_cos();
                (0.62 + 0.27 * c, 0.27 * s, 0.)
            })
            .collect();
        model.loft(Vec3::ZERO, Mat3::from_rotation_x(-0.55), 128, &profile, true);
        model
    }

    pub fn fixtures() -> Self {
        let mut model = Self::default();
        let rot = |x, y| Mat3::from_rotation_x(x) * Mat3::from_rotation_y(y);
        model.loft(Vec3::new(-0.5, 0.5, 0.), rot(0.28, 0.4), 3, &[(0.45, -0.27, 0.35), (0.45, 0.27, 0.35)], false);
        model.loft(
            Vec3::new(0.5, 0.5, 0.),
            rot(-0.27, -0.22),
            10,
            &[(0.08, -0.31, 0.), (0.43, 0., 0.31), (0.42, 0.04, 0.31), (0.26, 0.21, 0.)],
            false,
        );
        let ring: Vec<_> = (0..16)
            .map(|i| {
                let (s, c) = (TAU * i as f32 / 16.).sin_cos();
                (0.305 + 0.13 * c, 0.13 * s, 0.)
            })
            .collect();
        model.loft(Vec3::new(-0.5, -0.5, 0.), rot(-0.52, 0.33), 48, &ring, true);
        model.loft(
            Vec3::new(0.5, -0.5, 0.),
            rot(-0.34, -0.38),
            5,
            &[(0.36, -0.32, 0.), (0.29, 0., 0.43), (0.36, 0.32, 0.86)],
            false,
        );
        model
    }
}

#[test]
fn reject_missing_and_reversed_faces() {
    let mut m = Model::fixtures();
    assert!(m.triangles().is_ok());
    let mut t = m.facets.pop().unwrap();
    assert!(m.triangles().is_err());
    t.swap(0, 1);
    m.facets.push(t);
    assert!(m.triangles().is_err());
}
