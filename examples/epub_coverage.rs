//! Compare visible text runs to independently traversed EPUB body text.
//! No text or title leaves this process.
use anyhow::{Result, ensure};
use leaf::{epub::{Document, Layout}, Source};
use std::{io::{self, Read}, path::Path};
use unicode_normalization::UnicodeNormalization;

fn normalized(s:&str)->String {
    s.nfc().filter(|c|!c.is_whitespace() && !matches!(*c,'\u{feff}'|'\u{200b}'|'\u{00ad}')).collect()
}

fn main()->Result<()> {
    let path=std::env::args_os().nth(1).ok_or_else(||anyhow::anyhow!("Missing sample"))?;
    let path=Path::new(&path);
    ensure!(path.file_name().is_some_and(|f|f=="Sample.epub"), "Use the isolated sample");
    let mut text=String::new();
    io::stdin().lock().take(64*1024*1024).read_to_string(&mut text)?;
    let original=normalized(&text);
    let mut doc=Document::new(leaf::load_book(path)?,Layout::default())?;
    let mut display=String::new();
    let mut rendered=String::new();
    let mut images=0;
    let meta=doc.meta();
    for index in 0..meta.sizes.len() {
        let page=doc.text(index)?;
        display.push_str(&page.value);
        images+=page.images;
        for l in &page.letters {
            rendered.push_str(&page.value[l.start..l.end]);
        }
    }
    let actual=normalized(&display);
    let drawn=normalized(&rendered);
    let prefix=actual.chars().zip(original.chars()).take_while(|(a,b)|a==b).count();
    let suffix=actual.chars().rev().zip(original.chars().rev()).take_while(|(a,b)|a==b).count();
    println!("{}",serde_json::json!({"input":original.chars().count(),"shaped":drawn.chars().count(),
        "placed":actual.chars().count(),"images":images,"pages":meta.sizes.len(),
        "textMatches":original==actual,"rangesMatch":drawn==actual,"commonStart":prefix,"commonEnd":suffix}));
    Ok(())
}
