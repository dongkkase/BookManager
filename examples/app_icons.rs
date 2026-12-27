//! Regenerate the desktop and website icons from the homepage mark.
//! cargo run --release --locked --example app_icons [-- --check]
use anyhow::{Context, Result, ensure};
use image::{
    ExtendedColorType, ImageEncoder, Rgba, RgbaImage,
    codecs::{ico::{IcoEncoder, IcoFrame}, png::PngEncoder},
    imageops::{FilterType, resize},
};
use std::{collections::BTreeMap, fs, path::Path};

const MARK: &[u8] = include_bytes!("../docs/home/mark.svg");

fn png(rgba: &[u8], size: u32) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes).write_image(rgba, size, size, ExtendedColorType::Rgba8)?;
    Ok(bytes)
}

fn menu_template() -> Result<Vec<u8>> {
    // AppKit tints the alpha mask. Keep the cat and book solid, with the
    // cream pages and facial features cut out before downsampling.
    let rgba = leaf::epub::svg_pixels(MARK, 256, 256, false).context("Invalid homepage mark")?;
    let mut mask = RgbaImage::from_raw(256, 256, rgba).context("Invalid icon size")?;
    for pixel in mask.pixels_mut() {
        let alpha = if pixel[2] < 128 { pixel[3] } else { 0 };
        *pixel = Rgba([0, 0, 0, alpha]);
    }
    png(&resize(&mask, 32, 32, FilterType::Lanczos3), 32)
}

fn main() -> Result<()> {
    let check = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "--check" => true,
        _ => anyhow::bail!("Usage: app_icons [--check]"),
    };
    let write = |name: &str, bytes: &[u8]| -> Result<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        if check {
            ensure!(fs::read(path)? == bytes, "Outdated icon: {name}");
        } else {
            fs::write(path, bytes)?;
        }
        Ok(())
    };
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut images = BTreeMap::new();
    for size in sizes.into_iter().chain([512, 1024]) {
        let rgba = leaf::epub::svg_pixels(MARK, size, size, false).context("Invalid homepage mark")?;
        images.insert(size, png(&rgba, size)?);
    }
    for name in ["assets/app.png", "backup/legacy2/src/images/app-1024.png"] {
        write(name, &images[&1024])?;
    }
    for name in ["docs/app.png", "backup/legacy2/src/images/app.png"] {
        write(name, &images[&256])?;
    }
    write("assets/tray.png", &images[&32])?;
    let template = menu_template()?;
    for name in ["assets/tray-template.png", "backup/legacy2/src/images/trayTemplate@2x.png"] {
        write(name, &template)?;
    }

    let mut frames = Vec::new();
    for size in sizes {
        frames.push(IcoFrame::with_encoded(images[&size].as_slice(), size, size, ExtendedColorType::Rgba8)?);
    }
    let mut ico = Vec::new();
    IcoEncoder::new(&mut ico).encode_images(&frames)?;
    for name in ["docs/app.ico", "backup/legacy2/app.ico", "backup/legacy2/src/images/app.ico"] {
        write(name, &ico)?;
    }

    // Each ICNS chunk includes its eight-byte header in its length.
    let mut icns = b"icns\0\0\0\0".to_vec();
    for (kind, size) in [
        (b"icp4", 16), (b"ic11", 32), (b"icp5", 32), (b"ic12", 64),
        (b"ic07", 128), (b"ic13", 256), (b"ic08", 256), (b"ic14", 512),
        (b"ic09", 512), (b"ic10", 1024),
    ] {
        let data = &images[&size];
        icns.extend(kind);
        icns.extend((data.len() as u32 + 8).to_be_bytes());
        icns.extend(data);
    }
    let length = icns.len() as u32;
    icns[4..8].copy_from_slice(&length.to_be_bytes());
    write("assets/BookManager.icns", &icns)
}
