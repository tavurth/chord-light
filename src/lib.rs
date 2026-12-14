//! Scene-independent CPU light transport. Disable default features to
//! build the library without the research scenes or their dependencies.
#![forbid(unsafe_code)]

pub mod diffuse;
mod endpoints;
pub use endpoints::EndpointMasks;

use std::ops::{Add, Mul};

/// Binding-free WGSL functions for two independent lighting responses
/// (`rayloom_pair`) and front-to-back composition (`rayloom_over`).
pub const TRANSPORT_WGSL: &str = include_str!("transport.wgsl");

/// Evaluate one interval with an integrated source and remaining transmission.
/// Transmission can be scalar or coloured. Apply coverage before calling.
///
/// ```
/// assert_eq!(rayloom::over(0.25, 0.5, 4.0), 2.25);
/// ```
#[inline]
pub fn over<T, G>(source: T, gain: G, background: T) -> T
where
    G: Mul<T, Output = T>,
    T: Add<Output = T>,
{
    source + gain * background
}

/// Combine responses to independent unit sources in linear light.
/// Each response and its source occupy the same slot. Products are
/// added from left to right. An empty set returns the default (black).
/// Scalars and component-wise RGB vectors both work.
///
/// A beam with half visibility and a quarter of the open sky:
/// ```
/// assert_eq!(rayloom::relight([0.5, 0.25], [8.0, 2.0]), 4.5);
/// ```
#[inline]
pub fn relight<T, S, const N: usize>(responses: [T; N], sources: [S; N]) -> T
where
    T: Mul<S, Output = T> + Add<Output = T> + Default,
{
    responses.into_iter().zip(sources).map(|(r, s)| r * s).reduce(|a, b| a + b).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::relight;

    #[test]
    fn sun_and_sky_can_change_independently() {
        let response = [0.5, 0.25];
        for (lamps, expected) in [([0., 0.], 0.), ([8., 0.], 4.), ([0., 2.], 0.5), ([8., 2.], 4.5)] {
            assert_eq!(relight(response, lamps), expected);
        }
    }

    #[test]
    fn preserve_source_order_even_when_values_differ_in_scale() {
        let result = relight([1_f32; 4], [16_777_216., 1., 1., 1.]);
        assert_eq!(result, 16_777_216.);
    }
}
