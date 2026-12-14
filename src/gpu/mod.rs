//! One filtered 3D lookup per eligible pixel of a rasterized mesh.
//! A benchmark of the first scattered term, without specular paths.
pub(crate) mod cloud;
mod pipeline;
mod preview;
mod timing;
pub(super) use preview::Preview;

pub mod screen;
use crate::benchmarks::setup::geometry;
use crate::benchmarks::strip::{self, Caption, Shot};
use crate::{
    cpu::shells::radiance::Field,
    scene::{
        medium::{Medium, SIDE},
        shells::JADE,
    },
};
use glam::{Vec3, Vec4};
use pipeline::Passes;
use rayon::prelude::*;
use std::{error::Error, path::Path, time::Instant};
pub(super) use timing::Timer;

fn validate(field: &Field, points: &[[f32; 4]], result: &[[f32; 4]]) -> Result<(), Box<dyn Error>> {
    let evaluate = || {
        points
            .par_iter()
            .map(|&v| {
                let p = Vec4::from_array(v);
                if p.w > 0. {
                    field.sample(p.truncate(), 1).expect("GPU selected an unprobed cell") * JADE * p.w
                } else {
                    Vec3::ZERO
                }
            })
            .collect()
    };
    let cpu = Shot::median(evaluate);
    let mut count = 0usize;
    let mut missing = 0usize;
    let mut square = 0.;
    let mut peak = 0_f64;
    assert_eq!(cpu.pixels.len(), result.len());
    for ((reference, &v), p) in cpu.pixels.iter().zip(result).zip(points) {
        let value = Vec4::from_array(v);
        if !value.is_finite() || p[3] != value.w {
            return Err("invalid lookup or coverage".into());
        }
        count += usize::from(value.w > 0.);
        missing += usize::from(value.w < 0.);
        let e = (value.truncate() - *reference).as_dvec3();
        square += e.length_squared();
        peak = peak.max(e.abs().max_element());
    }
    if count == 0 {
        return Err("no covered probes".into());
    }
    let rmse = (square / (3 * count) as f64).sqrt();
    println!(
        "CPU lookup {:.4} ms, {count}/{} samples, {missing} unprobed pixels, linear RGB RMSE {rmse:.7}, peak {peak:.7}",
        cpu.ms,
        points.len()
    );
    if rmse > 0.001 || peak > 0.01 {
        return Err("GPU lookup differs from CPU field".into());
    }
    Ok(())
}

pub fn run(input: Option<&Path>, out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    let timer = Timer::new()?;
    if u64::from(size).pow(2) > u64::from(timer.device.limits().max_storage_buffer_binding_size) / 16 {
        return Err("image exceeds device storage buffer limit".into());
    }
    let (name, bench, grid, triangles) = geometry(input, out, size, samples)?;
    let start = Instant::now();
    let (field, _) = Field::bake(&bench, &grid, JADE, samples);
    println!(
        "{name} field bake {:.2} ms, {} probes, {samples} directions each",
        start.elapsed().as_secs_f64() * 1e3,
        field.probes()
    );
    let passes = Passes::new(&timer.device, &timer.queue, &triangles, &field, &bench.field, size, false);
    let mut shots = Vec::new();
    for angle in [0., -20., -40.] {
        println!("{name} {angle} degrees, {size} square");
        passes.rotate(&timer.queue, angle);
        let total = timer.measure("raster + positions + lookup", &passes, true);
        let lookup = timer.measure("lookup", &passes, false);
        let points = timer.read::<[f32; 4]>(&passes.points);
        let result = timer.read::<[f32; 4]>(passes.result());
        validate(&field, &points, &result)?;
        let pixels = result.iter().map(|v| Vec4::from_array(*v).truncate()).collect();
        shots.push((Shot { pixels, ms: total }, lookup));
        if angle == 0. {
            // Fill every lane with an actual valid query, including the
            // screen area that was empty. The next view overwrites it.
            let dense: Vec<_> = points.iter().copied().filter(|v| v[3] > 0.).cycle().take(points.len()).collect();
            timer.queue.write_buffer(&passes.points, 0, bytemuck::cast_slice(&dense));
            timer.measure("full-screen lookup", &passes, false);
            validate(&field, &dense, &timer.read(passes.result()))?;
        }
    }
    let panels: Vec<_> = shots
        .iter()
        .enumerate()
        .map(|(i, (shot, lookup))| Caption {
            shot,
            title: ["Front", "20 degrees", "40 degrees"][i],
            detail: format!("Raster + scatter   /   lookup {lookup:.3} ms   /   wall"),
        })
        .collect();
    strip::write(&out.join(format!("{name}-gpu-strip.png")), size, &panels)
}

#[test]
#[ignore = "GPU benchmark, requires target/chordlight/bunny.ply"]
fn gpu_lookup() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(None, &out, 768, 256).unwrap();
    run(Some(&out.join("bunny.ply")), &out, 768, 256).unwrap();
}
