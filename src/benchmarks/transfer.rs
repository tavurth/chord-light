use crate::{
    benchmarks::setup::setup,
    benchmarks::strip::{self, Caption, Shot},
    cpu::{
        bundles::draw,
        shells::{
            radiance::Field,
            transfer::{Cache, Method},
        },
    },
    scene::shells::JADE,
    shared::shells::View,
};
use std::{error::Error, path::Path, time::Instant};

pub fn compare_transfer(input: Option<&Path>, out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    let (name, bench, grid) = setup(input, out, size, samples)?;
    let start = Instant::now();
    let (field, _) = Field::bake(&bench, &grid, JADE, samples);
    let bake = start.elapsed().as_secs_f64() * 1e3;
    println!(
        "{name} light bake {bake:.2} ms, {} bytes, cache {} bytes per active pixel",
        field.bytes(),
        size_of::<Cache>()
    );
    let render = |mode: &str, method| {
        let view = View { bench: &bench, albedo: Some(JADE), grid: Some(&grid), light: Some(&field), method };
        let start = Instant::now();
        let (pixels, stats, _) = draw(&view, size as usize);
        let shot = Shot { pixels, ms: start.elapsed().as_secs_f64() * 1e3 };
        println!("{name} {mode} {:.2} ms {stats:?}", shot.ms);
        assert!(shot.pixels.iter().all(|p| p.is_finite()));
        shot
    };
    let sampled = render("voxel", Method::Sample);
    let integrated = render("integrated", Method::Integrate);
    let cached = render("cached", Method::Reuse);
    let mut squared = 0.;
    let mut bias = 0.;
    let mut peak = 0f64;
    for (&a, &b) in integrated.pixels.iter().zip(&cached.pixels) {
        let e = b.as_dvec3() - a.as_dvec3();
        squared += e.length_squared();
        bias += e.element_sum();
        peak = peak.max(e.abs().max_element());
    }
    let n = 3. * integrated.pixels.len() as f64;
    println!(
        "{name} cached vs integrated linear RMSE {:.7}, bias {:+.7}, peak {:.7}",
        (squared / n).sqrt(),
        bias / n,
        peak
    );
    strip::write(
        &out.join(format!("{name}-transfer-strip.png")),
        size,
        &[
            Caption {
                shot: &sampled,
                title: "Voxel light",
                detail: format!("{size} x {size}    /    {samples} spp    /    CPU"),
            },
            Caption {
                shot: &integrated,
                title: "Integrated",
                detail: format!("Shared light bake    /    {bake:.1} ms"),
            },
            Caption {
                shot: &cached,
                title: "Transfer cache",
                detail: format!(
                    "{:.2}x vs integrated    /    RMSE {:.6}",
                    integrated.ms / cached.ms,
                    (squared / n).sqrt()
                ),
            },
        ],
    )
}

#[test]
#[ignore = "full transfer comparison, requires target/chordlight/bunny.ply"]
fn compare_transfers() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    compare_transfer(None, &out, 768, 256).unwrap();
    compare_transfer(Some(&out.join("bunny.ply")), &out, 768, 256).unwrap();
}

pub fn orbit(input: Option<&Path>, out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    let (name, mut bench, grid) = setup(input, out, size, samples)?;
    let start = Instant::now();
    let (field, _) = Field::bake(&bench, &grid, JADE, samples);
    let bake = start.elapsed().as_secs_f64() * 1e3;
    println!("{name} orbit one light bake {bake:.2} ms, {} probes", field.probes());
    let angles = [0_f32, -20., -40.];
    let shots = angles.map(|angle| {
        bench.camera = Some(glam::Mat3::from_rotation_y(angle.to_radians()));
        let view =
            View { bench: &bench, albedo: Some(JADE), grid: Some(&grid), light: Some(&field), method: Method::Reuse };
        let start = Instant::now();
        let (pixels, stats, _) = draw(&view, size as usize);
        let shot = Shot { pixels, ms: start.elapsed().as_secs_f64() * 1e3 };
        println!("{name} orbit {angle} {:.2} ms {stats:?}", shot.ms);
        shot
    });
    let panels = std::array::from_fn::<_, 3, _>(|i| Caption {
        shot: &shots[i],
        title: ["Front", "20 degrees", "40 degrees"][i],
        detail: format!("{size} x {size}    /    {samples} spp    /    one {bake:.1} ms bake"),
    });
    strip::write(&out.join(format!("{name}-orbit-strip.png")), size, &panels)
}

#[test]
#[ignore = "timed views with one field, requires target/chordlight/bunny.ply"]
fn orbit_bunny() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    orbit(Some(&out.join("bunny.ply")), &out, 768, 256).unwrap();
}

#[test]
fn moving_camera_keeps_beams_and_scalar_paths_in_agreement() {
    let mut triangles = crate::scene::models::Model::fixtures().triangles().unwrap();
    // At 91 square the first 13 film points are at least 0.113 cells
    // apart. Exercise both sparse sampling and the cache's 1/16 radius.
    for samples in [13, 64] {
        let mut bench = crate::scene::shells::Bench::new(crate::scene::mesh::Mesh::new(&mut triangles), samples);
        let grid = crate::cpu::shells::grid::Grid::build(&triangles);
        let (field, _) = Field::bake(&bench, &grid, JADE, 13);
        for angle in [-0.31, 0.72] {
            bench.camera = Some(glam::Mat3::from_rotation_y(angle));
            let view = View {
                bench: &bench,
                albedo: Some(JADE),
                grid: Some(&grid),
                light: Some(&field),
                method: Method::Reuse,
            };
            let (pixels, stats, _) = draw(&view, 91);
            if samples == 64 {
                assert!(stats.transfer_hits > 0);
            }
            let reference = View { grid: None, ..view };
            for (i, (p, q)) in pixels.iter().zip(reference.scalar(91)).enumerate() {
                assert_eq!(*p, q, "pixel {i} at {angle} rad, {samples} spp");
            }
        }
    }
}
