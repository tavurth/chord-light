//! Polished conductors use an RGB normal-incidence reflectance. A rough
//! conductor samples one visible GGX microfacet per incident path.
use glam::{Vec2, Vec3};

fn fresnel(f0: Vec3, cosine: f32) -> Vec3 {
    f0 + (Vec3::ONE - f0) * (1. - cosine.clamp(0., 1.)).powi(5)
}

pub fn bounce(d: &mut Vec3, n: Vec3, f0: Vec3, alpha: f32, sample: impl FnOnce() -> Vec2) -> Option<Vec3> {
    let view = -*d;
    let nv = n.dot(view);
    if alpha == 0. {
        *d = d.reflect(n).normalize();
        return Some(fresnel(f0, nv));
    }

    // Stretch the view into the isotropic hemisphere. A uniform point
    // on the spherical cap above -dot(n,v) gives a visible half vector
    // when added to v. Undo the stretch before reflecting.
    let v = (alpha * view + ((1. - alpha) * nv) * n).normalize();
    let uv = sample();
    let z = 1. - uv.x * (1. + n.dot(v));
    let (s, c) = (std::f32::consts::TAU * uv.y).sin_cos();
    let u = n.any_orthonormal_vector();
    let cap = z * n + (1. - z * z).max(0.).sqrt() * (c * u + s * n.cross(u));
    let m = v + cap;
    let h = (alpha * m + ((1. - alpha) * m.dot(n)) * n).try_normalize()?;
    *d = d.reflect(h).normalize();
    let nl = n.dot(*d);
    if nl <= 0. {
        return None;
    }
    // With visible normals only the outgoing Smith masking factor remains.
    let g = 2. * nl / (nl + (nl * nl + alpha * alpha * (1. - nl * nl)).sqrt());
    Some(fresnel(f0, view.dot(h)) * g)
}

#[test]
fn grazing_metal_brightens_and_rough_reflections_conserve_energy() {
    let gold = Vec3::new(0.97, 0.55, 0.20);
    assert_eq!(fresnel(gold, 1.), gold);
    assert_eq!(fresnel(gold, 0.), Vec3::ONE);
    for j in 1..=1024 {
        let mut d = Vec3::new(1., 0., -0.08).normalize();
        let gain = bounce(&mut d, Vec3::Z, gold, 0.2, || {
            Vec2::new(crate::shared::sampling::halton(j, 2), crate::shared::sampling::halton(j, 3))
        });
        if let Some(g) = gain {
            assert!(d.z > 0. && d.is_normalized());
            assert!(g.min_element() >= 0. && g.max_element() <= 1.);
        }
    }
}
