//! Compile beam plans, then integrate or reuse the baked volume along each path.
pub mod grid;
pub mod radiance;
pub mod transfer;
use crate::{
    cpu::bundles::{Scene, Volume},
    scene::{
        mesh::Mesh,
        models::Model,
        shells::{softboxes, Bench},
        studio::origin,
    },
    shared::counts::Counts,
    shared::{
        film::Tiles,
        shells::{split, Footprint, Plan, Step, View, NONE},
    },
};
use glam::{Vec2, Vec3};
use grid::Grid;
use std::{error::Error, time::Instant};

#[cfg(feature = "gpu")]
pub(crate) fn render_rows(
    bench: &Bench,
    grid: &Grid,
    field: &radiance::Field,
    size: usize,
    rows: std::ops::Range<usize>,
    cancelled: impl Fn() -> bool + Sync,
) -> Vec<Vec3> {
    let view = View {
        bench,
        method: transfer::Method::Reuse,
        grid: Some(grid),
        albedo: Some(crate::scene::shells::JADE),
        light: Some(field),
    };
    crate::cpu::bundles::draw_rows(&view, size, rows, cancelled).0
}

impl Mesh {
    fn compile(&self, beam: Footprint, inside: bool, skip: usize, plan: &mut Plan, slot: usize, tests: &mut u64) {
        let (step, point) = self.bound(beam, inside, skip, tests);
        plan[slot] = step;
        let (Step::Face(id), Some(mut next)) = (step, point) else { return };
        let left = slot * 2 + 1;
        if left >= plan.len() {
            return;
        }
        let interface = split(beam.ray.d, self.faces[id].normal, inside);
        next.ray.d = interface.reflected;
        self.compile(next, inside, id, plan, left, tests);
        if let Some(d) = interface.transmitted {
            next.ray.d = d;
            self.compile(next, !inside, id, plan, left + 1, tests);
        }
    }
}

impl Scene for View<'_> {
    type Plan = Plan;
    fn volume(&self, lo: Vec2, hi: Vec2) -> Volume {
        let (a, b) = (origin(lo), origin(hi));
        Volume { p: (a + b) * 0.5, dp: (b - a).abs() * 0.5 + 0.000002, d: Vec3::NEG_Z, dd: Vec3::ZERO }
    }
    fn tiles(&self, size: usize) -> Tiles {
        Tiles::uniform(size, 0)
    }
    fn classify(&self, volume: Volume, _: &mut u32, stats: &mut Counts) -> Option<Plan> {
        let frame = self.bench.camera.unwrap_or(glam::Mat3::IDENTITY);
        let beam = Footprint {
            ray: self.bench.camera_ray(volume.p),
            u: volume.dp.x * frame.x_axis,
            v: volume.dp.y * frame.y_axis,
            error: 0.,
        };
        let mut plan = [Step::Search; 7];
        self.bench.mesh.compile(beam, false, NONE, &mut plan, 0, &mut stats.volume_tests);
        (!matches!(plan[0], Step::Search)).then_some(plan)
    }
    fn refine(&self, plan: &Option<Plan>) -> bool {
        plan.as_ref().is_none_or(|p| matches!(p[0], Step::Candidates(_)))
    }
    fn shade(&self, size: usize, i: usize, plan: Option<Plan>, _: u32, stats: &mut Counts) -> Vec3 {
        let n = self.bench.film.len() as u64;
        if !self.refine(&plan) {
            stats.plane += n;
        } else {
            stats.searches += n;
            if plan.is_some() {
                stats.primary_lists += n;
            }
        }
        self.pixel(size, i, plan.as_ref().unwrap_or(&[Step::Search; 7]), stats)
    }
}

pub(crate) fn build(
    model: Model,
    samples: u32,
    studio_lights: bool,
) -> Result<(Bench, Grid, Vec<[Vec3; 3]>), Box<dyn Error>> {
    let start = Instant::now();
    let mut triangles = model.triangles()?;
    let mut bench = Bench::new(Mesh::new(&mut triangles), samples);
    if studio_lights {
        bench.lighting = softboxes;
    }
    println!("{} triangles, mesh + field setup {:.3} ms", bench.mesh.faces.len(), start.elapsed().as_secs_f64() * 1e3);
    let start = Instant::now();
    let grid = Grid::build(&triangles);
    println!("surface grid {:.3} ms, {} bytes", start.elapsed().as_secs_f64() * 1e3, grid.bytes());
    Ok((bench, grid, triangles))
}
