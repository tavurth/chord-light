//! Compile one decision for a square of camera rays. Refine only
//! unresolved squares. Small independent roots keep workers local.
pub mod cornell;
pub mod glass;
pub mod mirrors;

pub mod projected;

mod volume;

use crate::shared::counts::Counts;
use crate::shared::film::{Camera, Tiles, TILE};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
pub(crate) use volume::{Plane, Volume};

use crate::scene::gallery::OFFSET;

// Record which branch actually produced each pixel. Colour and
// composite the diagnostic after timing the render.
#[derive(Clone, Copy)]
pub(crate) enum Coverage {
    Constant,
    Plane,
    Curved,
    Mixed,
}

impl Volume {
    fn perspective(camera: Camera, lo: Vec2, hi: Vec2) -> Self {
        let a = camera.vector(lo);
        let b = camera.vector(hi);
        Self { p: camera.eye, dp: Vec3::ZERO, d: (a + b) * 0.5, dd: (a - b).abs() * 0.5 + 0.000002 }
    }
}

pub(crate) trait Scene: Sync {
    type Plan: Copy;
    fn volume(&self, lo: Vec2, hi: Vec2) -> Volume;
    fn tiles(&self, size: usize) -> Tiles;
    fn classify(&self, volume: Volume, mask: &mut u32, stats: &mut Counts) -> Option<Self::Plan>;
    fn refine(&self, plan: &Option<Self::Plan>) -> bool {
        plan.is_none()
    }
    fn shade(&self, size: usize, i: usize, plan: Option<Self::Plan>, mask: u32, stats: &mut Counts) -> Vec3;
}

struct Band<'a, S> {
    scene: &'a S,
    size: usize,
    y0: usize,
    pixels: &'a mut [Vec3],
    coverage: &'a mut [Coverage],
    counts: Counts,
}

impl<S: Scene> Band<'_, S> {
    fn fill(&mut self, x: usize, y: usize, side: usize, mut mask: u32) {
        let end_x = (x + side).min(self.size);
        let end_y = (y + side).min(self.size);
        let volume = self.scene.volume(
            Vec2::new(x as f32, y as f32) / self.size as f32,
            Vec2::new(end_x as f32, end_y as f32) / self.size as f32,
        );
        self.counts.bundles += 1;
        let plan = self.scene.classify(volume, &mut mask, &mut self.counts);
        if side > 1 && self.scene.refine(&plan) {
            let half = side / 2;
            for row in [y, y + half] {
                for col in [x, x + half] {
                    if row < end_y && col < end_x {
                        self.fill(col, row, half, mask);
                    }
                }
            }
            return;
        }
        for row in y..end_y {
            for col in x..end_x {
                let i = row * self.size + col;
                let at = i - self.y0 * self.size;
                let before = self.counts;
                self.pixels[at] = self.scene.shade(self.size, i, plan, mask, &mut self.counts);
                self.coverage[at] = if self.counts.constant != before.constant {
                    Coverage::Constant
                } else if self.counts.plane != before.plane {
                    Coverage::Plane
                } else if self.counts.curved != before.curved {
                    Coverage::Curved
                } else {
                    Coverage::Mixed
                };
            }
        }
    }
}

pub(crate) fn draw(scene: &impl Scene, size: usize) -> (Vec<Vec3>, Counts, Vec<Coverage>) {
    draw_rows(scene, size, 0..size, || false)
}

// The interactive renderer delivers complete bands as they finish.
// Use global film coordinates so a band is identical to the same rows
// of an offline image, including the partial tiles at the far edges.
pub(crate) fn draw_rows(
    scene: &impl Scene,
    size: usize,
    rows: std::ops::Range<usize>,
    cancelled: impl Fn() -> bool + Sync,
) -> (Vec<Vec3>, Counts, Vec<Coverage>) {
    assert!(rows.start.is_multiple_of(TILE) && (rows.end == size || rows.end.is_multiple_of(TILE)) && rows.end <= size);
    let tiles = scene.tiles(size);
    let mut output = vec![Vec3::ZERO; size * rows.len()];
    let mut map = vec![Coverage::Mixed; size * rows.len()];
    let counts = output
        .par_chunks_mut(TILE * size)
        .zip(map.par_chunks_mut(TILE * size))
        .enumerate()
        .map(|(j, (pixels, coverage))| {
            let y0 = rows.start + j * TILE;
            let mut band = Band { scene, size, y0, pixels, coverage, counts: Counts::default() };
            for x in (0..size).step_by(TILE) {
                if cancelled() {
                    break;
                }
                band.fill(x, y0, TILE, tiles.mask(x, y0));
            }
            band.counts
        })
        .reduce(Counts::default, Counts::merge);
    (output, counts, map)
}
