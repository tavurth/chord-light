//! Identical camera, material data and WGSL for desktop and web.
use super::{
    arena::{MAX, MIN},
    clouds::CLOUDS,
    gallery, lights, Finish, Game, BAR, BOUNDS, GOAL,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::shared::segments;
use glam::Vec3;
#[cfg(target_arch = "wasm32")]
#[path = "../shared/segments.rs"]
mod segments;
const _: () = assert!(MAX % 128 == 0);

const LIGHT_OFFSET: usize = 6 + 2 * MAX;
const STATUE_OFFSET: usize = LIGHT_OFFSET + 2 * lights::COUNT;
const CLOUD_OFFSET: usize = STATUE_OFFSET + 3 * gallery::STATUES.len();
const SUPPORT: usize = CLOUD_OFFSET + 2 * CLOUDS.len();
const MASKS: usize = SUPPORT + 5;
const SHADOWS: usize = MASKS + segments::ROWS * (MAX / 128);
const VIEWPORT: usize = SHADOWS + lights::COUNT * lights::ROWS * (MAX / 128);
const _: () = assert!(size_of::<Uniforms>() <= 65536);
pub(crate) type Uniforms = [[f32; 4]; VIEWPORT + 1];

pub(crate) const EMPTY: Uniforms = [[0.; 4]; VIEWPORT + 1];

impl Game {
    pub(crate) fn uniforms(&self, width: u32, height: u32, support: &super::clouds::Support) -> Uniforms {
        let mut data = EMPTY;
        let size = width.min(height) as f32;
        // Include the radii so a ball halfway through a door is visible from both sides.
        let far_z = self.balls.iter().filter(|b| b.radius > 0.).map(|b| b.p.z + b.radius).fold(-BOUNDS.z, f32::max);
        data[VIEWPORT] = [width as f32, height as f32, far_z, self.secondary_limit.min(self.bounces) as f32];
        data[0] = self.player.eye.extend(size).to_array();
        data[1] = self.player.forward().extend(self.target().map_or(-1., |i| i as f32)).to_array();
        data[2] = BOUNDS.extend(GOAL).to_array();
        data[3] = [BAR, self.score() as f32, self.balls.len() as f32, self.panel.open as u8 as f32];
        data[4] = [self.panel.cursor.x, self.panel.cursor.y, MIN as f32, MAX as f32];
        let highest = self.balls.iter().filter(|b| b.radius > 0.).map(|b| b.p.y + b.radius).fold(0f32, f32::max);
        data[5] = [self.mirrors as u8 as f32, highest, self.bounces as f32, super::MAX_BOUNCES as f32];
        for (i, b) in self.balls.iter().enumerate() {
            data[6 + 2 * i] = b.p.extend(b.radius).to_array();
            data[7 + 2 * i] = match b.finish {
                Finish::Jade(rgb) => rgb.extend(3.),
                Finish::Gold => Vec3::new(1., 0.44, 0.035).extend(-1.),
                Finish::Frosted(rgb) => rgb.extend(2.5),
                Finish::Glow(rgb) => rgb.extend(-2.),
                Finish::Metal(rgb) => rgb.extend(0.),
                Finish::Glass(rgb, ior) => rgb.extend(ior),
            }
            .to_array();
        }
        for (i, (p, radius, rgb)) in lights::sample(self.seed, self.ticks).into_iter().enumerate() {
            let stride = lights::ROWS * (MAX / 128);
            let start = SHADOWS + i * stride;
            lights::blockers(&mut data[start..start + stride], p, radius, &self.balls);
            data[LIGHT_OFFSET + 2 * i] = p.extend(radius).to_array();
            data[LIGHT_OFFSET + 2 * i + 1] = rgb.extend(0.).to_array();
        }
        for (i, s) in self.statues().iter().enumerate() {
            data[STATUE_OFFSET + 3 * i] = s.centre.extend(s.size).to_array();
            let material = match s.finish {
                gallery::Finish::Glass(ior) => ior,
                gallery::Finish::Painted if self.textured => -1.,
                _ => 0.,
            };
            let scale = 1. / gallery::MODELS as f32;
            data[STATUE_OFFSET + 3 * i + 1] = [s.model as f32 * scale, scale, 0., 0.];
            data[STATUE_OFFSET + 3 * i + 2] = [s.yaw.cos(), s.yaw.sin(), material, gallery::RADIUS * s.size];
        }
        for (i, cloud) in CLOUDS.iter().enumerate() {
            data[CLOUD_OFFSET + 2 * i] = cloud.centre.extend(cloud.size).to_array();
            data[CLOUD_OFFSET + 2 * i + 1] = [cloud.yaw.cos(), cloud.yaw.sin(), cloud.dusk, 0.];
        }
        data[SUPPORT..MASKS].copy_from_slice(support);
        let bounds = self
            .balls
            .iter()
            .enumerate()
            .filter_map(|(i, ball)| (ball.radius > 0.).then_some((i, ball.p, Vec3::splat(ball.radius))));
        let masks = segments::Segments::<{ MAX / 32 }>::build(BOUNDS, bounds);
        // Reinterpret bits only. WGSL reads this part of the buffer as vec4u.
        for (dst, src) in data[MASKS..SHADOWS].iter_mut().zip(masks.rows.as_flattened().chunks_exact(4)) {
            *dst = std::array::from_fn(|i| f32::from_bits(src[i]));
        }
        data
    }
}

#[test]
fn moving_balls_survive_packed_masks() {
    let mut game = Game::with_balls(MAX);
    game.kick();
    for _ in 0..12 {
        game.advance(0.1);
        let data = game.uniforms(960, 540, &super::clouds::FULL);
        for (id, ball) in game.balls.iter().enumerate() {
            for axis in 0..3 {
                let scale = 0.5 * segments::BINS as f32;
                let bin = |x: f32| ((scale + x * (scale / BOUNDS[axis])) as usize).min(segments::BINS - 1);
                let base = axis * 2 * segments::BINS;
                let present = |j: usize| {
                    let row = MASKS + (base + j) * (MAX / 128) + id / 128;
                    data[row][id / 32 % 4].to_bits() & (1 << (id % 32)) != 0
                };
                let lo = bin(ball.p[axis] - ball.radius);
                let hi = bin(ball.p[axis] + ball.radius);
                assert_eq!(present(lo), ball.radius > 0.);
                assert_eq!(present(2 * segments::BINS - 1 - hi), ball.radius > 0.);
            }
        }
    }
}

pub(crate) fn shader() -> String {
    format!(
        "const MAX_BALLS: u32 = {MAX}u;\nconst AXIS_BINS: u32 = {}u;\nconst LIGHT_COUNT: u32 = {}u;\nconst SHADOW_BINS: u32 = {}u;\nconst CORE: f32 = {};\nconst STATUE_COUNT: u32 = {}u;\nconst CLOUD_COUNT: u32 = {}u;\nconst PI: f32 = {};\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        segments::BINS,
        lights::COUNT,
        lights::BINS,
        lights::CORE,
        gallery::STATUES.len(),
        CLOUDS.len(),
        std::f32::consts::PI,
        include_str!("court.wgsl"),
        include_str!("../shared/segments.wgsl"),
        include_str!("lights.wgsl"),
        include_str!("balls.wgsl"),
        include_str!("gallery.wgsl"),
        include_str!("clouds.wgsl"),
        include_str!("mirrors.wgsl"),
        include_str!("panel.wgsl")
    )
}

/// Force the shadow shader to examine every active ball, or none.
/// The full scan also disables segment culling for primary rays since
/// those masks are shared. The unshadowed control keeps primary masks.
#[cfg(test)]
pub(super) fn shadow_control(frame: &mut Uniforms, game: &Game, all: bool) {
    let mut groups = [[0u32; 4]; MAX / 128];
    if all {
        for (id, b) in game.balls.iter().enumerate() {
            if b.radius > 0. {
                groups[id / 128][id / 32 % 4] |= 1 << (id % 32);
            }
        }
    }
    let start = if all { MASKS } else { SHADOWS };
    for (row, mask) in frame[start..VIEWPORT].iter_mut().zip(groups.iter().cycle()) {
        *row = mask.map(f32::from_bits);
    }
}
