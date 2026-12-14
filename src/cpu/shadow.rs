//! Inverse octree of the 64 directions to the area light. Each child
//! inherits all proven visibility bits. Only receivers with undecided
//! bits reach the next level. The final directory is indexed by surface.
use crate::scene::cornell::{slabs, Room, CENTRE};
use glam::{Vec2, Vec3};
use rayon::prelude::*;

pub const LIGHTS: usize = 64;
pub type Panel = [Vec3; LIGHTS];

pub fn panel(room: &Room) -> Panel {
    std::array::from_fn(|i| {
        let uv = Vec2::new((i % 8) as f32, (i / 8) as f32);
        room.light_point((uv + 0.5) / 8.)
    })
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub cubes: usize,
    pub settled: usize,
    pub rays: usize,
}

#[derive(Clone, Copy)]
struct Cube {
    centre: Vec3,
    half: f32,
}

impl Cube {
    // Every segment from the same lamp point to this cube differs
    // from the central segment by at most the cube's radius at any t.
    // Miss an expanded solid: all clear. Hit an eroded solid: all dark.
    fn blocked(self, room: &Room, light: Vec3) -> Option<bool> {
        let d = self.centre - light;
        let radius = self.half * 3f32.sqrt() + 0.00001;
        let to_sphere = room.sphere - light;
        let t = (to_sphere.dot(d) / d.length_squared()).clamp(0., 1.);
        let distance = (to_sphere - d * t).length();
        if distance + radius < room.radius {
            return Some(true);
        }
        let mut possible = distance <= room.radius + radius;
        for b in &room.blocks {
            let local = b.rotation.transpose();
            let p = local * (light - b.centre);
            let direction = local * d;
            let pad = local.abs() * Vec3::splat(self.half) + Vec3::splat(0.00001);
            let touches = |half| {
                let (near, far) = slabs(p, direction, half);
                near.max_element().max(0.) <= far.min_element().min(1.)
            };
            if touches(b.half + pad) {
                if b.half.cmpgt(pad).all() && touches(b.half - pad) {
                    return Some(true);
                }
                possible = true;
            }
        }
        (!possible).then_some(false)
    }
}

#[derive(Clone, Copy)]
struct Receiver {
    index: usize,
    p: Vec3,
}

#[derive(Default)]
struct ResultSet {
    masks: Vec<(usize, u64)>,
    stats: Stats,
}

impl ResultSet {
    fn merge(mut self, other: Self) -> Self {
        self.masks.extend(other.masks);
        self.stats.cubes += other.stats.cubes;
        self.stats.settled += other.stats.settled;
        self.stats.rays += other.stats.rays;
        self
    }
}

fn bits(mut mask: u64, mut f: impl FnMut(usize, u64)) {
    while mask != 0 {
        let i = mask.trailing_zeros();
        f(i as usize, 1 << i);
        mask &= mask - 1;
    }
}

fn descend(room: &Room, lamp: &Panel, cube: Cube, points: Vec<Receiver>, mut open: u64, mut unknown: u64) -> ResultSet {
    let mut output = ResultSet::default();
    output.stats.cubes = 1;
    if points.len() >= 4 {
        bits(unknown, |i, bit| {
            if let Some(blocked) = cube.blocked(room, lamp[i]) {
                unknown &= !bit;
                if blocked {
                    open &= !bit;
                }
            }
        });
    }
    if unknown == 0 || points.len() < 4 || cube.half <= 1. / 128. {
        for point in points {
            let mut mask = open;
            bits(unknown, |i, bit| {
                let d = lamp[i] - point.p;
                let distance = d.length();
                if room.contents(point.p, d / distance, distance).is_some() {
                    mask &= !bit;
                }
                output.stats.rays += 1;
            });
            output.masks.push((point.index, mask));
        }
        output.stats.settled = output.masks.len() * LIGHTS - output.stats.rays;
        return output;
    }

    let mut children: [Vec<Receiver>; 8] = std::array::from_fn(|_| Vec::new());
    for r in points {
        children[r.p.cmpge(cube.centre).bitmask() as usize].push(r);
    }
    let child = |(i, receivers): (usize, Vec<Receiver>)| {
        if receivers.is_empty() {
            return ResultSet::default();
        }
        let half = cube.half * 0.5;
        let sign = |bit| if i & bit == 0 { -half } else { half };
        let centre = cube.centre + Vec3::new(sign(1), sign(2), sign(4));
        descend(room, lamp, Cube { centre, half }, receivers, open, unknown)
    };
    let below = if cube.half >= 0.25 {
        children.into_par_iter().enumerate().map(child).reduce(ResultSet::default, ResultSet::merge)
    } else {
        children.into_iter().enumerate().map(child).fold(ResultSet::default(), ResultSet::merge)
    };
    output.merge(below)
}

pub fn build(room: &Room, lamp: &Panel, positions: &[Vec3]) -> (Vec<u64>, Stats) {
    let points = positions
        .iter()
        .enumerate()
        .filter(|(_, p)| !room.in_solid(**p))
        .map(|(index, &p)| Receiver { index, p })
        .collect();
    let result = descend(room, lamp, Cube { centre: CENTRE, half: 1. }, points, u64::MAX, u64::MAX);
    let mut masks = vec![0; positions.len()];
    for (i, mask) in result.masks {
        masks[i] = mask;
    }
    (masks, result.stats)
}
