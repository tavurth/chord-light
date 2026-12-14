use glam::{Vec2, Vec3};
pub(crate) const PITCH: f32 = 2. / 3.;

pub(crate) fn origin(uv: Vec2) -> Vec3 {
    Vec3::new(2. * uv.x - 1., 1. - 2. * uv.y, 1.)
}

// Emissive calibration chart and two strip lights on the camera side.
pub(crate) fn studio(p: Vec3, d: Vec3) -> Vec3 {
    if d.z >= 0. {
        let mut rgb = Vec3::new(0.025, 0.04, 0.085) * (0.7 + 0.6 * d.y);
        if (d.x + 0.45).abs() < 0.12 && (d.y - 0.54).abs() < 0.27 {
            rgb += Vec3::splat(8.);
        }
        if (d.x - 0.7).abs() < 0.048 && d.y.abs() < 0.53 {
            rgb += Vec3::new(2., 3.8, 5.);
        }
        return rgb;
    }
    let uv = (p + ((-0.75 - p.z) / d.z) * d).truncate() / PITCH;
    let q = uv - uv.round();
    let grid = (q * 8. + 0.5).floor();
    let edge = (q * 8. - grid).abs().max_element();
    let dark = Vec3::new(0.016, 0.03, 0.059);
    let light = Vec3::new(0.106, 0.21, 0.33);
    let mut rgb = if (grid.x + grid.y) as i32 & 1 == 0 { dark } else { light };
    if edge > 0.48 {
        rgb *= 0.45;
    }
    if (q.x + 0.134).abs() < 0.021 {
        rgb = Vec3::new(0.015, 1.26, 1.95);
    }
    if (q.y - 0.114).abs() < 0.023 {
        rgb = Vec3::new(2.7, 0.51, 0.056);
    }
    if (q.length() - 0.309).abs() < 0.006 {
        rgb = Vec3::splat(1.7);
    }
    rgb
}
