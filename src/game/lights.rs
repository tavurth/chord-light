//! Analytic paths sampled on the simulation clock. Shuffle changes the seed.
use super::{BOUNDS, STEP};
use crate::rng::Rng;
use glam::Vec3;

const COLORS: [Vec3; 3] = [Vec3::new(0.035, 0.65, 1.), Vec3::new(1., 0.18, 0.05), Vec3::new(0.55, 0.08, 1.)];
pub(super) const COUNT: usize = COLORS.len() * 3;

pub(super) fn sample(seed: u32, ticks: u64) -> [(Vec3, f32, Vec3); COUNT] {
    let mut rng = Rng(seed ^ 0x518acf34);
    let t = ticks as f64 * f64::from(STEP);
    std::array::from_fn(|i| {
        let color = COLORS[i % COLORS.len()];
        let radius = 1.15 + 0.4 * rng.next();
        let mut wave = |base: f64| {
            let phase = f64::from(rng.next()) * std::f64::consts::TAU;
            (phase + t * (base + 0.17 * f64::from(rng.next()))).sin() as f32
        };
        let side = (i % COLORS.len()) as f32 - 1.;
        let room = (i / COLORS.len()) as f32 * 2. * BOUNDS.z;
        let p = Vec3::new(
            side * 3. + 3.3 * wave(0.29),
            BOUNDS.y * 0.5 + (BOUNDS.y * 0.5 - radius) * wave(0.51),
            room + (BOUNDS.z - radius) * wave(0.22),
        );
        (p, radius, color)
    })
}

// A fixed-depth partition of directions from each light. Store the two
// projections separately so each lookup intersects just two bitsets.
pub(super) const BINS: usize = 12;
pub(super) const ROWS: usize = 6 * 2 * BINS;
pub(super) const CORE: f32 = 0.25;

pub(super) fn blockers(rows: &mut [[f32; 4]], light: Vec3, radius: f32, balls: &[super::Ball]) {
    const GROUPS: usize = super::arena::MAX / 128;
    let step = 2. / BINS as f32;
    for (id, ball) in balls.iter().enumerate() {
        if ball.radius <= 0. {
            continue;
        }
        let v = ball.p - light;
        // A blocker touching any ray to the core lies within this radius
        // of the centre ray. Pad across CPU/GPU slope rounding.
        let r = ball.radius + radius * CORE + 0.0001;
        let largest = v.abs().max_element();
        for face in 0..6 {
            let axis = face / 2;
            let z = if face % 2 == 0 { v[axis] } else { -v[axis] };
            if z < -r || z + 2. * r < largest {
                continue;
            }
            for j in 0..2 {
                let x = v[(axis + j + 1) % 3];
                for bin in 0..BINS {
                    let a = bin as f32 * step - 1.;
                    let b = a + step;
                    // Distance to each bounding plane, with unnormalised normal.
                    if x - a * z < -r * (1. + a * a).sqrt() || x - b * z > r * (1. + b * b).sqrt() {
                        continue;
                    }
                    let row = ((face * 2 + j) * BINS + bin) * GROUPS + id / 128;
                    let word = &mut rows[row][id / 32 % 4];
                    *word = f32::from_bits(word.to_bits() | (1 << (id % 32)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{arena::MAX, Ball, Finish};

    #[test]
    fn shadow_bins_cover_face_seams_and_core_edges() {
        let mut rows = [[0.; 4]; ROWS * (MAX / 128)];
        let mut balls = vec![Ball::new(0., 0., 0., Finish::Gold); MAX];
        let core = 1.5 * CORE;
        for face in 0..6 {
            for bin in 0..=BINS {
                let axis = face / 2;
                let x = (axis + 1) % 3;
                let y = (axis + 2) % 3;
                let slope = 2. * bin as f32 / BINS as f32 - 1.;
                let mut dir = Vec3::ZERO;
                dir[axis] = if face % 2 == 0 { 1. } else { -1. };
                dir[x] = slope;
                dir[y] = -1.;
                // A small ball just grazing the outer cone must appear even
                // if neither its centre nor the central ray crosses the bin.
                for id in [0, 31, 32, 127, 128, 255] {
                    balls[id].radius = 0.25;
                    balls[id].p = dir * 2. + Vec3::AXES[x] * (0.25 + 0.99 * core);
                }
                rows.fill([0.; 4]);
                blockers(&mut rows, Vec3::ZERO, 1.5, &balls);
                let hit = |id: usize, j: usize, b: usize| {
                    let row = ((face * 2 + j) * BINS + b) * (MAX / 128) + id / 128;
                    rows[row][id / 32 % 4].to_bits() & (1 << (id % 32)) != 0
                };
                for id in [0, 31, 32, 127, 128, 255] {
                    assert!(hit(id, 0, bin.min(BINS - 1)) && hit(id, 0, bin.saturating_sub(1)));
                    assert!(hit(id, 1, 0));
                }
                assert!(!hit(1, 1, 0));
            }
        }
    }
}
