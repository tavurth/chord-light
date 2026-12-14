use crate::benchmarks::compare::{DIRECTIONS, SIDE};
use crate::benchmarks::strip::{self, Caption, Shot};
use crate::cpu::angular::Index;
use crate::cpu::transport::Field;
use crate::reference::cornell as reference;
use crate::scene::cornell::Room;
use crate::scene::gallery::Gallery;
use crate::{
    cpu::bundles::{cornell::BoxView, draw, mirrors::Mirrors, projected::Projected, Coverage},
    shared::{counts::Counts, sampling::sequence},
};
use glam::Vec3;
use std::{error::Error, path::Path, time::Instant};

pub(super) fn compare(
    out: &Path,
    name: &str,
    size: u32,
    samples: u32,
    full: Shot,
    control: Shot,
    render: impl FnOnce() -> (Vec<Vec3>, Counts, Vec<Coverage>),
) -> Result<Vec<Vec3>, Box<dyn Error>> {
    let start = Instant::now();
    let (pixels, stats, coverage) = render();
    let bundle = Shot { pixels, ms: start.elapsed().as_secs_f64() * 1e3 };
    let total = size as u64 * size as u64 * samples as u64;
    assert_eq!(stats.searches + stats.curved + stats.constant + stats.plane, total);
    let mut changed = 0;
    let mut peak = 0f32;
    let mut error = 0.;
    for ((a, b), c) in full.pixels.iter().zip(&control.pixels).zip(&bundle.pixels) {
        assert!(c.is_finite());
        if b != c {
            changed += 1;
        }
        peak = peak.max((*b - *c).abs().max_element());
        error += (*a - *c).abs().element_sum() as f64;
    }
    println!("{name} {size} square {samples} spp  full {:.3} ms, control {:.3} ms, bundles {:.3} ms, {total} primary samples, {stats:?}",full.ms,control.ms,bundle.ms);
    println!(
        "control: {changed} differing linear pixels, max {peak:.9}. vs path: linear RGB MAE {:.9}",
        error / (3 * bundle.pixels.len()) as f64
    );
    crate::benchmarks::save(&out.join(format!("{name}-bundles.png")), size, bundle.pixels.iter().copied())?;
    let map: Vec<_> = coverage
        .into_iter()
        .zip(&bundle.pixels)
        .map(|(kind, rgb)| {
            let value = rgb.max_element();
            let scale = 0.35 + 0.65 * value / (value + 0.20);
            match kind {
                Coverage::Mixed => Vec3::new(2.6, 0.28, 0.015),
                Coverage::Plane => Vec3::new(0.025, 0.64, 0.49) * scale,
                Coverage::Curved => Vec3::new(0.075, 0.23, 1.6) * scale,
                Coverage::Constant => Vec3::new(0.24, 0.28, 0.35) * scale,
            }
        })
        .collect();
    strip::with_map(
        &out.join(format!("{name}-bundles-strip.png")),
        size,
        &[
            Caption {
                shot: &full,
                title: "Full trace",
                detail: format!("{samples} spp    /    {size} x {size}    /    CPU"),
            },
            Caption { shot: &control, title: "Accelerated", detail: format!("{samples} spp    /    indexed control") },
            Caption {
                shot: &bundle,
                title: "Ray bundles",
                detail: format!("{samples} spp    /    {:.2}M unresolved camera samples", stats.searches as f64 * 1e-6),
            },
        ],
        Some(&map),
    )?;
    if changed != 0 {
        return Err(format!("{name}: bundle results differ from control").into());
    }
    Ok(bundle.pixels)
}

pub fn run(out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    if size == 0 || samples == 0 {
        return Err("size and samples must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    let n = size as usize;
    let start = Instant::now();
    let field = Field::bake(Room::default(), SIDE, DIRECTIONS);
    println!("Cornell field bake {:.3} ms shared", start.elapsed().as_secs_f64() * 1e3);
    compare(
        out,
        "base",
        size,
        samples,
        Shot::time(|| reference::render(&field.room, n, samples).into_iter().map(|p| p.direct + p.indirect).collect()),
        Shot::time(|| field.render(n, samples)),
        || draw(&BoxView { field: &field, film: sequence(samples).iter().map(|s| s[0]).collect() }, n),
    )?;
    let gallery = Gallery::default();
    let start = Instant::now();
    let index = Index::build(&gallery);
    println!("Gallery control index {:.3} ms", start.elapsed().as_secs_f64() * 1e3);
    let start = Instant::now();
    let projected = Projected::build(&gallery);
    println!("Gallery projected index {:.3} ms, {} bytes", start.elapsed().as_secs_f64() * 1e3, projected.bytes());
    compare(
        out,
        "gallery",
        size,
        samples,
        Shot::time(|| gallery.render(None, n, samples, false)),
        Shot::time(|| gallery.render(Some(&index), n, samples, false)),
        || draw(&Mirrors { gallery: &gallery, index: &projected, film: sequence(samples) }, n),
    )?;
    super::glass::run(out, size, samples)
}

#[test]
#[ignore = "timed CPU comparisons for all scenes"]
fn render_bundles() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(&out, 768, 256).unwrap();
}

#[test]
fn bundles_keep_samples_through_edits_and_partial_tiles() {
    let mut room = Room::default();
    let mut gallery = Gallery::default();
    for (pose, size) in [(0, 123), (1, 144), (2, 177)] {
        if pose == 1 {
            room.light_centre += glam::Vec2::new(0.38, -0.22);
        }
        if pose == 2 {
            room.blocks[1].centre += Vec3::new(0.17, 0., -0.03);
        }
        let field = Field::bake(room, 24, 32);
        let (image, stats, _) =
            draw(&BoxView { field: &field, film: sequence(13).iter().map(|s| s[0]).collect() }, size);
        assert!(stats.searches > 0 && stats.plane > 0 && stats.secondary > 0);
        let expected = field.render(size, 13);
        for (i, (p, q)) in image.iter().zip(expected).enumerate() {
            assert_eq!(*p, q, "room {pose} pixel {i}");
        }
        crate::scene::gallery::pose(&mut gallery, pose);
        let projected = Projected::build(&gallery);
        let (image, stats, _) = draw(&Mirrors { gallery: &gallery, index: &projected, film: sequence(13) }, size);
        assert!(stats.curved > 0 && stats.reflected_masks > 0 && stats.searches > 0);
        let expected = gallery.render(None, size, 13, false);
        for (i, (p, q)) in image.iter().zip(expected).enumerate() {
            assert_eq!(*p, q, "gallery {pose} pixel {i}");
        }
    }
}
