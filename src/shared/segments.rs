//! Conservative segment queries over axis-aligned bounds. A bit represents
//! an object ID, including holes left by removed objects. Rows are also the
//! upload format for the arena. Off-grid coordinates saturate at either end.
use glam::Vec3;
#[cfg(not(target_arch = "wasm32"))]
#[path = "segments/tree.rs"]
mod tree;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use tree::Tree;

pub(crate) const BINS: usize = 16;
pub(crate) const ROWS: usize = 6 * BINS;

pub(crate) struct Segments<const WORDS: usize> {
    pub rows: [[u32; WORDS]; ROWS],
    pub centre: Vec3,
    pub half: Vec3,
    #[cfg(not(target_arch = "wasm32"))]
    scale: Vec3,
}

fn bucket(x: f32) -> usize {
    ((BINS as f32 * 0.5 + x) as usize).min(BINS - 1)
}

impl<const WORDS: usize> Segments<WORDS> {
    /// Fit the grid to the occupied bounds. Each leaf keeps its own scale
    /// so a remote cluster does not set the bin width for the whole scene.
    pub fn fit(objects: impl Iterator<Item = (usize, Vec3, Vec3)> + Clone) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for (_, p, r) in objects.clone() {
            lo = lo.min(p - r);
            hi = hi.max(p + r);
        }
        if !lo.is_finite() {
            return Self::build(Vec3::ONE, std::iter::empty());
        }
        let centre = lo * 0.5 + hi * 0.5;
        let half = (hi - centre).max(centre - lo).max(Vec3::splat(0.0001));
        let mut grid = Self::build(half, objects.map(|(id, p, r)| (id, p - centre, r)));
        grid.centre = centre;
        grid
    }

    /// The resolution covers [-half, half]. Objects may extend outside it.
    /// Supply (id, centre, half extents) in one coordinate system.
    pub fn build(half: Vec3, objects: impl IntoIterator<Item = (usize, Vec3, Vec3)>) -> Self {
        assert!(half.is_finite() && half.min_element() > 0.);
        let scale = (BINS as f32 * 0.5) / half;
        let mut rows = [[0u32; WORDS]; ROWS];
        for (id, centre, extent) in objects {
            debug_assert!(extent.min_element() >= 0.);
            // Round outwards across a bucket edge despite CPU/GPU rounding.
            let pad = half * 0.00015;
            let lo = (centre - extent - pad) * scale;
            let hi = (centre + extent + pad) * scale;
            for axis in 0..3 {
                let offset = axis * 2 * BINS;
                rows[offset + bucket(lo[axis])][id / 32] |= 1 << (id % 32);
                rows[offset + 2 * BINS - 1 - bucket(hi[axis])][id / 32] |= 1 << (id % 32);
            }
        }
        // Each axis has two prefix scans. Reverse the upper endpoints so
        // both scans grow in memory order. Equality retains touching bounds.
        for row in rows.chunks_exact_mut(BINS) {
            for j in 1..BINS {
                for w in 0..WORDS {
                    row[j][w] |= row[j - 1][w];
                }
            }
        }
        Self {
            rows,
            centre: Vec3::ZERO,
            half,
            #[cfg(not(target_arch = "wasm32"))]
            scale,
        }
    }

    /// The segment is inside its endpoint box. Every real hit must overlap
    /// the box along all three axes. Survivors still require intersection.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn candidates(&self, a: Vec3, b: Vec3) -> [u32; WORDS] {
        let lo = (a.min(b) - self.centre) * self.scale;
        let hi = (a.max(b) - self.centre) * self.scale;
        let mut result = [u32::MAX; WORDS];
        for axis in 0..3 {
            let offset = axis * 2 * BINS;
            let left = &self.rows[offset + bucket(hi[axis])];
            let right = &self.rows[offset + 2 * BINS - 1 - bucket(lo[axis])];
            for w in 0..WORDS {
                result[w] &= left[w] & right[w];
            }
        }
        result
    }
}

#[test]
fn masks_keep_contacts_across_bins_and_word_boundaries() {
    let half = Vec3::new(8., 7., 9.);
    let extent = Vec3::new(0.5, 0.375, 0.125);
    for step in -10..=10 {
        let edge = half * (step as f32 / 8.);
        let ids = [0, 31, 32, 127, 128, 255];
        let masks = Segments::<8>::build(half, ids.map(|id| (id, edge + extent, extent)));
        for end in [edge, edge - half, edge + half, edge.with_z(45.)] {
            let words = masks.candidates(edge, end);
            assert_eq!(words, masks.candidates(end, edge));
            assert_eq!(words.iter().map(|w| w.count_ones()).sum::<u32>(), ids.len() as u32);
            for id in ids {
                assert_ne!(words[id / 32] & (1 << (id % 32)), 0);
            }
        }
    }
    let masks = Segments::<1>::build(half, [(0, Vec3::ZERO, extent)]);
    for axis in Vec3::AXES {
        assert_eq!(masks.candidates(axis * 3., axis * 5.), [0]);
        assert_eq!(masks.candidates(-axis * 3., axis * 5.), [1]);
    }
}
