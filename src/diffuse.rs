//! Finite-depth diffuse transport with a single specular detour.
//! Keep packed addresses, emissive hits and sample generation in the caller.

use std::ops::{AddAssign, Mul};

/// Destination of a sampled ray, after resolving scene-specific intersections.
pub enum Link {
    /// No diffuse return. Count this sample in the caller's normalization.
    Escape,
    /// Read one bounce back.
    Diffuse(usize),
    /// Read two bounces back and apply the mirror reflectance.
    Reflected(usize),
}

/// Sum one receiver's equal-weight samples in input order. Apply albedo
/// and divide by the original sample count afterwards, preserving rounding.
/// T can be scalar or component-wise RGB and its default must be black.
/// Panics if a sampled address is outside the corresponding pass.
#[inline]
pub fn gather<T>(links: impl IntoIterator<Item = Link>, previous: &[T], older: &[T], mirror: T) -> T
where
    T: Copy + Default + AddAssign + Mul<Output = T>,
{
    let mut sum = T::default();
    for link in links {
        match link {
            Link::Escape => continue,
            Link::Diffuse(i) => sum += previous[i],
            Link::Reflected(i) => sum += mirror * older[i],
        }
    }
    sum
}

#[test]
fn reflection_consumes_two_hits() {
    use Link::*;
    let links = [Diffuse(0), Escape, Reflected(1), Diffuse(0)];
    assert_eq!(gather(links, &[2., 99.], &[99., 6.], 0.5), 7.);
}
