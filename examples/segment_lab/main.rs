//! CPU volume experiments and an optional headless GPU beam benchmark.
mod beams;
mod bounds;
mod cells;
mod line;
#[cfg(feature = "gpu")]
mod metal;
mod motion;
mod radiance;
#[path = "../../src/rng.rs"]
mod rng;
mod share;
mod transfer;
use glam::{Vec3, Vec4};
use line::Lines;
use rng::Rng;
use std::{hint::black_box, time::Instant};
use transfer::{Suffix, Transfer};

struct Volume {
    n: usize,
    data: Vec<Vec4>,
}
impl Volume {
    fn occupied(&self) -> impl Iterator<Item = usize> + '_ {
        self.data.iter().enumerate().filter_map(|(i, v)| (*v != Vec4::ZERO).then_some(i))
    }
    fn sample(&self, p: Vec3) -> Vec4 {
        let n = self.n;
        let q = (p * n as f32 - 0.5).clamp(Vec3::ZERO, Vec3::splat((n - 1) as f32));
        let z = q.z as usize;
        self.plane(q, z).lerp(self.plane(q, (z + 1).min(n - 1)), q.z - z as f32)
    }
    // q is clamped in texel coordinates, z selects the slice.
    #[inline]
    fn plane(&self, q: Vec3, z: usize) -> Vec4 {
        let n = self.n;
        let x = q.x as usize;
        let y = q.y as usize;
        let row = |j: usize| {
            let base = (z * n + j) * n;
            self.data[base + x].lerp(self.data[base + (x + 1).min(n - 1)], q.x - x as f32)
        };
        row(y).lerp(row((y + 1).min(n - 1)), q.y - y as f32)
    }
    fn bands(&self) -> [(Vec3, Vec3); 4] {
        let mut bands = [(Vec3::ONE, Vec3::ZERO); 4];
        let n = self.n;
        for i in self.occupied() {
            let y = i / n % n * 4 / n;
            let (lo, hi) = &mut bands[y];
            let p = Vec3::new((i % n) as f32 + 0.5, 0., (i / n / n) as f32 + 0.5);
            *lo = lo.min((p - 1.) / n as f32).with_y(y as f32 * 0.25 - 1. / n as f32);
            *hi = hi.max((p + 1.) / n as f32).with_y((y + 1) as f32 * 0.25 + 1. / n as f32);
        }
        bands
    }
}
#[cfg(feature = "gpu")]
fn bunny() -> Volume {
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/models/stanford-bunny.cloud")).unwrap();
    let n = 128usize;
    let (mask, raw) = bytes.split_at(n.pow(3) / 8);
    let mut values = raw.as_chunks::<2>().0.iter().map(|&v| half::f16::from_le_bytes(v).to_f32());
    let data = (0..n.pow(3))
        .map(|i| {
            if mask[i / 8] & (1 << (i % 8)) == 0 {
                Vec4::ZERO
            } else {
                Vec4::from_array(std::array::from_fn(|_| values.next().unwrap()))
            }
        })
        .collect();
    assert!(values.next().is_none());
    Volume { n, data }
}

#[derive(Clone, Copy)]
struct Ray {
    p: Vec3,
    step: Vec3,
    len: f32,
}
fn slab(p: Vec3, inv: Vec3, lo: Vec3, hi: Vec3) -> (f32, f32) {
    let a = (lo - p) * inv;
    let b = (hi - p) * inv;
    (a.min(b).max_element(), a.max(b).min_element())
}
fn rays(n: usize, count: usize) -> Vec<Ray> {
    let mut r = Rng(792);
    (0..count)
        .map(|i| {
            let o = Vec3::new(r.next(), r.next(), r.next());
            let z = 2. * r.next() - 1.;
            let (s, c) = (r.next() * std::f32::consts::TAU).sin_cos();
            let d = Vec3::new(c * (1. - z * z).sqrt(), s * (1. - z * z).sqrt(), z);
            let (mut a, mut b) = slab(o, d.recip(), Vec3::ZERO, Vec3::ONE);
            if i % 3 == 1 {
                a = 0.;
            }
            if i % 3 == 2 {
                a *= r.next();
                b *= r.next();
            }
            Ray { p: o + a * d, step: d / n as f32, len: (b - a) * n as f32 }
        })
        .collect()
}
impl Ray {
    fn span(self, bands: &[(Vec3, Vec3); 4]) -> (usize, usize) {
        let inv = Vec3::select(self.step.abs().cmplt(Vec3::splat(1e-12)), Vec3::splat(1e-12), self.step).recip();
        let (mut first, mut last) = (self.len + 2., -2f32);
        for &(lo, hi) in bands {
            if lo.x > hi.x {
                continue;
            }
            let (a, b) = slab(self.p, inv, lo, hi);
            if a <= b {
                first = first.min(a);
                last = last.max(b);
            }
        }
        ((first.floor() - 1.) as usize, ((last.ceil() + 1.) as usize).min(self.len.ceil() as usize))
    }
    fn at(self, v: &Volume, t: f32) -> Vec4 {
        v.sample(self.p + t * self.step)
    }
    fn integrate(self, v: &Volume, out: &mut Transfer, start: usize, end: usize, base: usize) {
        for i in start..end {
            let w = (self.len - i as f32).min(1.);
            let t = i as f32 + w * 0.5;
            out.push(self.at(v, t) * w, t as f64 - base as f64);
        }
    }
}
fn median<T>(mut run: impl FnMut() -> T) -> f64 {
    let mut times = [0.; 7];
    for t in &mut times {
        let start = Instant::now();
        let result = run();
        *t = start.elapsed().as_secs_f64() * 1000.;
        black_box(result);
    }
    times.sort_by(f64::total_cmp);
    times[3]
}
fn experiment(name: &str, v: Volume) {
    let rays = rays(v.n, 16384);
    let bands = v.bands();
    let build = || Lines::build(v.n, v.occupied());
    let lines = build();
    println!("{name} n={} mask={} bytes build={:.3} ms", v.n, lines.bytes(), median(build));
    let trace = |r: Ray, mode: u8| {
        let mut out = Transfer::default();
        let mut samples = 0;
        let mut visit = |a: usize, b: usize| {
            samples += b.saturating_sub(a);
            r.integrate(&v, &mut out, a, b, 0);
        };
        match mode {
            0 => visit(0, r.len.ceil() as usize),
            1 => {
                let (a, b) = r.span(&bands);
                visit(a, b)
            }
            _ => lines.runs(r.p, r.p + r.step * r.len, r.len, visit),
        }
        (out, samples)
    };
    for &r in &rays {
        let full = trace(r, 0).0;
        for m in 1..=2 {
            assert_eq!(full.error(trace(r, m).0), 0.);
        }
    }
    for (mode, label) in ["full", "bands", "mask"].into_iter().enumerate() {
        let run = || rays.iter().map(|&r| black_box(trace(r, mode as u8)).1).sum::<usize>();
        println!("  {label} {} samples {:.3} ms", run(), median(run));
    }
    motion::bench(&v, &lines, &bands);
    reuse(&v, &rays[..4096], &bands);
}
fn reuse(v: &Volume, rays: &[Ray], bands: &[(Vec3, Vec3); 4]) {
    let build = || rays.iter().map(|&r| Suffix::build(r.len as usize, |i| r.at(v, i as f32 + 0.5))).collect::<Vec<_>>();
    let tables = build();
    let spans = rays.iter().map(|r| r.span(bands)).collect::<Vec<_>>();
    let mut rng = Rng(72);
    let mut queries = vec![];
    for _ in 0..8 {
        for (id, r) in rays.iter().enumerate() {
            let a = (rng.next() * r.len) as usize;
            let end = a as f32 + rng.next() * (r.len - a as f32);
            queries.push((id, a, end));
        }
    }
    let calc = |(id, a, end): (usize, usize, f32), cached: bool| {
        let r = rays[id];
        let b = end as usize;
        let mut t = if cached {
            tables[id].query(a, b)
        } else {
            let mut t = Transfer::default();
            let (lo, hi) = spans[id];
            r.integrate(v, &mut t, a.max(lo), b.min(hi), a);
            t
        };
        let w = end.fract();
        if w > 0. {
            let x = b as f32 + w * 0.5;
            t.push(r.at(v, x) * w, x as f64 - a as f64);
        }
        t
    };
    // Deliberately shift the start half a step. Test the tempting shortcut
    // of a short first sample followed by the old lattice.
    let mut changed = 0;
    let mut tested = 0;
    let mut worst = 0f64;
    for (id, &r) in rays.iter().enumerate() {
        let n = r.len as usize;
        if n < 2 {
            continue;
        }
        let shifted = Ray { p: r.p + 0.5 * r.step, len: n as f32 - 0.5, ..r };
        let mut exact = Transfer::default();
        shifted.integrate(v, &mut exact, 0, n, 0);
        let mut approx = Transfer::default();
        approx.push(r.at(v, 0.75) * 0.5, 0.25);
        let tail = tables[id].query(1, n);
        approx.value += approx.t * (tail.value + glam::DVec4::W * (0.5 * (1. - tail.t)));
        approx.t *= tail.t;
        let delta = (approx.value - exact.value).truncate().abs().max_element().max((approx.t - exact.t).abs());
        tested += 1;
        changed += usize::from(delta > 1e-5);
        worst = worst.max(delta);
    }
    println!("  shifted grid shortcut changes {changed}/{tested} max RGB or T deviation {worst:.3e}");
    let setup = median(build);
    println!("  compact suffix {} bytes setup={setup:.3} ms", tables.iter().map(Suffix::bytes).sum::<usize>());
    for kind in ["fractional end", "aligned", "long aligned"] {
        if kind == "aligned" {
            for q in &mut queries {
                q.2 = q.2.floor();
            }
        }
        if kind == "long aligned" {
            for (id, a, b) in &mut queries {
                let len = rays[*id].len.floor();
                *a = (rng.next() * len * 0.25) as usize;
                *b = (len * (1. - rng.next() * 0.25)).floor();
            }
        }
        let error = queries.iter().map(|&q| calc(q, false).error(calc(q, true))).fold(0., f64::max);
        assert!(error < 1e-8);
        let timed = |cache| {
            median(|| {
                for &q in &queries {
                    black_box(calc(q, cache));
                }
            })
        };
        let direct = timed(false);
        let cached = timed(true);
        let breakeven = if direct > cached { 8. * setup / (direct - cached) } else { f64::INFINITY };
        println!("  {kind} error={error:.2e} direct={direct:.3} ms lookup={cached:.3} ms {:.2}x break-even={breakeven:.1} queries/line",direct/cached);
    }
}
fn synthetic(n: usize, occupied: impl Fn(usize, usize, usize) -> bool) -> Volume {
    let data = (0..n.pow(3))
        .map(|i| if occupied(i % n, i / n % n, i / n / n) { Vec4::new(0.1, 0.08, 0.02, 0.2) } else { Vec4::ZERO })
        .collect();
    Volume { n, data }
}
fn main() {
    #[cfg(feature = "gpu")]
    if std::env::args().any(|a| a == "--beam-gpu") {
        return metal::bench();
    }
    if std::env::args().any(|a| a == "--beams") {
        return beams::bench();
    }
    if std::env::args().any(|a| a == "--adaptive") {
        return share::adaptive::bench();
    }
    if std::env::args().any(|a| a == "--share") {
        return share::bench();
    }
    if std::env::args().any(|a| a == "--bounds") {
        return bounds::bench();
    }
    #[cfg(feature = "gpu")]
    experiment("bunny", bunny());
    experiment("sheets", synthetic(128, |x, _, _| x == 8 || x == 119));
    experiment("dense", synthetic(64, |_, _, _| true));
}

#[test]
fn conservative_runs() {
    for n in [8, 32, 67, 128] {
        let v = synthetic(n, |x, y, z| (x == 0 && y == 0) || (y == n - 1 && z == n - 1) || (x == n / 2 && z == n / 2));
        let lines = Lines::build(n, v.occupied());
        let check = |r: Ray| {
            let mut visited = vec![false; r.len.ceil() as usize];
            lines.runs(r.p, r.p + r.step * r.len, r.len, |a, b| {
                for slot in &mut visited[a..b] {
                    assert!(!*slot);
                    *slot = true;
                }
            });
            for (i, hit) in visited.into_iter().enumerate() {
                if !hit {
                    let t = i as f32 + 0.5 * (r.len - i as f32).min(1.);
                    assert_eq!(r.at(&v, t), Vec4::ZERO);
                }
            }
        };
        for r in rays(n, 8192) {
            check(r)
        }
        for x in [0., 0.5, 1.] {
            for p in [Vec3::splat(x), Vec3::new(0., x, 1.), Vec3::new(x, 1., x)] {
                for q in [p, Vec3::ONE - p, p.with_y(0.), p.with_x(1.), p.with_z(0.)] {
                    check(Ray { p, step: (q - p).normalize_or_zero() / n as f32, len: p.distance(q) * n as f32 });
                }
            }
        }
    }
}
