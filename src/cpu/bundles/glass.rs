//! An orthographic optical bench. All spheres see the same repeating
//! target at the same distance. Both branches of each split are traced.
use crate::{
    scene::studio::{origin, studio},
    shared::optics,
};

use super::{projected::Projected, Counts, Scene, Tiles, Volume};
use crate::cpu::angular::RayIndex;
use crate::scene::gallery::Shape;
use crate::scene::glass::{centres, INDICES, R};
use crate::shared::sampling::{film_shift, halton, BOUNCES};
use glam::{Vec2, Vec3};
use rayon::prelude::*;

pub(crate) struct Bench {
    centres: [Vec3; 9],
    pub(crate) index: Projected,
    active: u32,
    film: Vec<Vec2>,
}

impl Bench {
    pub(crate) fn new(samples: u32) -> Self {
        let centres = centres();
        let index = Projected::from_shapes(&centres.map(|c| (c, Shape::Sphere(R))));
        // An index-matched boundary is transparent even at grazing
        // incidence. It consumes no interface in the depth budget.
        let active = INDICES.iter().enumerate().fold(0, |m, (i, &n)| m | (u32::from(n != 1.) << i));
        let film = (1..=samples).map(|i| Vec2::new(halton(i, 2), halton(i, 3))).collect();
        Self { centres, index, active, film }
    }

    fn nearest(&self, p: Vec3, d: Vec3, mut mask: u32) -> Option<usize> {
        let mut limit = f32::INFINITY;
        let mut hit = None;
        while mask != 0 {
            let id = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let v = self.centres[id] - p;
            let t = d.dot(v);
            if t <= 0. || t - R >= limit {
                continue;
            }
            let h2 = R * R - (v - t * d).length_squared();
            if h2 > 0. && t - h2.sqrt() < limit {
                limit = t - h2.sqrt();
                hit = Some(id);
            }
        }
        hit
    }

    fn outside(&self, p: Vec3, d: Vec3, skip: usize, depth: usize, work: &mut Work) -> Vec3 {
        if depth >= BOUNCES {
            return Vec3::ZERO;
        }
        work.segments += 1;
        let mask = if work.indexed { self.index.candidates(p, d) } else { self.active };
        match self.nearest(p, d, mask & self.active & !(1 << skip)) {
            None => studio(p, d),
            Some(id) => self.enter(p, d, id, depth, work),
        }
    }

    fn enter(&self, p: Vec3, d: Vec3, id: usize, depth: usize, work: &mut Work) -> Vec3 {
        let centre = self.centres[id];
        let v = centre - p;
        let along = v.dot(d);
        let t = along - (R * R - (v - along * d).length_squared()).sqrt();
        let normal = (t * d - v).normalize();
        let mut pos = centre + R * normal;
        let n = INDICES[id];
        let split = optics::split(d, normal, 1., n);
        let mut rgb = split.reflectance * self.outside(pos, split.reflected, id, depth + 1, work);
        let Some(mut dir) = split.transmitted else {
            return rgb;
        };
        let mut gain = 1. - split.reflectance;
        // Disjoint spheres. Inside this one, the next boundary lies
        // exactly one chord away. Each internal reflection stays here.
        for bounce in depth + 1..BOUNCES {
            work.segments += 1;
            let chord = 2. * (centre - pos).dot(dir);
            let outward = (pos - centre + dir * chord).normalize();
            pos = centre + R * outward;
            let exit = optics::split(dir, -outward, n, 1.);
            if let Some(transmitted) = exit.transmitted {
                // Every contributing camera path starts and ends in
                // air, so radiance index factors cancel in pairs.
                rgb += (gain * (1. - exit.reflectance)) * self.outside(pos, transmitted, id, bounce + 1, work);
            }
            gain *= exit.reflectance;
            dir = exit.reflected;
        }
        rgb
    }

    fn pixel(&self, size: usize, i: usize, plan: Option<Action>, mask: u32, work: &mut Work) -> Vec3 {
        let shift = film_shift(i);
        let xy = Vec2::new((i % size) as f32, (i / size) as f32);
        let mut sum = Vec3::ZERO;
        for uv in &self.film {
            let p = origin((xy + (*uv + shift).fract()) / size as f32);
            let d = Vec3::NEG_Z;
            let id = match plan {
                Some(Action::Chart) => None,
                Some(Action::Glass(id)) => Some(id),
                None => self.nearest(p, d, mask),
            };
            sum += if let Some(id) = id { self.enter(p, d, id, 0, work) } else { studio(p, d) };
        }
        sum / self.film.len() as f32
    }

    pub(crate) fn render(&self, size: usize, indexed: bool) -> Vec<Vec3> {
        (0..size * size)
            .into_par_iter()
            .map(|i| self.pixel(size, i, None, self.active, &mut Work { indexed, segments: 0 }))
            .collect()
    }
}

struct Work {
    indexed: bool,
    segments: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Chart,
    Glass(usize),
}

impl Scene for Bench {
    type Plan = Action;
    fn volume(&self, lo: Vec2, hi: Vec2) -> Volume {
        let a = origin(lo);
        let b = origin(hi);
        Volume { p: (a + b) * 0.5, dp: (a - b).abs() * 0.5 + 0.000002, d: Vec3::NEG_Z, dd: Vec3::ZERO }
    }

    fn tiles(&self, size: usize) -> Tiles {
        Tiles::uniform(size, self.active)
    }

    fn classify(&self, volume: Volume, mask: &mut u32, stats: &mut Counts) -> Option<Action> {
        let mut todo = *mask;
        while todo != 0 {
            let id = todo.trailing_zeros() as usize;
            todo &= todo - 1;
            stats.volume_tests += 1;
            if volume.misses_sphere(self.centres[id], R) {
                *mask &= !(1 << id);
            }
        }
        if *mask == 0 {
            return Some(Action::Chart);
        }
        let id = mask.trailing_zeros() as usize;
        (mask.is_power_of_two() && volume.sphere_entry(self.centres[id], R).is_some()).then_some(Action::Glass(id))
    }

    fn shade(&self, size: usize, i: usize, plan: Option<Action>, mask: u32, stats: &mut Counts) -> Vec3 {
        let n = self.film.len() as u64;
        match plan {
            Some(Action::Chart) => stats.plane += n,
            Some(Action::Glass(_)) => stats.curved += n,
            None => stats.searches += n,
        }
        let mut work = Work { indexed: true, segments: 0 };
        let rgb = self.pixel(size, i, plan, mask, &mut work);
        stats.secondary += work.segments;
        rgb
    }
}

#[cfg(test)]
mod ablation;
