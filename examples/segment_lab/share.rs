//! Share a bounded affine light transfer S + T * background across a packet.
//! Arbitrary ray order is legal. Spatially nearby rays are more useful.
use super::{
    bounds::State,
    median,
    motion::{camera_at, Grid, Tube},
    Ray, Volume,
};
use glam::{Vec3, Vec4};
use std::hint::black_box;

pub(crate) mod adaptive;
const B: usize = 4;
#[derive(Clone, Copy)]
struct Range {
    lo: Vec4,
    hi: Vec4,
}
struct Tiles {
    side: usize,
    data: Vec<Range>,
}
impl Tiles {
    fn build(v: &Volume) -> Self {
        assert!(v.n > 0 && v.n <= 2048);
        let side = v.n.div_ceil(B);
        let data = (0..side.pow(3))
            .map(|id| {
                let [x, y, z] = [id % side, id / side % side, id / side / side].map(|x| x * B);
                let mut lo = Vec4::splat(f32::INFINITY);
                let mut hi = Vec4::ZERO;
                // A positive border supplies the far corner of the last cell.
                for k in z..(z + B + 1).min(v.n) {
                    for j in y..(y + B + 1).min(v.n) {
                        for i in x..(x + B + 1).min(v.n) {
                            let a = v.data[(k * v.n + j) * v.n + i];
                            assert!(a.cmpge(Vec4::ZERO).all() && a.cmple(Vec4::new(1e12, 1e12, 1e12, 1.)).all());
                            lo = lo.min(a);
                            hi = hi.max(a);
                        }
                    }
                }
                // Slack for three f32 lerps. Zero is exactly preserved.
                // lerp(1,1,f) rounds to one for all f32 fractions in [0,1].
                let one = lo.cmpeq(Vec4::ONE) & hi.cmpeq(Vec4::ONE);
                let zero = hi.cmpeq(Vec4::ZERO);
                lo = (lo * 0.99999 - 1e-34).max(Vec4::ZERO);
                hi = Vec4::select(zero, Vec4::ZERO, hi * 1.00001 + 1e-34);
                Range {
                    lo: Vec4::select(one, Vec4::ONE, lo),
                    hi: Vec4::select(one, Vec4::ONE, hi.with_w(hi.w.min(1.))),
                }
            })
            .collect();
        Self { side, data }
    }
    fn range(&self, p: Vec3, q: Vec3, n: usize) -> Option<Range> {
        let tile = |p: Vec3| (p * n as f32 - 0.5).to_array().map(|x| ((x as usize) / B).min(self.side - 1));
        let [x, y, z] = tile(p);
        let [a, b, c] = tile(q);
        if a > x + 1 || b > y + 1 || c > z + 1 {
            return None;
        }
        let mut lo = Vec4::splat(f32::INFINITY);
        let mut hi = Vec4::ZERO;
        for k in z..=c {
            for j in y..=b {
                for i in x..=a {
                    let r = self.data[(k * self.side + j) * self.side + i];
                    lo = lo.min(r.lo);
                    hi = hi.max(r.hi);
                }
            }
        }
        Some(Range { lo, hi })
    }
}

#[derive(Clone, Copy)]
struct Envelope {
    lo: State,
    hi: State,
}
impl Envelope {
    fn push(&mut self, s: Range, w0: f32, w1: f32, t0: f32, t1: f32) {
        let a = s.lo * w0;
        let b = s.hi * w1;
        let t_lo = self.lo.through * (1. - b.w);
        let t_hi = self.hi.through * (1. - a.w);
        self.lo.push(a, t0);
        self.hi.push(b, t1);
        self.lo.through = t_lo;
        self.hi.through = t_hi;
    }
}

// At positive depths, componentwise extrema of origin and step enclose
// every sample. The last partial step can occur at a different depth.
fn bound(rays: &[Ray], tiles: &Tiles, n: usize, exact: bool) -> Option<Envelope> {
    let mut p0 = Vec3::splat(f32::INFINITY);
    let mut p1 = -p0;
    let mut d0 = p0;
    let mut d1 = p1;
    let mut l0 = f32::INFINITY;
    let mut l1 = 0f32;
    for r in rays {
        p0 = p0.min(r.p);
        p1 = p1.max(r.p);
        d0 = d0.min(r.step);
        d1 = d1.max(r.step);
        l0 = l0.min(r.len);
        l1 = l1.max(r.len);
    }
    let mut out = Envelope { lo: State::START, hi: State::START };
    for i in 0..l1.ceil() as usize {
        if out.hi.through == 0. {
            break;
        }
        let j = i as f32;
        let w0 = (l0 - j).clamp(0., 1.);
        let w1 = (l1 - j).min(1.);
        let t0 = j + 0.5 * w0;
        let t1 = j + 0.5 * w1;
        let min = p0 + (t0 * d0).min(t1 * d0);
        let max = p1 + (t0 * d1).max(t1 * d1);
        let s = tiles.range(min, max, n)?;
        if s.hi != Vec4::ZERO {
            out.push(s, w0, w1, t0, t1);
            // Split early when transfer bounds diverge. A later collapse
            // would be safe too, but waiting for it costs extra scans.
            if exact && out.lo != out.hi {
                return None;
            }
        }
    }
    Some(out)
}

pub(super) fn direct(v: &Volume, r: Ray, out: &mut State, a: usize, b: usize) {
    for j in a..b {
        let w = (r.len - j as f32).min(1.);
        let t = j as f32 + 0.5 * w;
        out.push(r.at(v, t) * w, t);
    }
}
pub(super) fn full(v: &Volume, r: Ray) -> State {
    let mut out = State::START;
    direct(v, r, &mut out, 0, r.len.ceil() as usize);
    out
}

#[derive(Default)]
struct Stats {
    shared: usize,
    lit: usize,
    steps: usize,
}
struct Trial<'a> {
    v: &'a Volume,
    tiles: &'a Tiles,
    bands: [(Vec3, Vec3); 4],
}
impl Trial<'_> {
    // In terminal mode only the RGB8 projection of the returned state is valid.
    fn solve<const TERMINAL: bool>(&self, rays: &[Ray], tube: Tube, output: &mut [State], stats: &mut Stats) {
        if rays.len() > 1 {
            if let Some(e) = bound(rays, self.tiles, self.v.n, !TERMINAL) {
                if e.lo == e.hi || (TERMINAL && e.lo.pixel() == e.hi.pixel()) {
                    output.fill(e.lo);
                    stats.shared += rays.len();
                    if e.lo.response != Vec4::ZERO {
                        stats.lit += rays.len();
                    }
                    return;
                }
            }
            let mid = rays.len() / 2;
            self.solve::<TERMINAL>(&rays[..mid], tube, &mut output[..mid], stats);
            self.solve::<TERMINAL>(&rays[mid..], tube, &mut output[mid..], stats);
        } else {
            output[0] = self.single(rays[0], tube, stats);
        }
    }
    fn single(&self, r: Ray, tube: Tube, stats: &mut Stats) -> State {
        let mut out = State::START;
        let mut visit = |a: usize, b: usize| {
            stats.steps += b.saturating_sub(a);
            direct(self.v, r, &mut out, a, b);
        };
        if !tube.try_runs(r, &mut visit) {
            let (a, b) = r.span(&self.bands);
            visit(a, b)
        }
        out
    }
}

// 4x4 tiles with nearby pairs adjacent. Pixel IDs only select candidate tubes.
fn order(width: usize) -> Vec<usize> {
    (0..4096)
        .map(|i| {
            let x = (i / 16 % 16) * 4 + (i & 1) + ((i >> 1) & 2);
            let y = (i / 256) * 4 + ((i >> 1) & 1) + ((i >> 2) & 2);
            // A regular 16 by 16 grid of 4 by 4 patches at either resolution.
            let patch = |p: usize| p / 4 * (width / 16) + (width / 16 - 4) / 2 + p % 4;
            patch(y) * width + patch(x)
        })
        .collect()
}
fn experiment(name: &str, v: Volume) {
    let tiles = Tiles::build(&v);
    let grid = Grid::build(&v);
    let trial = Trial { v: &v, tiles: &tiles, bands: v.bands() };

    println!(
        "{name} grid {:.3} ms tiles {:.3} ms {} bytes",
        median(|| Grid::build(&v)),
        median(|| Tiles::build(&v)),
        tiles.data.len() * std::mem::size_of::<Range>()
    );
    for resolution in [64, 1024] {
        let ids = order(resolution);
        for lateral in [false, true] {
            let rays: Vec<_> = [-0.75, 0.75]
                .into_iter()
                .flat_map(|f| ids.iter().map(move |&id| (id, f)))
                .map(|(id, f)| camera_at(v.n, id, f, lateral, resolution))
                .collect();
            let refs: Vec<_> = rays.iter().map(|&r| full(&v, r)).collect();
            let build = |width: usize| {
                ids.chunks_exact(width)
                    .map(|group| {
                        let anchor = camera_at(v.n, group[if width == 16 { 3 } else { 0 }], 0., lateral, resolution);
                        Tube::build(anchor, &grid, v.n, if width == 16 && resolution == 64 { 7. } else { 2. })
                    })
                    .collect::<Vec<_>>()
            };
            let individual = build(1);
            let packet = build(16);
            println!(
                "  width={resolution} lateral={lateral} single map {:.3} ms packet map {:.3} ms",
                median(|| build(1)),
                median(|| build(16))
            );
            let mut output = vec![State::START; rays.len()];
            for (mode, label) in ["single", "shared map", "shared transfer", "shared pixel"].into_iter().enumerate() {
                let run = |output: &mut [State]| {
                    let mut stats = Stats::default();
                    for (i, (rs, dst)) in
                        rays.as_chunks::<16>().0.iter().zip(output.as_chunks_mut::<16>().0).enumerate()
                    {
                        let tube = packet[i % packet.len()];
                        match mode {
                            2 => trial.solve::<false>(rs, tube, dst, &mut stats),
                            3 => trial.solve::<true>(rs, tube, dst, &mut stats),
                            _ => {
                                for (j, (&r, s)) in rs.iter().zip(dst).enumerate() {
                                    let map =
                                        if mode == 0 { individual[(i * 16 + j) % individual.len()] } else { tube };
                                    *s = trial.single(r, map, &mut stats);
                                }
                            }
                        }
                    }
                    stats
                };
                let stats = run(&mut output);
                let mut changed = 0;
                for (&a, &b) in refs.iter().zip(&output) {
                    if mode == 3 {
                        assert_eq!(a.pixel(), b.pixel())
                    } else {
                        assert_eq!(a, b)
                    }
                    changed += usize::from(a != b);
                }
                let ms = median(|| {
                    let stats = run(&mut output);
                    black_box(&output);
                    stats
                });
                println!(
                    "    {label} {ms:.3} ms steps {} accepted {} nonzero lower {} changed states {changed}",
                    stats.steps, stats.shared, stats.lit
                );
            }
        }
    }
}
pub(super) fn bench() {
    #[cfg(feature = "gpu")]
    experiment("bunny", super::bunny());
    experiment("sheets", super::synthetic(128, |x, _, _| x == 8 || x == 119));
    experiment("dense", super::synthetic(64, |_, _, _| true));
}

#[test]
fn contains_transfers() {
    for n in [3, 13, 32, 65] {
        let mut v = super::synthetic(n, |x, y, z| x + y > z);
        for (i, s) in v.data.iter_mut().enumerate() {
            *s *= ((i * 37) % 101) as f32 / 100.;
        }
        let tiles = Tiles::build(&v);
        let mut checked = 0;
        for r in super::rays(n, 512) {
            let group = [
                r,
                Ray { p: r.p + Vec3::splat(0.01 / n as f32), len: r.len * 0.98, ..r },
                Ray { len: r.len * 0.55, ..r },
            ];
            if let Some(e) = bound(&group, &tiles, n, false) {
                checked += 1;
                for ray in group {
                    let s = full(&v, ray);
                    assert!(e.lo.response.cmple(s.response).all() && e.hi.response.cmpge(s.response).all());
                    assert!(e.lo.through <= s.through && s.through <= e.hi.through);
                }
            }
        }
        assert!(checked > 0);
    }
}

#[test]
fn shared_opaque_layer_and_divergent_rays() {
    let n = 32;
    let mut v = super::synthetic(n, |x, _, _| x < n / 2);
    for s in &mut v.data {
        if *s != Vec4::ZERO {
            *s = Vec4::new(1., 0., 1., 1.);
        }
    }
    let tiles = Tiles::build(&v);
    let trial = Trial { v: &v, tiles: &tiles, bands: v.bands() };
    let rays = std::array::from_fn::<_, 16, _>(|i| Ray {
        p: Vec3::new(if i < 8 { 0.1 } else { 0.9 }, 0.2 + i as f32 * 0.001, 0.),
        step: Vec3::Z / n as f32,
        len: n as f32 - i as f32 * 0.01,
    });
    let tube = Tube::build(rays[0], &Grid::build(&v), n, 2.);
    let mut output = [State::START; 16];
    let mut stats = Stats::default();
    trial.solve::<false>(&rays, tube, &mut output, &mut stats);
    assert_eq!(stats.lit, 8);
    assert_eq!(stats.shared, 16);
    for (r, result) in rays.into_iter().zip(output) {
        assert_eq!(full(&v, r), result);
    }
}
