//! The full scan and indexed methods use the same reflection path.
//! With no index the walker tests all objects at every bounce.
use crate::{
    cpu::{
        angular::{Index, RayIndex},
        relight::{Beam, Lights, STUDIO},
    },
    scene::gallery::{axis, Finish, Gallery, OFFSET, VIEW},
    shared::{
        film::Tiles,
        sampling::{rotation, sequence, BOUNCES},
    },
};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
pub(crate) struct PathState {
    pub p: Vec3,
    pub d: Vec3,
    pub gain: Vec3,
    pub candidates: u32,
    pub depth: usize,
}

impl Gallery {
    pub(crate) fn walk(
        &self,
        state: PathState,
        index: Option<&impl RayIndex>,
        direct: bool,
        sample: impl Fn(usize) -> Vec2,
        segments: &mut u64,
    ) -> Option<Beam> {
        let PathState { mut p, mut d, mut gain, mut candidates, depth: start } = state;
        for depth in start..BOUNCES {
            *segments += 1;
            // Rays start inside the box, so only the exit plane matters.
            let far = Vec3::select(d.cmpeq(Vec3::ZERO), Vec3::splat(f32::INFINITY), (d.signum() - p) / d);
            let mut t = far.min_element();
            let mut normal = -d.signum() * axis(far, t);
            let mut selected = None;
            let mut previous = 0;
            while candidates != 0 {
                let id = candidates.trailing_zeros();
                let obj = &self.objects[id as usize];
                candidates &= candidates - 1;
                if let Some((near, n)) = obj.hit(p, d, t) {
                    t = near;
                    normal = n;
                    selected = Some(obj.finish);
                    previous = 1 << id;
                }
            }
            p += t * d;
            match selected.unwrap_or_else(|| self.wall(p, normal)) {
                Finish::Light(weights) => return Some(Beam { gain, weights }),
                Finish::Mirror(tint, alpha) => {
                    if direct || depth + 1 == BOUNCES {
                        break;
                    }
                    gain *= crate::shared::metal::bounce(&mut d, normal, tint, alpha, || sample(depth + 1))?;
                    p += normal * OFFSET;
                    // The outgoing ray leaves a convex surface.
                    candidates = match index {
                        None => (1u32 << self.objects.len()) - 1,
                        Some(tree) => tree.candidates(p, d) & !previous,
                    };
                }
            }
        }
        None
    }

    pub fn render(&self, index: Option<&Index>, size: usize, samples: u32, direct: bool) -> Vec<Vec3> {
        self.lit(index, size, samples, direct, STUDIO)
    }

    pub fn lit(&self, index: Option<&Index>, size: usize, samples: u32, direct: bool, lights: Lights) -> Vec<Vec3> {
        self.integrate(index, size, samples, direct, |sum, beam| *sum += beam.rgb(lights))
    }

    pub fn integrate<T>(
        &self,
        index: Option<&(impl RayIndex + Sync)>,
        size: usize,
        samples: u32,
        direct: bool,
        add: impl Fn(&mut T, Beam) + Sync,
    ) -> Vec<T>
    where
        T: Default + Send + std::ops::Div<f32, Output = T>,
    {
        let camera = index.map(|_| Tiles::build(&VIEW, size, self.objects.iter().map(|o| (o.centre, o.extent()))));
        let film = sequence(samples);
        (0..size * size)
            .into_par_iter()
            .map(|i| {
                let shift = rotation(i);
                let mask = camera.as_ref().map_or((1u32 << self.objects.len()) - 1, |c| c.mask(i % size, i / size));
                let xy = Vec2::new((i % size) as f32, (i / size) as f32);
                let mut sum = T::default();
                for ray in &film {
                    let uv = |j: usize| (ray[j] + shift[j]).fract();
                    let d = VIEW.direction((xy + uv(0)) / size as f32);
                    let state = PathState { p: VIEW.eye, d, candidates: mask, gain: Vec3::ONE, depth: 0 };
                    if let Some(beam) = self.walk(state, index, direct, uv, &mut 0) {
                        add(&mut sum, beam);
                    }
                }
                sum / samples as f32
            })
            .collect()
    }
}
