//! At an isotropic scatter the expected continuation depends on position
//! and remaining interfaces, independent of the arriving direction. Store
//! it before multiplying by the albedo of this collision.
use super::grid::Grid;
use crate::{
    scene::{
        medium::{address, index, Rng, CELLS, SCALE, SIDE},
        shells::Bench,
    },
    shared::counts::Counts,
    shared::{
        sampling::{halton, BOUNCES},
        shells::{Ray, Step, View, NONE},
    },
};
use glam::Vec3;
use rayon::prelude::*;
use std::f32::consts::TAU;

const WIDTH: usize = SIDE + 1;
const BUDGETS: usize = BOUNCES - 2;
type Probe = [Vec3; BUDGETS];

pub(crate) struct Field {
    // Zero means trace through this cell normally. A nonzero index
    // selects a block of eight corners shared with neighbouring cells.
    cells: Vec<u32>,
    blocks: Vec<[u32; 8]>,
    light: Vec<Probe>,
}

fn coords(i: usize, width: usize) -> Vec3 {
    Vec3::new((i % width) as f32, (i / width % width) as f32, (i / (width * width)) as f32)
}

fn inside(bench: &Bench, i: usize) -> bool {
    // On a closed, outward-wound shell the first crossing from inside
    // is an exit. This also leaves cavities and torus holes empty.
    let ray = Ray { p: (coords(i, SIDE) + 0.5) / SCALE - 1., d: Vec3::new(1., 0.371, -0.647).normalize() };
    let depth = |exiting| bench.mesh.nearest(ray, exiting, NONE).map_or(f32::INFINITY, |(_, t)| t);
    depth(true) < depth(false)
}

// A connected run of surface-free cells cannot cross a closed shell.
// Classify its first centre and reuse that answer until the next stamp.
fn classify(bench: &Bench, grid: &Grid, cells: &mut [u32]) {
    cells.par_chunks_mut(SIDE).enumerate().for_each(|(row, line)| {
        let mut known = None;
        for (x, cell) in line.iter_mut().enumerate() {
            let i = row * SIDE + x;
            if grid.surface_free(i) {
                *cell = *known.get_or_insert_with(|| u32::from(inside(bench, i)));
            } else {
                known = None;
                *cell = 0;
            }
        }
    });
}

fn integrate(view: &View, corner: usize, samples: u32, counts: &mut Counts) -> Probe {
    let p = coords(corner, WIDTH) / SCALE - 1.;
    let mut totals = [Vec3::ZERO; BUDGETS];
    let mut rng = Rng((corner as u32).wrapping_mul(0x85ebca6b));
    let rotation = rng.next();
    for i in 0..samples {
        let z = 2. * ((i as f32 + rng.next()) / samples as f32) - 1.;
        let (s, c) = (TAU * (halton(i, 2) + rotation)).sin_cos();
        let r = (1. - z * z).max(0.).sqrt();
        let ray = Ray { p, d: Vec3::new(c * r, s * r, z) };
        let seed = rng.0 ^ i.wrapping_mul(0xc2b2ae35);
        let (rgb, used) = view.trace(ray, None, Rng(seed), &[Step::Search; 7], counts);
        // The walk started with one surface used. An escape at 'used'
        // costs used-1 more, so it also fits after up to BOUNCES-used
        // previous surfaces. Failed paths contribute zero to every mean.
        if used > 1 && used < BOUNCES {
            totals[used - 2] += rgb;
        }
    }
    let mut sum = Vec3::ZERO;
    totals.map(|rgb| {
        sum += rgb;
        sum / samples as f32
    })
}

impl Field {
    pub fn bake(bench: &Bench, grid: &Grid, albedo: Vec3, samples: u32) -> (Self, Counts) {
        assert!(samples > 0);
        let view = View { method: Default::default(), bench, grid: Some(grid), albedo: Some(albedo), light: None };
        let mut cells = vec![0; CELLS];
        let mut blocks = Vec::new();
        let mut corners = Vec::new();
        let mut ids = vec![u32::MAX; WIDTH.pow(3)];
        // No segment between a point and its eight probes may cross
        // a shell. The padded triangle stamp includes both cells at a tie.
        classify(bench, grid, &mut cells);
        for (i, cell) in cells.iter_mut().enumerate() {
            if *cell == 0 {
                continue;
            }
            let base = i % SIDE + WIDTH * (i / SIDE % SIDE + WIDTH * (i / (SIDE * SIDE)));
            blocks.push(std::array::from_fn(|k| {
                let j = base + (k & 1) + WIDTH * ((k >> 1 & 1) + WIDTH * (k >> 2));
                if ids[j] == u32::MAX {
                    ids[j] = corners.len() as u32;
                    corners.push(j);
                }
                ids[j]
            }));
            *cell = blocks.len() as u32;
        }
        blocks.shrink_to_fit();
        let mut light = vec![[Vec3::ZERO; BUDGETS]; corners.len()];
        let counts = light
            .par_iter_mut()
            .zip(corners)
            .fold(Counts::default, |mut counts, (probe, j)| {
                *probe = integrate(&view, j, samples, &mut counts);
                counts
            })
            .reduce(Counts::default, Counts::merge);
        (Self { cells, blocks, light }, counts)
    }

    pub fn probes(&self) -> usize {
        self.light.len()
    }

    pub fn bytes(&self) -> usize {
        size_of_val(self)
            + self.cells.capacity() * size_of::<u32>()
            + self.blocks.capacity() * size_of::<[u32; 8]>()
            + self.light.capacity() * size_of::<Probe>()
    }

    pub fn corners(&self, i: usize, used: usize) -> Option<[Vec3; 8]> {
        let id = self.cells[i].checked_sub(1)?;
        Some(self.blocks[id as usize].map(|j| self.light[j as usize][BUDGETS - used]))
    }

    pub fn sample(&self, p: Vec3, used: usize) -> Option<Vec3> {
        let id = self.cells[index(address(p))];
        if id == 0 {
            return None;
        }
        // An interior path needs at least one more interface to escape.
        if used == BOUNCES - 1 {
            return Some(Vec3::ZERO);
        }
        let [x, y, z] = ((p + 1.) * SCALE).fract().to_array();
        let [a, b, c, d, e, f, g, h] = self.blocks[id as usize - 1].map(|j| self.light[j as usize][BUDGETS - used]);
        Some(a.lerp(b, x).lerp(c.lerp(d, x), y).lerp(e.lerp(f, x).lerp(g.lerp(h, x), y), z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cpu::bundles::draw,
        scene::{mesh::Mesh, models::Model},
    };

    #[test]
    fn interpolation_keeps_interface_budgets_separate() {
        let mut cells = vec![0; CELLS];
        cells[0] = 1;
        let field = Field {
            cells,
            blocks: vec![std::array::from_fn(|i| i as u32)],
            light: (0..8)
                .map(|i| {
                    let corner = coords(i, 2);
                    std::array::from_fn(|j| corner + j as f32)
                })
                .collect(),
        };
        let xyz = Vec3::new(0.125, 0.25, 0.75);
        let p = xyz / SCALE - 1.;
        for used in 1..=BUDGETS {
            assert_eq!(field.sample(p, used), Some(xyz + (BUDGETS - used) as f32));
        }
        assert_eq!(field.sample(p, BOUNCES - 1), Some(Vec3::ZERO));
        assert_eq!(field.sample(Vec3::ZERO, 1), None);
    }

    #[test]
    fn shared_interior_matches_each_independent_query() {
        let mut triangles = Model::fixtures().triangles().unwrap();
        let bench = Bench::new(Mesh::new(&mut triangles), 32);
        let grid = Grid::build(&triangles);
        let mut cells = vec![0; CELLS];
        let mut control = cells.clone();
        let mut times = [[0.; 9]; 2];
        for j in 0..9 {
            for k in 0..2 {
                let i = (j + k) % 2;
                let start = std::time::Instant::now();
                if i == 0 {
                    control.par_iter_mut().enumerate().for_each(|(i, cell)| {
                        *cell = u32::from(grid.surface_free(i) && inside(&bench, i));
                    });
                } else {
                    classify(&bench, &grid, &mut cells);
                }
                times[i][j] = start.elapsed().as_secs_f64() * 1e3;
            }
            if let Some(i) = cells.iter().zip(&control).position(|(a, b)| a != b) {
                panic!("interior mismatch at cell {i}");
            }
        }
        for (mode, t) in ["independent", "shared"].iter().zip(&mut times) {
            t.sort_by(f64::total_cmp);
            println!("{mode} classification {:.3} ms", t[4]);
        }
    }

    #[test]
    fn reuse_stays_inside_and_saves_walks() {
        let mut triangles = Model::fixtures().triangles().unwrap();
        let bench = Bench::new(Mesh::new(&mut triangles), 32);
        let grid = Grid::build(&triangles);
        let albedo = Vec3::splat(0.85);
        let (field, work) = Field::bake(&bench, &grid, albedo, 32);
        assert!(work.collisions > 0);
        assert!(field.sample(Vec3::new(-0.5, -0.5, 0.), 1).is_none()); // torus hole
        let centre = Vec3::new(-0.5, 0.5, 0.);
        assert!(field.sample(centre, 1).unwrap().min_element() > 0.);
        for (i, &block) in field.cells.iter().enumerate() {
            assert!(block == 0 || grid.surface_free(i));
        }
        for probe in &field.light {
            assert!(probe.windows(2).all(|w| w[0].cmple(w[1]).all()));
        }
        let view =
            View { method: Default::default(), bench: &bench, grid: Some(&grid), albedo: Some(albedo), light: None };
        let (reference, a, _) = draw(&view, 96);
        let (cached, b, _) = draw(&View { light: Some(&field), ..view }, 96);
        assert!(b.light_lookups > 0 && b.secondary < a.secondary && b.collisions < a.collisions);
        assert_eq!(reference[0], cached[0]);
        assert!(cached.iter().all(|p| p.is_finite() && p.min_element() >= 0.));
        let mean = |rgb: &[Vec3]| rgb.iter().sum::<Vec3>() / rgb.len() as f32;
        assert!(mean(&reference).abs_diff_eq(mean(&cached), 0.01));
    }
}
