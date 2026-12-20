//! Piped, short-lived statistics for the controlled PDF.js comparison.
//! Text, object names, image files and the per-cell data never enter the report.
use anyhow::{Result, ensure};
use leaf::{Size, Source, pdf::{Document, Pdf}};
use std::{io::IsTerminal, path::Path};

fn main() -> Result<()> {
    ensure!(!std::io::stdout().is_terminal(), "For the comparison utility only");
    let path = std::env::args_os().nth(1).ok_or_else(||anyhow::anyhow!("Missing local sample"))?;
    let path = Path::new(&path);
    ensure!(path.file_name().is_some_and(|f| f == "Sample.pdf"), "Use the isolated sample");
    let pdf = Pdf::new(std::sync::Arc::new(leaf::load_book(path)?))?;
    let mut doc = Document::new(&pdf)?;
    let mut values = vec![];
    for (i, original) in doc.meta().sizes.iter().enumerate() {
        let bounds = original.fit(Size { w: 624., h: 611. });
        let page = doc.render(i, bounds)?;
        let mut sums = [0u64; 256];
        let mut counts = [0u64; 256];
        let mut ink = 0u64;
        let mut darkest = 255u8;
        for (n, pixel) in page.pixels.as_chunks::<4>().0.iter().enumerate() {
            let x = n % page.width as usize;
            let y = n / page.width as usize;
            let cell = y * 16 / page.height as usize * 16 + x * 16 / page.width as usize;
            sums[cell] += pixel[..3].iter().map(|&v|v as u64).sum::<u64>();
            counts[cell] += 3;
            let min = *pixel[..3].iter().min().unwrap();
            darkest = darkest.min(min);
            ink += u64::from(min < 240);
        }
        let mean: Vec<_> = sums.iter().zip(counts).map(|(s,n)|*s as f64/n.max(1) as f64).collect();
        let detail = if ink == 0 {
            let probe = doc.render(i, Size { w: page.width as f32 * 3., h: page.height as f32 * 3. })?;
            Some(probe.pixels.as_chunks::<4>().0.iter().filter(|p|p[..3].iter().any(|&v|v<240)).count())
        } else { None };
        values.push((page.width, page.height, ink, mean, darkest, detail));
    }
    println!("{}", serde_json::to_string(&values)?);
    Ok(())
}
