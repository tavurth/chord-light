//! Selene, an original bust modelled in voxel units. Y is up and the face
//! looks down -Z. Run once with the path of the desired R8 volume.
use glam::{vec2, vec3, Vec3};
use rayon::prelude::*;
use std::error::Error;

const N: usize = 128;

// Polynomial smooth union. Negating both operands gives a rounded cut.
fn join(a: f32, b: f32, width: f32) -> f32 {
    let overlap = (width - (a - b).abs()).max(0.);
    a.min(b) - overlap * overlap / (4. * width)
}

fn oval(p: Vec3, centre: Vec3, radii: Vec3) -> f32 {
    let d = (p - centre).abs();
    // Two lower bounds outside. The box keeps the ends of flat shapes
    // from inflating when they blend into the surrounding stone.
    let scaled = ((d / radii).length() - 1.) * radii.min_element();
    scaled.max((d - radii).max_element())
}

fn rod(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let axis = b - a;
    let t = ((p - a).dot(axis) / axis.length_squared()).clamp(0., 1.);
    p.distance(a + axis * t) - r
}

fn face(p: Vec3) -> f32 {
    let e = |x, y, z, a, b, c| oval(p, vec3(x, y, z), vec3(a, b, c));
    let mut d = e(0., 29., 1., 19., 24., 21.);
    d = join(d, e(0., 25., -7., 17., 20., 14.), 4.);
    d = join(d, e(0., 10., -11., 9., 6., 7.), 5.);
    d = join(d, rod(p, vec3(4., 10., -9.), vec3(11., 17., -1.), 6.), 3.);
    d = join(d, e(10., 21., -12., 6., 6., 6.5), 3.);
    d = join(d, e(18., 23., 0., 3.5, 6.4, 4.), 1.8);
    d = -join(-d, e(21., 24., 0., 1.8, 4., 2.2), 0.8);

    // Recessed eye, upper lid and a small hollow for the iris.
    d = join(d, rod(p, vec3(3., 30., -19.), vec3(12., 31., -15.), 2.8), 2.);
    d = -join(-d, e(7., 26., -21., 6.4, 4.1, 5.8), 1.);
    let eye = vec3(p.x - 7., p.y - 26., p.z + 17.5 - 0.32 * (p.x - 7.));
    d = join(d, oval(eye, Vec3::ZERO, vec3(4.8, 2.25, 2.8)), 0.65);
    let lid = 1.95 - 0.085 * eye.x * eye.x;
    d = join(d, vec2(eye.y - lid, eye.z + 1.55).length().max(eye.x.abs() - 4.) - 0.88, 0.4);
    d = d.max(1.22 - eye.distance(vec3(-0.3, 0., -3.1)));

    // Bridge, tip, wings and nostrils.
    d = join(d, rod(p, vec3(0., 31., -19.), vec3(0., 19., -24.), 2.35), 1.8);
    d = join(d, e(2.65, 18.7, -21., 2.45, 1.95, 2.8), 1.);
    d = d.max(-e(2.35, 17., -23., 1.1, 1.15, 1.45));
    d = join(d, e(0., 14., -15.5, 7.8, 4.6, 4.3), 2.);
    d = join(d, e(1.7, 14.5, -19.5, 4.25, 1.35, 1.95), 0.65);
    d = join(d, e(0., 12.4, -19., 5.2, 1.5, 2.05), 0.55);
    d.max(-e(0., 13.55, -21., 6., 0.74, 1.55))
}

fn crown(p: Vec3) -> f32 {
    let mut d = oval(p, vec3(0., 32., 7.), vec3(22., 22., 21.));
    d = join(d, oval(p, vec3(0., 37., 26.), vec3(14., 13., 12.)), 4.);
    // Each swept lock starts at the parting and ends behind the ear.
    for i in 0..4 {
        let t = i as f32;
        let a = vec3(0., 39. + 4.1 * t, -16. + 4. * t);
        let b = vec3(13., 38. + 3. * t, -14. + 3.5 * t);
        let c = vec3(18.5 + t, 31. + 2.9 * t, -5. + 3.5 * t);
        let end = vec3(16. + t, 21. + 4.2 * t, 14. + 2. * t);
        let lock = rod(p, a, b, 4.6).min(rod(p, b, c, 4.6)).min(rod(p, c, end, 4.6));
        d = join(d, lock, 1.6);
    }
    for i in 0..3 {
        let t = i as f32;
        d = join(d, rod(p, vec3(16. - 4. * t, 23., 11. + 4. * t), vec3(14. - 3. * t, 3., 14. + t), 4.1), 1.8);
    }
    let arc = vec2(p.x, p.z).length();
    let band = vec2(arc - 20., p.y - 40. + 0.26 * p.x).length() - 2.3;
    d = d.min(band);
    let gem = oval(p, vec3(0., 40., -21.), vec3(4., 6., 2.6));
    d.min(gem)
}

fn body(p: Vec3) -> f32 {
    let mut d = rod(p, vec3(0., 13., 3.), vec3(0., -17., 1.), 12.5);
    d = join(d, oval(p, vec3(0., -26., 0.), vec3(41., 17., 21.)), 7.);
    d = join(d, rod(p, vec3(6., -10., 3.), vec3(32., -21., 2.), 10.), 5.);
    // Nested folds sweep over the shoulders and meet on the chest.
    for i in 0..3 {
        let t = i as f32;
        let a = vec3(0., -22. - 6. * t, -20.5 + 0.55 * t);
        let b = vec3(20. + 3. * t, -14. - 5. * t, -15.5);
        let c = vec3(23. + 5. * t, -12. - 3. * t, 1.);
        d = join(d, rod(p, a, b, 3.25).min(rod(p, b, c, 3.25)), 1.75);
    }
    let r = vec2(p.x, p.z).length();
    let disc = |y: f32, radius: f32, h: f32| {
        let q = vec2(r - radius, (p.y - y).abs() - h);
        q.max(glam::Vec2::ZERO).length() + q.max_element().min(0.) - 1.
    };
    let base = disc(-54., 29., 2.6).min(disc(-47., 22., 6.)).min(disc(-41., 25., 1.5));
    join(d, base, 2.)
}

fn distance(p: Vec3) -> f32 {
    let p = p.with_x(p.x.abs());
    let head = join(face(p), crown(p), 1.4);
    join(head, body(p), 2.)
}

fn field() -> Vec<u8> {
    (0..N * N * N)
        .into_par_iter()
        .map(|i| {
            let p = vec3((i % N) as f32, (i / N % N) as f32, (i / N / N) as f32) - 63.5;
            let d = distance(p);
            assert!(d.is_finite());
            assert!(d > 0. || p.length() < 0.63 * N as f32);
            (127.5 + 8. * d).round() as u8
        })
        .collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [path] = args.as_slice() else { return Err("expected OUTPUT.sdf".into()) };
    std::fs::write(path, field())?;
    Ok(())
}
