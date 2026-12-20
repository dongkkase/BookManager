//! Offline smoke check. Never prints paths, text, or titles. Only export generated fixtures.
use anyhow::{Result, ensure};
use leaf::{Source, Size};
use std::{path::Path, time::Instant};

fn pages(doc: &mut impl Source, started: Instant) -> Result<()> {
    let meta = doc.meta();
    println!("prepared {} pages / {} headings in {}ms", meta.sizes.len(), meta.toc.len(), started.elapsed().as_millis());
    let n: usize = std::env::var("LEAF_PAGES").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    for (i,original) in meta.sizes.iter().take(n).enumerate() {
        let size = original.fit(Size { w: 624., h: if original.w==526. { 663. } else { 611. } });
        let then = Instant::now();
        let raster = doc.render(i, size)?;
        let rendered = then.elapsed().as_millis();
        ensure!(raster.pixels.len() == (raster.width*raster.height*4) as usize);
        let text = doc.text(i)?;
        let nonwhite = raster.pixels.as_chunks::<4>().0.iter().filter(|s| s[0] < 240 || s[1] < 240 || s[2] < 240).count();
        let rect = text.letters.first().map(|s| s.rect);
        println!("{i} {}x{} paint={rendered}ms total={}ms chars={} links={} ink={nonwhite} rect={rect:?}",
            raster.width, raster.height, then.elapsed().as_millis(), text.letters.len(), text.links.len());
        if let Some(dir) = std::env::var_os("LEAF_FIXTURE_OUTPUT") {
            let mut pixels = raster.pixels;
            for p in pixels.as_chunks_mut::<4>().0 { p.swap(0,2); }
            image::save_buffer(Path::new(&dir).join(format!("page-{i}.png")), &pixels, raster.width, raster.height,
                image::ColorType::Rgba8)?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let t = Instant::now();
    let path = std::env::args_os().nth(1).expect("input");
    let path = Path::new(&path);
    if std::env::var_os("LEAF_FIXTURE_OUTPUT").is_some() {
        ensure!(matches!(path.file_stem().and_then(|s|s.to_str()), Some("01 Coast"|"02 바다를 걷는 시간")));
    }
    let data = leaf::load_book(path)?;
    if path.extension().is_some_and(|s| s.eq_ignore_ascii_case("pdf")) {
        let pdf = leaf::pdf::Pdf::new(std::sync::Arc::new(data))?;
        pages(&mut leaf::pdf::Document::new(&pdf)?, t)
    } else {
        let mut layout=leaf::epub::Layout::default();
        if let Ok(size)=std::env::var("LEAF_SIZE") {layout.font_size=size.parse()?;}
        pages(&mut leaf::epub::Document::new(data,layout)?,t)
    }
}
