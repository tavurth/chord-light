//! Convert Stanford's ASCII bun_zipper.ply into the gallery R8 distance texture.
//! Usage: cargo run --release --example bake_bunny -- INPUT.ply OUTPUT.sdf
use glam::Vec3;
use rayon::prelude::*;
use std::{collections::BTreeMap, error::Error, time::Instant};

const N: usize = 128;
const AREA: usize = N * N;
const BAND: f32 = 2.5;
type Triangle = [Vec3; 3];

fn read(text: &str) -> Result<Vec<Triangle>, Box<dyn Error>> {
    let (header, body) = text.split_once("end_header\n").ok_or("missing header")?;
    if !header.starts_with("ply\nformat ascii 1.0\n") {
        return Err("expected the original ASCII Stanford scan".into());
    }
    let count = |kind: &str| header.lines().find_map(|s| s.strip_prefix(kind)).and_then(|n| n.parse::<usize>().ok());
    let mut lines = body.lines();
    let mut v = Vec::new();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for _ in 0..count("element vertex ").ok_or("missing vertices")? {
        let mut row = lines.next().ok_or("missing point")?.split_ascii_whitespace();
        let mut next = || row.next().and_then(|n| n.parse().ok()).ok_or("bad coordinate");
        let p = Vec3::new(next()?, next()?, next()?);
        if !p.is_finite() {
            return Err("invalid point".into());
        }
        lo = lo.min(p);
        hi = hi.max(p);
        v.push(p);
    }
    let scale = 118. / (hi.y - lo.y);
    if !scale.is_finite() || (hi - lo).max_element() * scale > (N - 4) as f32 {
        return Err("scan does not fit the volume".into());
    }
    for p in &mut v {
        *p = (*p - (lo + hi) * 0.5) * scale + Vec3::splat((N - 1) as f32 * 0.5);
    }
    let mut triangles = Vec::new();
    let mut edges = std::collections::HashSet::new();
    for _ in 0..count("element face ").ok_or("missing faces")? {
        let mut row = lines.next().ok_or("missing face")?.split_ascii_whitespace();
        if row.next() != Some("3") {
            return Err("expected triangle".into());
        }
        let mut next = || row.next().and_then(|n| n.parse::<usize>().ok()).filter(|&i| i < v.len()).ok_or("bad index");
        let (a, b, c) = (next()?, next()?, next()?);
        triangles.push([v[a], v[b], v[c]]);
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if !edges.remove(&(j, i)) && !edges.insert((i, j)) {
                return Err("repeated edge".into());
            }
        }
    }
    // A boundary edge has no reverse partner. Close each loop with an
    // oppositely wound fan, starting at its lowest index for reproducibility.
    let mut border = BTreeMap::new();
    for (i, j) in edges {
        if border.insert(i, j).is_some() {
            return Err("branched boundary".into());
        }
    }
    while let Some(&start) = border.keys().next() {
        let mut ring = vec![start];
        loop {
            let j = border.remove(ring.last().unwrap()).ok_or("open boundary chain")?;
            if j == start {
                break;
            }
            ring.push(j);
        }
        let centre = ring.iter().map(|&i| v[i]).sum::<Vec3>() / ring.len() as f32;
        ring.push(start);
        for edge in ring.windows(2) {
            triangles.push([v[edge[1]], v[edge[0]], centre]);
        }
    }
    Ok(triangles)
}

// Rasterize a narrow band of exact point-to-triangle distances in each
// Z slice. The winding along X classifies all centres in a row at once.
fn slice(z: usize, faces: &[Triangle], dist: &mut [f32], sign: &mut [i8]) {
    let z = z as f32;
    for &[a, b, c] in faces {
        let low = a.min(b).min(c);
        let high = a.max(b).max(c);
        let ab = b - a;
        let ac = c - a;
        let normal = ab.cross(ac);
        if normal.length_squared() == 0. {
            continue;
        }
        let n = normal.normalize();
        let edges = [(a, ab), (b, c - b), (c, a - c)].map(|(p, e)| (p, e, e.length_squared().recip(), n.cross(e)));
        for y in (low.y - BAND).ceil() as usize..=((high.y + BAND) as usize).min(N - 1) {
            let p = Vec3::new(0., y as f32, z);
            if normal.x != 0. {
                // Top-left fill rule in the YZ projection. Exactly one
                // triangle owns a centre on a shared edge.
                let side = normal.x.signum() as f64;
                let weight = |u: Vec3, v: Vec3| {
                    let u = u.as_dvec3() - p.as_dvec3();
                    let v = v.as_dvec3() - p.as_dvec3();
                    let w = side * (u.y * v.z - u.z * v.y);
                    let e = (v - u) * side;
                    if w == 0. && (e.z < 0. || (e.z == 0. && e.y < 0.)) {
                        -1.
                    } else {
                        w
                    }
                };
                let (u, v, w) = (weight(b, c), weight(c, a), weight(a, b));
                if u >= 0. && v >= 0. && w >= 0. && u + v + w > 0. {
                    let x = ((a.x as f64 * u + b.x as f64 * v + c.x as f64 * w) / (u + v + w)).ceil() as usize;
                    sign[y * N + x] += if normal.x > 0. { -1 } else { 1 };
                }
            }
            for x in (low.x - BAND).ceil() as usize..=((high.x + BAND) as usize).min(N - 1) {
                let q = p.with_x(x as f32);
                let d = (q - a).dot(n);
                let best = &mut dist[y * N + x];
                if d * d >= *best {
                    continue;
                }
                let mut outside = false;
                let mut r2 = f32::INFINITY;
                for (v, e, inv, side) in edges {
                    let delta = q - v;
                    if delta.dot(side) < 0. {
                        outside = true;
                        let t = (delta.dot(e) * inv).clamp(0., 1.);
                        r2 = r2.min((delta - e * t).length_squared());
                    }
                }
                *best = best.min(if outside { r2 } else { d * d });
            }
        }
    }
    for row in sign.chunks_exact_mut(N) {
        let mut winding = 0;
        for value in row {
            winding += *value;
            *value = if winding == 0 { 1 } else { -1 };
        }
        assert_eq!(winding, 0, "unbalanced crossing in slice {z}");
    }
}

// The squared distance at x is the lower envelope of parabolas
// f(i)+(x-i)^2. Each site enters and leaves the envelope at most once.
// Three separable passes give Euclidean distances in linear time.
fn envelope(line: &mut [f32; N]) {
    let mut sites = [(0., 0., 0.); N];
    let mut len = 0;
    for (i, &f) in line.iter().enumerate() {
        if !f.is_finite() {
            continue;
        }
        let x = i as f32;
        let mut start = f32::NEG_INFINITY;
        while len > 0 {
            let (a, b, left) = sites[len - 1];
            start = ((f + x * x) - (b + a * a)) / (2. * (x - a));
            if start > left {
                break;
            }
            len -= 1;
        }
        sites[len] = (x, f, start);
        len += 1;
    }
    if len == 0 {
        return;
    }
    let mut k = 0;
    for (i, v) in line.iter_mut().enumerate() {
        let x = i as f32;
        while k + 1 < len && sites[k + 1].2 <= x {
            k += 1
        }
        let (a, b, _) = sites[k];
        *v = b + (x - a) * (x - a);
    }
}

fn axis(data: &mut [f32], stride: usize, apply: fn(&mut [f32; N])) {
    let visit = |plane: &mut [f32], step: usize| {
        for i in 0..N {
            let start = if step == 1 { i * N } else { i };
            let mut line = std::array::from_fn(|j| plane[start + j * step]);
            apply(&mut line);
            for (j, v) in line.into_iter().enumerate() {
                plane[start + j * step] = v
            }
        }
    };
    if stride != AREA {
        data.par_chunks_exact_mut(AREA).for_each(|plane| visit(plane, stride));
    } else {
        // Process adjacent columns together while reading across Z slices.
        let mut transposed = vec![0.; data.len()];
        transposed.par_chunks_exact_mut(AREA).enumerate().for_each(|(y, plane)| {
            for (z, row) in plane.chunks_exact_mut(N).enumerate() {
                let i = z * AREA + y * N;
                row.copy_from_slice(&data[i..i + N]);
            }
            visit(plane, N);
        });
        data.par_chunks_exact_mut(AREA).enumerate().for_each(|(z, plane)| {
            for (y, row) in plane.chunks_exact_mut(N).enumerate() {
                let i = y * AREA + z * N;
                row.copy_from_slice(&transposed[i..i + N]);
            }
        });
    }
}

fn smooth(line: &mut [f32; N]) {
    // Gaussian sigma 0.62 voxels. Keep the outer padding unchanged.
    let original = *line;
    for i in 3..N - 3 {
        line[i] = 0.642804 * original[i]
            + 0.175057 * (original[i - 1] + original[i + 1])
            + 0.00353575 * (original[i - 2] + original[i + 2])
            + 0.00000529646 * (original[i - 3] + original[i + 3]);
    }
}

fn bake(triangles: &[Triangle]) -> Vec<u8> {
    let mut buckets = vec![Vec::new(); N];
    for &[a, b, c] in triangles {
        let first = (a.z.min(b.z).min(c.z) - BAND).ceil() as usize;
        let last = ((a.z.max(b.z).max(c.z) + BAND) as usize).min(N - 1);
        for bucket in &mut buckets[first..=last] {
            bucket.push([a, b, c])
        }
    }
    let mut near = vec![f32::INFINITY; N * AREA];
    let mut sign = vec![0i8; N * AREA];
    near.par_chunks_exact_mut(AREA)
        .zip(sign.par_chunks_exact_mut(AREA))
        .enumerate()
        .for_each(|(z, (dist, s))| slice(z, &buckets[z], dist, s));
    // Every intersected voxel centre lies within half a voxel diagonal
    // of its surface. Subtract that bound outside the exact band.
    let mut field: Vec<_> = near.par_iter().map(|&d| if d <= 0.751 { 0. } else { f32::INFINITY }).collect();
    for stride in [1, N, AREA] {
        axis(&mut field, stride, envelope)
    }
    field.par_iter_mut().enumerate().for_each(|(i, d)| {
        let r = near[i].sqrt();
        let safe = (d.sqrt() - 0.867).max(BAND);
        *d = if r < BAND { r } else { safe } * sign[i] as f32;
    });
    for stride in [1, N, AREA] {
        axis(&mut field, stride, smooth)
    }
    field.into_par_iter().map(|d| (127.5 + 8. * d).round() as u8).collect()
}

#[test]
fn envelope_matches_exhaustive_distance() {
    let input = std::array::from_fn(|i| if i % 7 == 3 { ((i * 331) % 100) as f32 } else { f32::INFINITY });
    let mut actual = input;
    envelope(&mut actual);
    for (i, d) in actual.into_iter().enumerate() {
        let expected =
            input.iter().enumerate().map(|(j, &f)| f + (i.abs_diff(j) as f32).powi(2)).fold(f32::INFINITY, f32::min);
        assert_eq!(d, expected);
    }
}

#[test]
fn closed_cube_has_six_faces_and_a_solid_interior() {
    let mut faces = Vec::new();
    for i in 0..3 {
        for s in [-1., 1.] {
            let point = Vec3::splat(63.5) + s * Vec3::AXES[i] * 20.;
            let a = Vec3::AXES[(i + 1) % 3] * 20.;
            let b = Vec3::AXES[(i + 2) % 3] * 20. * s;
            faces.push([point - a - b, point + a - b, point + a + b]);
            faces.push([point - a - b, point + a + b, point - a + b]);
        }
    }
    let data = bake(&faces);
    for (i, d) in data.into_iter().enumerate() {
        let p = Vec3::new((i % N) as f32, (i / N % N) as f32, (i / AREA) as f32);
        let delta = (p - Vec3::splat(63.5)).abs().max_element() - 20.;
        assert_eq!(d < 128, delta < 0.);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [source, out] = args.as_slice() else { return Err("expected bun_zipper.ply OUTPUT.sdf".into()) };
    let triangles = read(&std::fs::read_to_string(source)?)?;
    let loaded = start.elapsed();
    let field = bake(&triangles);
    std::fs::write(out, field)?;
    println!(
        "{} triangles including caps, read and repair {:.2?}, total {:.2?}",
        triangles.len(),
        loaded,
        start.elapsed()
    );
    Ok(())
}
