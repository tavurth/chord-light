//! Group consecutive rays by separation on two planes. The grouping rule
//! is only a cost heuristic. Every ray still passes Tube::try_runs.
use super::{camera_at, direct, full, median, Grid, Ray, State, Tube, Vec3, Volume};
use std::hint::black_box;

struct Maps {
    tubes: Box<[Tube]>,
    // Fixed-width groups need no per-group index.
    ends: Box<[usize]>,
}
impl Maps {
    fn bytes(&self) -> usize {
        std::mem::size_of_val(&*self.tubes) + std::mem::size_of_val(&*self.ends)
    }
    fn ranges(&self, count: usize, mut visit: impl FnMut(usize, usize, Tube)) {
        if self.tubes.is_empty() {
            assert_eq!(count, 0);
            return;
        }
        if self.ends.is_empty() {
            let width = count / self.tubes.len();
            for (i, &tube) in self.tubes.iter().enumerate() {
                visit(i * width, (i + 1) * width, tube)
            }
        } else {
            let mut start = 0;
            for (&tube, &end) in self.tubes.iter().zip(&self.ends) {
                visit(start, end, tube);
                start = end;
            }
        }
    }
}

const RADIUS: f32 = 2.;
const SPREAD: f32 = 1.6;

// Fit a center line to the two transverse coordinates at depths 0 and 1.
// For fixed depth the deviation is affine between the endpoint deviations.
fn fit(rays: &[Ray], n: usize) -> (Ray, usize) {
    let r = rays[0];
    let axis = r.step.abs().max_position();
    let limit = SPREAD / n as f32;
    let mut lo = [Vec3::splat(f32::INFINITY); 2];
    let mut hi = [Vec3::splat(f32::NEG_INFINITY); 2];
    let mut count = 0;
    for r in rays {
        if r.step.abs().max_position() != axis || r.step[axis] == 0. {
            break;
        }
        let slope = r.step / r.step[axis];
        let a = r.p - r.p[axis] * slope;
        let b = a + slope;
        let lower = [lo[0].min(a), lo[1].min(b)];
        let upper = [hi[0].max(a), hi[1].max(b)];
        if (upper[0] - lower[0]).max(upper[1] - lower[1]).max_element() > limit {
            break;
        }
        lo = lower;
        hi = upper;
        count += 1;
    }
    if count < 2 {
        return (r, 1);
    }
    let p = (hi[0] + lo[0]) * 0.5;
    let step = (hi[1] + lo[1]) * 0.5 - p;
    (Ray { p, step, len: 1. }, count)
}

fn single(rays: &[Ray], grid: &Grid, n: usize) -> Maps {
    Maps { tubes: rays.iter().map(|&r| Tube::build(r, grid, n, RADIUS)).collect(), ends: Box::default() }
}

fn build(rays: &[Ray], grid: &Grid, n: usize) -> Maps {
    // Sample pairs across the batch before spending work on grouping.
    // Missing a sharing opportunity here affects cost only.
    if rays.len() < 2
        || !(0..16).any(|i| {
            let start = (i * rays.len() / 16).min(rays.len() - 2);
            fit(&rays[start..start + 2], n).1 == 2
        })
    {
        return single(rays, grid, n);
    }
    let mut tubes = Vec::new();
    let mut ends = Vec::new();
    let mut start = 0;
    while start < rays.len() {
        let (center, len) = fit(&rays[start..], n);
        start += len;
        ends.push(start);
        tubes.push(Tube::build(center, grid, n, RADIUS));
    }
    if ends.iter().enumerate().all(|(i, &end)| end == (i + 1) * ends[0]) {
        ends.clear();
    }
    let maps = Maps { tubes: tubes.into_boxed_slice(), ends: ends.into_boxed_slice() };
    if maps.bytes() > rays.len() * std::mem::size_of::<Tube>() {
        single(rays, grid, n)
    } else {
        maps
    }
}

fn trace(v: &Volume, r: Ray, tube: Tube, bands: &[(Vec3, Vec3); 4]) -> (State, bool) {
    let mut out = State::START;
    let mut visit = |a, b| direct(v, r, &mut out, a, b);
    let hit = tube.try_runs(r, &mut visit);
    if !hit {
        let (a, b) = r.span(bands);
        visit(a, b)
    }
    (out, hit)
}

// 64 spatially stratified patches. Morton order keeps neighbors together.
fn pixels(width: usize) -> Vec<usize> {
    let coord =
        |i: usize, patch: usize| patch * (width / 8) + (width / 8 - 8) / 2 + (i & 1) + ((i >> 1) & 2) + ((i >> 2) & 4);
    (0..4096).map(|i| coord(i, i / 64 % 8) + width * coord(i >> 1, i / 512)).collect()
}
fn experiment(name: &str, v: Volume) {
    let grid = Grid::build(&v);
    let bands = v.bands();
    println!("{name} grid {:.3} ms", median(|| Grid::build(&v)));
    for width in [64, 256, 1024] {
        let ids = pixels(width);
        for lateral in [false, true] {
            let pose = |f| ids.iter().map(|&id| camera_at(v.n, id, f, lateral, width)).collect::<Vec<_>>();
            let anchor = pose(0.);
            let batches = [pose(-0.75), pose(0.75)];
            let single = || single(&anchor, &grid, v.n);
            let adaptive = || build(&anchor, &grid, v.n);
            let individual = single();
            let groups = adaptive();
            let run = |shared: bool, dst: &mut [State]| {
                let mut misses = 0;
                for (rays, out) in batches.iter().zip(dst.chunks_exact_mut(anchor.len())) {
                    let maps = if shared { &groups } else { &individual };
                    maps.ranges(rays.len(), |start, end, tube| {
                        for (&r, s) in rays[start..end].iter().zip(&mut out[start..end]) {
                            let (t, hit) = trace(&v, r, tube, &bands);
                            *s = t;
                            misses += usize::from(!hit);
                        }
                    });
                }
                misses
            };
            let refs = batches.iter().flatten().map(|&r| full(&v, r)).collect::<Vec<_>>();
            let mut out = vec![State::START; refs.len()];
            let mut time = |shared| {
                let misses = run(shared, &mut out);
                assert_eq!(refs, out);
                let ms = median(|| {
                    let misses = run(shared, &mut out);
                    black_box(&out);
                    misses
                });
                (ms, misses)
            };
            let (a, u) = time(false);
            let (b, w) = time(true);
            let first = median(single);
            let second = median(adaptive);
            println!("  {width} lateral={lateral} groups {} bytes {} -> {} misses {u} -> {w} build {first:.3} -> {second:.3} trace {a:.3} -> {b:.3} total {:.3} -> {:.3}",groups.tubes.len(),individual.bytes(),groups.bytes(),a+first,b+second);
        }
    }
}
pub(crate) fn bench() {
    #[cfg(feature = "gpu")]
    experiment("bunny", super::super::bunny());
    experiment("sheets", super::super::synthetic(128, |x, _, _| x == 8 || x == 119));
    experiment("dense", super::super::synthetic(64, |_, _, _| true));
}

#[test]
fn mixed_groups_and_camera_jumps() {
    let v = super::super::synthetic(65, |x, y, z| x + y == z || x == 0 || y == 64);
    let grid = Grid::build(&v);
    let bands = v.bands();
    let anchor = super::super::rays(v.n, 128);
    let mut mixed = Vec::new();
    for (i, r) in anchor.iter().enumerate() {
        mixed.extend(std::iter::repeat_n(*r, 1 + i % 5));
    }
    for rays in [&anchor, &mixed] {
        let maps = build(rays, &grid, v.n);
        assert!(maps.bytes() <= rays.len() * std::mem::size_of::<Tube>());
        if rays.len() == mixed.len() {
            assert!(!maps.ends.is_empty());
        }
        let mut misses = 0;
        let mut visited = 0;
        maps.ranges(rays.len(), |start, end, tube| {
            assert_eq!(visited, start);
            for (i, &r) in rays[start..end].iter().enumerate() {
                let jumped = anchor[(start + i + 11) % anchor.len()];
                let reversed = Ray { p: r.p + r.step * r.len, step: -r.step, ..r };
                for ray in [r, reversed, jumped] {
                    let (t, hit) = trace(&v, ray, tube, &bands);
                    assert_eq!(full(&v, ray), t);
                    misses += usize::from(!hit);
                }
                visited += 1;
            }
        });
        assert_eq!(visited, rays.len());
        assert!(misses > 0);
    }
}
