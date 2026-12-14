//! Two counter-propagating streams on one chord. RGB channels are independent.
//! This is a transport model for layers, not a model of angular redistribution.
use glam::Vec3;

/// Reciprocal transmission, potentially different reflectance from either side.
/// Passive layers with loss or transmission have no perfectly trapped cavity.
#[derive(Clone, Copy)]
pub(crate) struct Layer {
    front: Vec3,
    back: Vec3,
    through: Vec3,
}

impl Layer {
    pub fn symmetric(reflect: Vec3, through: Vec3) -> Self {
        assert!(reflect.min_element() >= 0. && reflect.max_element() < 1.);
        assert!(through.min_element() >= 0. && (reflect + through).max_element() <= 1.);
        Self { front: reflect, back: reflect, through }
    }

    pub fn vacuum(self) -> bool {
        self.through == Vec3::ONE && self.front == Vec3::ZERO && self.back == Vec3::ZERO
    }

    pub fn apply(self, front: Vec3, back: Vec3) -> Vec3 {
        self.front * front + self.through * back
    }

    // Eliminate the two unknown intensities on the common boundary.
    // Every round trip multiplies by self.back * far.front.
    fn join(self, far: Self) -> (Self, Join) {
        let inverse = (Vec3::ONE - self.back * far.front).recip();
        let left = self.through * inverse;
        let right = far.through * inverse;
        let coupling = Join { left, right, left_return: left * far.front, right_return: right * self.back };
        let total = Self {
            front: self.front + left * far.front * self.through,
            back: far.back + right * self.back * far.through,
            through: left * far.through,
        };
        (total, coupling)
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Join {
    left: Vec3,
    right: Vec3,
    left_return: Vec3,
    right_return: Vec3,
}

// A balanced tree of n leaves has n-1 interior boundaries. Store each
// join at its split, so there is no padding or power-of-two requirement.
fn reduce(layers: &[Layer], joins: &mut [Join]) -> Layer {
    if layers.len() == 1 {
        return layers[0];
    }
    let mid = layers.len() / 2;
    let (a, rest) = joins.split_at_mut(mid - 1);
    let near = reduce(&layers[..mid], a);
    let far = reduce(&layers[mid..], &mut rest[1..]);
    let (total, coupling) = near.join(far);
    rest[0] = coupling;
    total
}

// Adjoint sweep. l and r say how much each outgoing stream contributes
// to the eye. Pass the weights down to both children, once per boundary.
fn distribute(joins: &[Join], gains: &mut [Vec3], l: Vec3, r: Vec3) {
    if joins.is_empty() {
        return;
    }
    let mid = (joins.len() - 1) / 2;
    let node = joins[mid];
    let left = l * node.left + r * node.right_return;
    let right = r * node.right + l * node.left_return;
    gains[mid] = left + right;
    let (near, rest) = gains.split_at_mut(mid);
    distribute(&joins[..mid], near, l, right);
    distribute(&joins[mid + 1..], &mut rest[1..], left, r);
}

/// Gain i maps equal emission in both directions between layers i and i+1
/// to front radiance. The tree is temporary. Independent sources add.
pub(crate) fn compile(layers: &[Layer], scratch: &mut [Join], gains: &mut [Vec3]) -> Layer {
    assert_eq!(layers.len(), gains.len() + 1);
    assert_eq!(scratch.len(), gains.len());
    let root = reduce(layers, scratch);
    distribute(scratch, gains, Vec3::ONE, Vec3::ZERO);
    root
}

/// Independent linear sweep. The suffix returns reflection * incident + source.
/// Inject a sheet after rank layers, including the light it sends away.
pub(crate) fn sweep(
    layers: impl DoubleEndedIterator<Item = Layer> + ExactSizeIterator,
    front: Vec3,
    back: Vec3,
    rank: usize,
    sheet: Vec3,
) -> Vec3 {
    assert!(rank <= layers.len());
    let mut reflection = Vec3::ZERO;
    let mut source = back;
    for (i, layer) in layers.enumerate().rev() {
        if i + 1 == rank {
            source += sheet * (Vec3::ONE + reflection);
        }
        let scale = layer.through / (Vec3::ONE - layer.back * reflection);
        source *= scale;
        reflection = layer.front + scale * reflection * layer.through;
    }
    if rank == 0 {
        source += sheet * (Vec3::ONE + reflection);
    }
    source + reflection * front
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_split_matches_independent_sweep() {
        for n in [1, 2, 3, 7, 16, 63, 128] {
            let layers: Vec<_> = (0..n)
                .map(|i| {
                    let r = Vec3::new(0.01, 0.25, 0.6) * ((i * 13 % 19) as f32 / 19.);
                    Layer::symmetric(r, Vec3::splat(0.98) - r)
                })
                .collect();
            let mut gains = vec![Vec3::ZERO; n - 1];
            let root = compile(&layers, &mut vec![Join::default(); n - 1], &mut gains);
            for (k, gain) in gains.into_iter().enumerate() {
                for (l, r, e) in [
                    (Vec3::ONE, Vec3::ZERO, Vec3::ZERO),
                    (Vec3::ZERO, Vec3::ONE, Vec3::ZERO),
                    (Vec3::ZERO, Vec3::ZERO, Vec3::ONE),
                    (Vec3::X, Vec3::Y, Vec3::Z),
                ] {
                    let actual = root.apply(l, r) + gain * e;
                    let expected = sweep(layers.iter().copied(), l, r, k + 1, e);
                    assert!(actual.abs_diff_eq(expected, 0.00001), "{n} {k} {actual} {expected}");
                }
            }
            if n == 1 {
                assert_eq!(root.apply(Vec3::ONE, Vec3::ONE), Vec3::splat(0.98));
            }
        }
    }

    #[test]
    fn cavity_sums_round_trips_and_preserves_energy() {
        let mirror = Layer::symmetric(Vec3::splat(0.875), Vec3::splat(0.125));
        let mut gains = [Vec3::ZERO];
        let root = compile(&[mirror, mirror], &mut [Join::default()], &mut gains);
        assert!(root.through.abs_diff_eq(Vec3::splat(1. / 15.), 1e-6));
        assert!(root.apply(Vec3::ONE, Vec3::ONE).abs_diff_eq(Vec3::ONE, 1e-6));
        assert!(gains[0].abs_diff_eq(Vec3::ONE, 1e-6));
    }
}
