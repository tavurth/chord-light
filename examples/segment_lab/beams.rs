//! Dual subdivision of a ray packet and its sample intervals.
//! All ray coordinates are in the unit cube. Only empty boxes are culled.
use super::{
    bounds::State,
    median,
    motion::{camera_at, Grid, Tube},
    share::{direct, full},
    Ray, Volume,
};
use glam::Vec3;
use std::hint::black_box;

#[derive(Clone, Copy)]
struct Beam {
    p_min: Vec3,
    p_max: Vec3,
    d_min: Vec3,
    d_max: Vec3,
    end: usize,
}
impl Beam {
    fn fit(rays: &[Ray]) -> Self {
        let r = rays[0];
        let mut b = Self { p_min: r.p, p_max: r.p, d_min: r.step, d_max: r.step, end: r.len.ceil() as usize };
        for r in &rays[1..] {
            b.p_min = b.p_min.min(r.p);
            b.p_max = b.p_max.max(r.p);
            b.d_min = b.d_min.min(r.step);
            b.d_max = b.d_max.max(r.step);
            b.end = b.end.max(r.len.ceil() as usize);
        }
        b
    }
    fn bounds(self, a: usize, b: usize) -> (Vec3, Vec3) {
        // The step midpoint, including a shortened last step, lies in
        // [a,b]. Both signs of each direction component are possible.
        (
            self.p_min + (self.d_min * a as f32).min(self.d_min * b as f32),
            self.p_max + (self.d_max * a as f32).max(self.d_max * b as f32),
        )
    }
}
#[derive(Default, Debug)]
struct Stats {
    boxes: usize,
    splits: usize,
    empty: usize,
    shared_empty: usize,
    samples: usize,
}
struct March<'a> {
    n: usize,
    unit: usize,
    grid: &'a Grid,
    leaf: usize,
    stats: Stats,
}
impl March<'_> {
    // Children share the already traversed prefix. Returning from a
    // subdivision lets the parent resume as one beam at the next interval.
    fn visit(
        &mut self,
        beam: Beam,
        rays: &[Ray],
        offset: usize,
        a: usize,
        end: usize,
        emit: &mut impl FnMut(usize, usize, usize, usize),
    ) {
        let b = end.min(beam.end);
        if a >= b {
            return;
        }
        let n = self.n as f32;
        let (lo, hi) = beam.bounds(a, b);
        let (occupied, total) = self.grid.coverage(lo * n, hi * n);
        self.stats.boxes += 1;
        if occupied == 0 {
            self.stats.empty += 1;
            if rays.len() > 1 {
                self.stats.shared_empty += 1;
            }
            return;
        }
        if occupied < total {
            let spread = ((beam.p_max - beam.p_min) + (beam.d_max - beam.d_min) * b as f32).max_element() * n;
            let split = rays.len() > self.leaf && rays.len().is_multiple_of(4) && spread > 2.;
            if b - a > self.unit && (!split || (b - a) as f32 > spread) {
                let mid = a + (b - a).div_ceil(self.unit) / 2 * self.unit;
                self.visit(beam, rays, offset, a, mid, emit);
                self.visit(beam, rays, offset, mid, b, emit);
                return;
            }
            if split {
                self.stats.splits += 1;
                let len = rays.len() / 4;
                for (i, rs) in rays.chunks_exact(len).enumerate() {
                    self.visit(Beam::fit(rs), rs, offset + i * len, a, b, emit);
                }
                return;
            }
        }
        // Even a fully occupied brick box can contain empty texels.
        // It only stops subdivision. Every ray retains its own integral.
        emit(offset, rays.len(), a, b);
    }
}

// Keep one identical code path for the baseline and dense fallback.
#[inline(always)]
fn band_march(v: &Volume, bands: &[(Vec3, Vec3); 4], rays: &[Ray], out: &mut [State]) -> usize {
    let mut samples = 0;
    for (&r, s) in rays.iter().zip(out) {
        *s = State::START;
        let (a, b) = r.span(bands);
        samples += b.saturating_sub(a);
        direct(v, r, s, a, b);
    }
    samples
}

fn render<const DEFER: bool>(
    v: &Volume,
    grid: &Grid,
    bands: &[(Vec3, Vec3); 4],
    rays: &[Ray],
    out: &mut [State],
    root: usize,
    leaf: usize,
) -> Stats {
    assert_eq!(rays.len(), out.len());
    // A fully occupied brick grid cannot prove any gaps. Bypass the tree.
    let (occupied, total) = grid.coverage(Vec3::ZERO, Vec3::splat(v.n as f32));
    if occupied == total {
        return Stats { samples: band_march(v, bands, rays, out), ..Stats::default() };
    }
    let mut march = March { n: v.n, grid, leaf, unit: 4, stats: Stats::default() };
    let mut masks = if DEFER { vec![0u64; root] } else { Vec::new() };
    let mut samples = 0;
    if !DEFER {
        out.fill(State::START);
    }
    for (rs, dst) in rays.chunks(root).zip(out.chunks_mut(root)) {
        let beam = Beam::fit(rs);
        let unit = 4.max(beam.end.div_ceil(64));
        march.unit = unit;
        if DEFER {
            masks[..rs.len()].fill(0);
        }
        march.visit(beam, rs, 0, 0, beam.end, &mut |offset, count, a, b| {
            if DEFER {
                // All lower bounds are aligned. Upper bounds may be
                // shortened by ray lengths. Clip again during evaluation.
                let bits = (u64::MAX << (a / unit)) & (u64::MAX >> (64 - b.div_ceil(unit)));
                for m in &mut masks[offset..offset + count] {
                    *m |= bits;
                }
            } else {
                for i in offset..offset + count {
                    let r = rs[i];
                    let last = b.min(r.len.ceil() as usize);
                    samples += last.saturating_sub(a);
                    direct(v, r, &mut dst[i], a, last);
                }
            }
        });
        if DEFER {
            for ((&r, s), &mask) in rs.iter().zip(dst).zip(&masks) {
                let mut result = State::START;
                let mut bits = mask;
                while bits != 0 {
                    let a = bits.trailing_zeros();
                    let b = a + (bits >> a).trailing_ones();
                    let start = a as usize * unit;
                    let end = (b as usize * unit).min(r.len.ceil() as usize);
                    samples += end.saturating_sub(start);
                    direct(v, r, &mut result, start, end);
                    if b == 64 {
                        break;
                    }
                    bits &= u64::MAX << b;
                }
                *s = result;
            }
        }
    }
    march.stats.samples = samples;
    march.stats
}
fn morton(i: usize, bits: usize) -> (usize, usize) {
    let axis = |shift: usize| (0..bits).fold(0, |a, k| a | (((i >> (2 * k + shift)) & 1) << k));
    (axis(0), axis(1))
}
pub(super) fn camera_rays(n: usize, width: usize, inside: bool) -> Vec<Ray> {
    // Four by four 64x64 patches. Full view at 256 square.
    (0..65536)
        .map(|i| {
            let (x, y) = morton(i % 4096, 6);
            let patch = width / 4;
            let start = (patch - 64) / 2;
            let pixel = (i / 4096 % 4) * patch + start + x + (i / 16384 * patch + start + y) * width;
            camera_at(n, pixel, 0.43, !inside, width)
        })
        .collect()
}
fn experiment(name: &str, v: Volume) {
    let grid = Grid::build(&v);
    let bands = v.bands();
    println!("{name} grid {:.3} ms", median(|| Grid::build(&v)));
    for (width, inside) in [(256, false), (256, true), (1024, false)] {
        let rays = camera_rays(v.n, width, inside);
        let reference: Vec<_> = rays.iter().map(|&r| full(&v, r)).collect();
        let mut out = vec![State::START; rays.len()];
        let base = |out: &mut [State]| band_march(&v, &bands, &rays, out);
        let samples = base(&mut out);
        assert_eq!(out, reference);
        let baseline = median(|| {
            black_box(base(&mut out));
            black_box(&out);
        });
        println!("  width {width} inside {inside} bands {baseline:.3} ms {samples} samples");
        // Compare an 8x8 tile sharing a single tube. Rebuild for each pose.
        let build_tubes =
            || rays.as_chunks::<64>().0.iter().map(|rs| Tube::build(rs[15], &grid, v.n, 2.)).collect::<Vec<_>>();
        let tubes = build_tubes();
        let fixed = |out: &mut [State]| {
            let mut misses = 0;
            for ((rs, dst), tube) in rays.as_chunks::<64>().0.iter().zip(out.as_chunks_mut::<64>().0).zip(&tubes) {
                for (&r, s) in rs.iter().zip(dst) {
                    *s = State::START;
                    let mut visit = |a, b| direct(&v, r, s, a, b);
                    if !tube.try_runs(r, &mut visit) {
                        let (a, b) = r.span(&bands);
                        visit(a, b);
                        misses += 1;
                    }
                }
            }
            misses
        };
        let misses = fixed(&mut out);
        assert_eq!(out, reference);
        let fixed_ms = median(|| {
            black_box(fixed(&mut out));
            black_box(&out);
        });
        println!("    fixed 8x8 {fixed_ms:.3} ms plus {:.3} ms build {misses} misses", median(build_tubes));
        let mut measure = |label: &str, run: &dyn Fn(&mut [State]) -> Stats| {
            let stats = run(&mut out);
            assert_eq!(out, reference);
            let ms = median(|| {
                black_box(run(&mut out));
                black_box(&out);
            });
            println!("    {label} {ms:.3} ms {:.2}x {stats:?}", baseline / ms);
            stats.samples
        };
        measure("individual", &|o| render::<false>(&v, &grid, &bands, &rays, o, 1, 1));
        let steps = measure("recursive", &|o| render::<false>(&v, &grid, &bands, &rays, o, 4096, 1));
        assert_eq!(steps, measure("deferred", &|o| render::<true>(&v, &grid, &bands, &rays, o, 4096, 1)));
        measure("8x8 leaf", &|o| render::<true>(&v, &grid, &bands, &rays, o, 4096, 64));
    }
}
pub(super) fn bench() {
    #[cfg(feature = "gpu")]
    experiment("bunny", super::bunny());
    experiment("sheets", super::synthetic(128, |x, _, _| x == 8 || x == 119));
    experiment("dense", super::synthetic(64, |_, _, _| true));
}

#[test]
fn mixed_rays_match_every_sample() {
    for n in [7, 32, 65, 128] {
        let mut v = super::synthetic(n, |x, y, z| x == n / 2 || y == 0 || z == n - 1 || x == z && y == z);
        for (i, s) in v.data.iter_mut().enumerate() {
            *s *= ((i * 13 + 3) % 101) as f32 / 101.;
        }
        let grid = Grid::build(&v);
        let mut rays = super::rays(n, 1021);
        for (i, r) in rays.iter_mut().enumerate() {
            if i % 3 == 0 {
                r.p += r.len * r.step;
                r.step = -r.step;
            }
            if i % 7 == 0 {
                r.len *= 0.013;
            }
        }
        rays.extend([
            Ray { p: Vec3::ZERO, step: Vec3::ZERO, len: 0. },
            Ray { p: Vec3::ONE, step: -Vec3::Z / n as f32, len: n as f32 },
            Ray { p: Vec3::ZERO, step: Vec3::X / n as f32, len: 0.25 },
            Ray { p: Vec3::splat(0.5), step: Vec3::X / n as f32, len: 0.5 },
        ]);
        let reference: Vec<_> = rays.iter().map(|&r| full(&v, r)).collect();
        let mut out = vec![State::START; rays.len()];
        let a = render::<false>(&v, &grid, &v.bands(), &rays, &mut out, 256, 1);
        assert_eq!(out, reference);
        let b = render::<true>(&v, &grid, &v.bands(), &rays, &mut out, 256, 1);
        assert_eq!(out, reference);
        assert_eq!(a.samples, b.samples);
        assert!(a.splits > 0);
    }
}

#[test]
fn separated_layers_and_full_mask() {
    let v = super::synthetic(64, |_, _, z| z == 0 || z == 63);
    let grid = Grid::build(&v);
    let r = Ray { p: Vec3::ZERO, step: Vec3::Z / 256., len: 256. };
    let rays = [r; 16];
    let mut out = [State::START; 16];
    let stats = render::<true>(&v, &grid, &v.bands(), &rays, &mut out, 16, 1);
    assert!(stats.shared_empty > 0 && stats.samples < 16 * 256);
    assert_eq!(out, [full(&v, r); 16]);
    let v = super::synthetic(64, |x, _, _| x == 0);
    let grid = Grid::build(&v);
    let stats = render::<true>(&v, &grid, &v.bands(), &rays, &mut out, 16, 1);
    assert_eq!(stats.samples, 16 * 256);
    assert_eq!(out, [full(&v, r); 16]);
}
