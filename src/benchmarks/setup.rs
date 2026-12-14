//! Validate offline inputs and prepare one model for comparison.
use crate::{
    cpu::shells::{build, grid::Grid},
    scene::{models::Model, shells::Bench},
};
use glam::Vec3;
use std::{error::Error, path::Path};
pub(crate) fn setup(
    input: Option<&Path>,
    out: &Path,
    size: u32,
    samples: u32,
) -> Result<(&'static str, Bench, Grid), Box<dyn Error>> {
    let (name, bench, grid, _) = geometry(input, out, size, samples)?;
    Ok((name, bench, grid))
}

type Geometry = (&'static str, Bench, Grid, Vec<[Vec3; 3]>);

pub(crate) fn geometry(input: Option<&Path>, out: &Path, size: u32, samples: u32) -> Result<Geometry, Box<dyn Error>> {
    if size == 0 || samples == 0 {
        return Err("size and samples must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    let (name, model) = match input {
        Some(file) => ("mesh", Model::load(file).map_err(|e| format!("{}: {e}", file.display()))?),
        None => ("shells", Model::fixtures()),
    };
    let (bench, grid, triangles) = build(model, samples, input.is_some())?;
    Ok((name, bench, grid, triangles))
}
