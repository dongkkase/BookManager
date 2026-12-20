//! Measure synthetic GPUI screenshots against the two other viewers.
//! The middle reading area excludes the toolbar, tray and footer. Panels
//! and notices within that area intentionally count as part of the result.
use anyhow::{Result, ensure};
use image::RgbImage;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Write, path::Path};

fn compare(a: &RgbImage, b: &RgbImage, top: u32, end: u32) -> Value {
    let mut error = 0u64;
    let mut large = 0u64;
    let width = a.width();
    let pixels = width as u64 * (end - top) as u64;
    let range = (top * width * 3) as usize..(end * width * 3) as usize;
    let first = a.as_raw()[range.clone()].as_chunks::<3>().0;
    let second = b.as_raw()[range].as_chunks::<3>().0;
    for (x, y) in first.iter().zip(second) {
        let d = [x[0].abs_diff(y[0]), x[1].abs_diff(y[1]), x[2].abs_diff(y[2])];
        error += d.iter().map(|v| *v as u64).sum::<u64>();
        large += u64::from(d.iter().any(|v| *v > 24));
    }
    json!({"mae":error as f64 / (3 * pixels) as f64, "large":large, "pixels":pixels})
}

fn capture(path: &Path, engine: &str, scene: &str) -> Result<RgbImage> {
    let path = path.join(engine).join(format!("{scene}.png"));
    ensure!(path.is_file() && !path.is_symlink(), "Missing screenshot");
    let image = image::open(path)?.into_rgb8();
    ensure!(image.dimensions() == (1280, 900), "Unexpected window size");
    Ok(image)
}

fn main() -> Result<()> {
    let arg = std::env::args_os().nth(1).expect("Provide the screenshot folder");
    let path = Path::new(&arg);
    let mut report = BTreeMap::new();
    for scene in [
        "pdf", "pdf-settings", "pdf-search", "pdf-spread", "pdf-scroll", "pdf-fold", "pdf-corner",
        "epub", "epub-toc", "epub-settings", "epub-optimized", "epub-spread", "epub-scroll",
        "epub-fold", "epub-corner",
    ] {
        let native = capture(path, "native", scene)?;
        let electron = capture(path, "electron", scene)?;
        let hybrid = capture(path, "gpui", scene)?;
        let crop = match scene.split_once('-').map(|s|s.1) {
            Some("fold") => Some((530,396)),
            Some("corner") => Some((700,60)),
            _ => None,
        };
        let bottom = if scene.ends_with("-scroll") {784} else {742};
        let mut views = BTreeMap::new();
        for (pair, left, right) in [
            ("electron", &electron, &native),
            ("gpui", &hybrid, &native),
            ("web", &electron, &hybrid),
        ] {
            let detail = crop.map(|(x, y)| {
                let a = image::imageops::crop_imm(left,x,y,420,336).to_image();
                let b = image::imageops::crop_imm(right,x,y,420,336).to_image();
                compare(&a, &b, 0, 336)
            });
            views.insert(pair, json!({
                "window": compare(left, right, 0, 900),
                "stage": compare(left, right, 51, bottom),
                "detail": detail,
            }));
        }
        report.insert(scene, views);
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    serde_json::to_writer_pretty(&mut out, &report)?;
    writeln!(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threshold_uses_largest_channel_and_crops_before_counting() {
        let a = RgbImage::new(2, 2);
        let mut b = a.clone();
        b.put_pixel(0, 0, image::Rgb([255, 255, 255]));
        b.put_pixel(0, 1, image::Rgb([0, 24, 0]));
        b.put_pixel(1, 1, image::Rgb([0, 0, 30]));
        let result = compare(&a, &b, 1, 2);
        assert_eq!(result["large"], 1);
        assert_eq!(result["pixels"], 2);
        assert_eq!(result["mae"], 9.);
    }
}
