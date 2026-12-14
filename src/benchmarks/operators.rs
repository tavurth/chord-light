//! Relight a sampled volume from both ends and a moving internal sheet.
//! Hold the rays, density samples and material palette fixed in both methods.
use super::strip::{self, Caption, Shot};
use crate::cpu::operators::{compile, sweep, Join, Layer};
use glam::{Mat3, Vec3};
use rayon::prelude::*;
use std::{error::Error, hint::black_box, path::Path, time::Instant};

const N: usize = 128;
const TILE: usize = 64;
type Column = [u8; N];

fn sample(volume: &[u8], p: Vec3) -> u8 {
    if p.min_element() < 0. || p.max_element() > (N - 1) as f32 {
        return 255;
    }
    let [x, y, z] = p.as_uvec3().to_array().map(|u| (u as usize).min(N - 2));
    let f = p - Vec3::new(x as f32, y as f32, z as f32);
    let mix = |a: f32, b: f32, t: f32| a + t * (b - a);
    let row = |i: usize| mix(volume[i] as f32, volume[i + 1] as f32, f.x);
    let plane = |k| {
        let i = x + N * (y + N * k);
        mix(row(i), row(i + N), f.y)
    };
    mix(plane(z), plane(z + 1), f.z).round() as u8
}

fn columns(volume: &[u8], size: usize, angle: f32) -> Vec<Column> {
    let rotation = Mat3::from_rotation_y(angle);
    (0..size * size)
        .into_par_iter()
        .map(|i| {
            let x = ((i % size) as f32 + 0.5) / size as f32 - 0.5;
            let y = 0.5 - ((i / size) as f32 + 0.5) / size as f32;
            std::array::from_fn(|z| {
                let p = Vec3::new(x * N as f32, y * N as f32, z as f32 - 63.5);
                sample(volume, rotation * p + 63.5)
            })
        })
        .collect()
}

// Fractional coverage over one voxel, with stronger reflection at the skin.
// These are illustrative material coefficients for a two-stream medium.
fn palette() -> [Layer; 256] {
    std::array::from_fn(|i| {
        let d = (i as f32 - 127.5) / 8.;
        let coverage = (0.5 - d).clamp(0., 1.);
        let skin = (1. - d.abs() * 0.5).max(0.);
        let reflection = coverage * (Vec3::new(0.007, 0.028, 0.021) + skin * Vec3::splat(0.12));
        let loss = coverage * Vec3::new(0.082, 0.009, 0.022);
        Layer::symmetric(reflection, Vec3::ONE - reflection - loss)
    })
}

// Store only nonidentity layers. Every boundary in a vacuum gap has
// the same gain. Rank maps the physical sheet depth to the compact row.
struct Packed {
    masks: Vec<u128>,
    offsets: Vec<usize>,
    ids: Vec<u8>,
}

impl Packed {
    fn new(cols: &[Column], lut: &[Layer; 256]) -> Self {
        let active = lut.map(|l| !l.vacuum());
        let masks: Vec<u128> = cols
            .par_iter()
            .map(|ray| ray.iter().rev().fold(0, |m, &v| (m << 1) | active[v as usize] as u128))
            .collect();
        let mut offsets = Vec::with_capacity(cols.len() + 1);
        offsets.push(0);
        for m in &masks {
            offsets.push(offsets.last().unwrap() + m.count_ones() as usize);
        }
        let mut ids = Vec::with_capacity(offsets[cols.len()]);
        for (ray, &mask) in cols.iter().zip(&masks) {
            let mut bits = mask;
            while bits != 0 {
                ids.push(ray[bits.trailing_zeros() as usize]);
                bits &= bits - 1;
            }
        }
        Self { masks, offsets, ids }
    }

    fn row(&self, i: usize) -> &[u8] {
        &self.ids[self.offsets[i]..self.offsets[i + 1]]
    }

    fn rank(&self, i: usize, k: usize) -> usize {
        (self.masks[i] & (u128::MAX >> (N - 1 - k))).count_ones() as usize
    }

    fn sweep(&self, lut: &[Layer; 256], light: &Light) -> Vec<Vec3> {
        light
            .sheet
            .par_iter()
            .enumerate()
            .map(|(i, &s)| {
                sweep(
                    self.row(i).iter().map(|&v| lut[v as usize]),
                    light.front,
                    light.back,
                    self.rank(i, light.split),
                    s,
                )
            })
            .collect()
    }
}

struct Tile {
    roots: Vec<Layer>,
    gains: Vec<Vec3>,
}

struct Response(Vec<Tile>);

impl Response {
    fn bake(p: &Packed, lut: &[Layer; 256]) -> Self {
        Self(
            (0..p.masks.len().div_ceil(TILE))
                .into_par_iter()
                .map(|t| {
                    let start = t * TILE;
                    let end = (start + TILE).min(p.masks.len());
                    let mut roots = Vec::with_capacity(end - start);
                    let mut gains = Vec::with_capacity(p.offsets[end] - p.offsets[start] + end - start);
                    let mut joins = [Join::default(); N - 1];
                    let air = Layer::symmetric(Vec3::ZERO, Vec3::ONE);
                    let mut layers = [air; N];
                    for i in start..end {
                        let row = p.row(i);
                        let n = row.len();
                        let first = gains.len();
                        gains.resize(first + n + 1, Vec3::ONE);
                        if n == 0 {
                            roots.push(air);
                            continue;
                        }
                        for (l, &id) in layers.iter_mut().zip(row) {
                            *l = lut[id as usize];
                        }
                        let root = compile(&layers[..n], &mut joins[..n - 1], &mut gains[first + 1..first + n]);
                        // Emission outside the stack reaches the eye directly plus
                        // reflection on the near side, or via transmission at the far end.
                        gains[first] = Vec3::ONE + root.apply(Vec3::ONE, Vec3::ZERO);
                        gains[first + n] = root.apply(Vec3::ZERO, Vec3::ONE);
                        roots.push(root);
                    }
                    Tile { roots, gains }
                })
                .collect(),
        )
    }

    fn bytes(&self, p: &Packed) -> usize {
        size_of_val(p.masks.as_slice())
            + size_of_val(p.offsets.as_slice())
            + size_of_val(self.0.as_slice())
            + self.0.iter().map(|b| size_of_val(b.roots.as_slice()) + size_of_val(b.gains.as_slice())).sum::<usize>()
    }

    fn draw(&self, p: &Packed, light: &Light) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; light.sheet.len()];
        out.par_chunks_mut(TILE).zip(&self.0).enumerate().for_each(|(t, (pixels, b))| {
            let start = t * TILE;
            for (j, rgb) in pixels.iter_mut().enumerate() {
                let i = start + j;
                let offset = p.offsets[i] - p.offsets[start] + j;
                *rgb = b.roots[j].apply(light.front, light.back)
                    + b.gains[offset + p.rank(i, light.split)] * light.sheet[i];
            }
        });
        out
    }
}

struct Light {
    front: Vec3,
    back: Vec3,
    sheet: Vec<Vec3>,
    split: usize,
}

fn lighting(cols: &[Column], size: usize, k: usize, phase: f32) -> Light {
    let sheet = cols
        .par_iter()
        .enumerate()
        .map(|(i, ray)| {
            let x = (i % size) as f32 / size as f32 - 0.5;
            let y = (i / size) as f32 / size as f32 - 0.5;
            let d = (ray[k] as f32 + ray[k + 1] as f32 - 255.) / 16.;
            if d >= 0.5 {
                return Vec3::ZERO;
            }
            let ring = ((x - 0.18 * phase).hypot(y + 0.08) - 0.225).abs();
            let power = 0.11 + 3.2 * (-110. * ring).exp();
            Vec3::new(1.0, 0.43, 0.09) * power * (0.5 - d).clamp(0., 1.)
        })
        .collect();
    Light {
        front: Vec3::new(0.38, 1.05, 1.25) * (1. + phase * 0.25),
        back: Vec3::new(0.017, 0.029, 0.07) * (1. - phase * 0.4),
        sheet,
        split: k,
    }
}

fn direct(cols: &[Column], lut: &[Layer; 256], light: &Light) -> Vec<Vec3> {
    cols.par_iter()
        .zip(&light.sheet)
        .map(|(ray, &src)| sweep(ray.iter().map(|&v| lut[v as usize]), light.front, light.back, light.split + 1, src))
        .collect()
}

fn error(a: &[Vec3], b: &[Vec3]) -> (f64, f32) {
    assert_eq!(a.len(), b.len());
    let mut sum = 0.;
    let mut peak = 0f32;
    for (&x, &y) in a.iter().zip(b) {
        assert!(x.is_finite() && y.is_finite());
        let e = x - y;
        sum += e.as_dvec3().length_squared();
        peak = peak.max(e.abs().max_element());
    }
    ((sum / (3 * a.len()) as f64).sqrt(), peak)
}

pub fn run(out: &Path, size: u32) -> Result<(), Box<dyn Error>> {
    if size == 0 {
        return Err("size must be positive".into());
    }
    std::fs::create_dir_all(out)?;
    let lut = palette();
    for (name, angle) in [("stanford-bunny", 0.), ("roman", -0.36)] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("docs/models/{name}.sdf"));
        let volume = std::fs::read(path)?;
        if volume.len() != N.pow(3) {
            return Err("expected 128 cubed distance field".into());
        }
        let start = Instant::now();
        let cols = columns(&volume, size as usize, angle);
        let sampling = start.elapsed().as_secs_f64() * 1e3;
        let start = Instant::now();
        let packed = Packed::new(&cols, &lut);
        let pack_ms = start.elapsed().as_secs_f64() * 1e3;
        let start = Instant::now();
        let response = Response::bake(&packed, &lut);
        let bake = start.elapsed().as_secs_f64() * 1e3;
        let bytes = response.bytes(&packed);
        println!("{name} {size} x {size}, {N} layers, sampling {sampling:.3} ms, packing {pack_ms:.3} ms, hierarchy {bake:.3} ms, response {bytes} bytes");
        let mut times = [[0.; 11]; 3];
        let mut input_ms = [0.; 11];
        let mut csv = String::from("split,input_ms,dense_ms,sparse_ms,response_ms,rmse,peak\n");
        let mut plots = Vec::new();
        let mut peak = 0f32;
        let mut rms = 0f64;
        for j in 0..12 {
            let k = 30 + 6 * j;
            let input_start = Instant::now();
            let light = lighting(&cols, size as usize, k, (j as f32 - 6.) / 6.);
            let input = input_start.elapsed().as_secs_f64() * 1e3;
            if j > 0 {
                input_ms[j - 1] = input;
            }
            let mut render = |method: usize| {
                let shot = Shot::time(|| match method {
                    0 => direct(&cols, &lut, &light),
                    1 => packed.sweep(&lut, &light),
                    _ => response.draw(&packed, &light),
                });
                if j > 0 {
                    times[method][j - 1] = shot.ms;
                }
                black_box(shot)
            };
            let (dense, a, b) = match j % 3 {
                0 => (render(0), render(1), render(2)),
                1 => {
                    let a = render(1);
                    let b = render(2);
                    (render(0), a, b)
                }
                _ => {
                    let b = render(2);
                    (render(0), render(1), b)
                }
            };
            assert_eq!(dense.pixels, a.pixels, "dropping vacuum changed the sweep");
            let (rmse, max) = error(&a.pixels, &b.pixels);
            if j > 0 {
                use std::fmt::Write;
                writeln!(csv, "{},{input:.6},{:.6},{:.6},{:.6},{rmse:.10},{max:.10}", k + 1, dense.ms, a.ms, b.ms)?;
            }
            peak = peak.max(max);
            rms = rms.max(rmse);
            if j == 4 {
                plots.extend([a, b]);
            } else if j == 8 {
                plots.push(b);
            }
        }
        std::fs::write(out.join(format!("{name}-operators.csv")), csv)?;
        let total = times.map(|mut seq| {
            for (ms, base) in seq.iter_mut().zip(input_ms) {
                *ms += base;
            }
            seq.sort_by(f64::total_cmp);
            seq[5]
        });
        println!(
            "including source generation, median dense {:.4} ms, sparse {:.4} ms, response {:.4} ms",
            total[0], total[1], total[2]
        );
        for t in &mut times {
            t.sort_by(f64::total_cmp);
        }
        let [dense, full, fast] = times.map(|t| t[5]);
        println!("median dense {dense:.4} ms, sparse sweep {full:.4} ms, lookup {fast:.4} ms, {:.2}x, amortization {:.1} updates, worst linear RMSE {rms:.8}, max {peak:.8}",full/fast,if full>fast {bake/(full-fast)} else {f64::INFINITY});
        strip::write(
            &out.join(format!("{name}-operators.png")),
            size,
            &[
                Caption { shot: &plots[0], title: "Sparse sweep", detail: format!("{N} layers   /   split 55") },
                Caption { shot: &plots[1], title: "Response", detail: "Same sources   /   split 55".into() },
                Caption { shot: &plots[2], title: "Moved light", detail: "New sources   /   split 79".into() },
            ],
        )?;
    }
    Ok(())
}

#[test]
fn rotated_partial_tile_matches_sweep() {
    let size = 19;
    let sdf = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/models/roman.sdf")).unwrap();
    let cols = columns(&sdf, size, 0.53);
    let lut = palette();
    let packed = Packed::new(&cols, &lut);
    let r = Response::bake(&packed, &lut);
    for k in [0, 18, 62, 83, N - 2] {
        let light = lighting(&cols, size, k, 0.4);
        let full = direct(&cols, &lut, &light);
        assert_eq!(full, packed.sweep(&lut, &light));
        let (rms, max) = error(&full, &r.draw(&packed, &light));
        assert!(rms < 1e-6 && max < 1e-5, "{k} {rms} {max}");
    }
}

#[test]
fn light_in_empty_space_reaches_both_sides_of_the_stack() {
    let lut = palette();
    let mut ray = [255; N];
    for i in [1, 6, 16, 64, 65, 72, 123] {
        ray[i] = 64;
    }
    let cols = [ray, [255; N], [0; N]];
    let packed = Packed::new(&cols, &lut);
    let r = Response::bake(&packed, &lut);
    for split in 0..N - 1 {
        let light = Light { front: Vec3::ZERO, back: Vec3::ZERO, sheet: vec![Vec3::ONE; cols.len()], split };
        let full = direct(&cols, &lut, &light);
        assert_eq!(full, packed.sweep(&lut, &light));
        let (_, max) = error(&full, &r.draw(&packed, &light));
        assert!(max < 1e-5, "split {split}, peak {max}");
    }
}
