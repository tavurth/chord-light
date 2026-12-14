use super::*;

#[test]
fn packed_sky_patterns_preserve_coloured_relighting() {
    let grid = Grid::new(4, (0..64).map(|i| (i % 5) as f32 * 0.1));
    for albedo in [Vec3::splat(0.99), Vec3::new(0.2, 0.5, 0.8)] {
        let solver = Solver::new(&grid, 26, albedo, 8);
        let mut basis = [
            solver.incident(|d| Vec3::splat(0.41 + 0.38 * d.y)),
            solver.incident(|d| Vec3::splat(d.x.max(0.).powi(8))),
            solver.incident(|d| Vec3::splat((-d.z).max(0.).powi(8))),
            solver.incident(|_| Vec3::ONE),
        ];
        for coloured_sky in [false, true] {
            if coloured_sky {
                basis[0][5].z += 0.37;
            }
            // Exercise a partial final batch and both RGB fallback cases.
            let response = solver.bake_basis(basis.iter().cloned());
            let scalar = !coloured_sky && albedo.x == albedo.y;
            assert_eq!(response.bytes(), grid.active() * basis.len() * if scalar { 4 } else { 12 });
            for weights in
                [[Vec3::new(0.2, 0.7, 0.9), Vec3::new(3., 2., 1.), Vec3::new(0.1, 0.4, 0.6), Vec3::Y], [Vec3::ZERO; 4]]
            {
                let sky: Vec<Vec3> = (0..26).map(|i| basis.iter().zip(weights).map(|(b, w)| b[i] * w).sum()).collect();
                let direct = solver.solve(&sky);
                let mixed = response.relight(&weights);
                for (a, b) in direct.iter().zip(mixed) {
                    assert!(a.abs_diff_eq(b, 2e-6));
                }
            }
        }
    }
}

#[test]
fn quadrature_is_normalized_and_balanced() {
    for n in [6, 14, 26] {
        let dirs = directions(n);
        assert_eq!(dirs.len(), n);
        let mut sum = 0.;
        let mut first = Vec3::ZERO;
        let mut second = Vec3::ZERO;
        for d in dirs {
            let v = d.step.as_vec3().normalize();
            sum += d.weight;
            first += v * d.weight;
            second += v * v * d.weight;
        }
        assert!((sum - 1.).abs() < 1e-6);
        assert!(first.length() < 1e-6);
        assert!(second.abs_diff_eq(Vec3::splat(1. / 3.), 1e-6));
    }
}

// Dense reference in f64. Trace backwards from each receiver to the
// exterior for every direction, without packed IDs or shared sweeps.
fn reference(n: usize, sigma: &[f32], solver: &Solver, sky: &[Vec3]) -> Vec<Vec3> {
    use glam::DVec3;
    let mut last = vec![DVec3::ZERO; n.pow(3)];
    for _ in 0..solver.orders {
        last = (0..last.len())
            .map(|id| {
                if sigma[id] == 0. {
                    return DVec3::ZERO;
                }
                let origin = IVec3::new((id % n) as i32, (id / n % n) as i32, (id / n / n) as i32);
                let mut sum = DVec3::ZERO;
                for (stream, &light) in solver.streams.iter().zip(sky) {
                    let d = stream.direction;
                    let mut p = origin;
                    let mut gain = 1.;
                    let mut l = DVec3::ZERO;
                    while p.min_element() >= 0 && p.max_element() < n as i32 {
                        let i = p.x as usize + n * (p.y as usize + n * p.z as usize);
                        let length = d.step.as_dvec3().length() * if i == id { 0.5 } else { 1. };
                        let t = (-length * sigma[i] as f64).exp();
                        l += last[i] * gain * (1. - t);
                        gain *= t;
                        p -= d.step;
                    }
                    sum += (l + gain * light.as_dvec3()) * d.weight as f64;
                }
                sum * solver.albedo.as_dvec3()
            })
            .collect();
    }
    last.into_iter().zip(sigma).filter_map(|(v, &s)| (s > 0.).then(|| v.as_vec3())).collect()
}

#[test]
fn packed_and_reused_solutions_match_backward_rays() {
    let n = 5usize;
    let density: Vec<_> = (0..n.pow(3)).map(|i| ((i * 7) % 9) as f32 * 0.09).collect();
    let grid = Grid::new(n, density.iter().copied());
    for count in [6, 14, 26] {
        let solver = Solver::new(&grid, count, Vec3::new(0.42, 0.73, 0.89), 4);
        let response = solver.bake();
        for light in [
            solver.incident(|v| v + Vec3::ONE),
            solver.incident(|v| Vec3::splat(v.z.max(0.))),
            solver.incident(|_| Vec3::ZERO),
        ] {
            let expected = reference(n, &density, &solver, &light);
            for image in [solver.solve(&light), response.relight(&light)] {
                assert_eq!(expected.len(), image.len());
                for (a, &b) in image.iter().zip(&expected) {
                    assert!(a.abs_diff_eq(b, 2e-6), "{count} directions {a:?} {b:?}");
                }
            }
        }
    }
}

#[test]
fn scattering_crosses_columns_and_vacuum_gaps() {
    // Left cell sees the lamp. The other is shaded along Z but
    // receives an extra contribution along X on the second pass.
    let grid = |left: bool| Grid::new(3, (0..27).map(|i| if i == 14 || (left && i == 12) { 0.8 } else { 0. }));
    let sample = |g: &Grid, orders| {
        let s = Solver::new(g, 6, Vec3::ONE, orders);
        *s.solve(&s.incident(|v| Vec3::splat(v.z.max(0.)))).last().unwrap()
    };
    assert_eq!(sample(&grid(true), 1), sample(&grid(false), 1));
    assert!(sample(&grid(true), 2).x > sample(&grid(false), 2).x);
}
