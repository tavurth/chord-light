//! A first-person kick arena with a fixed simulation clock.
mod arena;
mod camera;
pub(crate) mod clouds;
pub(crate) mod frame;
pub(crate) mod gallery;
pub(crate) mod glaze;
mod lights;
mod panel;
mod physics;
#[cfg(not(target_arch = "wasm32"))]
mod render;
#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
use crate::KeyCode;
use arena::{BAR, BOUNDS, DEFAULT, GOAL, REACH};
use camera::Player;
use glam::Vec3;
use physics::{Ball, Finish};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use render::Court;
#[cfg(not(target_arch = "wasm32"))]
use winit::keyboard::KeyCode;

const MAX_BOUNCES: u32 = 64;
const STEP: f32 = 1. / 120.;

pub(super) struct Game {
    player: Player,
    balls: Vec<Ball>,
    seed: u32,
    ticks: u64,
    pub panel: panel::Panel,
    cooldown: f32,
    remainder: f32,
    #[cfg(not(target_arch = "wasm32"))]
    pub active: bool,
    mirrors: bool,
    bounces: u32,
    pub(crate) secondary_limit: u32,
    pub(crate) textured: bool,
    pub(crate) subject: usize,
}

impl Default for Game {
    fn default() -> Self {
        Self::with_balls(DEFAULT)
    }
}

impl Game {
    pub(crate) fn with_balls(count: usize) -> Self {
        Self {
            player: Player::default(),
            balls: arena::balls(count, 0),
            seed: 0,
            ticks: 0,
            panel: Default::default(),
            cooldown: 0.,
            remainder: 0.,
            #[cfg(not(target_arch = "wasm32"))]
            active: false,
            mirrors: false,
            bounces: 6,
            secondary_limit: 2,
            textured: true,
            subject: 0,
        }
    }

    pub(crate) fn set_bounces(&mut self, count: u32) {
        self.bounces = count.clamp(1, MAX_BOUNCES);
    }

    pub fn release(&mut self) {
        self.panel.release();
        self.player.input = Default::default();
        self.player.velocity = Vec3::ZERO;
    }

    pub fn look(&mut self, delta: (f64, f64)) {
        self.player.turn(delta.0 as f32 * 0.0025, delta.1 as f32 * 0.0025);
    }

    fn target(&self) -> Option<usize> {
        if self.cooldown > 0. {
            return None;
        }
        let forward = self.player.horizontal();
        self.balls
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let delta = (b.p - self.player.eye).with_y(0.);
                let along = delta.dot(forward);
                let offset = delta.cross(forward).length();
                (b.radius > 0. && b.p.y <= 1.45 && along > 0. && delta.length() < REACH && offset < b.radius + 0.35)
                    .then_some((i, along + 2. * offset))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub fn kick(&mut self) {
        if let Some(i) = self.target() {
            let lift = 0.17 + 0.9 * self.player.forward().y.max(0.);
            let aim = (self.player.horizontal() + Vec3::Y * lift).normalize();
            self.balls[i].v = aim * 18. + self.player.velocity * 0.4;
            self.cooldown = 0.24;
        }
    }

    fn statues(&self) -> &'static [gallery::Statue] {
        &gallery::DISPLAYS[self.subject]
    }

    pub fn key(&mut self, key: KeyCode, down: bool) {
        if key == KeyCode::KeyV && down {
            self.subject = (self.subject + 1) % gallery::MODELS;
            return;
        }
        if key == KeyCode::KeyT && down {
            self.textured = !self.textured;
            return;
        }
        if key == KeyCode::KeyB && down {
            self.secondary_limit = self.secondary_limit % 6 + 2;
            return;
        }
        if self.panel.open {
            if down {
                self.settings_key(key);
            }
            return;
        }
        match key {
            KeyCode::Space if down => self.kick(),
            KeyCode::KeyR if down => self.restart(false),
            KeyCode::KeyN if down => self.restart(true),
            KeyCode::KeyJ if down => {
                let enter = self.player.eye.z < gallery::DOOR;
                self.player = Player::default();
                if enter {
                    self.player.eye.z = gallery::DOOR + 0.9;
                    self.player.turn(std::f32::consts::PI, -0.43);
                }
            }
            KeyCode::KeyM if down => self.mirrors = !self.mirrors,
            _ => self.player.key(key, down),
        }
    }

    pub(crate) fn score(&self) -> usize {
        self.balls.iter().filter(|b| b.radius == 0.).count()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn title(&self) -> String {
        if self.panel.open {
            return format!("Rayloom  ·  {}", self.panel.title());
        }
        let score = self.score();
        let status = if score == 3 { "Clear!" } else { "Gold into the goal" };
        format!("Rayloom  ·  {status}  ·  {score}/3   J  rabbits   V  statue   T  texture   B  secondary {}   Tab  settings   M  mirrors   WASD  move   Click  kick   G  viewer",self.secondary_limit)
    }

    pub fn advance(&mut self, dt: f32) -> bool {
        if self.panel.open {
            return false;
        }
        let before = self.score();
        self.remainder += dt.min(0.1);
        while self.remainder >= STEP {
            self.remainder -= STEP;
            self.step();
        }
        self.score() != before
    }

    fn step(&mut self) {
        self.ticks += 1;
        self.cooldown = (self.cooldown - STEP).max(0.);
        let statues = self.statues();
        self.player.step(STEP, BOUNDS, statues);
        let mut old_z = [0.; arena::MAX];
        for (z, b) in old_z.iter_mut().zip(&self.balls) {
            *z = b.p.z;
        }
        for b in self.balls.iter_mut().filter(|b| b.radius > 0.) {
            b.integrate(STEP);
            b.push(&self.player);
        }
        for i in 0..self.balls.len() {
            let (left, right) = self.balls.split_at_mut(i);
            let b = &mut right[0];
            if b.radius == 0. {
                continue;
            }
            for other in left.iter_mut().filter(|p| p.radius > 0.) {
                b.collide(other);
            }
        }
        for (b, z) in self.balls.iter_mut().zip(old_z) {
            if b.radius == 0. {
                continue;
            }
            if matches!(b.finish, Finish::Gold)
                && b.p.z - b.radius <= -BOUNDS.z
                && b.p.x.abs() + b.radius <= GOAL
                && b.p.y + b.radius <= BAR
            {
                b.radius = 0.;
                b.v = Vec3::ZERO;
                continue;
            }
            b.contain(BOUNDS, STEP, z, statues);
        }
    }
}
