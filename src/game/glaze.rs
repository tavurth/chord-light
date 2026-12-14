//! One repeating cobalt rosette and its mip chain, shared by Metal and WebGPU.
pub(crate) const SIDE: u32 = 256;
pub(crate) const LEVELS: u32 = SIDE.ilog2() + 1;

fn ink(x: f32, y: f32) -> u8 {
    // Fold a square tile into eight sectors, then fold each petal in half.
    let (a, b) = (x.abs().max(y.abs()), x.abs().min(y.abs()));
    let c = std::f32::consts::FRAC_1_SQRT_2;
    let (u, v) = if b > a * 0.414214 { ((a + b) * c, (a - b) * c) } else { (a, b) };
    let r = (x * x + y * y).sqrt();
    let petal = ((u - 0.245) / 0.15).powi(2) + (v / 0.074).powi(2);
    let leaf = ((a - 0.49) / 0.126).powi(2) + ((b - 0.24) / 0.048).powi(2);
    if r < 0.045 || (r - 0.086).abs() < 0.013 || (r - 0.431).abs() < 0.011 || r > 0.62 {
        255
    } else if leaf < 1. || (petal < 1. && (petal > 0.65 || v < 0.009)) {
        245
    } else if petal < 0.46 || (r - 0.457).abs() < 0.007 {
        146
    } else {
        0
    }
}

pub(crate) fn tile() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4 / 3) as usize);
    let coord = |i: u32| (i as f32 + 0.5) / SIDE as f32 - 0.5;
    for y in 0..SIDE {
        for x in 0..SIDE {
            pixels.push(ink(coord(x), coord(y)));
        }
    }
    let mut width = SIDE as usize;
    while width > 1 {
        let start = pixels.len() - width * width;
        for y in (0..width).step_by(2) {
            for x in (0..width).step_by(2) {
                let i = start + y * width + x;
                let pair = |i: usize| u16::from(pixels[i]) + u16::from(pixels[i + 1]);
                pixels.push(((pair(i) + pair(i + width) + 2) / 4) as u8);
            }
        }
        width /= 2;
    }
    pixels
}
