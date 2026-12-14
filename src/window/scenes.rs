//! A turntable scene owns one immutable bake for all renderers and angles.
use crate::{
    cpu::shells::{build, grid::Grid, radiance::Field},
    scene::{
        models::Model,
        shells::{Bench, JADE},
    },
};
use glam::Vec3;
use std::{error::Error, path::Path, sync::Arc};

pub(super) struct Scene {
    pub name: String,
    pub triangles: Vec<[Vec3; 3]>,
    pub bench: Bench,
    pub grid: Grid,
    pub field: Field,
}

impl Scene {
    pub fn new(name: String, model: Model, samples: u32) -> Result<Arc<Self>, Box<dyn Error>> {
        // Compare every model under the same lights as the GPU studio.
        let (bench, grid, triangles) = build(model, samples, true)?;
        let (field, _) = Field::bake(&bench, &grid, JADE, samples);
        println!("{} / {} triangles / {} probes", name, triangles.len(), field.probes());
        Ok(Arc::new(Self { name, triangles, bench, grid, field }))
    }
}

pub(super) fn load(input: Option<&Path>, samples: u32) -> Result<Vec<Arc<Scene>>, Box<dyn Error>> {
    let mut scenes = vec![];
    if let Some(path) = input {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        scenes.push(Scene::new(name, Model::load(path).map_err(|e| format!("{}: {e}", path.display()))?, samples)?);
    }
    scenes.push(Scene::new("Facets".into(), Model::fixtures(), samples)?);
    scenes.push(Scene::new("Torus".into(), Model::torus(), samples)?);
    Ok(scenes)
}
