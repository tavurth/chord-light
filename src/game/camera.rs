//! The eye looks down -Z at yaw zero. Movement always stays on the floor.
use super::KeyCode;
use glam::Vec3;

#[derive(Default)]
pub(super) struct Input {
    movement: [bool; 4],
    look: [bool; 4],
    sprint: bool,
}

pub(super) struct Player {
    pub eye: Vec3,
    pub velocity: Vec3,
    yaw: f32,
    pitch: f32,
    pub input: Input,
}

impl Default for Player {
    fn default() -> Self {
        Self { eye: Vec3::new(0., 1.58, 6.6), velocity: Vec3::ZERO, yaw: 0., pitch: -0.31, input: Input::default() }
    }
}

impl Player {
    pub const RADIUS: f32 = 0.32;

    pub fn key(&mut self, key: KeyCode, down: bool) {
        let input = &mut self.input;
        match key {
            KeyCode::KeyW => input.movement[0] = down,
            KeyCode::KeyA => input.movement[1] = down,
            KeyCode::KeyS => input.movement[2] = down,
            KeyCode::KeyD => input.movement[3] = down,
            KeyCode::ArrowUp => input.look[0] = down,
            KeyCode::ArrowLeft => input.look[1] = down,
            KeyCode::ArrowDown => input.look[2] = down,
            KeyCode::ArrowRight => input.look[3] = down,
            KeyCode::ShiftLeft => input.sprint = down,
            _ => {}
        }
    }

    pub fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw + dx) % std::f32::consts::TAU;
        self.pitch = (self.pitch - dy).clamp(-1.48, 1.48);
    }

    pub fn horizontal(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0., -self.yaw.cos())
    }

    pub fn forward(&self) -> Vec3 {
        self.horizontal() * self.pitch.cos() + Vec3::Y * self.pitch.sin()
    }

    pub fn step(&mut self, dt: f32, bounds: Vec3, statues: &[super::gallery::Statue]) {
        let [up, left, down, right] = self.input.look.map(|v| u8::from(v) as f32);
        self.turn((right - left) * dt * 2., (down - up) * dt * 1.6);
        let [w, a, s, d] = self.input.movement.map(|v| u8::from(v) as f32);
        let forward = self.horizontal();
        let movement = forward * (w - s) + forward.cross(Vec3::Y) * (d - a);
        let speed = if self.input.sprint { 7.2 } else { 4.6 };
        self.velocity = self.velocity.lerp(movement.normalize_or_zero() * speed, 1. - (-20. * dt).exp());
        let limit = bounds - Vec3::splat(Self::RADIUS);
        let old_z = self.eye.z;
        self.eye = (self.eye + self.velocity * dt).clamp(-limit, limit.with_z(super::gallery::BACK - Self::RADIUS));
        self.eye += super::arena::partition(self.eye, Self::RADIUS, old_z);
        if self.eye.z > super::gallery::DOOR {
            for y in [Self::RADIUS, 0.75, 1.18, self.eye.y] {
                self.eye += super::gallery::contact(self.eye.with_y(y), Self::RADIUS, true, statues);
            }
        }
    }
}
