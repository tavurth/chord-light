//! Exact multiaffine interpolation for arbitrary ray origins and directions.
//! Each brick contains B^3 cells and the positive-side border of knots.
use super::{
    median,
    motion::{traverse, Tube},
    Ray, Transfer, Volume,
};
use glam::{Vec3, Vec4};
use std::hint::black_box;

#[inline]
fn evaluate(data: &[Vec4], base: usize, w: usize, f: Vec3) -> Vec4 {
    let k = &data[base..=base + w * w + w + 1];
    let row = |i: usize| k[i].lerp(k[i + 1], f.x);
    let plane = |i| row(i).lerp(row(i + w), f.y);
    plane(0).lerp(plane(w * w), f.z)
}

// Reuse the existing dense data. At the upper boundary use the last cell
// with fraction one, avoiding eight separate neighbor clamps.
#[inline]
fn dense(v: &Volume, p: Vec3) -> Vec4 {
    let n = v.n;
    if n == 1 {
        return v.data[0];
    }
    let q = (p * n as f32 - 0.5).clamp(Vec3::ZERO, Vec3::splat((n - 1) as f32));
    let lower = q.floor().min(Vec3::splat((n - 2) as f32));
    let [x, y, z] = lower.as_uvec3().to_array().map(|x| x as usize);
    evaluate(&v.data, (z * n + y) * n + x, n, q - lower)
}

struct Cells<const B: usize> {
    n: usize,
    side: usize,
    offsets: Box<[u32]>,
    knots: Box<[Vec4]>,
}

impl<const B: usize> Cells<B> {
    fn build(v: &Volume) -> Self {
        let n = v.n;
        let side = n.div_ceil(B);
        let width = B + 1;
        let size = width.pow(3);
        let mut offsets = vec![0u32; side.pow(3)];
        let mut knots = Vec::new();
        for (id, offset) in offsets.iter_mut().enumerate() {
            let first = knots.len();
            let [x, y, z] = [id % side, id / side % side, id / side / side].map(|x| x * B);
            let mut empty = true;
            for k in z..z + width {
                for j in y..y + width {
                    let base = (k.min(n - 1) * n + j.min(n - 1)) * n;
                    for i in x..x + width {
                        let value = v.data[base + i.min(n - 1)];
                        empty &= value == Vec4::ZERO;
                        knots.push(value);
                    }
                }
            }
            if empty {
                knots.truncate(first)
            } else {
                *offset = u32::try_from(first + 1).unwrap();
                debug_assert_eq!(knots.len() - first, size);
            }
        }
        Self { n, side, offsets: offsets.into_boxed_slice(), knots: knots.into_boxed_slice() }
    }

    #[inline]
    fn sample(&self, p: Vec3) -> Vec4 {
        let q = (p * self.n as f32 - 0.5).clamp(Vec3::ZERO, Vec3::splat((self.n - 1) as f32));
        let [x, y, z] = q.as_uvec3().to_array().map(|a| a as usize);
        let id = (z / B * self.side + y / B) * self.side + x / B;
        let offset = self.offsets[id];
        if offset == 0 {
            return Vec4::ZERO;
        }
        let w = B + 1;
        let base = offset as usize - 1 + (z % B * w + y % B) * w + x % B;
        evaluate(&self.knots, base, w, q - q.floor())
    }

    fn measured(v: &Volume) -> Self {
        let build = || Self::build(v);
        let cells = build();
        let bytes = std::mem::size_of_val(&*cells.knots) + std::mem::size_of_val(&*cells.offsets);
        println!("  cells B={B} bytes {bytes} build {:.3} ms", median(build));
        cells
    }
}
// The single-cell layout can also store polynomial coefficients.
// Successive differences along x, y, z give the eight power-basis terms.
struct Polynomial(Cells<1>);
impl Polynomial {
    fn build(v: &Volume) -> Self {
        let mut cells = Cells::build(v);
        for k in cells.knots.as_chunks_mut::<8>().0 {
            for bit in [1, 2, 4] {
                for i in 0..8 {
                    if i & bit != 0 {
                        k[i] -= k[i ^ bit];
                    }
                }
            }
        }
        Self(cells)
    }
    #[inline]
    fn sample(&self, p: Vec3) -> Vec4 {
        let n = self.0.n;
        let q = (p * n as f32 - 0.5).clamp(Vec3::ZERO, Vec3::splat((n - 1) as f32));
        let [x, y, z] = q.as_uvec3().to_array().map(|x| x as usize);
        let offset = self.0.offsets[(z * n + y) * n + x];
        if offset == 0 {
            return Vec4::ZERO;
        }
        let base = offset as usize - 1;
        let k = &self.0.knots[base..base + 8];
        let f = q - q.floor();
        let row = |i: usize| k[i] + f.x * k[i + 1];
        let plane = |i| row(i) + f.y * row(i + 2);
        plane(0) + f.z * plane(4)
    }
}

pub(super) struct Trials(Cells<1>, Cells<4>, Cells<8>, Polynomial);
impl Trials {
    pub(super) fn new(v: &Volume) -> Self {
        let poly = || Polynomial::build(v);
        println!("  polynomial build {:.3} ms", median(poly));
        Self(Cells::measured(v), Cells::measured(v), Cells::measured(v), poly())
    }
    pub(super) fn bench(
        &self,
        v: &Volume,
        queries: &[(usize, Ray)],
        sideways: bool,
        tubes: &[Tube],
        bands: &[(Vec3, Vec3); 4],
    ) {
        let refs = queries
            .iter()
            .map(|&(_, r)| {
                let mut t = Transfer::default();
                r.integrate(v, &mut t, 0, r.len.ceil() as usize, 0);
                t
            })
            .collect::<Vec<_>>();
        println!("  cell trials sideways={sideways}");
        let batch = Batch { queries, sideways, tubes, bands, refs };
        batch.measure("direct", true, |p| v.sample(p));
        batch.measure("dense", true, |p| dense(v, p));
        batch.measure("B1", true, |p| self.0.sample(p));
        batch.measure("B4", true, |p| self.1.sample(p));
        batch.measure("B8", true, |p| self.2.sample(p));
        batch.measure("power", false, |p| self.3.sample(p));
    }
}

struct Batch<'a> {
    queries: &'a [(usize, Ray)],
    sideways: bool,
    tubes: &'a [Tube],
    bands: &'a [(Vec3, Vec3); 4],
    refs: Vec<Transfer>,
}
impl Batch<'_> {
    fn measure(&self, label: &str, exact: bool, sample: impl Fn(Vec3) -> Vec4) {
        let trace = |(id, r): (usize, Ray)| {
            let mut out = Transfer::default();
            traverse(self.tubes, self.bands, self.sideways, id, r, |a, b| {
                for i in a..b {
                    let weight = (r.len - i as f32).min(1.);
                    let t = i as f32 + 0.5 * weight;
                    out.push(sample(r.p + t * r.step) * weight, t as f64);
                }
            });
            out
        };
        let mut changed = 0;
        let mut worst = 0f64;
        for (&q, &reference) in self.queries.iter().zip(&self.refs) {
            let error = reference.error(trace(q));
            if exact {
                assert_eq!(error, 0.);
            }
            changed += usize::from(error > 0.);
            worst = worst.max(error);
        }
        let ms = median(|| {
            for &q in self.queries {
                black_box(trace(q));
            }
        });
        println!("    {label} {ms:.3} ms changed {changed}/{} max {worst:.3e}", self.queries.len());
    }
}

#[test]
fn arbitrary_motion() {
    for n in [1, 3, 11, 32, 67] {
        let mut v = super::synthetic(n, |x, y, z| x == 0 || y == z || z == n - 1);
        for (i, s) in v.data.iter_mut().enumerate() {
            *s *= ((i * 13 + 1) % 997) as f32 / 997.;
        }
        let one = Cells::<1>::build(&v);
        let four = Cells::<4>::build(&v);
        let check = |p| {
            assert_eq!(v.sample(p), dense(&v, p));
            assert_eq!(v.sample(p), one.sample(p));
            assert_eq!(v.sample(p), four.sample(p));
        };
        for r in super::rays(n, 4096) {
            for i in 0..r.len.ceil() as usize {
                check(r.p + (i as f32 + 0.5) * r.step);
            }
        }
        for i in 0..=n {
            let p = (i as f32 + 0.5) / n as f32;
            check(Vec3::new(p, 0., 1.));
            check(Vec3::splat(p));
        }
    }
}
