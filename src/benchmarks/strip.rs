//! Plain RGB contact sheets. Time the image that appears above each caption.
use ab_glyph::{point, Font, FontArc, ScaleFont};
use glam::Vec3;
use std::{error::Error, path::Path};

pub struct Shot {
    pub pixels: Vec<Vec3>,
    pub ms: f64,
}

impl Shot {
    // Short renders are sensitive to scheduler stalls. Every repetition
    // renders the same deterministic pixels and includes output allocation.
    pub fn median(render: impl Fn() -> Vec<Vec3>) -> Self {
        std::hint::black_box(render());
        let mut times = [0.; 11];
        let mut shot = Shot { pixels: Vec::new(), ms: 0. };
        for time in &mut times {
            shot = Shot::time(&render);
            *time = shot.ms;
        }
        times.sort_by(f64::total_cmp);
        shot.ms = times[5];
        shot
    }

    pub fn time(render: impl FnOnce() -> Vec<Vec3>) -> Self {
        let start = std::time::Instant::now();
        let pixels = render();
        Self { pixels, ms: start.elapsed().as_secs_f64() * 1e3 }
    }
}

fn font() -> Result<FontArc, Box<dyn Error>> {
    let paths = [
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
        "C:/Windows/Fonts/arialbd.ttf",
    ];
    for path in std::env::var("CORNELL_FONT").into_iter().chain(paths.map(String::from)) {
        if let Ok(data) = std::fs::read(path) {
            return Ok(FontArc::try_from_vec(data)?);
        }
    }
    Err("set CORNELL_FONT to a TrueType font file to draw the captions".into())
}

struct Sheet {
    rgb: Vec<u8>,
    width: usize,
    font: FontArc,
}

impl Sheet {
    fn text(&mut self, x: usize, y: usize, height: f32, colour: [u8; 3], text: &str, right: bool) {
        let scaled = self.font.as_scaled(height);
        let width: f32 = text.chars().map(|c| scaled.h_advance(scaled.glyph_id(c))).sum();
        let mut cursor = point(x as f32 - if right { width } else { 0. }, y as f32 + scaled.ascent());
        for c in text.chars() {
            let mut glyph = scaled.scaled_glyph(c);
            glyph.position = cursor;
            cursor.x += scaled.h_advance(glyph.id);
            if let Some(outline) = self.font.outline_glyph(glyph) {
                let lo = outline.px_bounds().min;
                outline.draw(|dx, dy, coverage| {
                    let i = 3 * ((dy as usize + lo.y as usize) * self.width + dx as usize + lo.x as usize);
                    for (dst, src) in self.rgb[i..i + 3].iter_mut().zip(colour) {
                        *dst = (*dst as f32 * (1. - coverage) + src as f32 * coverage).round() as u8;
                    }
                });
            }
        }
    }
}

pub struct Caption<'a> {
    pub shot: &'a Shot,
    pub title: &'a str,
    pub detail: String,
}

pub fn write(path: &Path, size: u32, panels: &[Caption<'_>]) -> Result<(), Box<dyn Error>> {
    with_map(path, size, panels, None)
}

pub fn with_map(path: &Path, size: u32, panels: &[Caption<'_>], map: Option<&[Vec3]>) -> Result<(), Box<dyn Error>> {
    let s = size as usize;
    let unit = (s as f32 / 768.).max(0.6);
    let px = |v: f32| (unit * v).round() as usize;
    let cell = s.max(px(768.));
    let gap = px(20.);
    let width = (panels.len() + usize::from(map.is_some())) * (cell + gap) + gap;
    let height = s + px(156.);
    let mut sheet = Sheet { rgb: [13, 17, 23].repeat(width * height), width, font: font()? };
    let images = panels.iter().map(|c| c.shot.pixels.as_slice()).chain(map);
    for (k, pixels) in images.enumerate() {
        let x = gap + k * (cell + gap);
        assert_eq!(pixels.len(), s * s);
        for (y, row) in pixels.chunks(s).enumerate() {
            let start = 3 * ((gap + y) * width + x + (cell - s) / 2);
            for (dst, p) in sheet.rgb[start..start + 3 * s].chunks_exact_mut(3).zip(row) {
                dst.copy_from_slice(&p.to_array().map(crate::benchmarks::display));
            }
        }
        let Some(panel) = panels.get(k) else {
            sheet.text(x + px(10.), s + px(40.), 42. * unit, [243, 245, 249], "First surface", false);
            for (dx, colour, label) in [
                (10., [180, 190, 206], "Constant"),
                (205., [95, 225, 205], "Plane"),
                (363., [116, 171, 255], "Sphere"),
                (540., [255, 172, 78], "Unresolved"),
            ] {
                sheet.text(x + px(dx), s + px(96.), 30. * unit, colour, label, false);
            }
            continue;
        };
        let accent = if k < 2 { [244, 190, 117] } else { [95, 225, 205] };
        sheet.text(x + px(10.), s + px(40.), 42. * unit, [243, 245, 249], panel.title, false);
        sheet.text(x + cell - px(10.), s + px(40.), 42. * unit, accent, &format!("{:.2} ms", panel.shot.ms), true);
        sheet.text(x + px(10.), s + px(96.), 28. * unit, [166, 183, 203], &panel.detail, false);
    }
    crate::benchmarks::write_png(path, width as u32, height as u32, &sheet.rgb)
}

// Annotate a finished render, keeping each chart cell at native resolution.
pub fn glass_plate(path: &Path, size: usize, image: &[Vec3], indices: &[f32; 9]) -> Result<(), Box<dyn Error>> {
    let unit = (size as f32 / 768.).max(0.6);
    let px = |v: f32| (v * unit).round() as usize;
    let cell = size.div_ceil(3).max(px(210.));
    let gap = px(12.);
    let footer = px(43.);
    let width = 3 * cell + 4 * gap;
    let height = width + 3 * footer;
    let mut sheet = Sheet { rgb: [13, 17, 23].repeat(width * height), width, font: font()? };
    for (i, index) in indices.iter().enumerate() {
        let (col, row) = (i % 3, i / 3);
        let (x0, x1) = (col * size / 3, (col + 1) * size / 3);
        let (y0, y1) = (row * size / 3, (row + 1) * size / 3);
        let left = gap + col * (cell + gap);
        let top = gap + row * (cell + footer + gap);
        for y in y0..y1 {
            let start = 3 * ((top + (cell - (y1 - y0)) / 2 + y - y0) * width + left + (cell - (x1 - x0)) / 2);
            for (dst, p) in
                sheet.rgb[start..start + 3 * (x1 - x0)].chunks_exact_mut(3).zip(&image[y * size + x0..y * size + x1])
            {
                dst.copy_from_slice(&p.to_array().map(crate::benchmarks::display));
            }
        }
        let y = top + cell + px(8.);
        sheet.text(left + px(3.), y, 24. * unit, [108, 222, 209], &format!("n = {index:.2}"), false);
        if *index == 1. {
            sheet.text(left + cell - px(3.), y, 21. * unit, [182, 192, 209], "Control", true);
        }
    }
    crate::benchmarks::write_png(path, width as u32, height as u32, &sheet.rgb)
}
