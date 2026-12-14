//! Positions and radii in metres. Equal density gives mass proportional to r³.
use super::camera::Player;
use glam::Vec3;

#[derive(Clone, Copy)]
pub(super) enum Finish {
    Gold,
    Jade(Vec3),
    Frosted(Vec3),
    Glow(Vec3),
    Metal(Vec3),
    Glass(Vec3, f32),
}

#[derive(Clone, Copy)]
pub(super) struct Ball {
    pub p: Vec3,
    pub v: Vec3,
    pub radius: f32,
    pub finish: Finish,
}

impl Ball {
    pub fn new(x: f32, z: f32, radius: f32, finish: Finish) -> Self {
        Self { p: Vec3::new(x, radius, z), v: Vec3::ZERO, radius, finish }
    }

    pub fn integrate(&mut self, dt: f32) {
        self.v.y -= 9.81 * dt;
        self.v *= (-0.08 * dt).exp();
        self.p += self.v * dt;
    }

    pub fn collide(&mut self, other: &mut Self) {
        let delta = other.p - self.p;
        let distance = delta.length();
        let overlap = self.radius + other.radius - distance;
        if overlap <= 0. {
            return;
        }
        let n = delta.try_normalize().unwrap_or(Vec3::X);
        let share = other.radius.powi(3) / (self.radius.powi(3) + other.radius.powi(3));
        self.p -= share * overlap * n;
        other.p += (1. - share) * overlap * n;
        let impulse = 1.82 * (self.v - other.v).dot(n).max(0.) * n;
        self.v -= share * impulse;
        other.v += (1. - share) * impulse;
    }

    pub fn push(&mut self, player: &Player) {
        // Vertical capsule. The camera is inside its upper cap.
        let centre = player.eye.with_y(self.p.y.clamp(Player::RADIUS, player.eye.y));
        let delta = self.p - centre;
        let minimum = self.radius + Player::RADIUS;
        if delta.length_squared() < minimum * minimum {
            let n = delta.try_normalize().unwrap_or_else(|| player.horizontal());
            self.p = centre + minimum * n;
            self.v += n * 1.25 * (player.velocity - self.v).dot(n).max(0.);
        }
    }

    pub fn contain(&mut self, bounds: Vec3, dt: f32, old_z: f32, statues: &[super::gallery::Statue]) {
        let hi = bounds - Vec3::splat(self.radius);
        let lo = (-hi).with_y(self.radius);
        let hi = hi.with_z(super::gallery::BACK - self.radius);
        let correction = super::arena::partition(self.p, self.radius, old_z)
            + super::gallery::contact(self.p, self.radius, false, statues);
        self.p += correction;
        let n = correction.normalize_or_zero();
        self.v -= 1.82 * self.v.dot(n).min(0.) * n;
        for axis in 0..3 {
            let q = self.p[axis].clamp(lo[axis], hi[axis]);
            let excess = self.p[axis] - q;
            self.p[axis] = q;
            if excess * self.v[axis] > 0. {
                self.v[axis] *= -0.82;
            }
        }
        if self.p.y == self.radius {
            if self.v.y < 0.45 {
                self.v.y = 0.;
            }
            let friction = (-0.95 * dt).exp();
            self.v.x *= friction;
            self.v.z *= friction;
        }
    }
}
