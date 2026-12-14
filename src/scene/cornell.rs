//! One open-front room in metres. Y is up and the camera looks down -Z.
use glam::{Mat3, Vec2, Vec3};

const EYE: Vec3 = Vec3::new(0., 1., 3.95);
pub const VIEW: crate::shared::film::Camera =
    crate::shared::film::Camera { eye: EYE, width: 2.12, shift: 0., focal: EYE.z - 1. };

/// Film coordinates run from the top left (0, 0) to the bottom right (1, 1).
pub fn camera(film: Vec2) -> (Vec3, Vec3) {
    (VIEW.eye, VIEW.direction(film))
}

#[derive(Clone, Copy, Debug)]
pub enum Surface {
    Diffuse(Vec3),
    Mirror(Vec3),
    Emitter,
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub distance: f32,
    pub normal: Vec3,
    pub surface: Surface,
    /// Room 0, then one-based block index. Mirror hits need no diffuse address.
    pub object: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Block {
    pub centre: Vec3,
    pub half: Vec3,
    pub rotation: Mat3,
}

impl Block {
    fn standing(x: f32, z: f32, width: f32, height: f32, yaw: f32) -> Self {
        Self {
            centre: Vec3::new(x, height * 0.5, z),
            half: Vec3::new(width, height, width) * 0.5,
            rotation: Mat3::from_rotation_y(yaw.to_radians()),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Room {
    pub blocks: [Block; 2],
    pub sphere: Vec3,
    pub radius: f32,
    pub light_half: Vec2,
    pub light_centre: Vec2,
    pub emission: Vec3,
}

pub const CENTRE: Vec3 = Vec3::Y;
pub const WHITE: Vec3 = Vec3::splat(0.74);
pub const MIRROR: Vec3 = Vec3::splat(0.94);

pub fn wall_colour(normal: Vec3) -> Vec3 {
    if normal == Vec3::X {
        Vec3::new(0.70, 0.052, 0.035)
    } else if normal == Vec3::NEG_X {
        Vec3::new(0.055, 0.54, 0.095)
    } else {
        WHITE
    }
}

impl Default for Room {
    fn default() -> Self {
        Self {
            blocks: [Block::standing(-0.31, -0.41, 0.63, 1.23, -19.), Block::standing(-0.47, 0.43, 0.55, 0.49, 17.)],
            sphere: Vec3::new(0.427, 0.365, 0.345),
            radius: 0.365,
            light_half: Vec2::new(0.34, 0.29),
            light_centre: Vec2::ZERO,
            emission: Vec3::splat(14.),
        }
    }
}

// Entry and exit distances per slab. A parallel ray inside the slab
// imposes no limit, including when it lies exactly on a boundary.
pub fn slabs(p: Vec3, d: Vec3, half: Vec3) -> (Vec3, Vec3) {
    let a = (-half - p) / d;
    let b = (half - p) / d;
    let parallel = d.cmpeq(Vec3::ZERO);
    let outside = p.abs().cmpgt(half);
    let limit = Vec3::select(outside, Vec3::splat(f32::NEG_INFINITY), Vec3::splat(f32::INFINITY));
    (Vec3::select(parallel, -limit, a.min(b)), Vec3::select(parallel, limit, a.max(b)))
}

fn axis(v: Vec3, t: f32) -> Vec3 {
    if v.x == t {
        Vec3::X
    } else if v.y == t {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

impl Room {
    pub fn in_solid(&self, p: Vec3) -> bool {
        p.distance_squared(self.sphere) < self.radius * self.radius
            || self.blocks.iter().any(|b| {
                let local = b.rotation.transpose() * (p - b.centre);
                local.abs().cmplt(b.half).all()
            })
    }

    pub fn light_point(&self, uv: Vec2) -> Vec3 {
        let p = self.light_centre + (2. * uv - Vec2::ONE) * self.light_half;
        Vec3::new(p.x, 2., p.y)
    }

    pub fn on_light(&self, p: Vec2) -> bool {
        (p - self.light_centre).abs().cmple(self.light_half).all()
    }

    pub fn light_area(&self) -> f32 {
        4. * self.light_half.x * self.light_half.y
    }

    // The room is convex. Only its contents can block a segment to the lamp.
    // Origins are in air, directions have unit length.
    pub fn contents(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        self.masked_contents(origin, dir, limit, u32::MAX)
    }

    pub fn tiles(&self, size: usize) -> crate::shared::film::Tiles {
        let sphere = std::iter::once((self.sphere, Vec3::splat(self.radius)));
        let blocks = self.blocks.iter().map(|b| (b.centre, b.rotation.abs() * b.half));
        crate::shared::film::Tiles::build(&VIEW, size, sphere.chain(blocks))
    }

    pub fn sphere_hit(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        let oc = self.sphere - origin;
        let along = oc.dot(dir);
        let h2 = self.radius * self.radius - (oc - along * dir).length_squared();
        if h2 < 0. {
            return None;
        }
        let t = along - h2.sqrt();
        if t <= 0. || t >= limit {
            return None;
        }
        Some(Hit { distance: t, normal: (dir * t - oc).normalize(), surface: Surface::Mirror(MIRROR), object: 0 })
    }

    fn masked_contents(&self, origin: Vec3, dir: Vec3, mut limit: f32, mask: u32) -> Option<Hit> {
        let mut hit = None;
        if mask & 1 != 0 {
            if let Some(ball) = self.sphere_hit(origin, dir, limit) {
                limit = ball.distance;
                hit = Some(ball);
            }
        }
        for (i, block) in self.blocks.iter().enumerate() {
            if mask & (2 << i) == 0 {
                continue;
            }
            let local = block.rotation.transpose();
            let d = local * dir;
            let (near, far) = slabs(local * (origin - block.centre), d, block.half);
            let t = near.max_element();
            if t > 0. && t < limit && t <= far.min_element() {
                limit = t;
                let normal = block.rotation * (-d.signum() * axis(near, t));
                hit = Some(Hit { distance: t, normal, surface: Surface::Diffuse(WHITE), object: i + 1 });
            }
        }
        hit
    }

    // Rays start in the room or in front of the opening. For a camera
    // outside, a ray must enter through the open face to see the room.
    pub fn trace(&self, origin: Vec3, dir: Vec3) -> Option<Hit> {
        self.trace_masked(origin, dir, u32::MAX)
    }

    pub fn trace_masked(&self, origin: Vec3, dir: Vec3, mask: u32) -> Option<Hit> {
        let (near, far) = slabs(origin - CENTRE, dir, Vec3::ONE);
        let t = far.min_element();
        if t <= 0. || near.max_element() > t || (origin.z > 1. && near.z < near.max_element()) {
            return None;
        }
        if let Some(hit) = self.masked_contents(origin, dir, t, mask) {
            return Some(hit);
        }
        let normal = -dir.signum() * axis(far, t);
        if normal == Vec3::NEG_Z {
            return None;
        }
        let p = origin + t * dir;
        let surface = if normal == Vec3::NEG_Y && self.on_light(Vec2::new(p.x, p.z)) {
            Surface::Emitter
        } else {
            Surface::Diffuse(wall_colour(normal))
        };
        Some(Hit { distance: t, normal, surface, object: 0 })
    }
}
