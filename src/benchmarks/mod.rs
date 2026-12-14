//! Offline comparisons, work measurements and PNG output.
pub mod bundles;
pub mod cloud;
pub mod compare;
pub mod gallery;
pub mod glass;
pub mod operators;
pub mod setup;
pub mod shells;
pub mod streams;
pub mod strip;
#[cfg(test)]
mod tests;
pub mod transfer;
mod volume_camera;
use std::error::Error;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

pub(crate) fn display(linear: f32) -> u8 {
    let x = 1. - (-1.6 * linear).exp();
    let srgb = if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1. / 2.4) - 0.055 };
    (255. * srgb).round() as u8
}

pub(crate) fn render(out: &Path, size: u32, samples: u32) -> Result<(), Box<dyn Error>> {
    if size == 0 || samples == 0 {
        return Err("size and samples must be positive".into());
    }
    fs::create_dir_all(out)?;
    let pixels = crate::reference::cornell::render(&crate::scene::cornell::Room::default(), size as usize, samples);
    for (name, indirect) in [("direct.png", false), ("reference.png", true)] {
        save(&out.join(name), size, pixels.iter().map(|p| if indirect { p.direct + p.indirect } else { p.direct }))?;
    }
    Ok(())
}

pub(crate) fn save(path: &Path, size: u32, pixels: impl Iterator<Item = glam::Vec3>) -> Result<(), Box<dyn Error>> {
    let mut bytes = Vec::with_capacity(size as usize * size as usize * 3);
    for rgb in pixels {
        assert!(rgb.is_finite());
        bytes.extend(rgb.to_array().map(display));
    }
    write_png(path, size, size, &bytes)
}

pub(crate) fn write_png(path: &Path, width: u32, height: u32, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::RelativeColorimetric);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(bytes)?;
    writer.finish()?;
    println!("{}", path.display());
    Ok(())
}
