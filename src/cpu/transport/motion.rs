//! Keep link addresses stable across rigid edits. A straight path can
//! change only if it intersects the old or new object. When a block
//! moves, retest rays through the mirror as well, including old misses
//! that may have escaped after reflection.
use super::*;
use glam::Mat3;

struct Bound {
    centre: Vec3,
    radius: f32,
}

impl Bound {
    fn covering(a: Vec3, b: Vec3, radius: f32) -> Self {
        Self { centre: (a + b) * 0.5, radius: radius + 0.5 * a.distance(b) }
    }

    // In the local sample frame, possible hits form a cone. Pad outwards
    // for roundoff when factoring the azimuth rotation out of hemisphere().
    fn cone(&self, p: Vec3, local: Mat3) -> Vec4 {
        let v = self.centre - p;
        let r = self.radius + 0.0001;
        let threshold = v.length_squared() - r * r;
        let limit = if threshold <= 0. { f32::NEG_INFINITY } else { threshold.sqrt() };
        (local * v).extend(limit)
    }
}

impl Field {
    // Changes to face dimensions or floor contact can renumber every
    // destination. Fall back to a fresh bake in those cases.
    pub(super) fn move_geometry(&mut self, next: Room) -> usize {
        let grid = Directory::build(&next, self.side);
        if !self.grid.same_layout(&grid) {
            self.links = links(&next, &grid, self.count);
            self.room = next;
            self.grid = grid;
            self.solve();
            return self.grid.solid.iter().filter(|&&s| !s).count() * self.count;
        }
        let mut changes = Vec::new();
        for (id, (a, b)) in self.room.blocks.iter().zip(&next.blocks).enumerate() {
            if a != b {
                let radius = a.half.length().max(b.half.length());
                changes.push((id + 1, Bound::covering(a.centre, b.centre, radius)));
            }
        }
        let mirror = Bound::covering(self.room.sphere, next.sphere, self.room.radius.max(next.radius));
        let samples = directions(self.count);
        // The cone test only needs an approximate direction. Recompute the
        // original sample exactly when tracing, so grazing hits are identical.
        let unit: Vec<_> = samples
            .iter()
            .map(|uv| {
                let (s, c) = (std::f32::consts::TAU * uv.y).sin_cos();
                Vec3::new(c * uv.x.sqrt(), s * uv.x.sqrt(), (1. - uv.x).sqrt())
            })
            .collect();
        let retraced = self
            .links
            .par_chunks_mut(self.count)
            .enumerate()
            .map(|(i, row)| {
                if grid.solid[i] {
                    row.fill(MISS);
                    return 0;
                }
                let moved = changes.iter().any(|(id, _)| grid.tags[i] as usize / 6 == *id);
                let all = moved || self.grid.solid[i];
                let p = grid.positions[i];
                let n = grid.face(i).n;
                let angle = halton(i as u32, 3);
                let (s, c) = (std::f32::consts::TAU * angle).sin_cos();
                let u = n.any_orthonormal_vector();
                let v = n.cross(u);
                let local = Mat3::from_cols(c * u + s * v, c * v - s * u, n).transpose();
                let a = mirror.cone(p, local);
                // Keep the per-receiver scratch space on the stack.
                let mut cones = next.blocks.map(|_| Vec4::ZERO);
                for (dst, (_, bound)) in cones.iter_mut().zip(&changes) {
                    *dst = bound.cone(p, local);
                }
                let cones = &cones[..changes.len()];
                let mut count = 0;
                for ((word, uv), &d) in row.iter_mut().zip(&samples).zip(&unit) {
                    if all || d.dot(a.truncate()) >= a.w || cones.iter().any(|b| d.dot(b.truncate()) >= b.w) {
                        *word = link(&next, &grid, p, hemisphere(n, Vec2::new(uv.x, uv.y + angle)));
                        count += 1;
                    }
                }
                count
            })
            .sum();
        self.room = next;
        self.grid = grid;
        // All receivers can be affected through later bounces. Rebuild
        // direct masks and propagate lighting through the updated graph.
        self.solve();
        retraced
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(field: &Field, fresh: &Field) {
        assert_eq!(field.grid.solid, fresh.grid.solid);
        assert_eq!(field.links.iter().zip(&fresh.links).position(|(a, b)| a != b), None);
        assert_eq!(field.links.len(), fresh.links.len());
        assert_eq!(field.values, fresh.values);
        assert_eq!(field.reflected, fresh.reflected);
    }

    #[test]
    fn incremental_geometry_matches_all_fresh_links() {
        let mut room = Room::default();
        let mut field = Field::bake(room, 20, 53);
        for step in 0..8 {
            match step {
                0 => room.blocks[1].centre += Vec3::new(0.17, 0., -0.03),
                1 => room.sphere.z -= 0.6,
                2 => room.blocks[0].rotation = Mat3::from_rotation_y(0.1),
                3 => {
                    room.radius *= 0.7;
                    room.blocks[1].centre.x -= 0.1;
                    room.light_centre.x += 0.2;
                }
                4 => room.blocks[0].centre.y += 0.1,
                5 => room.blocks[1].half.x *= 0.6,
                6 => room = Room::default(),
                _ => room.sphere.y += 0.1,
            }
            let traced = field.update(room);
            if step < 4 || step == 7 {
                assert!(traced > 0 && traced < field.links.len());
            }
            check(&field, &Field::bake(room, 20, 53));
        }
    }

    #[test]
    fn simultaneous_edits_reuse_only_stable_addresses() {
        let mut room = Room::default();
        let mut field = Field::bake(room, 16, 97);
        for i in 0..12 {
            let k = i as f32;
            room.blocks[0].rotation = Mat3::from_rotation_y(k * 0.11);
            room.blocks[0].centre.x = -0.31 + 0.12 * k.sin();
            room.blocks[1].centre.z = 0.43 + 0.09 * k.cos();
            room.blocks[1].half.x = 0.275 + 0.01 * k.sin();
            room.sphere.z = -0.12 + 0.18 * k.cos();
            room.light_centre.x = 0.1 * k.sin();
            let retraced = field.update(room);
            assert!(retraced > 0 && retraced < field.grid.solid.iter().filter(|&&s| !s).count() * field.count);
            check(&field, &Field::bake(room, 16, 97));
        }
        room.blocks[1].half.x *= 0.5;
        let retraced = field.update(room);
        assert_eq!(retraced, field.grid.solid.iter().filter(|&&s| !s).count() * field.count);
        check(&field, &Field::bake(room, 16, 97));
    }

    #[test]
    #[ignore = "alternates geometry updates with fresh Cornell bakes"]
    fn motion_cost() {
        use crate::benchmarks::compare::{DIRECTIONS, SIDE};
        use std::time::Instant;
        let mut base = Room::default();
        base.light_centre += Vec2::new(0.38, -0.22);
        for edit in ["block", "sphere"] {
            let mut moved = base;
            if edit == "block" {
                moved.blocks[1].centre += Vec3::new(0.17, 0., -0.03);
            } else {
                moved.sphere.z -= 0.17;
            }
            let mut field = Field::bake(base, SIDE, DIRECTIONS);
            let mut times = [[0.; 10]; 2];
            for trial in 0..=10 {
                let mut fresh = None;
                let mut traced = 0;
                for k in [trial % 2, 1 - trial % 2] {
                    let start = Instant::now();
                    if k == 0 {
                        traced = field.update(moved);
                    } else {
                        fresh = Some(Field::bake(moved, SIDE, DIRECTIONS));
                    }
                    let ms = start.elapsed().as_secs_f64() * 1e3;
                    if trial > 0 {
                        times[k][trial - 1] = ms;
                    }
                }
                check(&field, &fresh.unwrap());
                println!("{edit} trial {trial}: {traced}/{} links", field.links.len());
                field.update(base);
            }
            for (name, mut t) in ["update", "fresh"].into_iter().zip(times) {
                println!("{edit} {name}: {t:.3?}");
                t.sort_by(f64::total_cmp);
                println!("{edit} {name} median {:.3} ms", (t[4] + t[5]) * 0.5);
            }
        }
    }
}
