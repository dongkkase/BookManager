//! Offline accuracy check. Inputs are four synthetic leaves from measure_pages.
use anyhow::{Result,ensure};
use leaf::{curl::{Book,Leaf,Turn},Raster};
use std::{path::PathBuf,time::Instant};

fn main()->Result<()> {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let out=dir.join("native");
    std::fs::create_dir_all(&out)?;
    let mut pages=vec![];
    for i in 0..4 {
        let image=image::open(dir.join(format!("page-{i}.png")))?.into_rgba8();
        pages.push(Raster::from_rgba(image.width(),image.height(),image.into_raw()));
    }
    let (w,h)=(pages[0].width,pages[0].height);
    let book=Book::new(w,h,std::array::from_fn(|i|Leaf::from_page(&pages[i]))).unwrap();
    let single=Book::single(w,h,Leaf::from_page(&pages[0]),Leaf::from_page(&pages[1])).unwrap();
    let mut times=vec![];
    for (name,left,top,touch) in [("next",false,false,0.86),("prev",true,false,0.86),
        ("top",false,true,0.28),("drag",true,true,0.47),
        ("single",false,false,0.86),("single-prev",true,true,0.28)] {
        for percent in [0,4,10,16,22,28,33,40,50,60,70,80,85,90,95,98,100] {
            let turn=Turn{progress:percent as f32*0.01,left,top,touch};
            let t=Instant::now();
            let mut image=if name.starts_with("single"){single.render(turn)}else{book.render(turn)};
            times.push(t.elapsed().as_secs_f64()*1000.);
            for p in image.pixels.as_chunks_mut::<4>().0 {p.swap(0,2);ensure!(p[3]==255);}
            image::save_buffer(out.join(format!("{name}-{percent}.png")),&image.pixels,image.width,h,image::ColorType::Rgba8)?;
        }
    }
    // The report samples this evenly spaced clock at each measured draw.
    // It uses the same synthetic leaves for all three timing traces.
    let tile_width = 360;
    let tile_height = (h as f32 * tile_width as f32 / (2 * w) as f32).round() as u32;
    let mut atlas = image::RgbImage::new(tile_width * 10, tile_height * 10);
    for i in 0..100 {
        let t = i as f32 / 99.;
        let mut frame = book.render(Turn::key(leaf::curl::ease(t), false));
        for pixel in frame.pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let rgba = image::RgbaImage::from_raw(2 * w, h, frame.pixels).unwrap();
        let tile = image::imageops::resize(&rgba, tile_width, tile_height, image::imageops::FilterType::Triangle);
        for (x, y, color) in tile.enumerate_pixels() {
            atlas.put_pixel(i % 10 * tile_width + x, i / 10 * tile_height + y,
                image::Rgb([color[0],color[1],color[2]]));
        }
    }
    atlas.save(dir.join("playback.png"))?;
    times.sort_by(f64::total_cmp);
    println!("{}x{} frames={} median={:.2}ms p95={:.2}ms max={:.2}ms",w*2,h,times.len(),times[times.len()/2],times[times.len()*95/100],times.last().unwrap());
    Ok(())
}
