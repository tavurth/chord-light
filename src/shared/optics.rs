//! Lossless dielectric interfaces. The normal points into the incident
//! medium. Air has index one. Split power with unpolarised Fresnel.
use glam::Vec3;

pub struct Split {
    pub reflected: Vec3,
    pub transmitted: Option<Vec3>,
    pub reflectance: f32,
}

pub fn split(d: Vec3, n: Vec3, from: f32, to: f32) -> Split {
    let reflected = d.reflect(n).normalize();
    if from == to {
        return Split { reflected, transmitted: Some(d), reflectance: 0. };
    }
    let c = (-d.dot(n)).clamp(0., 1.);
    let ratio = from / to;
    let s2 = ratio * ratio * (1. - c * c);
    if s2 >= 1. {
        return Split { reflected, transmitted: None, reflectance: 1. };
    }
    let out = (1. - s2).sqrt();
    let transmitted = (ratio * d + (ratio * c - out) * n).normalize();
    let rs = (from * c - to * out) / (from * c + to * out);
    let rp = (to * c - from * out) / (to * c + from * out);
    Split { reflected, transmitted: Some(transmitted), reflectance: 0.5 * (rs * rs + rp * rp) }
}

#[test]
fn normal_incidence_and_matched_media() {
    let a = split(Vec3::NEG_Z, Vec3::Z, 1., 1.5);
    assert!((a.reflectance - 0.04).abs() < 1e-6);
    assert_eq!(a.transmitted, Some(Vec3::NEG_Z));
    let d = Vec3::new(0.6, 0., -0.8);
    let b = split(d, Vec3::Z, 1., 1.);
    assert_eq!(b.reflectance, 0.);
    assert_eq!(b.transmitted, Some(d));
}

#[test]
fn snell_reversibility_and_total_internal_reflection() {
    let d = Vec3::new(0.6, 0., -0.8);
    let a = split(d, Vec3::Z, 1., 1.5);
    let t = a.transmitted.unwrap();
    assert!((t.x - 0.4).abs() < 1e-6);
    let reverse = split(-t, Vec3::NEG_Z, 1.5, 1.);
    assert!(reverse.transmitted.unwrap().abs_diff_eq(-d, 1e-6));
    assert!((reverse.reflectance - a.reflectance).abs() < 1e-6);
    let b = split(Vec3::new(0.8, 0., 0.6), Vec3::NEG_Z, 1.5, 1.);
    assert!(b.transmitted.is_none());
    assert_eq!(b.reflectance, 1.);
    assert!(b.reflected.z < 0.);
}
