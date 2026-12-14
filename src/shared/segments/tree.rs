//! A node's word addresses up to 32 local items. Branch items represent
//! subtrees, leaf items map back to the caller's original object IDs.
use super::Segments;
use glam::Vec3;

type Object = (usize, Vec3, Vec3);

pub(crate) struct Tree {
    grid: Segments<1>,
    items: Items,
}

enum Items {
    Objects(Vec<usize>),
    Children(Vec<Tree>),
}

impl Tree {
    pub fn build(objects: impl IntoIterator<Item = Object>) -> Self {
        Self::partition(&mut objects.into_iter().collect::<Vec<_>>())
    }

    fn partition(objects: &mut [Object]) -> Self {
        if objects.len() <= 32 {
            return Self {
                grid: Segments::fit(objects.iter().enumerate().map(|(i, &(_, p, r))| (i, p, r))),
                items: Items::Objects(objects.iter().map(|o| o.0).collect()),
            };
        }
        // Equal populations give denser regions smaller cells. Recompute
        // the longest axis in each partition, even for a flat scene.
        let mut children = Vec::new();
        Self::split(objects, 32, &mut children);
        let grid = Segments::fit(children.iter().enumerate().map(|(i, child)| (i, child.grid.centre, child.grid.half)));
        Self { grid, items: Items::Children(children) }
    }

    fn split(objects: &mut [Object], slots: usize, children: &mut Vec<Tree>) {
        if slots == 1 || objects.len() <= 32 {
            children.push(Self::partition(objects));
            return;
        }
        let mut lo = objects[0].1;
        let mut hi = lo;
        for &(_, p, _) in objects.iter() {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let span = hi - lo;
        let axis = if span.x >= span.y.max(span.z) {
            0
        } else if span.y >= span.z {
            1
        } else {
            2
        };
        let mid = objects.len() / 2;
        objects.select_nth_unstable_by(mid, |a, b| a.1[axis].total_cmp(&b.1[axis]).then(a.0.cmp(&b.0)));
        let (left, right) = objects.split_at_mut(mid);
        Self::split(left, slots / 2, children);
        Self::split(right, slots / 2, children);
    }

    /// Enumerate a conservative set without a world-sized bitset. The
    /// caller tests the actual shapes and resolves ties by original ID.
    pub fn visit(&self, a: Vec3, b: Vec3, visit: &mut impl FnMut(usize)) {
        let mut bits = self.grid.candidates(a, b)[0];
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            match &self.items {
                Items::Objects(ids) => visit(ids[i]),
                Items::Children(children) => children[i].visit(a, b, visit),
            }
        }
    }
}

#[test]
fn arbitrary_bounds_match_exhaustive_overlap() {
    use crate::rng::Rng;
    let mut rng = Rng(1761);
    let mut random = || Vec3::new(rng.next(), rng.next(), rng.next()) * 2. - Vec3::ONE;
    for n in [0, 1, 32, 33, 1024, 4097] {
        let objects: Vec<_> = (0..n)
            .map(|i| {
                let cluster = Vec3::new((i % 7) as f32 * 10000., -30., 0.);
                let p = cluster + random() * Vec3::new(6., 0.01, 30.);
                let extent = if i % 9 == 0 { Vec3::ZERO } else { random().abs() * Vec3::new(0.1, 0.01, 2.) };
                (i * 17 + 5, p, extent)
            })
            .collect();
        let tree = Tree::build(objects.iter().copied());
        let mut candidates = vec![false; n];
        let mut visits = 0;
        for j in 0..256 {
            let (_, p, r) = objects.get(j % n.max(1)).copied().unwrap_or((0, Vec3::ZERO, Vec3::ZERO));
            let a = p - r;
            let b = match j % 4 {
                0 => a,
                1 => a + Vec3::Z * 500.,
                2 => a + random() * 1e5,
                _ => a + random(),
            };
            candidates.fill(false);
            tree.visit(a, b, &mut |id| {
                let i = (id - 5) / 17;
                assert!(!candidates[i]);
                candidates[i] = true;
                visits += 1;
            });
            for (i, &(_, centre, half)) in objects.iter().enumerate() {
                let overlap = (centre - half).cmple(a.max(b)).all() && (centre + half).cmpge(a.min(b)).all();
                assert!(!overlap || candidates[i], "lost object {i} in query {j} of {n}");
            }
        }
        if n > 1024 {
            assert!(visits < n * 256 / 2);
        }
    }
}
