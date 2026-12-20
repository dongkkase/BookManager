//! Produce independent Rust frames for the side-by-side visual demonstration.
//! Read only the four generated test leaves for each file type.
use anyhow::{Result, ensure};
use leaf::{Raster, curl::{Book, Leaf, Turn, ease}};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn render(root: &Path, format: &str) -> Result<()> {
    let target = root.join("movie").join(format);
    std::fs::create_dir(&target)?;
    let mut pages = Vec::new();
    for i in 0..4 {
        let image = image::open(root.join(format).join(format!("page-{i}.png")))?.into_rgba8();
        ensure!(image.width() <= 1024 && image.height() <= 1024, "Use the generated fixtures");
        pages.push(Raster::from_rgba(image.width(), image.height(), image.into_raw()));
    }
    let (width, height) = (pages[0].width, pages[0].height);
    let mut durations = Vec::new();
    for (scene, steps, top, left, touch) in [
        ("ahead", 36, false, false, 0.86),
        ("back", 36, false, true, 0.86),
        ("high", 108, true, false, 0.28),
        ("low", 108, true, true, 0.47),
    ] {
        let order = if left {[2,3,0,1]} else {[0,1,2,3]};
        let book = Book::new(width, height, order.map(|i| Leaf::from_page(&pages[i]))).unwrap();
        for i in 0..=steps {
            let turn = Turn {progress: ease(i as f32 / steps as f32), left, top, touch};
            let start = Instant::now();
            let mut image = book.render(turn);
            durations.push(start.elapsed().as_secs_f64()*1e3);
            for pixel in image.pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0,2);
                ensure!(pixel[3] == 255);
            }
            image::save_buffer(target.join(format!("{scene}-{i}.png")), &image.pixels,
                image.width, height, image::ColorType::Rgba8)?;
        }
    }
    durations.sort_by(f64::total_cmp);
    println!("{format} · {} renderer samples · median {:.3} ms · p95 {:.3} ms",
        durations.len(), durations[durations.len()/2], durations[durations.len()*95/100]);
    Ok(())
}

fn main() -> Result<()> {
    let root = PathBuf::from(std::env::args_os().nth(1).expect("fixture directory")).canonicalize()?;
    std::fs::create_dir(root.join("movie"))?;
    for format in ["pdf", "epub"] {
        render(&root, format)?;
    }
    Ok(())
}
