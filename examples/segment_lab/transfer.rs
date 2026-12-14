//! Each sample carries three premultiplied lighting responses and opacity.
//! Store the first absorption moment too, so a moving glow can be split
//! at the same mean absorption depth as in the arena.
use glam::{DVec4, Vec4};
#[derive(Clone, Copy, Debug)]
pub struct Transfer {
    pub value: DVec4, // RGB and absorption moment in local step units
    pub t: f64,
}
impl Default for Transfer {
    fn default() -> Self {
        Self { value: DVec4::ZERO, t: 1. }
    }
}
impl Transfer {
    pub fn push(&mut self, s: Vec4, x: f64) {
        let v = s.as_dvec4();
        self.value += self.t * v.with_w(v.w * x);
        self.t *= 1. - v.w;
    }
    pub fn error(self, other: Self) -> f64 {
        (self.value - other.value).abs().max_element().max((self.t - other.t).abs())
    }
}

#[derive(Clone, Copy, Default)]
struct Knot {
    value: DVec4, // all later responses, absolute moment in line coordinates
    depth: f64,   // sum of finite optical depths
    opaque: u32,  // number of fully opaque samples in the suffix
}
pub struct Suffix {
    indices: Box<[u16]>,
    knots: Box<[Knot]>,
}
impl Suffix {
    pub fn build(n: usize, mut at: impl FnMut(usize) -> Vec4) -> Self {
        assert!(n <= u16::MAX as usize);
        let mut indices = vec![0; n + 1];
        let mut knots = vec![Knot::default()];
        for i in (0..n).rev() {
            let v = at(i).as_dvec4();
            assert!((0.0..=1.0).contains(&v.w));
            if v == DVec4::ZERO {
                indices[i] = indices[i + 1];
                continue;
            }
            let next = knots[indices[i + 1] as usize];
            // Absolute moments need just one multiply-add per channel.
            let value = v.with_w(v.w * (i as f64 + 0.5)) + (1. - v.w) * next.value;
            let depth = if v.w == 1. { next.depth } else { next.depth - (-v.w).ln_1p() };
            indices[i] = knots.len() as u16;
            knots.push(Knot { value, depth, opaque: next.opaque + u32::from(v.w == 1.) });
        }
        Self { indices: indices.into_boxed_slice(), knots: knots.into_boxed_slice() }
    }
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&*self.indices) + std::mem::size_of_val(&*self.knots) + std::mem::size_of::<Self>()
    }
    pub fn query(&self, a: usize, b: usize) -> Transfer {
        assert!(a <= b);
        let (i, j) = (self.indices[a], self.indices[b]);
        if i == j {
            return Transfer::default();
        }
        let (near, far) = (self.knots[i as usize], self.knots[j as usize]);
        let t = if near.opaque != far.opaque { 0. } else { (far.depth - near.depth).exp() };
        let mut value = near.value - t * far.value;
        value.w -= a as f64 * (1. - t);
        Transfer { value, t }
    }
}

#[test]
fn opaque_and_dense_prefixes() {
    for opacity in [0.0, 0.00001, 0.4, 0.999, 1.0] {
        let at = |i: usize| {
            let w = if i < 100 {
                opacity
            } else if i == 104 {
                1.0
            } else {
                0.13
            };
            Vec4::new(i as f32 * 0.002, 0.3, 0.1, 1.) * w
        };
        let table = Suffix::build(128, at);
        for a in 0..=128 {
            let mut full = Transfer::default();
            for b in a..=128 {
                assert!(table.query(a, b).error(full) < 1e-9);
                if b < 128 {
                    full.push(at(b), (b - a) as f64 + 0.5);
                }
            }
        }
    }
}
