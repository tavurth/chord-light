//! A closed mirror gallery. Every surface either emits or reflects.
//! Coordinates run from -1 to +1 on each axis, with the eye just inside.
use crate::scene::cornell::slabs;
use crate::shared::film::Camera;
use glam::{Mat3, Vec2, Vec3, Vec4};

pub(crate) const VIEW: Camera = Camera { eye: Vec3::new(0., 0.08, 0.995), width: 2.10, shift: 0.12, focal: 1. };
const GOLD: Vec3 = Vec3::new(0.97, 0.55, 0.20);
const SILVER: Vec3 = Vec3::new(0.87, 0.91, 0.98);
const COPPER: Vec3 = Vec3::new(0.99, 0.38, 0.22);
const AMBER: Vec4 = Vec4::X;
const AQUA: Vec4 = Vec4::Y;

#[derive(Clone, Copy)]
pub(crate) enum Finish {
    Light(Vec4),
    Mirror(Vec3, f32),
}

#[derive(Clone, Copy)]
pub(crate) enum Shape {
    Sphere(f32),
    Panel { rotation: Mat3, half: Vec3 },
}

pub struct Object {
    pub centre: Vec3,
    pub(crate) shape: Shape,
    pub(crate) finish: Finish,
}

impl Object {
    fn ball(centre: Vec3, radius: f32, finish: Finish) -> Self {
        Self { centre, shape: Shape::Sphere(radius), finish }
    }

    pub fn extent(&self) -> Vec3 {
        match self.shape {
            Shape::Sphere(r) => Vec3::splat(r),
            Shape::Panel { rotation, half } => rotation.abs() * half,
        }
    }

    pub(crate) fn hit(&self, p: Vec3, d: Vec3, limit: f32) -> Option<(f32, Vec3)> {
        let delta = self.centre - p;
        match self.shape {
            Shape::Sphere(r) => {
                let t = delta.dot(d);
                if t <= 0. || t - r >= limit {
                    return None;
                }
                let h2 = r * r - (delta - t * d).length_squared();
                if h2 < 0. {
                    return None;
                }
                let near = t - h2.sqrt();
                if near <= 0. || near >= limit {
                    return None;
                }
                Some((near, (near * d - delta).normalize()))
            }
            Shape::Panel { rotation, half } => {
                let local = rotation.transpose();
                let dir = local * d;
                let (near, far) = slabs(local * (-delta), dir, half);
                let t = near.max_element();
                if t <= 0. || t >= limit || t > far.min_element() {
                    return None;
                }
                Some((t, rotation * (-dir.signum() * axis(near, t))))
            }
        }
    }
}

pub(crate) fn axis(v: Vec3, t: f32) -> Vec3 {
    if v.x == t {
        Vec3::X
    } else if v.y == t {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

pub(crate) const OFFSET: f32 = 0.00001;

pub struct Gallery {
    pub objects: Vec<Object>,
    pub halo: Vec2,
}

impl Default for Gallery {
    fn default() -> Self {
        use Finish::*;
        let mut objects = vec![
            Object::ball(Vec3::new(-0.09, -0.18, -0.18), 0.365, Mirror(SILVER, 0.)),
            Object::ball(Vec3::new(0.53, -0.54, -0.06), 0.225, Mirror(GOLD, 0.035)),
            Object::ball(Vec3::new(-0.51, -0.67, 0.11), 0.185, Mirror(COPPER, 0.085)),
            Object::ball(Vec3::new(0.07, -0.85, -0.26), 0.15, Mirror(SILVER, 0.)),
            Object::ball(Vec3::new(-0.63, 0.28, -0.39), 0.14, Mirror(GOLD, 0.035)),
            Object::ball(Vec3::new(0.46, 0.54, -0.37), 0.17, Mirror(SILVER, 0.)),
        ];
        for i in 0..18 {
            let theta = i as f32 * std::f32::consts::TAU / 18.;
            let (s, c) = theta.sin_cos();
            let p = Vec3::new(0.57 * c, 0.07 + 0.24 * c + 0.11 * s, -0.18 + 0.60 * s);
            let finish = match i % 6 {
                1 => Light(AQUA),
                4 => Light(AMBER),
                0 | 3 => Mirror(GOLD, 0.035),
                _ => Mirror(SILVER, 0.),
            };
            objects.push(Object::ball(p, 0.048 + 0.015 * c, finish));
        }
        for side in [-1., 1.] {
            for i in 0..3 {
                objects.push(Object {
                    centre: Vec3::new(side * 0.875, 0., -0.78 + 0.38 * i as f32),
                    shape: Shape::Panel {
                        rotation: Mat3::from_rotation_y(side * (0.37 + 0.19 * i as f32)),
                        half: Vec3::new(0.025, 0.89, 0.14),
                    },
                    finish: Mirror(SILVER * 0.53, 0.018),
                });
            }
        }
        Self { objects, halo: Vec2::new(-0.10, 0.16) }
    }
}

impl Gallery {
    pub(crate) fn wall(&self, p: Vec3, n: Vec3) -> Finish {
        use Finish::*;
        if n == Vec3::NEG_Z {
            // The front wall is a studio softbox with a dark central flag.
            let band = (p.x.abs() - 0.66).abs();
            let side = if p.x < 0. { AMBER } else { AQUA };
            let glow = 1. / (1. + (band * 8.).powi(4));
            let studio = Vec4::W * (0.06 + (p.y + 0.33).max(0.).powi(2));
            if band < 0.076 && p.y.abs() < 0.80 {
                return Light(studio + side * (0.4 + 0.5 * (p.y + 0.4)));
            }
            if p.y > 0.74 && p.x.abs() < 0.38 {
                return Light(Vec4::Z * 1.8);
            }
            return Light(studio + glow * side * 0.13);
        }
        if n == Vec3::Z {
            let r = (p.truncate() - self.halo).length();
            if (r - 0.705).abs() < 0.029 || (r - 0.770).abs() < 0.005 {
                let t = (p.x * 0.5 + 0.5).clamp(0., 1.);
                return Light(AMBER * (1. - t).powi(3) + AQUA * t.powi(3));
            }
            return Mirror(Vec3::new(0.09, 0.13, 0.20), 0.);
        }
        if n.y != 0. {
            let x = p.x.abs();
            if (x - 0.78).abs() < 0.015 || (x - 0.71).abs() < 0.004 {
                return Light(if p.x < 0. { AMBER } else { AQUA });
            }
            if n.y < 0. && x < 0.42 && (p.z + 0.31).abs() < 0.075 {
                return Light(Vec4::Z * 2.3);
            }
            return Mirror(if n.y > 0. { Vec3::new(0.57, 0.63, 0.71) } else { Vec3::splat(0.12) }, 0.);
        }
        let bar = ((p.z + 1.) * 2.6).fract();
        if bar < 0.16 && p.y.abs() < 0.94 {
            let intensity = (0.2 + 0.8 * bar / 0.16) * (0.15 + 0.85 * (1. - p.y.abs()));
            return Light(intensity * if p.x < 0. { AMBER } else { AQUA });
        }
        Mirror(Vec3::splat(0.28), 0.)
    }
}
pub(crate) fn pose(scene: &mut Gallery, i: usize) {
    match i {
        1 => scene.halo += Vec2::new(0.29, -0.34),
        2 => scene.objects[0].centre += Vec3::new(0.15, 0.02, -0.12),
        _ => {}
    }
}
