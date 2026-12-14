use super::{Counts, Scene, Tiles, Volume};
use crate::cpu::field::Face;
use crate::cpu::transport::Field;
use crate::scene::cornell::{Hit, Surface, CENTRE, VIEW, WHITE};
use crate::shared::sampling::film_shift;
use glam::{Vec2, Vec3};

pub(crate) struct BoxView<'a> {
    pub field: &'a Field,
    pub film: Vec<Vec2>,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Sky,
    Ball,
    Plane { face: Face, axis: usize, distance: f32, local: Option<glam::Mat3> },
}

impl Scene for BoxView<'_> {
    type Plan = Action;

    fn volume(&self, lo: Vec2, hi: Vec2) -> Volume {
        Volume::perspective(VIEW, lo, hi)
    }
    fn tiles(&self, size: usize) -> Tiles {
        self.field.room.tiles(size)
    }

    fn classify(&self, cone: Volume, mask: &mut u32, stats: &mut Counts) -> Option<Action> {
        let room = &self.field.room;
        // First clip the entire bundle to the open front, including
        // rays that would enter the cube through the side instead.
        let t = (VIEW.eye.z - 1.) / VIEW.focal;
        let xy = (VIEW.eye - CENTRE + t * cone.d).truncate().abs();
        let radius = t * cone.dd.truncate() + 0.00001;
        if (xy - radius).max_element() > 1. {
            return Some(Action::Sky);
        }
        if (xy + radius).max_element() >= 1. {
            return None;
        }
        if *mask & 1 != 0 {
            stats.volume_tests += 1;
            if cone.misses_sphere(room.sphere, room.radius) {
                *mask &= !1;
            }
        }
        let mut selected = None;
        let mut far = f32::INFINITY;
        let mut other = f32::INFINITY;
        if *mask & 1 != 0 {
            other = (VIEW.eye.z - room.sphere.z - room.radius) / VIEW.focal;
        }
        for (i, block) in room.blocks.iter().enumerate() {
            let bit = 2 << i;
            if *mask & bit == 0 {
                continue;
            }
            stats.volume_tests += 1;
            let local = block.rotation.transpose();
            let rays = cone.local(block.centre, local);
            if !rays.overlaps(Vec3::ZERO, block.half) {
                *mask &= !bit;
                continue;
            }
            let zmin = (VIEW.eye.z - block.centre.z - (block.rotation.abs() * block.half).z) / VIEW.focal;
            if let Some(hit) = rays.face(block.half, false) {
                if hit.far < far {
                    if let Some((_, _, _, previous)) = selected {
                        other = other.min(previous);
                    }
                    selected = Some((i, hit, rays.p, hit.near));
                    far = hit.far;
                    continue;
                }
            }
            other = other.min(zmin);
        }
        if *mask == 1 && cone.sphere_entry(room.sphere, room.radius).is_some() {
            return Some(Action::Ball);
        }
        let (object, normal, axis, distance, local) = if *mask == 0 {
            let p = VIEW.eye - CENTRE;
            let wall = Volume { p, ..cone }.face(Vec3::ONE, true)?;
            let k = wall.axis;
            (0, -wall.sign * Vec3::AXES[k], k, wall.sign - p[k], None)
        } else {
            let (i, hit, p, _) = selected?;
            if far + 0.00001 >= other {
                return None;
            }
            let block = &room.blocks[i];
            let k = hit.axis;
            let n = block.rotation * (-hit.sign * Vec3::AXES[k]);
            (i + 1, n, k, -hit.sign * block.half[k] - p[k], Some(block.rotation.transpose()))
        };
        let h = Hit { object, normal, distance: 0., surface: Surface::Diffuse(WHITE) };
        Some(Action::Plane { face: self.field.grid.hit(room, h), axis, distance, local })
    }

    fn shade(&self, size: usize, i: usize, plan: Option<Action>, mask: u32, stats: &mut Counts) -> Vec3 {
        let xy = Vec2::new((i % size) as f32, (i / size) as f32);
        let shift = film_shift(i);
        let d = |uv: &Vec2| VIEW.direction((xy + (*uv + shift).fract()) / size as f32);
        let room = &self.field.room;
        let n = self.film.len() as u64;
        let mut sum = Vec3::ZERO;
        match plan {
            Some(Action::Ball) => {
                stats.curved += n;
                for uv in &self.film {
                    let dir = d(uv);
                    let hit = room.sphere_hit(VIEW.eye, dir, f32::INFINITY).expect("covered sphere");
                    sum += self.field.shade_hit(VIEW.eye, dir, hit, &mut stats.secondary);
                }
            }
            Some(Action::Sky) => {
                stats.constant += n;
                return Vec3::ZERO;
            }
            Some(Action::Plane { face, axis, distance, local }) => {
                stats.plane += n;
                for uv in &self.film {
                    let dir = d(uv);
                    let slope = local.map_or(dir, |r| r * dir)[axis];
                    let p = VIEW.eye + dir * (distance / slope);
                    sum += if face.n == Vec3::NEG_Y && local.is_none() && room.on_light(Vec2::new(p.x, p.z)) {
                        room.emission
                    } else {
                        room.emission * face.address(p).read(&self.field.values)
                    };
                }
            }
            None => {
                stats.searches += n;
                for uv in &self.film {
                    sum += self.field.counted(VIEW.eye, d(uv), mask, &mut stats.secondary);
                }
            }
        }
        sum / n as f32
    }
}
