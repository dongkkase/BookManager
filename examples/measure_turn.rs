//! Frame generation time for a single page turn, independent of the window server and GPU.
//! Use --verify separately for an exact digest of every frame, including padding.
//! LEAF_FIXTURE_INPUT may point at four page images exported by measure_pages.
use leaf::{Raster, curl::{Book, Leaf, Turn, ease}};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, hint::black_box, time::Instant};

fn sheet(width: u32, height: u32, index: u32) -> Raster {
    let mut pixels = vec![0; (4 * width * height) as usize];
    for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i as u32 % width;
        let y = i as u32 / width;
        *p = [(x + 53 * index) as u8, (y + 83 * index) as u8,
            ((x ^ y) + 97 * index) as u8, 255];
    }
    Raster {width, height, pixels}
}

fn measure(name: &str, width: u32, height: u32, spread: bool, margin: (u32, u32), mode: &str) {
    let source = std::env::var_os("LEAF_FIXTURE_INPUT").map(std::path::PathBuf::from);
    let sheets: [_; 4] = std::array::from_fn(|i| {
        let Some(dir) = &source else { return sheet(width, height, i as u32); };
        let mut page = image::open(dir.join(format!("page-{i}.png"))).expect("fixture page").into_rgba8();
        for p in page.pixels_mut() { p.0.swap(0, 2); }
        Leaf { width: page.width(), height: page.height(), pixels: page.as_raw() }
            .resample(width, height).expect("fixture size")
    });
    let leaves = sheets.each_ref().map(Leaf::from_page);
    let scene = if spread {
        Book::new(width, height, leaves)
    } else {
        Book::single(width, height, leaves[0], leaves[2])
    }.unwrap();
    let mut digest = Sha256::new();
    let mut times = Vec::new();
    let mut history = VecDeque::new();
    for step in 0..4 {
        let left = step % 2 == 1;
        let top = step >= 2;
        for n in 0..=36 {
            let t = n as f32 / 36.;
            let turn = if top {
                Turn {left, top, touch: 0.16 + 0.32 * t, progress: t}
            } else {
                Turn::key(ease(t), left)
            };
            let start = Instant::now();
            let frame = if margin == (0, 0) {
                scene.render(turn)
            } else {
                scene.render_padded(turn, margin).unwrap()
            };
            let ns = start.elapsed().as_nanos() as u64;
            if mode == "--verify" {
                digest.update(&frame.pixels);
            } else if n != 0 && n != 36 {
                times.push(ns);
            }
            history.push_back(black_box(frame));
            if history.len() > 2 {
                history.pop_front();
            }
        }
    }
    if mode == "--verify" {
        let hex = digest.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>();
        println!("{name} {hex}");
    } else if mode == "--samples" {
        println!("{name} {times:?}");
    } else {
        times.sort_unstable();
        let ms = |percent: usize| times[(times.len() * percent).div_ceil(100) - 1] as f64 / 1_000_000.;
        println!("{name} n={} median={:.3}ms p95={:.3}ms", times.len(), ms(50), ms(95));
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    measure("spread", 720, 1000, true, (0, 0), &mode);
    measure("single", 980, 1350, false, (0, 0), &mode);
    measure("padded", 523, 746, true, (61, 34), &mode);
}
