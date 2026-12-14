use crate::benchmarks::strip::{self, Caption, Shot};
use crate::cpu::bundles::draw;
use crate::shared::shells::View;
use glam::Vec3;
use std::{error::Error, path::Path, time::Instant};

use super::setup::setup;
use crate::scene::shells::JADE;
#[cfg(test)]
use crate::{
    cpu::shells::grid::Grid,
    scene::{mesh::Mesh, models::Model, shells::Bench},
};

pub fn run(input: Option<&Path>, out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    let (name, bench, grid) = setup(input, out, size, samples)?;
    let side = size as usize;
    let scalar = Shot::time(|| {
        View { method: Default::default(), light: None, bench: &bench, albedo: None, grid: None }.scalar(side)
    });
    println!("{name} scalar {size} square {samples} spp {:.3} ms", scalar.ms);
    let render = |mode: &str, albedo| -> Result<Shot, Box<dyn Error>> {
        let start = Instant::now();
        let (pixels, stats, _) =
            draw(&View { method: Default::default(), light: None, bench: &bench, albedo, grid: Some(&grid) }, side);
        let shot = Shot { pixels, ms: start.elapsed().as_secs_f64() * 1e3 };
        println!("{name} {mode} {:.3} ms {stats:?}", shot.ms);
        if albedo.is_none() {
            let diff = scalar.pixels.iter().zip(&shot.pixels).filter(|(a, b)| a != b).count();
            println!("{diff} differing linear pixels");
            if diff != 0 {
                return Err("bundle and scalar mesh renders differ".into());
            }
        }
        crate::benchmarks::save(&out.join(format!("{name}-{mode}.png")), size, shot.pixels.iter().copied())?;
        Ok(shot)
    };
    let clear = render("clear", None)?;
    let dark = render("absorb", Some(Vec3::ZERO))?;
    let scattering = render("scatter", Some(JADE))?;
    strip::write(
        &out.join(format!("{name}-strip.png")),
        size,
        &[
            Caption {
                shot: &scalar,
                title: "Clear / BVH",
                detail: format!("{size} x {size}    /    {samples} spp    /    CPU"),
            },
            Caption {
                shot: &clear,
                title: "Clear / bundles",
                detail: format!("{} triangles    /    n = {:.2}", bench.mesh.faces.len(), crate::scene::shells::IOR),
            },
            Caption { shot: &dark, title: "Absorption", detail: "Voxel extinction    /    no scattered light".into() },
            Caption {
                shot: &scattering,
                title: "Scattering",
                detail: "Same extinction    /    isotropic scattering".into(),
            },
        ],
    )
}

#[test]
fn mesh_beams_match_scalar_even_after_scattering() {
    let mut triangles = Model::fixtures().triangles().unwrap();
    let bench = Bench::new(Mesh::new(&mut triangles), 13);
    let grid = Grid::build(&triangles);
    for albedo in [None, Some(Vec3::ZERO), Some(JADE)] {
        let view = View { method: Default::default(), light: None, bench: &bench, albedo, grid: Some(&grid) };
        let (pixels, counts, _) = draw(&view, 117);
        assert!(counts.shared_secondary > 0 && counts.searches > 0);
        assert!(counts.primary_lists > 0 && counts.secondary_lists > 0);
        assert_eq!(counts.collisions > 0, albedo.is_some());
        assert!(counts.grid_walks > 0);
        assert!(counts.grid_jumps > 0);
        let reference = View { grid: None, ..view };
        for (i, (p, q)) in pixels.iter().zip(reference.scalar(117)).enumerate() {
            assert!(p.is_finite());
            assert_eq!(*p, q, "pixel {i}");
        }
    }
}

#[test]
#[ignore = "timed CPU render of procedural closed meshes"]
fn render_shells() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(None, &out, 768, 256).unwrap();
}

#[test]
#[ignore = "requires a local binary PLY in target/chordlight/bunny.ply"]
fn render_mesh() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(Some(&out.join("bunny.ply")), &out, 768, 256).unwrap();
}

#[test]
#[ignore = "full linear scattering comparisons, requires target/chordlight/bunny.ply"]
fn compare_scattering() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    for (name, model) in [("shells", Model::fixtures()), ("mesh", Model::load(&out.join("bunny.ply")).unwrap())] {
        let mut triangles = model.triangles().unwrap();
        let mut bench = Bench::new(Mesh::new(&mut triangles), 256);
        if name == "mesh" {
            bench.lighting = crate::scene::shells::softboxes;
        }
        let start = Instant::now();
        let grid = Grid::build(&triangles);
        let setup = start.elapsed().as_secs_f64() * 1e3;
        let measure = |grid| {
            let start = Instant::now();
            let (pixels, stats, _) =
                draw(&View { method: Default::default(), light: None, bench: &bench, albedo: Some(JADE), grid }, 768);
            let shot = Shot { pixels, ms: start.elapsed().as_secs_f64() * 1e3 };
            println!("{name} scatter {:.3} ms {stats:?}", shot.ms);
            (shot, stats)
        };
        let (control, a) = measure(None);
        let (fast, b) = measure(Some(&grid));
        for (i, (p, q)) in control.pixels.iter().zip(&fast.pixels).enumerate() {
            assert_eq!(*p, *q, "{name} pixel {i}");
        }
        assert_eq!(a.collisions, b.collisions);
        assert_eq!(a.secondary, b.secondary);
        println!(
            "{name} identical linear RGB, {:.2}x, grid {:.2} ms, {} bytes",
            control.ms / fast.ms,
            setup,
            grid.bytes()
        );
        strip::write(
            &out.join(format!("{name}-scattering-strip.png")),
            768,
            &[
                Caption {
                    shot: &control,
                    title: "Scattering / BVH",
                    detail: "768 x 768    /    256 spp    /    CPU".into(),
                },
                Caption {
                    shot: &fast,
                    title: "Scattering / grid",
                    detail: format!("Identical linear RGB    /    grid setup {setup:.2} ms"),
                },
            ],
        )
        .unwrap();
    }
}

pub fn compare_light(input: Option<&Path>, out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    let (name, bench, grid) = setup(input, out, size, samples)?;
    let measure = |light| {
        let view = View { method: Default::default(), bench: &bench, albedo: Some(JADE), grid: Some(&grid), light };
        let start = Instant::now();
        let (pixels, stats, _) = draw(&view, size as usize);
        let shot = Shot { pixels, ms: start.elapsed().as_secs_f64() * 1e3 };
        println!("{name} scatter {:.3} ms {stats:?}", shot.ms);
        shot
    };
    let control = measure(None);
    let start = Instant::now();
    let (field, work) = crate::cpu::shells::radiance::Field::bake(&bench, &grid, JADE, samples);
    let bake = start.elapsed().as_secs_f64() * 1e3;
    println!(
        "{name} bake {bake:.3} ms, {} probes, {} paths, {} bytes, {work:?}",
        field.probes(),
        field.probes() * samples as usize,
        field.bytes()
    );
    let cached = measure(Some(&field));
    let mut absolute = 0.;
    let mut squared = 0.;
    let mut bias = 0.;
    let mut peak = 0f64;
    let mut changed = 0;
    let mut error = Vec::with_capacity(control.pixels.len());
    for (&a, &b) in control.pixels.iter().zip(&cached.pixels) {
        assert!(a.is_finite() && b.is_finite());
        let delta = b.as_dvec3() - a.as_dvec3();
        absolute += delta.abs().element_sum();
        squared += delta.length_squared();
        bias += delta.element_sum();
        peak = peak.max(delta.abs().max_element());
        changed += usize::from(a != b);
        error.push((b - a).abs() * 4.);
    }
    let n = 3. * control.pixels.len() as f64;
    println!(
        "{name} linear RGB MAE {:.6}, RMSE {:.6}, bias {:+.6}, peak {:.6}, {changed} changed pixels",
        absolute / n,
        (squared / n).sqrt(),
        bias / n,
        peak
    );
    println!("{name} warm {:.2}x, with bake {:.2}x", control.ms / cached.ms, control.ms / (cached.ms + bake));
    crate::benchmarks::save(&out.join(format!("{name}-radiance.png")), size, cached.pixels.iter().copied())?;
    crate::benchmarks::save(&out.join(format!("{name}-error-x4.png")), size, error.into_iter())?;
    strip::write(
        &out.join(format!("{name}-radiance-strip.png")),
        size,
        &[
            Caption {
                shot: &control,
                title: "Full scattering",
                detail: format!("{size} x {size}    /    {samples} spp    /    CPU"),
            },
            Caption {
                shot: &cached,
                title: "Voxel light",
                detail: format!(
                    "Bake {bake:.1} ms    /    {} probes    /    {:.2}x warm",
                    field.probes(),
                    control.ms / cached.ms
                ),
            },
        ],
    )
}

#[test]
#[ignore = "timed scattering field comparison, requires target/chordlight/bunny.ply"]
fn compare_radiance() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    compare_light(None, &out, 768, 256).unwrap();
    compare_light(Some(&out.join("bunny.ply")), &out, 768, 256).unwrap();
}

#[test]
#[ignore = "independent 8192 spp reference on a stratified subset of the 768 square images"]
fn radiance_accuracy() {
    use crate::{
        scene::{medium::Rng, studio::origin},
        shared::counts::Counts,
        shared::shells::{Ray, Step},
    };
    use glam::{DVec3, Vec2};
    use rayon::prelude::*;

    const SIZE: usize = 768;
    const SAMPLES: usize = 8192;
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    let path = out.join("bunny.ply");
    for input in [None, Some(path.as_path())] {
        let (name, bench, grid) = setup(input, &out, SIZE as u32, 256).unwrap();
        let (field, _) = crate::cpu::shells::radiance::Field::bake(&bench, &grid, JADE, 256);
        let full =
            View { method: Default::default(), bench: &bench, grid: Some(&grid), albedo: Some(JADE), light: None };
        let fast = View { light: Some(&field), ..full };
        let integrated = View { method: crate::cpu::shells::transfer::Method::Integrate, ..fast };
        let cached = View { method: crate::cpu::shells::transfer::Method::Reuse, ..fast };
        // Choose one pixel per 8x8 tile before tracing. Include the
        // background and silhouettes. The longer reference uses fresh
        // subpixel positions, Fresnel choices and collision streams.
        let tiles = SIZE / 8;
        let errors: Vec<_> = (0..tiles * tiles)
            .into_par_iter()
            .map(|tile| {
                let mut rng = Rng((tile as u32).wrapping_mul(0x2545f491) ^ 0xd414b517);
                let x = 8 * (tile % tiles) + (rng.next() * 8.) as usize;
                let y = 8 * (tile / tiles) + (rng.next() * 8.) as usize;
                let i = y * SIZE + x;
                let plan = [Step::Search; 7];
                let mut counts = Counts::default();
                let mut reference = DVec3::ZERO;
                for j in 0..SAMPLES {
                    let uv = Vec2::new(x as f32 + rng.next(), y as f32 + rng.next()) / SIZE as f32;
                    let ray = Ray { p: origin(uv), d: Vec3::NEG_Z };
                    let first = (j as f32 + rng.next()) / SAMPLES as f32;
                    let seed = rng.0 ^ 0x34dcda79;
                    reference += full.trace(ray, Some(first), Rng(seed), &plan, &mut counts).0.as_dvec3();
                }
                let delta = |view: &View| {
                    view.pixel(SIZE, i, &plan, &mut Counts::default()).as_dvec3() - reference / SAMPLES as f64
                };
                [delta(&full), delta(&fast), delta(&integrated), delta(&cached)]
            })
            .collect();
        for (k, mode) in ["full", "voxel", "integrated", "cached"].into_iter().enumerate() {
            let n = 3. * errors.len() as f64;
            let rmse = (errors.iter().map(|e| e[k].length_squared()).sum::<f64>() / n).sqrt();
            let bias = errors.iter().map(|e| e[k].element_sum()).sum::<f64>() / n;
            assert!(rmse.is_finite());
            println!("{name} {mode} vs {SAMPLES} spp, {} pixels, linear RMSE {rmse:.6}, bias {bias:+.6}", errors.len());
        }
    }
}
