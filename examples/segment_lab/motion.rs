//! A segment has four continuous line coordinates plus start depth and a cutoff.
//! Cache only guaranteed empty slabs over a neighborhood of lines.
use super::{line::visit_mask, median, slab, Lines, Ray, Transfer, Volume};
use glam::Vec3;
use std::hint::black_box;

// Summed occupancy on 2x2x2 bricks. Used only during tube construction.
pub(super) struct Grid {
    side: usize,
    pub(super) sums: Vec<u32>,
}

impl Grid {
    pub(super) fn build(v: &Volume) -> Self {
        let side = v.n.div_ceil(2) + 1;
        let mut sums = vec![0; side.pow(3)];
        for i in v.occupied() {
            let [x, y, z] = [i % v.n, i / v.n % v.n, i / v.n / v.n].map(|x| x / 2 + 1);
            sums[(z * side + y) * side + x] = 1;
        }
        for stride in [1, side, side * side] {
            for i in stride..sums.len() {
                if i / stride % side != 0 {
                    sums[i] += sums[i - stride];
                }
            }
        }
        Self { side, sums }
    }
    // Include the linear filter footprint and round out to whole bricks.
    fn occupied(&self, lo: Vec3, hi: Vec3) -> bool {
        self.coverage(lo, hi).0 != 0
    }
    pub(super) fn coverage(&self, lo: Vec3, hi: Vec3) -> (u32, u32) {
        let n = self.side;
        let bin = |x: f32| ((x * 0.5) as usize).min(n - 2);
        let [a, b, c] = (lo - 0.501).to_array().map(bin);
        let [x, y, z] = (hi + 0.501).to_array().map(|v| bin(v) + 1);
        let at = |u: usize, v: usize, w: usize| self.sums[(w * n + v) * n + u];
        let area = |w| (at(x, y, w) - at(a, y, w)) - (at(x, b, w) - at(a, b, w));
        (area(z) - area(c), ((x - a) * (y - b) * (z - c)) as u32)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Tube {
    axis: usize,
    tolerance: f32,
    intercept: Vec3,
    slope: Vec3,
    mask: u32,
}

impl Tube {
    pub(super) fn build(r: Ray, grid: &Grid, n: usize, radius: f32) -> Self {
        let axis = r.step.abs().max_position();
        let slope = r.step / r.step[axis];
        let mut intercept = r.p - r.p[axis] * slope;
        intercept[axis] = 0.;
        let mut mask = 0;
        let mut pad = Vec3::splat(radius);
        pad[axis] = 0.;
        let width = n as f32 / 32.;
        let start = intercept * n as f32;
        for k in 0..32 {
            let a = start + slope * (k as f32 * width);
            let b = start + slope * ((k + 1) as f32 * width);
            if grid.occupied(a.min(b) - pad, a.max(b) + pad) {
                mask |= 1 << k;
            }
        }
        Self { axis, slope, intercept, mask, tolerance: radius / n as f32 }
    }
    pub(super) fn covers(self, r: Ray) -> bool {
        // The residual is affine in ray distance. Its maximum absolute
        // component on the whole segment is attained at an endpoint.
        let inside = |p: Vec3| (p - (self.intercept + p[self.axis] * self.slope)).abs().max_element() <= self.tolerance;
        inside(r.p) && inside(r.p + r.step * r.len) && r.step[self.axis].abs() > 1e-6
    }
    pub(super) fn try_runs(self, r: Ray, mut visit: impl FnMut(usize, usize)) -> bool {
        if !self.covers(r) {
            return false;
        }
        if self.mask == 0 || r.len == 0. {
            return true;
        }
        let dz = r.step[self.axis] * r.len;
        if dz.abs() < 1e-6 {
            visit(0, r.len.ceil() as usize);
            return true;
        }
        visit_mask(self.mask, r.p[self.axis], dz, r.len, visit);
        true
    }
}

// Fixed pixel IDs are cache hints only. Every hit requires a containment test.
pub(super) fn camera(n: usize, pixel: usize, frame: f32, sideways: bool) -> Ray {
    camera_at(n, pixel, frame, sideways, 64)
}

pub(super) fn camera_at(n: usize, pixel: usize, frame: f32, sideways: bool, width: usize) -> Ray {
    let x = ((pixel % width) as f32 + 0.5) / width as f32 - 0.5;
    let y = ((pixel / width) as f32 + 0.5) / width as f32 - 0.5;
    let drift = if sideways { frame / n as f32 } else { 0. };
    let dir = Vec3::new(x + drift * 0.35, y, 1.).normalize();
    let eye = Vec3::new(0.5 + drift, 0.5, if sideways { -0.48 } else { 0.18 + frame / n as f32 });
    let (a, b) = slab(eye, dir.recip(), Vec3::ZERO, Vec3::ONE);
    let a = a.max(0.);
    Ray { p: eye + a * dir, step: dir / n as f32, len: (b - a).max(0.) * n as f32 }
}

// Project the segment midpoint back into the reference pinhole camera.
// This only chooses a candidate. The endpoint test still has to pass.
fn reproject(r: Ray, sideways: bool) -> usize {
    let p = r.p + 0.5 * r.len * r.step;
    let z = p.z - if sideways { -0.48 } else { 0.18 };
    let pixel = |x: f32| ((32. + 64. * (x - 0.5) / z) as usize).min(63);
    pixel(p.x) + pixel(p.y) * 64
}

pub(super) fn traverse(
    tubes: &[Tube],
    bands: &[(Vec3, Vec3); 4],
    sideways: bool,
    id: usize,
    r: Ray,
    mut visit: impl FnMut(usize, usize),
) -> bool {
    if tubes[id].try_runs(r, &mut visit) || tubes[reproject(r, sideways)].try_runs(r, &mut visit) {
        return true;
    }
    let (a, b) = r.span(bands);
    visit(a, b);
    false
}

pub(super) fn bench(v: &Volume, lines: &Lines, bands: &[(Vec3, Vec3); 4]) {
    let grid = Grid::build(v);
    let grid_ms = median(|| Grid::build(v));
    let radius = 2.;
    let count = 4096;
    let cells = super::cells::Trials::new(v);
    for sideways in [false, true] {
        let build =
            || (0..count).map(|i| Tube::build(camera(v.n, i, 0., sideways), &grid, v.n, radius)).collect::<Vec<_>>();
        let tubes = build();
        let setup = median(build);
        let queries: Vec<_> = (0..16)
            .flat_map(|f| {
                (0..count).map(move |i| {
                    let frame = (f as f32 - 7.5) * if sideways { 0.22 } else { 0.113 };
                    (i, camera(v.n, i, frame, sideways))
                })
            })
            .collect();
        cells.bench(v, &queries, sideways, &tubes, bands);
        super::radiance::bench(v, &queries, sideways, &tubes);
        let trace = |(id, r): (usize, Ray), mode: u8| {
            let mut out = Transfer::default();
            let mut samples = 0;
            let mut hit = false;
            let mut visit = |a: usize, b: usize| {
                samples += b.saturating_sub(a);
                r.integrate(v, &mut out, a, b, 0);
            };
            match mode {
                0 => visit(0, r.len.ceil() as usize),
                1 => {
                    let (a, b) = r.span(bands);
                    visit(a, b)
                }
                3 => hit = traverse(&tubes, bands, sideways, id, r, visit),
                _ => lines.runs(r.p, r.p + r.step * r.len, r.len, visit),
            }
            (out, samples, hit)
        };
        let mut hits = 0;
        for &q in &queries {
            let full = trace(q, 0).0;
            for mode in 1..=3 {
                let (t, _, hit) = trace(q, mode);
                assert_eq!(full.error(t), 0.);
                hits += usize::from(hit);
            }
        }
        println!(
            "  camera {} hits {hits}/{} grid {} bytes {grid_ms:.3} ms tubes {} bytes {setup:.3} ms",
            if sideways { "lateral" } else { "inside" },
            queries.len(),
            grid.sums.len() * 4,
            std::mem::size_of_val(&tubes[..])
        );
        for (mode, label) in [(1, "bands"), (2, "mask"), (3, "tube")] {
            let run = || queries.iter().map(|&q| black_box(trace(q, mode)).1).sum::<usize>();
            println!("    {label} {} samples {:.3} ms", run(), median(run));
        }
    }
}

#[test]
fn phase_and_direction_changes() {
    for n in [15, 64, 129] {
        let v = super::synthetic(n, |x, y, z| (x == 1 && y == z) || (x + y + z == n) || (x == n - 1 && y == n - 1));
        let grid = Grid::build(&v);
        for r in super::rays(n, 1024) {
            let tube = Tube::build(r, &grid, n, 2.);
            for fraction in [0., 0.003, 0.49999, 0.5, 0.875, 0.99999] {
                let offset = fraction * r.len.min(1.);
                let a = r.p + offset * r.step;
                let b = r.p + r.len * r.step;
                for (p, q) in [(a, b), (b, a), (a, (b + Vec3::splat(0.75 / n as f32)).min(Vec3::ONE))] {
                    let ray = Ray { p, step: (q - p).normalize_or_zero() / n as f32, len: p.distance(q) * n as f32 };
                    let mut full = Transfer::default();
                    let mut skipped = Transfer::default();
                    ray.integrate(&v, &mut full, 0, ray.len.ceil() as usize, 0);
                    let hit = tube.try_runs(ray, |i, j| ray.integrate(&v, &mut skipped, i, j, 0));
                    if ray.len > 0.001 && (q == b || q == a) {
                        assert!(hit);
                    }
                    if hit {
                        assert_eq!(full.error(skipped), 0.);
                    }
                }
            }
        }
    }
}
