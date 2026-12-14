//! The arena's two cumulative bitmaps per axis. Each bin stores WORDS
//! integer masks. Quantize conservatively before recording bounds.
use std::ops::{BitAnd, BitOrAssign};

/// One axis of a segment index. Assign one bit per object. Record its
/// bounds on each axis, accumulate once, then intersect the candidates
/// across axes before performing exact tests.
///
/// ```
/// let mut x = rayloom::EndpointMasks::<16, 4>::default();
/// x.record(2, 5, 0, 1);
/// x.record(5, 9, 3, 2);
/// x.accumulate();
/// assert_eq!(x.candidates(5, 5), [1, 0, 0, 2]);
/// assert_eq!(x.candidates(6, 8), [0, 0, 0, 2]);
/// ```
#[derive(Clone, Copy)]
pub struct EndpointMasks<const BINS: usize, const WORDS: usize, T = u32> {
    tables: [[[T; WORDS]; BINS]; 2],
}

impl<const B: usize, const W: usize, T: Copy + Default> Default for EndpointMasks<B, W, T> {
    fn default() -> Self {
        Self { tables: [[[T::default(); W]; B]; 2] }
    }
}

impl<const B: usize, const W: usize, T> EndpointMasks<B, W, T>
where
    T: Copy + BitOrAssign + BitAnd<Output = T>,
{
    /// Set endpoint bits for an inclusive span. Upper bins run backwards
    /// so the same forward scan works for both tables.
    #[inline]
    pub fn record(&mut self, first: usize, last: usize, word: usize, bits: T) {
        assert!(first <= last && last < B);
        self.tables[0][first][word] |= bits;
        self.tables[1][B - 1 - last][word] |= bits;
    }

    #[inline]
    pub fn accumulate(&mut self) {
        for table in &mut self.tables {
            for j in 1..B {
                for w in 0..W {
                    table[j][w] |= table[j - 1][w];
                }
            }
        }
    }

    /// Objects starting at or before the last bin and ending at or
    /// after the first bin. Both bins must lie in the index.
    #[inline]
    pub fn candidates(&self, first: usize, last: usize) -> [T; W] {
        let left = self.tables[0][last];
        let right = self.tables[1][B - 1 - first];
        std::array::from_fn(|w| left[w] & right[w])
    }

    /// GPU upload order, lower bins followed by reversed upper bins.
    pub fn rows(&self) -> &[[T; W]] {
        self.tables.as_flattened()
    }
}

#[test]
fn upload_is_two_forward_scans() {
    let mut index = EndpointMasks::<4, 1>::default();
    index.record(0, 1, 0, 1);
    index.record(2, 3, 0, 2);
    index.record(2, 2, 0, 4);
    index.accumulate();
    assert_eq!(index.rows(), &[[1], [1], [7], [7], [2], [6], [7], [7]]);
}
