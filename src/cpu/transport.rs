//! Trace once per diffuse receiver and direction. A link carries the next
//! diffuse address and a flag for a path through the convex mirror. Keep
//! ceiling coordinates so a moving emitter can reuse those rays.
use crate::cpu::field::Directory;
use crate::cpu::shadow::{self, LIGHTS};
use crate::scene::cornell::{Room, Surface, MIRROR};
use crate::shared::sampling::{halton, hemisphere, BOUNCES};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::f32::consts::PI;

const MIRRORED: u32 = 1 << 31;
const CEILING: u32 = 1 << 30;
const MISS: u32 = u32::MAX;
const SCALE: f32 = 32767.;

fn link(room: &Room, grid: &Directory, mut p: Vec3, mut dir: Vec3) -> u32 {
    let mut flag = 0;
    for _ in 0..2 {
        let Some(hit) = room.trace(p, dir) else {
            return MISS;
        };
        p += hit.distance * dir;
        if matches!(hit.surface, Surface::Mirror(_)) {
            dir = dir.reflect(hit.normal);
            p += hit.normal * 0.00001;
            flag = MIRRORED;
        } else if hit.object == 0 && hit.normal == Vec3::NEG_Y {
            // Fifteen bits per coordinate. Keep the all-ones miss sentinel
            // distinct even for a reflected ray through the far corner.
            let pack = |x: f32| ((x + 1.) * (0.5 * SCALE)).clamp(0., SCALE - 1.) as u32;
            return flag | CEILING | (pack(p.z) << 15) | pack(p.x);
        } else {
            return flag | grid.hit(room, hit).nearest(p) as u32;
        }
    }
    MISS
}

fn links(room: &Room, grid: &Directory, count: usize) -> Vec<u32> {
    let mut out = vec![MISS; grid.positions.len() * count];
    let directions: Vec<_> =
        (0..count).map(|j| Vec2::new((j as f32 + 0.5) / count as f32, halton(j as u32, 2))).collect();
    out.par_chunks_mut(count).enumerate().for_each(|(i, row)| {
        if grid.solid[i] {
            return;
        }
        let face = grid.face(i);
        let angle = halton(i as u32, 3);
        for (dst, uv) in row.iter_mut().zip(&directions) {
            let dir = hemisphere(face.n, Vec2::new(uv.x, uv.y + angle));
            *dst = link(room, grid, grid.positions[i], dir);
        }
    });
    out
}

pub struct Field {
    pub room: Room,
    pub grid: Directory,
    pub values: Vec<Vec4>,
    pub reflected: Vec<Vec4>,
    pub stats: shadow::Stats,
    links: Vec<u32>,
    count: usize,
    side: usize,
}

impl Field {
    pub fn bake(room: Room, side: usize, count: usize) -> Self {
        let grid = Directory::build(&room, side);
        let links = links(&room, &grid, count);
        let mut field = Self {
            room,
            grid,
            links,
            count,
            side,
            values: Vec::new(),
            reflected: Vec::new(),
            stats: shadow::Stats::default(),
        };
        field.solve();
        field
    }

    pub fn update(&mut self, next: Room) {
        if next == self.room {
            return;
        }
        if next.blocks != self.room.blocks || next.sphere != self.room.sphere || next.radius != self.room.radius {
            // Either end of a link can move. Even rays which previously
            // escaped may now hit the new silhouette.
            *self = Self::bake(next, self.side, self.count);
        } else {
            let moved = next.light_centre != self.room.light_centre || next.light_half != self.room.light_half;
            self.room = next;
            if moved {
                self.solve();
            }
            // The field stores response to unit emission. Brightness and
            // tint changes are applied at read time without touching it.
        }
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self)
            + self.links.capacity() * size_of::<u32>()
            + (self.values.capacity() + self.reflected.capacity()) * size_of::<Vec4>()
            + self.grid.positions.capacity() * size_of::<Vec3>()
            + self.grid.solid.capacity()
            + self.grid.tags.capacity()
    }

    fn solve(&mut self) {
        let grid = &self.grid;
        let room = &self.room;
        let lamp = shadow::panel(room);
        let (masks, stats) = shadow::build(room, &lamp, &grid.positions);
        self.stats = stats;
        let direct: Vec<_> = grid
            .positions
            .par_iter()
            .enumerate()
            .map(|(i, &p)| {
                let face = grid.face(i);
                let mut sum = 0.;
                let mut mask = masks[i];
                while mask != 0 {
                    let v = lamp[mask.trailing_zeros() as usize] - p;
                    mask &= mask - 1;
                    let r2 = v.length_squared();
                    sum += v.dot(face.n).max(0.) * v.y.max(0.) / (r2 * r2);
                }
                face.albedo * (sum * room.light_area() / (PI * LIGHTS as f32))
            })
            .collect();

        // Resolve ceiling hits once per panel pose. Diffuse paths reaching
        // the panel directly are already counted by the shadow masks.
        let resolved: Vec<_> = self
            .links
            .par_iter()
            .map(|&word| {
                if word == MISS || word & CEILING == 0 {
                    return word;
                }
                let uv = (Vec2::new((word & 32767) as f32, ((word >> 15) & 32767) as f32) + 0.5) * (2. / SCALE) - 1.;
                if room.on_light(uv) {
                    if word & MIRRORED == 0 {
                        MISS
                    } else {
                        CEILING
                    }
                } else {
                    (word & MIRRORED) | grid.ceiling().nearest(Vec3::new(uv.x, 2., uv.y)) as u32
                }
            })
            .collect();

        // A rare lamp hit through the sphere carries much more energy than
        // an ordinary diffuse link. Pool just these samples on each face.
        let caustic: Vec<_> = resolved
            .par_chunks(self.count)
            .enumerate()
            .map(|(i, row)| {
                let hits = row.iter().filter(|&&w| w == CEILING).count();
                grid.face(i).albedo * MIRROR * (hits as f32 / self.count as f32)
            })
            .collect();
        let caustic = grid.filter(&caustic, 4);

        // Use synchronous passes. A path through the mirror consumes
        // two hits, so it reads the solution two passes back.
        let mut older = vec![Vec3::ZERO; direct.len()];
        let mut previous = direct.clone();
        let mut next = older.clone();
        for depth in 2..=BOUNCES {
            next.par_iter_mut().enumerate().for_each(|(i, dst)| {
                let mut sum = Vec3::ZERO;
                let row = &resolved[i * self.count..(i + 1) * self.count];
                for &word in row {
                    if word == MISS || word == CEILING {
                        continue;
                    }
                    if word & MIRRORED != 0 {
                        sum += MIRROR * older[(word & !MIRRORED) as usize];
                    } else {
                        sum += previous[word as usize];
                    }
                }
                *dst = direct[i] + grid.face(i).albedo * sum / self.count as f32;
                if depth >= 3 {
                    *dst += caustic[i];
                }
            });
            std::mem::swap(&mut older, &mut previous);
            std::mem::swap(&mut previous, &mut next);
        }
        // Share nearby diffuse samples without filtering direct shadows.
        let finish = |mut sum: Vec<Vec3>| {
            for (s, d) in sum.iter_mut().zip(&direct) {
                *s -= *d;
            }
            grid.filter(&sum, 2)
                .into_iter()
                .enumerate()
                .map(|(i, v)| if grid.solid[i] { Vec4::ZERO } else { (v + direct[i]).extend(1.) })
                .collect()
        };
        self.values = finish(previous);
        self.reflected = finish(older);
    }
}
