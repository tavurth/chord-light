//! Camera, medium and studio shared by the three shell renderers.
use super::{medium::Medium, mesh::Mesh, studio::studio};
use crate::shared::{sampling::halton, shells::Ray};
use glam::{Vec2, Vec3};
use std::sync::Arc;

pub(crate) const IOR: f32 = 1.46;
// Broad studio lights give scanned surfaces a readable silhouette.
// The background is on a plane behind the entire normalised mesh.
pub(crate) fn softboxes(ray: Ray) -> Vec3 {
    let d = ray.d;
    let key = d.dot(Vec3::new(-0.65, 0.60, 0.47).normalize()).max(0.);
    let rim = d.dot(Vec3::new(0.8, 0.35, -0.49).normalize()).max(0.);
    let mut rgb = Vec3::new(1.5, 1.32, 1.12) * key.powi(6) + Vec3::new(1.1, 1.55, 2.2) * rim.powi(12);
    rgb += Vec3::splat(0.016 + 0.12 * (d.y + 0.35).max(0.));
    if d.z < 0. {
        let xy = ray.at((-1.2 - ray.p.z) / d.z).truncate();
        let halo = (1. + (xy - Vec2::new(-0.4, 0.1)).length_squared()).recip();
        rgb = rgb * (1. + d.z) + Vec3::new(0.019, 0.032, 0.052) * halo;
        // A narrow amber strip sits out of direct view on the left.
        if (xy.x + 1.5).abs() < 0.16 && xy.y.abs() < 1.8 {
            rgb += Vec3::new(1.7, 0.66, 0.21);
        }
    }
    rgb
}

#[derive(Clone)]
pub(crate) struct Bench {
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) field: Arc<Medium>,
    pub(crate) film: Vec<Vec2>,
    pub(crate) lighting: fn(Ray) -> Vec3,
    pub(crate) camera: Option<glam::Mat3>,
}

impl Bench {
    pub(crate) fn camera_ray(&self, p: Vec3) -> Ray {
        match self.camera {
            // Launch outside the bounding sphere at every orbit angle.
            Some(frame) => Ray { p: frame * (p + Vec3::Z), d: -frame.z_axis },
            None => Ray { p, d: Vec3::NEG_Z },
        }
    }

    pub(crate) fn new(mesh: Mesh, samples: u32) -> Self {
        // Bands of suspended particles. Both participating materials
        // use exactly this extinction, in inverse scene units.
        let field = Medium::new(|p| {
            let h = p.y + 0.10 * (6. * p.x + 2. * p.z).sin();
            1.5 + 4.5 * (0.5 + 0.5 * (14. * h).cos()).powi(2)
        });
        let film = (1..=samples).map(|i| Vec2::new(halton(i, 2), halton(i, 3))).collect();
        Self {
            mesh: Arc::new(mesh),
            field: Arc::new(field),
            film,
            camera: None,
            lighting: |r| studio(r.p * (2. / 3.), r.d),
        }
    }
}

pub(crate) const JADE: Vec3 = Vec3::new(0.63, 0.94, 0.85);
