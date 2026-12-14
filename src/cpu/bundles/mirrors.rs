use super::projected::Projected;
use super::{Counts, Plane, Scene, Tiles, Volume, OFFSET};
use crate::cpu::angular::RayIndex;
use crate::cpu::relight::{Beam, STUDIO};
use crate::scene::gallery::{Finish, Gallery, Shape, VIEW};
use crate::shared::gallery::PathState;
use crate::shared::sampling::{rotation, Sample};
use glam::{Vec2, Vec3};

pub(crate) struct Mirrors<'a> {
    pub gallery: &'a Gallery,
    pub index: &'a Projected,
    pub film: Vec<Sample>,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Wall(Plane, u32),
    Panel(usize, Plane),
    Ball(usize),
}

impl Mirrors<'_> {
    fn narrow(&self, cone: Volume, mut mask: u32, stats: &mut Counts) -> u32 {
        let mut todo = mask;
        while todo != 0 {
            let id = todo.trailing_zeros() as usize;
            todo &= todo - 1;
            stats.volume_tests += 1;
            let obj = &self.gallery.objects[id];
            let miss = match obj.shape {
                Shape::Sphere(r) => cone.misses_sphere(obj.centre, r),
                Shape::Panel { rotation, half } => {
                    !cone.local(obj.centre, rotation.transpose()).overlaps(Vec3::ZERO, half)
                }
            };
            if miss {
                mask &= !(1 << id);
            }
        }
        mask
    }

    fn first(&self, plan: Action, d: Vec3) -> (Vec3, Vec3, Finish) {
        match plan {
            Action::Wall(plane, _) => {
                let k = plane.axis;
                let p = VIEW.eye + ((plane.sign - VIEW.eye[k]) / d[k]) * d;
                let n = -plane.sign * Vec3::AXES[k];
                (p, n, self.gallery.wall(p, n))
            }
            Action::Panel(id, plane) => {
                let obj = &self.gallery.objects[id];
                let Shape::Panel { rotation, half } = obj.shape else { unreachable!() };
                let k = plane.axis;
                let local = rotation.transpose();
                let t = (-plane.sign * half[k] - (local * (VIEW.eye - obj.centre))[k]) / (local * d)[k];
                (VIEW.eye + t * d, rotation * (-plane.sign * Vec3::AXES[k]), obj.finish)
            }
            Action::Ball(id) => {
                let obj = &self.gallery.objects[id];
                let (t, n) = obj.hit(VIEW.eye, d, f32::INFINITY).expect("bundle inside sphere silhouette");
                (VIEW.eye + t * d, n, obj.finish)
            }
        }
    }
}

impl Scene for Mirrors<'_> {
    type Plan = Action;
    fn volume(&self, lo: Vec2, hi: Vec2) -> Volume {
        Volume::perspective(VIEW, lo, hi)
    }
    fn tiles(&self, size: usize) -> Tiles {
        Tiles::build(&VIEW, size, self.gallery.objects.iter().map(|o| (o.centre, o.extent())))
    }

    fn classify(&self, cone: Volume, mask: &mut u32, stats: &mut Counts) -> Option<Action> {
        *mask = self.narrow(cone, *mask, stats);
        if *mask == 0 {
            let wall = cone.face(Vec3::ONE, true)?;
            // All room walls are smooth wherever they are mirrors.
            // Reuse this second mask only for that exact reflection.
            let next = cone.reflected(wall);
            let all = (1 << self.gallery.objects.len()) - 1;
            return Some(Action::Wall(wall, self.narrow(next, all, stats)));
        }
        // Overlapping silhouettes can still have unambiguous depth.
        // Compare the latest guaranteed hit to every other near bound.
        let mut todo = *mask;
        let mut nearest = None;
        let mut far = f32::INFINITY;
        let mut other = f32::INFINITY;
        while todo != 0 {
            let id = todo.trailing_zeros() as usize;
            todo &= todo - 1;
            let obj = &self.gallery.objects[id];
            let near = (VIEW.eye.z - obj.centre.z - obj.extent().z) / VIEW.focal;
            let candidate = match obj.shape {
                Shape::Sphere(r) => cone.sphere_entry(obj.centre, r).map(|t| (t, Action::Ball(id))),
                Shape::Panel { rotation, half } => cone
                    .local(obj.centre, rotation.transpose())
                    .face(half, false)
                    .map(|p| (p.far, Action::Panel(id, p))),
            };
            if let Some((t, action)) = candidate {
                if t < far {
                    if let Some((previous, _)) = nearest {
                        other = other.min(previous);
                    }
                    nearest = Some((near, action));
                    far = t;
                    continue;
                }
            }
            other = other.min(near);
        }
        if far + 0.00001 < other {
            nearest.map(|(_, plan)| plan)
        } else {
            None
        }
    }

    fn shade(&self, size: usize, i: usize, plan: Option<Action>, mask: u32, stats: &mut Counts) -> Vec3 {
        let count = self.film.len() as u64;
        let xy = Vec2::new((i % size) as f32, (i / size) as f32);
        let shift = rotation(i);
        let mut sum = Vec3::ZERO;
        match plan {
            Some(Action::Ball(id)) => {
                if let Finish::Light(weights) = self.gallery.objects[id].finish {
                    stats.constant += count;
                    let rgb = Beam { gain: Vec3::ONE, weights }.rgb(STUDIO);
                    // Preserve the control's floating-point summation order.
                    for _ in &self.film {
                        sum += rgb;
                    }
                    return sum / count as f32;
                }
                stats.curved += count;
            }
            Some(_) => stats.plane += count,
            None => stats.searches += count,
        }
        let mut segments = 0;
        for ray in &self.film {
            let uv = |j: usize| (ray[j] + shift[j]).fract();
            let mut d = VIEW.direction((xy + uv(0)) / size as f32);
            let state = if let Some(action) = plan {
                let (p, n, finish) = self.first(action, d);
                let (tint, alpha) = match finish {
                    Finish::Light(weights) => {
                        sum += Beam { gain: Vec3::ONE, weights }.rgb(STUDIO);
                        continue;
                    }
                    Finish::Mirror(tint, alpha) => (tint, alpha),
                };
                let Some(gain) = crate::shared::metal::bounce(&mut d, n, tint, alpha, || uv(1)) else { continue };
                let p = p + n * OFFSET;
                let candidates = match action {
                    Action::Wall(_, next) if alpha == 0. => {
                        stats.reflected_masks += 1;
                        next
                    }
                    Action::Wall(..) => self.index.candidates(p, d),
                    Action::Panel(id, _) | Action::Ball(id) => self.index.candidates(p, d) & !(1 << id),
                };
                PathState { p, d, gain, candidates, depth: 1 }
            } else {
                PathState { p: VIEW.eye, d, gain: Vec3::ONE, candidates: mask, depth: 0 }
            };
            if let Some(beam) = self.gallery.walk(state, Some(self.index), false, uv, &mut segments) {
                sum += beam.rgb(STUDIO);
            }
        }
        stats.secondary += segments - if plan.is_none() { count } else { 0 };
        sum / count as f32
    }
}
