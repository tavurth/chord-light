//! Orthographic beams through closed triangle meshes. The geometry is
//! independent of the medium. Each scatter invalidates the beam plan.
use crate::{
    cpu::shells::{grid::Grid, radiance, transfer},
    scene::shells::{Bench, IOR},
    shared::optics,
};
use glam::Vec3;
pub(crate) const NONE: usize = usize::MAX;

#[derive(Clone, Copy, Default)]
pub(crate) struct Ray {
    pub(crate) p: Vec3,
    pub(crate) d: Vec3,
}

impl Ray {
    pub(crate) fn at(self, t: f32) -> Vec3 {
        self.p + t * self.d
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Footprint {
    pub(crate) ray: Ray,
    pub(crate) u: Vec3,
    pub(crate) v: Vec3,
    pub(crate) error: f32,
}

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Search,
    Studio,
    Face(usize),
    Candidates([u32; 8]),
}

// Breadth first. A reflected child follows the left link, a transmitted
// child follows the right. Deeper segments use scalar intersections.
pub(crate) type Plan = [Step; 7];

pub(crate) fn split(d: Vec3, normal: Vec3, inside: bool) -> optics::Split {
    if inside {
        optics::split(d, -normal, IOR, 1.)
    } else {
        optics::split(d, normal, 1., IOR)
    }
}

pub(crate) struct View<'a> {
    pub(crate) method: transfer::Method,
    pub(crate) bench: &'a Bench,
    pub(crate) grid: Option<&'a Grid>,
    // None is clear glass. At a real collision, the remainder of the
    // incident energy after absorption scatters isotropically.
    pub(crate) albedo: Option<Vec3>,
    pub(crate) light: Option<&'a radiance::Field>,
}
