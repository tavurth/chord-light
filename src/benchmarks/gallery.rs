use crate::benchmarks::compare::Comparison;
#[cfg(test)]
use crate::scene::gallery::Shape;
use crate::{
    cpu::angular::Index,
    scene::gallery::{pose, Gallery},
};
use crate::{cpu::relight::STUDIO, shared::segments::Segments};
use glam::Vec3;
use std::{error::Error, path::Path, time::Instant};

fn segment_index(scene: &Gallery) -> Segments<1> {
    Segments::build(Vec3::ONE, scene.objects.iter().enumerate().map(|(i, obj)| (i, obj.centre, obj.extent())))
}

fn indexed(scene: &Gallery, index: &Segments<1>, n: usize, samples: u32) -> Vec<Vec3> {
    scene.integrate(Some(index), n, samples, false, |sum, beam| *sum += beam.rgb(STUDIO))
}

pub fn segments(out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(out)?;
    let scene = Gallery::default();
    let start = Instant::now();
    let index = segment_index(&scene);
    let setup_ms = start.elapsed().as_secs_f64() * 1e3;
    Comparison { name: "segments", setup: "bounds", setup_ms, method: "Segment masks", direct: "Visible lights" }.draw(
        out,
        size,
        samples,
        |direct| scene.render(None, size as usize, samples, direct),
        |s| indexed(&scene, &index, size as usize, s),
    )
}

pub fn run(out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(out)?;
    let mut scene = Gallery::default();
    let mut index = None;
    for (i, (name, setup)) in
        [("gallery", "index"), ("gallery-light", "relight"), ("gallery-ball", "rebuild")].into_iter().enumerate()
    {
        let start = Instant::now();
        pose(&mut scene, i);
        if i != 1 {
            index = Some(Index::build(&scene));
        }
        let setup_ms = start.elapsed().as_secs_f64() * 1e3;
        println!("{name} {setup} {setup_ms:.5} ms, {} bytes", index.as_ref().unwrap().bytes());
        Comparison { name, setup, setup_ms, method: "Ray index", direct: "Visible lights" }.draw(
            out,
            size,
            samples,
            |direct| scene.render(None, size as usize, samples, direct),
            |s| scene.render(index.as_ref(), size as usize, s, false),
        )?;
        if i == 0 {
            crate::cpu::relight::compare(&scene, index.as_ref().unwrap(), out, size, samples)?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "renders the mirror gallery strips"]
fn render_gallery() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(&out, 768, 256).unwrap();
}

#[test]
fn reflected_paths_match_full_scan() {
    let mut scene = Gallery::default();
    for i in 0..3 {
        pose(&mut scene, i);
        let index = Index::build(&scene);
        let full = scene.render(None, 128, 4, false);
        let accelerated = scene.render(Some(&index), 128, 4, false);
        assert!(full.iter().zip(accelerated).all(|(a, b)| *a == b));
        assert_eq!(full, indexed(&scene, &segment_index(&scene), 128, 4));
        assert_ne!(full, scene.render(None, 128, 4, true));
    }
}

#[test]
fn objects_fit_in_gallery() {
    let mut scene = Gallery::default();
    for i in 0..3 {
        pose(&mut scene, i);
        for (j, obj) in scene.objects.iter().enumerate() {
            assert!((obj.centre.abs() + obj.extent()).max_element() <= 1., "{j}");
            for (k, other) in scene.objects.iter().enumerate().take(j) {
                if let (Shape::Sphere(a), Shape::Sphere(b)) = (obj.shape, other.shape) {
                    assert!(obj.centre.distance(other.centre) > a + b, "overlap {j} {k}");
                } else if let (Shape::Panel { rotation, half }, Shape::Sphere(r)) = (obj.shape, other.shape) {
                    let p = rotation.transpose() * (other.centre - obj.centre);
                    assert!(p.distance(p.clamp(-half, half)) > r, "panel {j} touches {k}");
                }
            }
        }
    }
}
