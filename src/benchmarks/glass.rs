use super::{
    bundles,
    strip::{self, Shot},
};
use crate::{
    cpu::bundles::{draw, glass::Bench},
    scene::glass::INDICES,
};
use std::{error::Error, path::Path, time::Instant};
pub fn run(out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    if size == 0 || samples == 0 {
        return Err("size and samples must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    let n = size as usize;
    let start = Instant::now();
    let bench = Bench::new(samples);
    println!("glass setup {:.3} ms, {} index bytes", start.elapsed().as_secs_f64() * 1e3, bench.index.bytes());
    let image = bundles::compare(
        out,
        "glass",
        size,
        samples,
        Shot::time(|| bench.render(n, false)),
        Shot::time(|| bench.render(n, true)),
        || draw(&bench, n),
    )?;
    strip::glass_plate(&out.join("glass-indices.png"), n, &image, &INDICES)
}

#[test]
#[ignore = "renders the optical bench comparison"]
fn render_glass() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/chordlight");
    run(&out, 768, 256).unwrap();
}

#[test]
fn bundled_glass_matches_full_search() {
    let bench = Bench::new(11);
    let (image, counts, _) = draw(&bench, 109);
    assert!(counts.secondary > 0 && counts.curved > 0 && counts.searches > 0);
    for (i, (a, b)) in image.iter().zip(bench.render(109, false)).enumerate() {
        assert_eq!(*a, b, "pixel {i}");
    }
}
