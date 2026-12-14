//! A clear opening shot down the middle, with banks of glass and metal to either side.
use super::physics::{Ball, Finish::*};
use glam::Vec3;

// Half width, ceiling and half length. The floor is at y = 0.
pub(super) const BOUNDS: Vec3 = Vec3::new(8., 7., 9.);
pub(super) const GOAL: f32 = 2.15;
pub(super) const BAR: f32 = 2.8;
pub(super) const REACH: f32 = 2.15;
pub(super) const MIN: usize = 3;
pub(super) const MAX: usize = 256;
pub(super) const DEFAULT: usize = 96;

const GOLD_RADIUS: f32 = 0.46;

fn opening() -> [Ball; 24] {
    let chrome = Metal(Vec3::new(0.82, 0.88, 0.98));
    let red = Metal(Vec3::new(0.89, 0.055, 0.09));
    let blue = Metal(Vec3::new(0.055, 0.26, 0.95));
    let jade = Jade(Vec3::new(0.085, 0.72, 0.42));
    let clear = |ior| Glass(Vec3::ONE, ior);
    let ice = Glass(Vec3::new(0.65, 0.92, 1.), 1.33);
    let violet = Glass(Vec3::new(0.54, 0.2, 0.93), 1.67);
    [
        Ball::new(0., 4.85, GOLD_RADIUS, Gold),
        Ball::new(-3.1, -2.4, GOLD_RADIUS, Gold),
        Ball::new(3.5, -4.7, GOLD_RADIUS, Gold),
        Ball::new(-1.85, 3.32, 0.61, jade),
        Ball::new(1.62, 3.65, 0.55, chrome),
        Ball::new(-3.6, 2.18, 0.56, clear(1.33)),
        Ball::new(3.45, 1.72, 0.72, Frosted(Vec3::new(0.56, 0.25, 0.97))),
        Ball::new(1.58, 0.78, 0.38, clear(1.52)),
        Ball::new(-1.35, 0.42, 0.41, Glow(Vec3::new(0.02, 0.59, 1.))),
        Ball::new(-4.6, -1.2, 0.75, chrome),
        Ball::new(4.8, -1.1, 0.58, blue),
        Ball::new(2.36, -2., 0.62, clear(1.76)),
        Ball::new(-1.8, -4.5, 0.48, Frosted(Vec3::new(0.52, 0.94, 1.))),
        Ball::new(-5.5, -4.3, 0.59, violet),
        Ball::new(5.9, -4.8, 0.53, red),
        Ball::new(4.7, -6.9, 0.48, chrome),
        Ball::new(-4.2, -6.7, 0.49, jade),
        Ball::new(-6.5, 2.4, 0.45, ice),
        Ball::new(6.6, 2.1, 0.48, chrome),
        Ball::new(-3.6, 17.5, 0.58, blue),
        Ball::new(3.8, 16.1, 0.68, clear(1.42)),
        Ball::new(-1.84, 13.65, 0.65, Glow(Vec3::new(1., 0.06, 0.38))),
        Ball::new(1.8, 13.19, 0.61, jade),
        Ball::new(0., 18., 0.78, chrome),
    ]
}

// Derive every additional ball from its own slot so sliding up and down
// recreates the same layout without moving any existing balls.
fn extra(placed: &[Ball], eye: Vec3, seed: u32) -> Ball {
    use crate::rng::Rng;
    let mut rng = Rng(seed.wrapping_mul(0x85ebca6b) ^ (placed.len() as u32).wrapping_mul(0x9e3779b9));
    let hue = rng.next() * std::f32::consts::TAU;
    let rgb = Vec3::from_array([0., 2.1, 4.2].map(|phase| 0.08 + 0.86 * (hue + phase).cos().max(0.)));
    let finish = match (rng.next() * 10.) as u32 {
        0 => Glow(rgb),
        1 | 2 => Glass(rgb.lerp(Vec3::ONE, 0.24), 1.25 + rng.next() * 0.48),
        3 | 4 => Frosted(rgb.lerp(Vec3::ONE, 0.19)),
        5 | 6 => Glass(Vec3::ONE, 1.2 + rng.next() * 0.7),
        7 => Jade(Vec3::new(0.05 + 0.15 * rng.next(), 0.7, 0.28 + 0.24 * rng.next())),
        _ => Metal(rgb),
    };
    let radius = 0.24 + 0.39 * rng.next();
    let fits = |b: &Ball| {
        // Leave the opening shot clear even when the court is crowded.
        (b.p.z > BOUNDS.z || b.p.x.abs() > b.radius + GOLD_RADIUS + 0.04)
            && (b.p - eye).with_y(0.).length() > b.radius + 0.48
            && placed.iter().all(|a| a.radius == 0. || a.p.distance(b.p) > a.radius + b.radius + 0.04)
    };
    for _ in 0..96 {
        let x = (2. * rng.next() - 1.) * (BOUNDS.x - radius - 0.08);
        let z = (2. * rng.next() - 1.) * (BOUNDS.z - radius - 0.08);
        let room_offset = if placed.len() % 3 == 0 { 2. * BOUNDS.z } else { 0. };
        let b = Ball::new(x, room_offset + z, radius, finish);
        if fits(&b) {
            return b;
        }
    }
    // A crowded floor still has room above it. Drop a small ball into play.
    for y in 1..=6 {
        for z in -8..=8 {
            for x in -7..=7 {
                let mut b = Ball::new(x as f32, z as f32, 0.24, finish);
                b.p.y = y as f32;
                if fits(&b) {
                    return b;
                }
            }
        }
    }
    unreachable!("more free drop positions than balls")
}

pub(super) fn resize(balls: &mut Vec<Ball>, count: usize, eye: Vec3, seed: u32) {
    let count = count.clamp(MIN, MAX);
    balls.truncate(count);
    let initial = opening();
    while balls.len() < count {
        let b = if seed == 0 && balls.len() < initial.len() {
            let original = initial[balls.len()];
            if (eye - original.p).with_y(0.).length() > original.radius + 0.4
                && balls.iter().all(|b| b.p.distance(original.p) > b.radius + original.radius)
            {
                original
            } else {
                extra(balls, eye, seed)
            }
        } else {
            extra(balls, eye, seed)
        };
        balls.push(b);
    }
}

pub(super) fn balls(count: usize, seed: u32) -> Vec<Ball> {
    let mut balls = opening()[..MIN].to_vec();
    resize(&mut balls, count, super::Player::default().eye, seed);
    balls
}

// Resolve the nearer partition from the previous side of the doorway,
// including grazing hits on the jambs and the lintel.
pub(super) fn partition(p: Vec3, radius: f32, old_z: f32) -> Vec3 {
    let wall = if old_z < 2. * BOUNDS.z { BOUNDS.z } else { super::gallery::DOOR };
    let side = if old_z <= wall { -1. } else { 1. };
    let depth = (p.z - wall) * side;
    if depth >= radius {
        return Vec3::ZERO;
    }
    let opening = (GOAL - p.x.abs()).min(BAR - p.y);
    if opening >= radius {
        return Vec3::ZERO;
    }
    if opening <= 0. || depth < 0. {
        return Vec3::Z * (side * (radius - depth));
    }
    let lateral = if GOAL - p.x.abs() < BAR - p.y { -Vec3::X * p.x.signum() } else { -Vec3::Y };
    let delta = lateral * opening + Vec3::Z * (side * depth);
    delta.normalize_or_zero() * (radius - delta.length()).max(0.)
}
