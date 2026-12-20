//! Compare local samples. Neither traces nor page rasters are public report files.
#[cfg(not(unix))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("EPUB 조판 비교 도구는 macOS의 전용 임시 폴더에서 실행하세요.")
}

#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    use anyhow::{Result, ensure, Context};
    use leaf::{epub::{Document, Layout}, Size, Source};
    use serde_json::{Value,json};
    use std::{env, fs, path::Path, os::unix::fs::PermissionsExt, time::Instant};
    use unicode_normalization::UnicodeNormalization;

    let cwd = env::current_dir()?.canonicalize()?;
    ensure!(cwd.starts_with("/private/") && cwd.metadata()?.permissions().mode() & 0o077 == 0,
        "Use the private temporary workspace");
    let args = env::args().skip(1).collect::<Vec<_>>();
    ensure!(args.len() >= 2 && args.iter().all(|s| !s.is_empty() &&
        s.chars().all(|c| c.is_ascii_alphanumeric() || c=='-' || c=='_')), "Expected source and output names");
    let refdir = Path::new(&args[0]);
    let out = Path::new(&args[1]);
    fs::create_dir_all(out)?;
    ensure!(refdir.canonicalize()?.starts_with(&cwd) && out.canonicalize()?.starts_with(&cwd));
    let mut files = fs::read_dir(refdir)?.filter_map(Result::ok).map(|e| e.path()).collect::<Vec<_>>();
    files.sort();
    for file in files.iter().filter(|p| p.extension().is_some_and(|v|v=="json")) {
        let key = file.file_stem().unwrap().to_string_lossy();
        let (id,w) = key.split_once('-').context("sample name")?;
        if args.len()>2 && !args[2..].iter().any(|s|s==id) { continue; }
        let output = out.join(file.file_name().unwrap());
        if output.exists() { continue; }
        let input = Path::new("pool").join(format!("{id}.epub"));
        ensure!(input.canonicalize()?.starts_with(cwd.join("pool")) && !input.is_symlink());
        let reference: Value = serde_json::from_slice(&fs::read(file)?)?;
        let width = w.parse::<f32>()?;
        let pad = reference["pad"].as_f64().context("padding")? as f32;
        let height = reference["height"].as_f64().context("height")? as f32;
        ensure!(reference["width"].as_f64()==Some(width as f64) && pad>=0.);
        let layout = Layout{width,height,pad_x:pad,pad_y:pad,..Layout::default()};
        let start = Instant::now();
        let mut doc = match Document::new(leaf::load_book(&input)?,layout) {
            Ok(doc) => doc,
            Err(e) => {
                println!("Failed {id} {e}");
                continue;
            }
        };
        let elapsed = start.elapsed().as_millis();
        let meta = doc.meta();
        let mut items = vec![];
        for c in reference["items"].as_array().unwrap() {
            let idx = &c["idx"];
            let Some((base,mut audit)) = doc.audit(&c["name"].as_str().unwrap().nfc().collect::<String>()) else { continue; };
            audit["idx"] = idx.clone();
            let n = audit["count"].as_u64().unwrap() as usize;
            let prefix = format!("{id}-{w}-{idx}-");
            for img in files.iter().filter(|p|p.extension().is_some_and(|s|s=="png")) {
                let Some(page) = img.file_stem().unwrap().to_str().unwrap().strip_prefix(&prefix) else {continue};
                let page: usize = page.parse()?;
                if page>=n { continue; }
                let dpr = env::var("BM_DPR").ok().and_then(|s|s.parse::<f32>().ok()).unwrap_or(1.);
                let mut buf = doc.render(base+page, Size{w:width*dpr,h:height*dpr})?;
                for px in buf.pixels.as_chunks_mut::<4>().0 { px.swap(0,2); }
                image::save_buffer(out.join(img.file_name().unwrap()),&buf.pixels,buf.width,buf.height,image::ColorType::Rgba8)?;
            }
            items.push(audit);
        }
        let pages = meta.sizes.len();
        println!("Read {id} {w} {pages} {} {elapsed}ms",items.len());
        fs::write(output, serde_json::to_vec(&json!({"pages":pages,"addedCover":meta.added_cover,"items":items,"faces":doc.face_ids()}))?)?;
    }
    Ok(())
}
