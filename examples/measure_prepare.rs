//! Timing the preparation of two high-density spreads. Each of the four
//! sources already exists in the viewer cache. Keep all four outputs alive.
use image::{RgbaImage, imageops};
use leaf::curl::Leaf;
use std::{hint::black_box, time::Instant};

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let cache: [_; 4] = std::array::from_fn(|i| RgbaImage::from_fn(1440, 2000, |x, y| {
        image::Rgba([(5 * x + y + i as u32) as u8, (13 * y) as u8, (x ^ y) as u8, 255])
    }));
    let prepare = |source: &RgbaImage, original| {
        if original {
            imageops::resize(source, 720, 1000, imageops::FilterType::Triangle).into_raw()
        } else {
            Leaf {width: 1440, height: 2000, pixels: source.as_raw()}
                .resample(720, 1000).unwrap().pixels
        }
    };
    if mode == "--verify" {
        for image in &cache {
            assert!(prepare(image, true) == prepare(image, false));
        }
        println!("All four pages match");
        return;
    }
    let mut elapsed = Vec::new();
    for round in 0..9 {
        let start = Instant::now();
        let pages = cache.each_ref().map(|source| prepare(source, mode == "--original"));
        let ns = start.elapsed().as_nanos();
        if round > 0 { elapsed.push(ns); }
        black_box(pages);
    }
    elapsed.sort_unstable();
    println!("series {elapsed:?}");
    println!("median {:.3}ms", (elapsed[3] + elapsed[4]) as f64 / 2_000_000.);
}
