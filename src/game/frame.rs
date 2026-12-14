//! Identical camera, material data and WGSL for desktop and web.
use super::{
    arena::{MAX, MIN},
    gallery, lights, Finish, Game, BAR, BOUNDS, GOAL,
};
use glam::Vec3;

const LIGHT_OFFSET: usize = 6 + 2 * MAX;
const STATUE_OFFSET: usize = LIGHT_OFFSET + 2 * lights::COUNT;
const VIEWPORT: usize = STATUE_OFFSET + 2 * gallery::STATUES.len();
pub(crate) type Uniforms = [[f32; 4]; VIEWPORT + 1];

pub(crate) const EMPTY: Uniforms = [[0.; 4]; VIEWPORT + 1];

impl Game {
    pub(crate) fn uniforms(&self, width: u32, height: u32) -> Uniforms {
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
            data[LIGHT_OFFSET + 2 * i] = p.extend(radius).to_array();
            data[LIGHT_OFFSET + 2 * i + 1] = rgb.extend(0.).to_array();
        }
        for (i, s) in gallery::STATUES.iter().enumerate() {
            data[STATUE_OFFSET + 2 * i] = s.centre.extend(s.size).to_array();
            let material = match s.finish {
                gallery::Finish::Glass(ior) => ior,
                gallery::Finish::Painted if self.textured => -1.,
                _ => 0.,
            };
            data[STATUE_OFFSET + 2 * i + 1] = [s.yaw.cos(), s.yaw.sin(), material, gallery::RADIUS * s.size];
        }
        data
    }
}

pub(crate) fn shader() -> String {
    format!(
        "const MAX_BALLS: u32 = {MAX}u;\nconst LIGHT_COUNT: u32 = {}u;\nconst STATUE_COUNT: u32 = {}u;\nconst PI: f32 = {};\n{}\n{}\n{}\n{}\n{}\n{}",
        lights::COUNT,
        gallery::STATUES.len(),
        std::f32::consts::PI,
        include_str!("court.wgsl"),
        include_str!("lights.wgsl"),
        include_str!("balls.wgsl"),
        include_str!("gallery.wgsl"),
        include_str!("mirrors.wgsl"),
        include_str!("panel.wgsl")
    )
}
