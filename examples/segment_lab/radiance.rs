//! Reuse the two-dimensional part of a trilinear filter when the third
//! coordinate moves. A separate interpolation trial measures approximation error.
use super::{
    median,
    motion::{camera, Tube},
    Ray, Transfer, Volume,
};
use glam::{Vec3, Vec4};
use std::hint::black_box;

struct SliceCache {
    anchor: Ray,
    start: usize,
    // For each midpoint store four consecutive bilinear responses.
    indices: Box<[(u16, u16)]>,
    slices: Box<[[Vec4; 4]]>,
}

impl SliceCache {
    fn build(v: &Volume, r: Ray, tube: Tube) -> Self {
        // The tube supplies only a storage hint. Uncovered samples use direct filtering.
        let mut start = usize::MAX;
        let mut end = 0;
        tube.try_runs(r, |a, b| {
            start = start.min(a.saturating_sub(3));
            end = b + 3;
        });
        if end == 0 {
            start = 0;
        }
        Self::from_range(v, r, start, end)
    }
    fn from_range(v: &Volume, r: Ray, start: usize, end: usize) -> Self {
        assert!(v.n <= u16::MAX as usize && end - start <= u16::MAX as usize);
        let mut slices = vec![[Vec4::ZERO; 4]];
        let indices = (start..end)
            .map(|i| {
                let p = r.p + (i as f32 + 0.5) * r.step;
                let q = (p * v.n as f32 - 0.5).clamp(Vec3::ZERO, Vec3::splat((v.n - 1) as f32));
                let z = (q.z as usize).saturating_sub(1);
                let planes = std::array::from_fn(|j| v.plane(q, (z + j).min(v.n - 1)));
                let id = if planes == [Vec4::ZERO; 4] {
                    0
                } else {
                    slices.push(planes);
                    (slices.len() - 1) as u16
                };
                (z as u16, id)
            })
            .collect();
        Self { anchor: r, start, indices, slices: slices.into_boxed_slice() }
    }

    fn compatible(&self, r: Ray) -> bool {
        self.anchor.p.truncate() == r.p.truncate() && self.anchor.step.truncate() == r.step.truncate()
    }

    fn integrate(&self, v: &Volume, r: Ray, a: usize, b: usize, out: &mut Transfer) -> usize {
        if !self.compatible(r) {
            r.integrate(v, out, a, b, 0);
            return 0;
        }
        let mut reused = 0;
        for i in a..b {
            if i >= r.len as usize || i < self.start || i - self.start >= self.indices.len() {
                r.integrate(v, out, i, i + 1, 0);
                continue;
            }
            let t = i as f32 + 0.5;
            let z = ((r.p.z + t * r.step.z) * v.n as f32 - 0.5).clamp(0., (v.n - 1) as f32);
            let (base, id) = self.indices[i - self.start];
            let k = (z as usize).wrapping_sub(base as usize);
            if k >= 3 {
                r.integrate(v, out, i, i + 1, 0);
                continue;
            }
            reused += 1;
            if id == 0 {
                continue;
            }
            let s = &self.slices[id as usize];
            out.push(s[k].lerp(s[k + 1], z - z.floor()), t as f64);
        }
        reused
    }
}
fn direct(v: &Volume, r: Ray) -> Transfer {
    let mut t = Transfer::default();
    r.integrate(v, &mut t, 0, r.len.ceil() as usize, 0);
    t
}
pub(super) fn bench(v: &Volume, queries: &[(usize, Ray)], sideways: bool, tubes: &[Tube]) {
    path_trial(v, queries, sideways, tubes.len());
    if !sideways {
        let build =
            || (0..tubes.len()).map(|i| SliceCache::build(v, camera(v.n, i, 0., false), tubes[i])).collect::<Vec<_>>();
        let cache = build();
        let bytes = std::mem::size_of_val(&cache[..])
            + cache
                .iter()
                .map(|c| std::mem::size_of_val(&*c.slices) + std::mem::size_of_val(&*c.indices))
                .sum::<usize>();
        let trace = |(id, r): (usize, Ray), reuse: bool| {
            let mut out = Transfer::default();
            let mut used = 0;
            let mut count = 0;
            let hit = tubes[id].try_runs(r, |a, b| {
                count += b - a;
                if reuse {
                    used += cache[id].integrate(v, r, a, b, &mut out)
                } else {
                    r.integrate(v, &mut out, a, b, 0)
                }
            });
            if !hit {
                out = direct(v, r);
            }
            (out, used, count)
        };
        let mut used = 0;
        let mut total = 0;
        for &q in queries {
            let (out, num, count) = trace(q, true);
            assert_eq!(out.error(direct(v, q.1)), 0.);
            used += num;
            total += count;
        }
        let time = |reuse| {
            median(|| {
                for &q in queries {
                    black_box(trace(q, reuse));
                }
            })
        };
        println!(
            "  slices {used}/{total} bytes {bytes} setup {:.3} ms tube {:.3} ms cached {:.3} ms",
            median(build),
            time(false),
            time(true)
        );
    }
}

// Diagnostic only. Five reference views at frame offsets -8,-4,0,4,8.
// All 16 measured poses are held out, including the two central ones.
fn path_trial(v: &Volume, queries: &[(usize, Ray)], sideways: bool, count: usize) {
    let delta = if sideways { 0.22 } else { 0.113 };
    let build = || {
        (0..5 * count)
            .map(|i| {
                let frame = (4. * (i / count) as f32 - 8.) * delta;
                direct(v, camera(v.n, i % count, frame, sideways))
            })
            .collect::<Vec<_>>()
    };
    let table = build();
    let lookup = |i: usize| {
        let u = (i / count) as f64 * 0.25 + 0.125;
        let j = (u as usize) * count + i % count;
        let a = table[j];
        let b = table[j + count];
        let f = u.fract();
        Transfer { value: a.value + (b.value - a.value) * f, t: a.t + (b.t - a.t) * f }
    };
    let mut errors = Vec::new();
    let mut moment = 0f64;
    for (i, &(_, r)) in queries.iter().enumerate() {
        let t = direct(v, r);
        let pred = lookup(i);
        let diff = (t.value - pred.value).abs();
        moment = moment.max(diff.w);
        errors.push(diff.truncate().max_element().max((t.t - pred.t).abs()));
    }
    errors.sort_by(f64::total_cmp);
    let lookup_ms = median(|| {
        for i in 0..queries.len() {
            black_box(lookup(i));
        }
    });
    println!("  path interpolation setup {:.3} ms lookup {lookup_ms:.3} ms bytes {} error p99 {:.3e} max {:.3e} max moment {moment:.3e}",median(build),std::mem::size_of_val(&table[..]),errors[errors.len()*99/100],errors.last().unwrap());
}

#[test]
fn translated_and_incompatible() {
    let mut v = super::synthetic(32, |_, _, _| true);
    for (i, s) in v.data.iter_mut().enumerate() {
        *s *= ((i * 313) % 997) as f32 / 997.;
    }
    for r in super::rays(32, 512) {
        let cache = SliceCache::from_range(&v, r, 0, r.len.ceil() as usize);
        for displacement in [Vec3::ZERO, Vec3::Z * 0.012, -Vec3::Z * 0.025, Vec3::Z * 0.3, Vec3::X * 0.01] {
            let moved = Ray { p: r.p + displacement, len: r.len * 0.83, ..r };
            let mut t = Transfer::default();
            let used = cache.integrate(&v, moved, 0, moved.len.ceil() as usize, &mut t);
            assert_eq!(direct(&v, moved).error(t), 0.);
            if displacement.x != 0. {
                assert_eq!(used, 0);
            }
        }
        let turned = Ray { step: -r.step, ..r };
        assert!(!cache.compatible(turned));
    }
}
