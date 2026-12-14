//! Front-to-back transport through the trilinear light field. Gaps in
//! that field retain stochastic scattering, with a fresh draw per ray.
mod cache;
#[cfg(test)]
mod tests;
use super::radiance::Field;
use crate::{
    scene::medium::{address, index, Medium, Rng, SCALE, SIDE},
    shared::counts::Counts,
    shared::shells::{Ray, NONE},
};
pub(crate) use cache::Cache;
use glam::Vec3;
use glam::Vec4;

#[derive(Clone, Copy, Default)]
pub(crate) enum Method {
    #[default]
    Sample,
    Integrate,
    Reuse,
}

#[derive(Clone, Copy)]
pub(crate) struct Transfer {
    pub source: Vec3,
    pub through: f32,
}

impl Transfer {
    const IDENTITY: Self = Self { source: Vec3::ZERO, through: 1. };

    // The near interval attenuates all light from the farther one.
    fn then(self, far: Self) -> Self {
        Self { source: rayloom::over(self.source, self.through, far.source), through: self.through * far.through }
    }
}

// M_n = integral from 0 to 1 of x exp(-x u) u^n du, x = optical depth.
// Recurrence loses digits for thin cells. Evaluate the Taylor series
// through x^7 there, with omitted term <= 0.4^8 / 8! for every moment.
fn moments(x: f32) -> ([f32; 4], f32) {
    if x <= 0.4 {
        // Four moments in parallel. Each vector of Taylor coefficients
        // is constant, including the factorial and integration divisor.
        const fn term(k: usize, factorial: f32) -> Vec4 {
            let n = k as f32;
            Vec4::new(
                1. / (factorial * n),
                1. / (factorial * (n + 1.)),
                1. / (factorial * (n + 2.)),
                1. / (factorial * (n + 3.)),
            )
        }
        let u = Vec4::splat(-x);
        let mut m = term(7, 720.);
        for coefficient in [term(6, 120.), term(5, 24.), term(4, 6.), term(3, 2.), term(2, 1.), term(1, 1.)] {
            m = m.mul_add(u, coefficient);
        }
        m *= x;
        (m.to_array(), 1. - m.x)
    } else {
        let x = x as f64;
        let t = (-x).exp();
        let mut m = [1. - t; 4];
        for n in 1..4 {
            m[n] = n as f64 * m[n - 1] / x - t;
        }
        (m.map(|v| v as f32), t as f32)
    }
}

// Restrict trilinear interpolation to p + u*d. Integrate the resulting
// cubic exactly up to the precision of the exponential moments.
fn cell(corners: [Vec3; 8], p: Vec3, d: Vec3, depth: f32) -> Transfer {
    let ([m0, m1, m2, m3], through) = moments(depth);
    let layer = |a: Vec3, b: Vec3, c: Vec3, e: Vec3| {
        let dx = b - a;
        let dy = c - a;
        let xy = e - c - dx;
        [a + dx * p.x + (dy + xy * p.x) * p.y, dx * d.x + dy * d.y + xy * (d.x * p.y + d.y * p.x), xy * (d.x * d.y)]
    };
    let [a, b, c, e, f, g, h, i] = corners;
    let [l0, l1, l2] = layer(a, b, c, e);
    let [h0, h1, h2] = layer(f, g, h, i);
    let source = l0 * m0
        + l1 * m1
        + l2 * m2
        + (h0 - l0) * (p.z * m0 + d.z * m1)
        + (h1 - l1) * (p.z * m1 + d.z * m2)
        + (h2 - l2) * (p.z * m2 + d.z * m3);
    Transfer { source, through }
}

pub(crate) struct Segment<'a> {
    pub ray: Ray,
    pub length: f32,
    pub used: usize,
    pub entry: usize,
    pub exit: usize,
    pub light: &'a Field,
    pub medium: &'a Medium,
}

impl Segment<'_> {
    // Sample optical distance only in the intervals with no probes.
    // The transfer up to that event, or up to the exit, already includes
    // every possible first collision in the illuminated intervals.
    pub fn integrate(&self, rng: &mut Rng, cache: Option<&mut Cache>, stats: &mut Counts) -> (Transfer, Option<Vec3>) {
        let mut tau = -rng.next().ln();
        // A new isotropic direction has no coherent surface entry.
        let cache = cache.filter(|_| self.entry != NONE);
        if let Some(hit) = cache.as_ref().and_then(|c| c.find(self)) {
            stats.transfer_hits += 1;
            return hit.evaluate(self, tau);
        }
        stats.integrations += 1;
        let mut record = cache.as_ref().map(|_| cache::Record::new(self));
        let mut result = Transfer::IDENTITY;
        let mut event = None;
        let ray = self.ray;
        let mut xyz = address(ray.p);
        let mut lower = Vec3::from_array(xyz.map(|v| v as f32));
        let start = (ray.p + 1.) * SCALE;
        let velocity = ray.d * SCALE;
        let step = velocity.signum();
        let inv = velocity.recip();
        let mut edges = (lower + step.max(Vec3::ZERO) - start) * inv;
        edges = Vec3::select(velocity.cmpeq(Vec3::ZERO), Vec3::splat(f32::INFINITY), edges);
        let mut t = 0.;
        loop {
            let edge = edges.min_element();
            let end = edge.min(self.length);
            if end > t {
                let i = index(xyz);
                let depth = self.medium.rate(i) * (end - t);
                if let Some(rgb) = self.light.corners(i, self.used) {
                    stats.integrated_cells += 1;
                    let p = start + velocity * t - lower;
                    result = result.then(cell(rgb, p, velocity * (end - t), depth));
                } else if depth > 0. {
                    if event.is_none() {
                        if tau < depth {
                            let p = ray.at(t + (end - t) * (tau / depth));
                            if record.is_none() {
                                return (result, Some(p));
                            }
                            // Finish the record even on an early event.
                            // Selection must be independent of survival.
                            event = Some((result, Some(p)));
                        }
                        tau -= depth;
                    }
                    if let Some(r) = &mut record {
                        if !r.gap(t, end, depth, result) {
                            if let Some(hit) = event {
                                return hit;
                            }
                            record = None;
                        }
                    }
                }
                t = end;
            }
            if end >= self.length {
                break;
            }
            // At an edge or corner advance each tied axis in turn.
            let k = if edge == edges.x {
                0
            } else if edge == edges.y {
                1
            } else {
                2
            };
            lower[k] += step[k];
            if lower[k] < 0. || lower[k] >= SIDE as f32 {
                break;
            }
            xyz[k] = lower[k] as usize;
            edges[k] = (lower[k] + step[k].max(0.) - start[k]) * inv[k];
        }
        if let (Some(c), Some(r)) = (cache, record) {
            c.store(r, result);
        }
        event.unwrap_or((result, None))
    }
}
