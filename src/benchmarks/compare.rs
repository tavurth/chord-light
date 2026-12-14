//! End-to-end renders and a separate read benchmark with the first hits
//! provided. No PNG encoding or display transforms inside the timings.
use crate::benchmarks::strip::{self, Caption, Shot};
use crate::cpu::shadow;
use crate::cpu::transport::Field;
use crate::reference::cornell as reference;
use crate::scene::cornell::{camera, Hit, Room, Surface};
use crate::shared::sampling::{film_shift, halton};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::{error::Error, hint::black_box, path::Path, time::Instant};

pub(crate) const SIDE: usize = 64;
pub(crate) const DIRECTIONS: usize = 256;

impl Field {
    #[cfg(test)]
    pub fn radiance(&self, p: Vec3, dir: Vec3) -> Vec3 {
        self.primary(p, dir, u32::MAX)
    }

    pub(crate) fn primary(&self, p: Vec3, dir: Vec3, mask: u32) -> Vec3 {
        self.counted(p, dir, mask, &mut 0)
    }

    pub(crate) fn counted(&self, p: Vec3, dir: Vec3, mask: u32, secondary: &mut u64) -> Vec3 {
        let Some(hit) = self.room.trace_masked(p, dir, mask) else {
            return Vec3::ZERO;
        };
        self.shade_hit(p, dir, hit, secondary)
    }

    pub(crate) fn shade_hit(&self, mut p: Vec3, mut dir: Vec3, mut hit: Hit, secondary: &mut u64) -> Vec3 {
        let mut gain = self.room.emission;
        let mut values = &self.values;
        p += dir * hit.distance;
        if let Surface::Mirror(tint) = hit.surface {
            *secondary += 1;
            p += 0.00001 * hit.normal;
            dir = dir.reflect(hit.normal);
            gain *= tint;
            values = &self.reflected;
            let Some(next) = self.room.trace(p, dir) else {
                return Vec3::ZERO;
            };
            hit = next;
            p += dir * hit.distance;
        }
        match hit.surface {
            Surface::Emitter => gain,
            Surface::Diffuse(_) => gain * self.grid.hit(&self.room, hit).address(p).read(values),
            Surface::Mirror(_) => Vec3::ZERO,
        }
    }

    // With all objects ruled out, the projection of each wall clipped
    // by the opening is convex. Four matching corners settle the plane
    // for every sample in the pixel. The lamp still needs a point test.
    fn clear_wall(&self, xy: Vec2, size: usize) -> Option<crate::cpu::field::Face> {
        let corner = |offset| {
            let (p, d) = camera((xy + offset) / size as f32);
            self.room.trace_masked(p, d, 0)
        };
        let first = corner(Vec2::ZERO)?;
        for offset in [Vec2::X, Vec2::Y, Vec2::ONE] {
            if corner(offset)?.normal != first.normal {
                return None;
            }
        }
        Some(self.grid.hit(&self.room, first))
    }

    pub(crate) fn render(&self, size: usize, samples: u32) -> Vec<Vec3> {
        let tiles = self.room.tiles(size);
        let film: Vec<_> = (1..=samples).map(|i| Vec2::new(halton(i, 2), halton(i, 3))).collect();
        (0..size * size)
            .into_par_iter()
            .map(|i| {
                let xy = Vec2::new((i % size) as f32, (i / size) as f32);
                let shift = film_shift(i);
                let mask = tiles.mask(i % size, i / size);
                let mut sum = Vec3::ZERO;
                let ray = |uv: &Vec2| camera((xy + (*uv + shift).fract()) / size as f32);
                if mask == 0 && samples > 4 {
                    if let Some(face) = self.clear_wall(xy, size) {
                        let axis = if face.n.x != 0. {
                            0
                        } else if face.n.y != 0. {
                            1
                        } else {
                            2
                        };
                        let delta =
                            -face.n[axis] - (crate::scene::cornell::VIEW.eye - crate::scene::cornell::CENTRE)[axis];
                        for uv in &film {
                            let (eye, dir) = ray(uv);
                            let p = eye + dir * (delta / dir[axis]);
                            let on_lamp = face.n == Vec3::NEG_Y && self.room.on_light(Vec2::new(p.x, p.z));
                            sum += if on_lamp {
                                self.room.emission
                            } else {
                                self.room.emission * face.address(p).read(&self.values)
                            };
                        }
                        return sum / samples as f32;
                    }
                }
                for uv in &film {
                    let (eye, dir) = ray(uv);
                    sum += self.primary(eye, dir, mask);
                }
                sum / samples as f32
            })
            .collect()
    }
}

fn median(mut run: impl FnMut()) -> f64 {
    run();
    let mut ms = [0.; 11];
    for time in &mut ms {
        let start = Instant::now();
        run();
        *time = start.elapsed().as_secs_f64() * 1e3;
    }
    ms.sort_by(f64::total_cmp);
    ms[5]
}

fn reads(field: &Field) {
    // Diffuse endpoints in film order, including position and normal.
    let mut hits: Vec<(Vec3, Hit)> = Vec::new();
    for i in 0..384 * 384 {
        let film = (Vec2::new((i % 384) as f32, (i / 384) as f32) + 0.5) / 384.;
        let (p, d) = camera(film);
        if let Some(hit) = field.room.trace(p, d) {
            if matches!(hit.surface, Surface::Diffuse(_)) {
                hits.push((p + d * hit.distance, hit));
            }
        }
    }
    let count = 65536;
    assert!(hits.len() >= count);
    let input: Vec<_> = (0..count).map(|i| hits[i * hits.len() / count]).collect();
    let mut rgb = vec![Vec3::ZERO; count];
    let ms = median(|| {
        for (&(p, hit), dst) in black_box(&input).iter().zip(&mut rgb) {
            *dst = field.grid.hit(&field.room, hit).address(p).read(&field.values) * field.room.emission;
        }
        black_box(&rgb);
    });
    println!("{count} diffuse hits, single thread, address + interpolation + RGB write: {ms:.4} ms");
}

// Isolate the octree's contribution from the savings of caching diffuse light.
fn visibility_cost(field: &Field) {
    let room = &field.room;
    let lamp = shadow::panel(room);
    let points = &field.grid.positions;
    let all_rays = || {
        points
            .par_iter()
            .map(|&p| {
                let mut mask = 0u64;
                if !room.in_solid(p) {
                    for (i, &q) in lamp.iter().enumerate() {
                        let d = q - p;
                        if room.contents(p, d / d.length(), d.length()).is_none() {
                            mask |= 1 << i;
                        }
                    }
                }
                mask
            })
            .collect::<Vec<_>>()
    };
    let tree = || shadow::build(room, &lamp, points).0;
    assert_eq!(tree(), all_rays());
    let rays_ms = median(|| {
        black_box(all_rays());
    });
    let tree_ms = median(|| {
        black_box(tree());
    });
    println!("same direct visibility masks, individual segments {rays_ms:.3} ms, octree {tree_ms:.3} ms");
}

pub struct Comparison<'a> {
    pub name: &'a str,
    pub setup: &'a str,
    pub setup_ms: f64,
    pub method: &'a str,
    pub direct: &'a str,
}

impl Comparison<'_> {
    pub fn draw(
        &self,
        out: &Path,
        size: u32,
        samples: u32,
        reference: impl Fn(bool) -> Vec<Vec3>,
        inverse: impl Fn(u32) -> Vec<Vec3>,
    ) -> Result<(), Box<dyn Error>> {
        let name = self.name;
        let direct = Shot::time(|| reference(true));
        let full = Shot::time(|| reference(false));
        let cached = Shot::time(|| inverse(samples));
        let one = Shot::median(|| inverse(1));
        let mut squared = 0.;
        let mut absolute = 0.;
        let mut errors = Vec::with_capacity(cached.pixels.len());
        for (a, b) in full.pixels.iter().zip(&cached.pixels) {
            let e = (*a - *b).abs();
            errors.push(e);
            squared += e.length_squared() as f64;
            absolute += e.element_sum() as f64;
        }
        let n = (3 * errors.len()) as f64;
        println!("{name} {size}x{size} {samples} spp, direct {:.3} ms, path {:.3} ms, field {:.3} ms, single median {:.3} ms, linear RGB MAE {:.6}, RMSE {:.6}",
            direct.ms,full.ms,cached.ms,one.ms,absolute/n,(squared/n).sqrt());
        for (kind, shot) in [("direct", &direct), ("reference", &full), ("inverse", &cached), ("single", &one)] {
            crate::benchmarks::save(&out.join(format!("{name}-{kind}.png")), size, shot.pixels.iter().copied())?;
        }
        crate::benchmarks::save(&out.join(format!("{name}-error.png")), size, errors.into_iter().map(|e| e * 4.))?;
        let detail = format!("{samples} spp    /    {}  {:.2} ms extra", self.setup, self.setup_ms);
        strip::write(
            &out.join(format!("{name}-strip.png")),
            size,
            &[
                Caption {
                    shot: &direct,
                    title: self.direct,
                    detail: format!("{samples} spp    /    {size} x {size}    /    CPU"),
                },
                Caption {
                    shot: &full,
                    title: "Path tracing",
                    detail: format!("{samples} spp    /    {} surface hits max", crate::shared::sampling::BOUNCES),
                },
                Caption { shot: &cached, title: self.method, detail },
                Caption { shot: &one, title: self.method, detail: "1 spp    /    median of 11 renders".into() },
            ],
        )
    }
}

fn pair(
    out: &Path,
    name: &str,
    field: &Field,
    size: u32,
    samples: u32,
    setup: &str,
    setup_ms: f64,
) -> Result<(), Box<dyn Error>> {
    let view = Comparison { name, setup, setup_ms, method: "Inverse diffuse", direct: "Direct light" };
    view.draw(
        out,
        size,
        samples,
        |direct| {
            let pixels = if direct {
                reference::render_paths::<true>(&field.room, size as usize, samples)
            } else {
                reference::render(&field.room, size as usize, samples)
            };
            pixels.into_iter().map(|p| p.direct + p.indirect).collect()
        },
        |s| field.render(size as usize, s),
    )
}

pub fn run(out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    if size == 0 || samples == 0 {
        return Err("size and samples must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    println!("{} CPU workers, {SIDE} cells per room edge, {DIRECTIONS} directions", rayon::current_num_threads());
    let start = Instant::now();
    let mut field = Field::bake(Room::default(), SIDE, DIRECTIONS);
    let bake_ms = start.elapsed().as_secs_f64() * 1e3;
    println!(
        "initial bake {:.3} ms, {} resident bytes, {} receivers, {:?}",
        bake_ms,
        field.bytes(),
        field.values.len(),
        field.stats
    );
    reads(&field);
    visibility_cost(&field);
    let frame = median(|| {
        black_box(field.render(size as usize, 1));
    });
    println!("one camera sample per pixel, including mirror rays: {frame:.3} ms");
    crate::benchmarks::save(&out.join("single-inverse.png"), size, field.render(size as usize, 1).into_iter())?;
    pair(out, "base", &field, size, samples, "bake", bake_ms)?;
    let mut room = field.room;
    room.light_centre += Vec2::new(0.38, -0.22);
    let start = Instant::now();
    field.update(room);
    let ms = start.elapsed().as_secs_f64() * 1e3;
    println!("move emitter {ms:.3} ms, {:?}", field.stats);
    pair(out, "light", &field, size, samples, "relight", ms)?;
    room.blocks[1].centre += Vec3::new(0.17, 0., -0.03);
    let start = Instant::now();
    let traced = field.update(room);
    let ms = start.elapsed().as_secs_f64() * 1e3;
    println!("move block {ms:.3} ms, {traced} links retraced, {:?}", field.stats);
    pair(out, "block", &field, size, samples, "update", ms)?;
    Ok(())
}

#[test]
#[ignore = "writes and times three pairs of linear-light comparisons"]
fn render_comparisons() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(&out, 768, 256).unwrap();
}

#[test]
fn wall_shortcut_keeps_every_subpixel_sample() {
    let room = Room { light_centre: Vec2::new(0.2, -0.13), ..Room::default() };
    let field = Field::bake(room, 16, 32);
    let side = 97;
    let samples = 13;
    let film = crate::shared::sampling::sequence(samples);
    for (i, actual) in field.render(side, samples).into_iter().enumerate() {
        let xy = Vec2::new((i % side) as f32, (i / side) as f32);
        let shift = film_shift(i);
        let mut expected = Vec3::ZERO;
        for sample in &film {
            let (eye, dir) = camera((xy + (sample[0] + shift).fract()) / side as f32);
            expected += field.radiance(eye, dir);
        }
        assert_eq!(actual, expected / samples as f32, "pixel {xy:?}");
    }
}
