mod benchmarks;
mod cpu;
#[cfg(feature = "gpu")]
mod game;
#[cfg(feature = "gpu")]
mod gpu;
mod reference;
mod rng;
mod scene;
mod shared;
#[cfg(feature = "gpu")]
mod window;

use std::{error::Error, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    #[cfg(feature = "gpu")]
    if args.first().is_some_and(|arg| arg == "--bake-cloud") {
        if args.len() != 2 {
            return Err("usage: chordlight --bake-cloud output_dir".into());
        }
        return benchmarks::cloud::bake_game(Path::new(&args[1]));
    }
    if args.first().is_some_and(|a| matches!(a.as_str(), "--operators" | "--streams" | "--cloud" | "--cloud-gpu")) {
        if args.len() > 3 {
            return Err("usage: chordlight [--operators|--streams|--cloud|--cloud-gpu] [output_dir [size]]".into());
        }
        let out = args.get(1).map_or("target/chordlight", String::as_str);
        let size = args.get(2).map(|s| s.parse()).transpose()?.unwrap_or(384);
        let experiment = match args[0].as_str() {
            "--streams" => benchmarks::streams::run,
            "--cloud" => return benchmarks::cloud::run(Path::new(out), size, false),
            "--cloud-gpu" => return benchmarks::cloud::run(Path::new(out), size, true),
            _ => benchmarks::operators::run,
        };
        return experiment(Path::new(out), size);
    }
    let uncapped = args.iter().any(|s| s == "--uncapped");
    args.retain(|s| s != "--uncapped");
    let mut args = args.into_iter().peekable();
    let volume = args.next_if(|s| matches!(s.as_str(), "--radiance" | "--transfer" | "--orbit" | "--gpu" | "--spin"));
    if uncapped && volume.as_deref() != Some("--spin") {
        return Err("--uncapped requires --spin".into());
    }
    let mode = args.next_if(|s| {
        matches!(s.as_str(), "--bundles" | "--segments" | "--compare" | "--glass" | "--shells" | "--mesh")
    });
    let model = if mode.as_deref() == Some("--mesh") { Some(args.next().ok_or("expected a PLY file")?) } else { None };
    let out = args.next().unwrap_or_else(|| "target/chordlight".into());
    let size = args.next().map(|s| s.parse()).transpose()?.unwrap_or(768);
    let samples = args.next().map(|s| s.parse()).transpose()?.unwrap_or(256);
    if args.next().is_some() {
        return Err("usage: chordlight [--radiance|--transfer|--orbit|--gpu|--spin [--uncapped]] [--compare|--segments|--bundles|--glass|--shells|--mesh FILE.ply] [output_dir [size [samples_per_pixel]]]".into());
    }
    if let Some(volume) = volume {
        if !matches!(mode.as_deref(), None | Some("--mesh" | "--shells")) {
            return Err(format!("{volume} supports --shells or --mesh FILE.ply").into());
        }
        let compare = match volume.as_str() {
            #[cfg(feature = "gpu")]
            "--gpu" => gpu::run,
            #[cfg(feature = "gpu")]
            "--spin" => return window::spin(model.as_deref().map(Path::new), size, samples, uncapped),
            #[cfg(not(feature = "gpu"))]
            "--gpu" | "--spin" => return Err("build chordlight with --features gpu".into()),
            "--transfer" => benchmarks::transfer::compare_transfer,
            "--orbit" => benchmarks::transfer::orbit,
            _ => benchmarks::shells::compare_light,
        };
        return compare(model.as_deref().map(Path::new), Path::new(&out), size, samples);
    }
    if model.is_some() || mode.as_deref() == Some("--shells") {
        return benchmarks::shells::run(model.as_deref().map(Path::new), Path::new(&out), size, samples);
    }
    if mode.as_deref() == Some("--glass") {
        return benchmarks::glass::run(Path::new(&out), size, samples);
    }
    if mode.as_deref() == Some("--segments") {
        return benchmarks::gallery::segments(Path::new(&out), size, samples);
    }
    if mode.as_deref() == Some("--bundles") {
        return benchmarks::bundles::run(Path::new(&out), size, samples);
    }
    if mode.as_deref() == Some("--compare") {
        benchmarks::compare::run(Path::new(&out), size, samples)?;
        return benchmarks::gallery::run(Path::new(&out), size, samples);
    }
    benchmarks::render(Path::new(&out), size, samples)
}
