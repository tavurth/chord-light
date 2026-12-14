//! Rotate an environment and an orthographic camera independently.
//! Measure light transport separately from drawing the lit volume.
use super::strip::{self, Caption, Shot};
use super::volume_camera::{self, SIDE};
use crate::cpu::streams::{Grid, Solver};
use glam::{Mat3, Vec3, Vec4};
use std::{error::Error, fmt::Write, path::Path, time::Instant};

const ORDERS: usize = 6;
const ALBEDO: Vec3 = Vec3::new(0.48, 0.94, 0.85);

fn sky(d: Vec3, angle: f32) -> Vec3 {
    let key = Mat3::from_rotation_y(angle) * Vec3::new(-0.75, 0.6, -0.45).normalize();
    let rim = Vec3::new(0.65, 0.25, 0.8).normalize();
    Vec3::new(0.04, 0.06, 0.11)
        + Vec3::new(5.5, 4.8, 3.7) * d.dot(key).max(0.).powi(4)
        + Vec3::new(2.2, 3.5, 5.9) * d.dot(rim).max(0.).powi(6)
}

// One sample per voxel length, with trilinear reconstruction. Camera
// rotations change only this pass. Capture the full rotated box depth.
fn camera(data: &[Vec4], size: usize, angle: f32) -> Vec<Vec3> {
    let rot = Mat3::from_rotation_y(angle);
    let mid = (SIDE - 1) as f32 * 0.5;
    let stride = SIDE as f32 / size as f32;
    let background = Vec3::new(0.009, 0.016, 0.035);
    let depth = (mid * 2f32.sqrt()).ceil() as i32;
    volume_camera::render(
        data,
        size,
        rot.z_axis,
        depth,
        |i, j| {
            let x = (i as f32 + 0.5) * stride - SIDE as f32 * 0.5;
            let y = SIDE as f32 * 0.5 - (j as f32 + 0.5) * stride;
            rot * Vec3::new(x, y, 0.) + mid
        },
        |_| background,
    )
}

pub(super) fn error(a: &[Vec3], b: &[Vec3]) -> (f64, f32) {
    assert_eq!(a.len(), b.len());
    let mut s = 0.;
    let mut peak = 0f32;
    for (u, v) in a.iter().zip(b) {
        let e = *u - *v;
        assert!(e.is_finite());
        peak = peak.max(e.abs().max_element());
        s += e.as_dvec3().length_squared();
    }
    ((s / (3 * a.len()) as f64).sqrt(), peak)
}

pub(super) fn timed<T>(f: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let result = f();
    (result, start.elapsed().as_secs_f64() * 1e3)
}

fn run_one(grid: &Grid, name: &str, out: &Path, size: usize, n: usize) -> Result<Shot, Box<dyn Error>> {
    let (solver, setup) = timed(|| Solver::new(grid, n, ALBEDO, ORDERS));
    let (response, bake) = timed(|| solver.bake());
    let mut log = String::from("angle_rad,solve_ms,relight_ms,field_rmse,field_peak\n");
    let mut full = [0.; 5];
    let mut fast = [0.; 5];
    let mut worst = 0f64;
    let mut peak = 0f32;
    let mut panels = Vec::new();
    for j in 0..6 {
        let angle = (j as f32 - 3.) * 0.63;
        let input = solver.incident(|d| sky(d, angle));
        let solve = || timed(|| solver.solve(&input));
        let lookup = || timed(|| response.relight(&input));
        let ((a, ms), (b, read)) = if j % 2 == 0 {
            (solve(), lookup())
        } else {
            let b = lookup();
            (solve(), b)
        };
        let (rms, max) = error(&a, &b);
        worst = worst.max(rms);
        peak = peak.max(max);
        if j == 0 {
            continue;
        }
        full[j - 1] = ms;
        fast[j - 1] = read;
        writeln!(log, "{angle},{ms:.6},{read:.6},{rms:.10},{max:.10}")?;
        if j == 3 {
            let reference = grid.rgba(&a);
            let (lit, upload) = timed(|| grid.rgba(&b));
            let mut camera_ms = [0.; 5];
            let mut image_error = 0f64;
            for (i, view) in [-0.78, -0.39, 0., 0.39, 0.78].into_iter().enumerate() {
                let (pixels, draw) = timed(|| camera(&lit, size, view));
                camera_ms[i] = draw;
                let control = camera(&reference, size, view);
                image_error = image_error.max(error(&pixels, &control).0);
                if i == 2 || i == 4 {
                    panels.push(Shot { pixels, ms: draw });
                }
            }
            camera_ms.sort_by(f64::total_cmp);
            println!("{name} {n} directions, RGBA expansion {upload:.3} ms, median camera {:.3} ms, worst image RMSE {image_error:.9}",camera_ms[2]);
        }
        if j == 5 {
            let lit = grid.rgba(&b);
            panels.push(Shot::time(|| camera(&lit, size, 0.78)));
        }
    }
    std::fs::write(out.join(format!("{name}-{n}-streams.csv")), log)?;
    full.sort_by(f64::total_cmp);
    fast.sort_by(f64::total_cmp);
    let amortize = if full[2] > fast[2] { bake / (full[2] - fast[2]) } else { f64::INFINITY };
    println!("order {setup:.2} ms, {} order bytes, bake {bake:.2} ms, {} response bytes, direct {:.4} ms, reuse {:.4} ms, {:.2}x, break-even {amortize:.1} updates, worst field RMSE {worst:.9}, peak {peak:.9}",solver.order_bytes(),response.bytes(),full[2],fast[2],full[2]/fast[2]);
    if n == 26 {
        strip::write(
            &out.join(format!("{name}-orbit-streams.png")),
            size as u32,
            &[
                Caption { shot: &panels[0], title: "Front", detail: "26 directions   /   camera time".into() },
                Caption { shot: &panels[1], title: "Turned", detail: "Same field   /   camera time".into() },
                Caption { shot: &panels[2], title: "New light", detail: "Same view   /   camera time".into() },
            ],
        )?;
    }
    Ok(panels.remove(0))
}

pub fn run(out: &Path, size: u32) -> Result<(), Box<dyn Error>> {
    if size == 0 {
        return Err("size must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    for name in ["stanford-bunny", "roman"] {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("docs/models/{name}.sdf"));
        let volume = std::fs::read(file)?;
        if volume.len() != SIDE.pow(3) {
            return Err("expected 128 cubed field".into());
        }
        let (grid, setup) = timed(|| {
            Grid::new(
                SIDE,
                volume.iter().map(|&v| {
                    let d = (v as f32 - 127.5) / 8.;
                    0.24 * (0.5 - d).clamp(0., 1.)
                }),
            )
        });
        println!("{name} {} active cells, grid {setup:.3} ms, {} bytes", grid.active(), grid.bytes());
        let mut shots = Vec::new();
        for n in [6, 14, 26] {
            shots.push(run_one(&grid, name, out, size as usize, n)?);
        }
        let panels = std::array::from_fn::<_, 3, _>(|i| Caption {
            shot: &shots[i],
            title: ["6 directions", "14 directions", "26 directions"][i],
            detail: "6 scatter orders   /   camera time".into(),
        });
        strip::write(&out.join(format!("{name}-streams.png")), size, &panels)?;
    }
    Ok(())
}
