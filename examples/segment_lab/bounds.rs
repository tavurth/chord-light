//! Conservative skipping in a separate f32 CPU model of cloud integration.
use super::{median, motion::camera, Ray, Volume};
use glam::{Vec3, Vec4};
use std::hint::black_box;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct State {
    pub(super) response: Vec4,
    pub(super) through: f32,
}
impl State {
    pub(super) const START: Self = Self { response: Vec4::ZERO, through: 1. };
    pub(super) fn push(&mut self, v: Vec4, t: f32) {
        let scaled = self.through * v;
        self.response += scaled.with_w(scaled.w * t);
        self.through *= 1. - v.w;
    }
    // Monotonicity: a step at the componentwise maxima and latest depth
    // bounds the increase in response and the decrease in transmission.
    fn unchanged(self, limit: Vec4, end: f32) -> bool {
        let mut worst = self;
        worst.push(limit, end);
        worst == self
    }
    // Terminal diagnostic only. Fixed nonnegative linear lights, background
    // and exposure. No glow, further transport or temporal processing.
    pub(super) fn pixel(self) -> [u8; 3] {
        let v = self.response;
        let rgb = v.x * Vec3::new(0.31, 0.52, 0.98)
            + v.y * Vec3::new(11., 12., 14.)
            + v.z * Vec3::new(19., 8., 3.5)
            + self.through * Vec3::new(0.2, 0.3, 0.4);
        (rgb * 64.).round().to_array().map(|x| x as u8)
    }
    fn settled(self, max: Vec4, remaining: usize) -> bool {
        // The threshold only avoids expensive checks. The interval decides.
        if self.through > 0.02 {
            return false;
        }
        let lo = Self { through: 0., ..self };
        // Over <=4096 steps, roundoff on nonnegative sums grows by less
        // than 2*remaining*EPSILON. Pad products and subnormal errors too.
        let growth = 1. + 4. * remaining as f32 * f32::EPSILON;
        let extra = (2. * self.through * remaining as f32) * max + 1e-28;
        let hi = Self { response: (self.response + extra) * growth, ..self };
        lo.pixel() == hi.pixel()
    }
}

const TILE: usize = 4;
struct Level {
    side: usize,
    maxima: Vec<Vec4>,
}
impl Level {
    fn build(tiles: &[Vec4], side: usize, steps: usize) -> Self {
        // Each sample is at most steps/2 texels from the midpoint on any
        // axis. Include filter support and round out to whole tiles.
        let pad = (steps / 2 + 2).div_ceil(TILE);
        let mut maxima = tiles.to_vec();
        let mut tmp = vec![Vec4::ZERO; tiles.len()];
        // A box maximum separates into three one-dimensional passes.
        for stride in [1, side, side * side] {
            for (i, m) in tmp.iter_mut().enumerate() {
                let coordinate = i / stride % side;
                let start = i - coordinate.min(pad) * stride;
                let end = i + (side - 1 - coordinate).min(pad) * stride;
                *m = maxima[start];
                let mut j = start + stride;
                while j <= end {
                    *m = m.max(maxima[j]);
                    j += stride;
                }
            }
            std::mem::swap(&mut maxima, &mut tmp);
        }
        Self { side, maxima }
    }
    fn at(&self, ray: Ray, n: usize, a: usize, b: usize) -> Vec4 {
        let p = ray.p + (0.5 * (a + b) as f32) * ray.step;
        let [x, y, z] = (p * (n as f32 / TILE as f32)).to_array().map(|x| (x as usize).min(self.side - 1));
        self.maxima[(z * self.side + y) * self.side + x]
    }
}
fn inflate(m: Vec4) -> Vec4 {
    if m == Vec4::ZERO {
        return m;
    }
    // For f32 weights w in [0,1], round(round(1-w)+w) is one.
    // By monotonicity, lerping two opacities <=1 cannot exceed one.
    let upper = m * 1.00001 + 1e-34;
    upper.with_w(upper.w.min(1.))
}
struct Bounds {
    large: Level,
    small: Level,
    max: Vec4,
}
impl Bounds {
    fn build(v: &Volume) -> Self {
        assert!(v.n > 0 && v.n <= 2048);
        let side = v.n.div_ceil(TILE);
        let mut tiles = vec![Vec4::ZERO; side.pow(3)];
        let mut valid = true;
        for (i, row) in v.data.chunks_exact(v.n).enumerate() {
            let first = (i / v.n / TILE * side + i % v.n / TILE) * side;
            for (tile, group) in tiles[first..first + side].iter_mut().zip(row.chunks(TILE)) {
                for &value in group {
                    valid &= value.cmpge(Vec4::ZERO).all() && value.cmple(Vec4::new(1e12, 1e12, 1e12, 1.)).all();
                    *tile = tile.max(value);
                }
            }
        }
        assert!(valid);
        let mut max = Vec4::ZERO;
        for tile in &mut tiles {
            *tile = inflate(*tile);
            max = max.max(*tile);
        }
        Self { large: Level::build(&tiles, side, 16), small: Level::build(&tiles, side, 4), max }
    }
}
#[derive(Default, Clone, Copy)]
struct Counts {
    samples: usize,
    empty: usize,
    rounded: usize,
    tail: usize,
}
fn march<const MODE: u8>(v: &Volume, bounds: &Bounds, r: Ray, span: (usize, usize)) -> (State, Counts) {
    let (mut i, end) = span;
    debug_assert!(r.len <= 4096. && r.step.abs().max_element() * v.n as f32 <= 1.00001);
    let mut out = State::START;
    let mut counts = Counts::default();
    while i < end {
        let b = (i + 16).min(end);
        if MODE >= 3 && out.settled(bounds.max, end - i) {
            counts.tail = end - i;
            break;
        }
        let mut stop = b;
        if MODE == 1 || MODE == 2 {
            let m = bounds.large.at(r, v.n, i, b);
            if m == Vec4::ZERO {
                counts.empty += b - i;
                i = b;
                continue;
            }
            if MODE == 2 && out.unchanged(m, b as f32) {
                counts.rounded += b - i;
                i = b;
                continue;
            }
            stop = (i + 4).min(b);
            let small = bounds.small.at(r, v.n, i, stop);
            if small == Vec4::ZERO {
                counts.empty += stop - i;
                i = stop;
                continue;
            }
            if MODE == 2 && out.unchanged(small, stop as f32) {
                counts.rounded += stop - i;
                i = stop;
                continue;
            }
        }
        counts.samples += stop - i;
        for j in i..stop {
            let w = (r.len - j as f32).min(1.);
            let t = j as f32 + 0.5 * w;
            out.push(r.at(v, t) * w, t);
        }
        i = stop;
    }
    (out, counts)
}

fn experiment(name: &str, v: Volume) {
    let setup = median(|| Bounds::build(&v));
    let bounds = Bounds::build(&v);
    println!(
        "{name} bounds build {:.2} ms {} bytes",
        setup,
        (bounds.large.maxima.len() + bounds.small.maxima.len()) * 16
    );
    let bands = v.bands();
    let mut queries = super::rays(v.n, 8192);
    for sideways in [false, true] {
        for frame in [-0.75, 0.75] {
            queries.extend((0..4096).map(|i| camera(v.n, i, frame, sideways)));
        }
    }
    let batch: Vec<_> = queries.iter().map(|&r| (r, r.span(&bands))).collect();
    let mut counts = Counts::default();
    let mut total = 0;
    let mut pixel_changed = 0;
    let mut nonzero = 0;
    let mut ineffective = 0;
    let mut oracle_pixel = 0;
    let mut oracle_transfer = 0;
    for &(r, span) in &batch {
        let direct = march::<0>(&v, &bounds, r, span);
        let empty = march::<1>(&v, &bounds, r, span);
        let exact = march::<2>(&v, &bounds, r, span);
        let pixel = march::<3>(&v, &bounds, r, span);
        let mut reference = State::START;
        // Hindsight only. The first matching prefix may be followed by
        // other nonmatching prefixes before the final answer.
        let target = direct.0.pixel();
        let mut matched_pixel = false;
        let mut matched_transfer = false;
        for j in 0..r.len.ceil() as usize {
            let w = (r.len - j as f32).min(1.);
            let t = j as f32 + 0.5 * w;
            let value = r.at(&v, t) * w;
            let before = reference;
            matched_pixel |= before.pixel() == target;
            matched_transfer |= before == direct.0;
            reference.push(value, t);
            if value != Vec4::ZERO {
                oracle_pixel += usize::from(matched_pixel);
                oracle_transfer += usize::from(matched_transfer);
                nonzero += 1;
                ineffective += usize::from(before == reference);
            }
        }
        assert_eq!(reference, direct.0);
        assert_eq!(reference, empty.0);
        assert_eq!(reference, exact.0);
        assert_eq!(reference.pixel(), pixel.0.pixel());
        pixel_changed += usize::from(reference != pixel.0);
        total += direct.1.samples;
        counts.empty += exact.1.empty;
        counts.rounded += exact.1.rounded;
        counts.tail += pixel.1.tail;
    }
    println!("  {} rays {total} steps {} empty {} rounded {} terminal ({pixel_changed} changed transfers) {ineffective}/{nonzero} nonzero no-ops",batch.len(),counts.empty,counts.rounded,counts.tail);
    println!("  hindsight nonzero tail / {nonzero} samples: pixel {oracle_pixel}, transfer {oracle_transfer}");
    macro_rules! timed {
        ($mode:literal) => {
            median(|| {
                for &(r, span) in &batch {
                    black_box(march::<$mode>(&v, &bounds, r, span));
                }
            })
        };
    }
    println!(
        "  direct {:.3} ms empty {:.3} ms exact {:.3} ms terminal {:.3} ms",
        timed!(0),
        timed!(1),
        timed!(2),
        timed!(3)
    );
}
pub(super) fn bench() {
    #[cfg(feature = "gpu")]
    experiment("bunny", super::bunny());
    experiment("sheets", super::synthetic(128, |x, _, _| x == 8 || x == 119));
    experiment("dense", super::synthetic(64, |_, _, _| true));
    let mut v = super::synthetic(64, |_, _, _| true);
    for (i, s) in v.data.iter_mut().enumerate() {
        if i / 4096 > 20 {
            *s *= 1e-9;
        }
    }
    experiment("faint tail", v);
}

#[test]
fn block_and_terminal_guarantees() {
    for n in [1, 7, 32, 65] {
        let mut v = super::synthetic(n, |_, _, _| true);
        for (i, s) in v.data.iter_mut().enumerate() {
            *s = match i / n / n {
                0 => Vec4::new(0.1, 0.2, 0.3, 1.),
                1..=12 => *s,
                13..=39 => *s * 1e-10,
                _ => Vec4::ZERO,
            };
        }
        let bounds = Bounds::build(&v);
        for r in super::rays(n, 2048) {
            let span = (0, r.len.ceil() as usize);
            let reference = march::<0>(&v, &bounds, r, span).0;
            assert_eq!(reference, march::<2>(&v, &bounds, r, span).0);
            assert_eq!(reference.pixel(), march::<3>(&v, &bounds, r, span).0.pixel());
            for (level, size) in [(&bounds.large, 16), (&bounds.small, 4)] {
                for a in (0..span.1).step_by(size) {
                    let b = (a + size).min(span.1);
                    let m = level.at(r, n, a, b);
                    for j in a..b {
                        let w = (r.len - j as f32).min(1.);
                        assert!((r.at(&v, j as f32 + 0.5 * w) * w).cmple(m).all());
                    }
                }
            }
        }
    }
}

#[test]
fn faint_blocks_and_opaque_exit() {
    let mut v = super::synthetic(64, |_, _, _| true);
    let ray = Ray { p: Vec3::new(0.5, 0.5, 0.), step: Vec3::Z / 64., len: 64. };
    for s in &mut v.data[16 * 4096..] {
        *s *= 1e-10;
    }
    let bounds = Bounds::build(&v);
    let exact = march::<2>(&v, &bounds, ray, (0, 64));
    assert!(exact.1.rounded >= 16);
    assert_eq!(exact.0, march::<0>(&v, &bounds, ray, (0, 64)).0);
    v.data.fill(Vec4::ONE);
    let bounds = Bounds::build(&v);
    let terminal = march::<3>(&v, &bounds, ray, (0, 64));
    assert!(terminal.1.tail > 0);
    assert_eq!(terminal.0.pixel(), march::<0>(&v, &bounds, ray, (0, 64)).0.pixel());
}
