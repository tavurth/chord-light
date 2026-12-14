//! Factor a line through a unit cube into two slope/intercept pairs.
//! A table entry is a set of possible depths, never a colour estimate.
use glam::Vec3;
const DEPTH: usize = 32;
const SLOPES: usize = 32;
const OFFSETS: usize = 128;

pub struct Lines(Vec<u32>);

fn bins(lo: f32, hi: f32, n: usize) -> std::ops::RangeInclusive<usize> {
    let index = |v: f32| ((v * n as f32) as usize).min(n - 1);
    index(lo - 0.00001)..=index(hi + 0.00001)
}

fn range_mask(lo: f32, hi: f32) -> u32 {
    let span = bins(lo, hi, DEPTH);
    (u32::MAX << *span.start()) & (u32::MAX >> (31 - *span.end()))
}

impl Lines {
    // Mark every slab touched by a contributing texel's linear filter.
    // No assumptions about connectedness, object type or lighting.
    pub fn build(n: usize, occupied: impl Iterator<Item = usize>) -> Self {
        let mut projection = vec![0u32; 6 * n];
        for id in occupied {
            let p = [id % n, id / n % n, id / n / n];
            for axis in 0..3 {
                let z = p[axis] as f32;
                let bits = range_mask((z - 0.5) / n as f32, (z + 1.5) / n as f32);
                for j in 0..2 {
                    projection[(axis * 2 + j) * n + p[(axis + j + 1) % 3]] |= bits;
                }
            }
        }
        let mut table = vec![0u32; 6 * SLOPES * OFFSETS];
        for (plane, strip) in projection.chunks_exact(n).enumerate() {
            for k in 0..SLOPES {
                let step = 2. / SLOPES as f32;
                let m = k as f32 * step - 1.;
                let row = (plane * SLOPES + k) * OFFSETS;
                for slab in 0..DEPTH {
                    // b = x - m*z. Bilinear extrema occur at the four corners.
                    let z = slab as f32 / DEPTH as f32 - 0.5;
                    let end = z + 1. / DEPTH as f32;
                    let corners = [m * z, m * end, (m + step) * z, (m + step) * end];
                    let min = corners.into_iter().fold(f32::INFINITY, f32::min);
                    let max = corners.into_iter().fold(f32::NEG_INFINITY, f32::max);
                    for (i, &word) in strip.iter().enumerate() {
                        if word & (1 << slab) == 0 {
                            continue;
                        }
                        let x = (i as f32 + 0.5) / n as f32 - 0.5;
                        let r = 1. / n as f32;
                        for offset in bins((x - r - max + 1.) * 0.5, (x + r - min + 1.) * 0.5, OFFSETS) {
                            table[row + offset] |= 1 << slab;
                        }
                    }
                }
            }
        }
        Self(table)
    }

    pub fn bytes(&self) -> usize {
        self.0.len() * 4
    }

    // Coordinates in [0,1]^3. Query only the occupied runs on [a,b].
    // Convert each run back to the original sample grid before sampling.
    pub fn runs(&self, a: Vec3, b: Vec3, steps: f32, mut visit: impl FnMut(usize, usize)) {
        let d = b - a;
        let axis = d.abs().max_position();
        let dz = d[axis];
        if dz.abs() < 1e-6 {
            visit(0, steps.ceil() as usize);
            return;
        }
        let mut mask = range_mask(a[axis].min(b[axis]), a[axis].max(b[axis]));
        for j in 0..2 {
            let x = (axis + j + 1) % 3;
            let m = d[x] / dz;
            let offset = (a[x] - 0.5) - m * (a[axis] - 0.5);
            let bin = |v: f32, n: usize| (((v + 1.) * (n as f32 * 0.5)) as usize).min(n - 1);
            mask &= self.0[((axis * 2 + j) * SLOPES + bin(m, SLOPES)) * OFFSETS + bin(offset, OFFSETS)];
        }
        visit_mask(mask, a[axis], dz, steps, visit);
    }
}

pub(super) fn visit_mask(mut mask: u32, origin: f32, dz: f32, steps: f32, mut visit: impl FnMut(usize, usize)) {
    let start = if dz < 0. {
        mask = mask.reverse_bits();
        1. - origin
    } else {
        origin
    };
    let scale = steps / dz.abs();
    let mut prev = 0;
    while mask != 0 {
        let lo = mask.trailing_zeros();
        let hi = lo + (mask >> lo).trailing_ones();
        let index = |i: u32| (i as f32 / DEPTH as f32 - start) * scale;
        let first = ((index(lo).floor() - 1.) as usize).max(prev);
        let last = ((index(hi).ceil() + 1.) as usize).min(steps.ceil() as usize);
        if last > first {
            visit(first, last);
            prev = last;
        }
        if hi == 32 {
            break;
        }
        mask &= u32::MAX << hi;
    }
}
