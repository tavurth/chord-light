//! Trace independent camera rays through the BVH with no cached light.
use crate::{
    shared::counts::Counts,
    shared::shells::{Step, View},
};
use glam::Vec3;
use rayon::prelude::*;

#[cfg(feature = "gpu")]
pub(crate) fn render_rows(
    bench: &crate::scene::shells::Bench,
    size: usize,
    rows: std::ops::Range<usize>,
    cancelled: impl Fn() -> bool + Sync,
) -> Vec<Vec3> {
    View {
        bench,
        method: crate::cpu::shells::transfer::Method::Sample,
        grid: None,
        albedo: Some(crate::scene::shells::JADE),
        light: None,
    }
    .scalar_rows(size, rows, cancelled)
}

impl View<'_> {
    pub(crate) fn scalar(&self, size: usize) -> Vec<Vec3> {
        self.scalar_rows(size, 0..size, || false)
    }

    fn scalar_rows(&self, size: usize, rows: std::ops::Range<usize>, cancelled: impl Fn() -> bool + Sync) -> Vec<Vec3> {
        (rows.start * size..rows.end * size)
            .into_par_iter()
            .map(
                |i| {
                    if cancelled() {
                        Vec3::ZERO
                    } else {
                        self.pixel(size, i, &[Step::Search; 7], &mut Counts::default())
                    }
                },
            )
            .collect()
    }
}
