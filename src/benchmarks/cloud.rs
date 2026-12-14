//! Light a cloud shaped by a signed distance field. The density perturbation
//! lives in volume coordinates, so its wisps stay in place as the eye moves.
use super::{
    streams::{error, timed},
    strip::{self, Caption, Shot},
    volume_camera::{self, SIDE},
};
use crate::cpu::streams::{Grid, Solver};
use glam::{Mat3, Vec3, Vec3Swizzles, Vec4};
use rayon::prelude::*;
use std::{error::Error, path::Path};

fn value(x: u32, y: u32, z: u32) -> f32 {
    let mut n = x.wrapping_mul(0x8da6b343) ^ y.wrapping_mul(0xd8163841) ^ z.wrapping_mul(0xcb1ab31f);
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

fn noise(p: Vec3) -> f32 {
    let [x, y, z] = p.as_uvec3().to_array();
    let f = p.fract();
    let w = f * f * (3. - 2. * f);
    let mix = |a: f32, b: f32, t: f32| a + t * (b - a);
    let row = |j, k| mix(value(x, j, k), value(x + 1, j, k), w.x);
    let plane = |k| mix(row(y, k), row(y + 1, k), w.y);
    mix(plane(z), plane(z + 1), w.z)
}

fn density(i: usize, code: u8) -> f32 {
    let d = (code as f32 - 127.5) / 8.;
    if d > 7. {
        return 0.;
    }
    let p = Vec3::new((i % SIDE) as f32, (i / SIDE % SIDE) as f32, (i / SIDE / SIDE) as f32);
    let mut q = p * 0.095 + Vec3::new(7.8, 14.4, 3.1);
    let mut billows = 0.;
    for amp in [0.53, 0.27, 0.14, 0.06] {
        billows += amp * noise(q);
        q = q.yzx() * 2.09 + Vec3::splat(4.7);
    }
    let cover = ((billows - 0.5) * 2.2 + 0.52 - d * 0.16).clamp(0., 1.);
    let fade = p.min_element().min((SIDE - 1) as f32 - p.max_element()).min(3.) / 3.;
    0.18 * cover * cover * (0.22 + 1.65 * billows) * fade
}

fn light_weights(dusk: f32) -> [Vec3; 3] {
    [
        Vec3::new(0.34, 0.59, 0.98).lerp(Vec3::new(0.32, 0.27, 0.46), dusk),
        Vec3::new(19., 17.8, 15.2) * (1. - dusk),
        Vec3::new(30., 13., 4.5) * dusk,
    ]
}

fn sky_colours(dusk: f32) -> [Vec3; 2] {
    let low = Vec3::new(0.39, 0.69, 1.1).lerp(Vec3::new(1.3, 0.49, 0.18), dusk);
    let high = Vec3::new(0.022, 0.139, 0.45).lerp(Vec3::new(0.042, 0.039, 0.15), dusk);
    [low, high]
}

fn draw(lit: &[Vec4], size: usize, angle: f32, dusk: f32) -> Vec<Vec3> {
    let rotation = Mat3::from_rotation_y(angle);
    let mid = (SIDE - 1) as f32 * 0.5;
    let scale = SIDE as f32 * 1.18 / size as f32;
    let uv = |i: usize| (i as f32 + 0.5) / size as f32;
    let [low, high] = sky_colours(dusk);
    volume_camera::render(
        lit,
        size,
        rotation.z_axis,
        91,
        |x, y| rotation * Vec3::new(uv(x) - 0.5, 0.5 - uv(y), 0.) * (size as f32 * scale) + mid,
        |y| high.lerp(low, uv(y).powf(1.8)),
    )
}

// Independent full march for timing and linear RGB parity, including vacuum.
fn sample(data: &[Vec4], p: Vec3) -> Vec4 {
    let [x, y, z] = p.as_uvec3().to_array().map(|v| (v as usize).min(SIDE - 2));
    let f = p - Vec3::new(x as f32, y as f32, z as f32);
    let row = |i: usize| data[i].lerp(data[i + 1], f.x);
    let slice = |k| {
        let i = x + SIDE * (y + SIDE * k);
        row(i).lerp(row(i + SIDE), f.y)
    };
    slice(z).lerp(slice(z + 1), f.z)
}

fn dense(lit: &[Vec4], size: usize, angle: f32, dusk: f32) -> Vec<Vec3> {
    let rotation = Mat3::from_rotation_y(angle);
    let mid = (SIDE - 1) as f32 * 0.5;
    let scale = SIDE as f32 * 1.18 / size as f32;
    (0..size * size)
        .into_par_iter()
        .map(|i| {
            let uv = (Vec3::new((i % size) as f32, (i / size) as f32, 0.) + 0.5) / size as f32;
            let p = rotation * Vec3::new(uv.x - 0.5, 0.5 - uv.y, 0.) * (size as f32 * scale) + mid;
            let low = Vec3::new(0.39, 0.69, 1.1).lerp(Vec3::new(1.3, 0.49, 0.18), dusk);
            let high = Vec3::new(0.022, 0.139, 0.45).lerp(Vec3::new(0.042, 0.039, 0.15), dusk);
            let sky = high.lerp(low, uv.y.powf(1.8));
            if p.y < 0. || p.y > 2. * mid {
                return sky;
            }
            let mut through = 1.;
            let mut colour = Vec3::ZERO;
            for z in -91..91 {
                let q = p + rotation.z_axis * (z as f32 + 0.5);
                if q.min_element() < 0. || q.max_element() > 2. * mid {
                    continue;
                }
                let v = sample(lit, q);
                colour += through * v.truncate();
                through *= 1. - v.w;
            }
            colour + through * sky
        })
        .collect()
}

fn cloud_grid(scale: f32) -> Result<Grid, Box<dyn Error>> {
    let sdf = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/models/stanford-bunny.sdf"))?;
    if sdf.len() != SIDE.pow(3) {
        return Err("expected 128 cubed field".into());
    }
    let rho: Vec<_> = sdf.par_iter().enumerate().map(|(i, &v)| scale * density(i, v)).collect();
    Ok(Grid::new(SIDE, rho.into_iter()))
}

fn sky_basis(solver: &Solver) -> [Vec<Vec3>; 3] {
    // Sky and two sun positions span this lighting change. Bake directly
    // in that basis instead of storing all 26 directional responses.
    [
        solver.incident(|d| Vec3::splat(0.41 + 0.38 * d.y)),
        solver.incident(|d| Vec3::splat(d.dot(Vec3::new(-0.75, 0.9, -0.34).normalize()).max(0.).powi(8))),
        solver.incident(|d| Vec3::splat(d.dot(Vec3::new(0.9, 0.33, 0.62).normalize()).max(0.).powi(8))),
    ]
}

#[cfg(feature = "gpu")]
pub fn bake_game(out: &Path) -> Result<(), Box<dyn Error>> {
    // Players need to see the court through the centre of the cloud.
    // Recompute the scattering at the game's lower optical thickness.
    let grid = cloud_grid(0.28)?;
    let solver = Solver::new(&grid, 26, Vec3::splat(0.992), 8);
    let response = solver.bake_basis(sky_basis(&solver));
    let data = grid.rgba(&response.relight(&[Vec3::X, Vec3::Y, Vec3::Z]));
    std::fs::create_dir_all(out)?;
    crate::gpu::cloud::save_volume(out, &crate::gpu::cloud::pack(&data))?;
    Ok(())
}

pub fn run(out: &Path, size: u32, gpu: bool) -> Result<(), Box<dyn Error>> {
    #[cfg(not(feature = "gpu"))]
    if gpu {
        return Err("build with --features gpu for --cloud-gpu".into());
    }
    if size == 0 {
        return Err("size must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    let grid = cloud_grid(1.)?;
    let solver = Solver::new(&grid, 26, Vec3::splat(0.992), 8);
    let basis = sky_basis(&solver);
    let (response, bake) = timed(|| solver.bake_basis(basis.iter().cloned()));
    println!(
        "{} active voxels, 26 directions, 3 response fields, {} bytes, bake {bake:.3} ms",
        grid.active(),
        response.bytes()
    );
    #[cfg(feature = "gpu")]
    let renderer = gpu.then(|| crate::gpu::cloud::Cloud::new(&grid, &response, size)).transpose()?;
    let prefix = if gpu { "cloud-gpu" } else { "cloud" };
    let mut shots = Vec::new();
    for dusk in [0., 1.] {
        let weights = light_weights(dusk);
        let input: Vec<_> = (0..26).map(|i| basis.iter().zip(weights).map(|(f, w)| f[i] * w).sum()).collect();
        let (reference, full) = timed(|| solver.solve(&input));
        let (field, read) = timed(|| response.relight(&weights));
        let (rms, peak) = error(&reference, &field);
        println!("dusk {dusk} solve {full:.3} ms, lookup {read:.3} ms, field RMSE {rms:.9}, peak {peak:.9}");
        let (lit, expand) = timed(|| grid.rgba(&field));
        println!("RGBA expansion {expand:.3} ms");
        for (name, yaw) in [("day", 0.), ("turned", -0.66), ("sunset", -0.66)] {
            if (name == "sunset") != (dusk == 1.) {
                continue;
            }
            let shot = Shot::median(|| draw(&lit, size as usize, yaw, dusk));
            let control = Shot::median(|| dense(&lit, size as usize, yaw, dusk));
            assert!(control.pixels == shot.pixels, "{name} camera mismatch");
            println!(
                "{name} median dense {:.3} ms, camera {:.3} ms, {:.2}x, identical linear RGB",
                control.ms,
                shot.ms,
                control.ms / shot.ms
            );
            #[cfg(feature = "gpu")]
            let shot = if let Some(camera) = &renderer {
                let result = camera.draw(yaw, SIDE as f32 * 1.18, sky_colours(dusk), weights);
                let (rms, peak) = error(&shot.pixels, &result.pixels);
                println!("{name} GPU linear RGB RMSE {rms:.9}, peak {peak:.9}");
                if rms > 0.001 || peak > 0.01 {
                    return Err("GPU cloud differs from CPU reference".into());
                }
                result
            } else {
                shot
            };
            super::save(&out.join(format!("{prefix}-{name}.png")), size, shot.pixels.iter().copied())?;
            shots.push(shot);
        }
    }
    #[cfg(feature = "gpu")]
    if let Some(camera) = &renderer {
        let mut worst = 0f64;
        let mut peak = 0f32;
        camera.orbit(
            SIDE as f32 * 1.18,
            |dusk| (sky_colours(dusk), light_weights(dusk)),
            |yaw, dusk, pixels| {
                let lit = grid.rgba(&response.relight(&light_weights(dusk)));
                let control = draw(&lit, size as usize, yaw, dusk);
                let (rms, max) = error(&control, pixels);
                worst = worst.max(rms);
                peak = peak.max(max);
            },
        )?;
        println!("8 orbit checks, worst linear RGB RMSE {worst:.9}, peak {peak:.9}");
        if worst > 0.001 || peak > 0.01 {
            return Err("GPU orbit differs from CPU reference".into());
        }
    }
    let captions = std::array::from_fn::<_, 3, _>(|i| Caption {
        shot: &shots[i],
        title: ["Sunlight", "Camera turned", "Evening"][i],
        detail: if gpu { "GPU   /   single submit + wait" } else { "26 directions   /   median camera time" }.into(),
    });
    strip::write(&out.join(format!("{prefix}-strip.png")), size, &captions)
}

#[test]
fn column_camera_matches_full_march_at_sparse_boundaries() {
    let mut data = vec![Vec4::ZERO; SIDE.pow(3)];
    for i in (0..data.len()).step_by(137) {
        data[i] = Vec4::new(0.3, 0.25, 0.08, 0.5);
    }
    for yaw in [0., -0.66, std::f32::consts::FRAC_PI_2, 2.2] {
        let masked = draw(&data, 79, yaw, 0.35);
        let control = dense(&data, 79, yaw, 0.35);
        assert!(masked == control, "yaw {yaw}");
    }
}
