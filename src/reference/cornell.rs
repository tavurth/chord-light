//! CPU path tracing reference. All radiance stays linear until PNG export.
use crate::scene::cornell::{camera, Room, Surface};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::f32::consts::PI;

use crate::shared::sampling::{hemisphere, rotation, sequence, BOUNCES};
fn direct(room: &Room, p: Vec3, n: Vec3, uv: Vec2) -> Vec3 {
    let to_light = room.light_point(uv) - p;
    let r2 = to_light.length_squared();
    let distance = r2.sqrt();
    let dir = to_light / distance;
    let cosine = n.dot(dir);
    if cosine <= 0. || dir.y <= 0. || room.contents(p, dir, distance).is_some() {
        return Vec3::ZERO;
    }
    room.emission * (cosine * dir.y * room.light_area() / (PI * r2))
}

#[derive(Default, Clone, Copy)]
pub struct Pixel {
    pub direct: Vec3,
    pub indirect: Vec3,
}

fn trace<const DIRECT: bool>(room: &Room, mut p: Vec3, mut dir: Vec3, uv: impl Fn(usize) -> Vec2) -> Pixel {
    let mut result = Pixel::default();
    let mut throughput = Vec3::ONE;
    let mut diffuse = 0;
    let mut specular = true;
    for _ in 0..BOUNCES {
        let Some(hit) = room.trace(p, dir) else { break };
        let n = hit.normal;
        p += dir * hit.distance + n * 0.00001;
        let channel = if diffuse == 0 { &mut result.direct } else { &mut result.indirect };
        match hit.surface {
            Surface::Emitter => {
                // Diffuse vertices already sampled the lamp explicitly.
                if specular {
                    *channel += throughput * room.emission;
                }
                break;
            }
            Surface::Mirror(tint) => {
                throughput *= tint;
                dir = dir.reflect(n);
                specular = true;
            }
            Surface::Diffuse(albedo) => {
                // Cosine-weighted sampling cancels the Lambertian cosine / pi.
                throughput *= albedo;
                *channel += throughput * direct(room, p, n, uv(1 + 2 * diffuse));
                if DIRECT {
                    break;
                }
                dir = hemisphere(n, uv(2 + 2 * diffuse));
                diffuse += 1;
                specular = false;
            }
        }
    }
    result
}

pub fn render(room: &Room, size: usize, samples: u32) -> Vec<Pixel> {
    render_paths::<false>(room, size, samples)
}

pub fn render_paths<const DIRECT: bool>(room: &Room, size: usize, samples: u32) -> Vec<Pixel> {
    let sequence = sequence(samples);
    (0..size * size)
        .into_par_iter()
        .map(|i| {
            let shift = rotation(i);
            let xy = Vec2::new((i % size) as f32, (i / size) as f32);
            let mut pixel = Pixel::default();
            for sample in &sequence {
                let uv = |j: usize| (sample[j] + shift[j]).fract();
                let (eye, dir) = camera((xy + uv(0)) / size as f32);
                let path = trace::<DIRECT>(room, eye, dir, uv);
                pixel.direct += path.direct;
                pixel.indirect += path.indirect;
            }
            Pixel { direct: pixel.direct / samples as f32, indirect: pixel.indirect / samples as f32 }
        })
        .collect()
}
