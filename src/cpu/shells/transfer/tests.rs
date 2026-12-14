use super::*;
use crate::{
    cpu::shells::grid::Grid,
    scene::{mesh::Mesh, models::Model, shells::Bench},
};

#[test]
fn attenuated_cubic_matches_numerical_quadrature() {
    let rgb = std::array::from_fn(|k| Vec3::new((k % 3) as f32, (k * k % 7) as f32, (k == 5) as u8 as f32));
    let a = Vec3::new(0., 0.95, 0.13);
    let b = Vec3::new(0.9, 0.05, 1.);
    for depth in [0., 0.00001, 0.18, 0.4, 0.401, 1.2, 10.] {
        for (start, end) in [(a, b), (b, a)] {
            let value = cell(rgb, start, end - start, depth);
            let half = (end - start) * 0.5;
            let split = cell(rgb, start, half, depth * 0.5).then(cell(rgb, start + half, half, depth * 0.5));
            assert!((value.through - (-depth).exp()).abs() < 1e-6);
            assert!(split.source.abs_diff_eq(value.source, 2e-6));
            let mut sum = glam::DVec3::ZERO;
            let [a, b, c, d, e, f, g, h] = rgb.map(|p| p.as_dvec3());
            let n = 8192;
            for i in 0..n {
                let u = (i as f64 + 0.5) / n as f64;
                let [x, y, z] = start.as_dvec3().lerp(end.as_dvec3(), u).to_array();
                let light = a.lerp(b, x).lerp(c.lerp(d, x), y).lerp(e.lerp(f, x).lerp(g.lerp(h, x), y), z);
                sum += light * depth as f64 * (-u * depth as f64).exp();
            }
            assert!(value.source.abs_diff_eq((sum / n as f64).as_vec3(), 2e-6));
        }
    }
}

#[test]
fn grid_ties_partial_cells_and_reverse_rays() {
    let mut triangles = Model::fixtures().triangles().unwrap();
    let bench = Bench::new(Mesh::new(&mut triangles), 1);
    let grid = Grid::build(&triangles);
    let (field, _) = Field::bake(&bench, &grid, Vec3::ONE, 2);
    let medium = Medium::new(|p| if p.x < -0.5 { 2. } else { 4. });
    let middle = Vec3::new(-0.5, 0.5, 0.);
    for v in [Vec3::X, Vec3::Z, Vec3::ONE, Vec3::new(-1., 1., 0.)] {
        for d in [v.normalize(), -v.normalize()] {
            let s = Segment {
                ray: Ray { p: middle - d * 0.043, d },
                length: 0.086,
                used: 1,
                entry: NONE,
                exit: NONE,
                light: &field,
                medium: &medium,
            };
            let (tr, hit) = s.integrate(&mut Rng(42), None, &mut Counts::default());
            assert!(hit.is_none());
            let rate: f32 = if d.x == 0. { 4. } else { 3. };
            assert!((tr.through - (-rate * s.length).exp()).abs() < 2e-6);
        }
    }
}

#[test]
fn repeated_chord_replays_each_random_boundary_event() {
    let mut triangles = Model::fixtures().triangles().unwrap();
    let bench = Bench::new(Mesh::new(&mut triangles), 1);
    let grid = Grid::build(&triangles);
    let (field, _) = Field::bake(&bench, &grid, Vec3::ONE, 2);
    let ray = Ray { p: Vec3::new(-0.5, 0.5, 1.), d: Vec3::NEG_Z };
    let (entry, t) = bench.mesh.nearest(ray, false, NONE).unwrap();
    let ray = Ray { p: ray.at(t), ..ray };
    let (exit, length) = bench.mesh.nearest(ray, true, entry).unwrap();
    let s = Segment { ray, length, used: 1, entry, exit, light: &field, medium: &bench.field };
    let mut cache = Cache::default();
    let mut stats = Counts::default();
    let mut events = 0;
    for i in 0..512 {
        let (a, p) = s.integrate(&mut Rng(i), None, &mut Counts::default());
        let (b, q) = s.integrate(&mut Rng(i), Some(&mut cache), &mut stats);
        assert_eq!((a.source, a.through, p), (b.source, b.through, q));
        events += usize::from(p.is_some());
    }
    assert!(events > 0 && events < 512);
    assert_eq!(stats.transfer_hits, 511);
    for changed in [
        Segment { used: 2, ..s },
        Segment { exit: NONE, ..s },
        Segment { ray: Ray { p: ray.p + Vec3::X / SCALE, ..ray }, ..s },
    ] {
        assert!(cache.find(&changed).is_none());
    }
}
