//! One package generator for the authoring source pane, proof reader and export.
//! Display and synthesis settings are serialized into local XHTML/CSS only.
use super::*;
use crate::{work::Progress,publication::extension};
use std::fmt::Write as _;
use tts::{Dictionary,Tags};
use unicode_normalization::UnicodeNormalization;

mod inspect;
mod xhtml;
mod styles;
mod manifest;
mod archive;
#[cfg(test)]
mod tests;

pub(crate) use inspect::{Report,Spot};

fn string<'a>(value:&'a Value,key:&str)->&'a str {value[key].as_str().unwrap_or_default()}
fn number(value:&Value,key:&str,fallback:f64)->f64 {value[key].as_f64().unwrap_or(fallback)}
fn fallback<'a>(text:&'a str,default:&'a str)->&'a str {if text.is_empty() {default} else {text}}

fn xml(text:&str)->String {
    let mut value=String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&'=>value.push_str("&amp;"),'<'=>value.push_str("&lt;"),'>'=>value.push_str("&gt;"),
            '"'=>value.push_str("&quot;"),'\''=>value.push_str("&apos;"),_=>value.push(c),
        }
    }
    value
}

// Preserve line breaks inside XML attributes (notably multi-line TTS replacements).
fn attribute(text:&str)->String {xml(text).replace('\n',"&#10;").replace('\r',"&#13;").replace('\t',"&#9;")}

fn plain(node:&Node)->String {
    let mut text=String::new();
    node.visit(&mut |n|text.push_str(&n.text));
    text
}

pub(crate) fn body_title(ch:&Chapter)->Option<&Node> {
    let first=ch.content.content.iter().find(|n|n.kind!="paragraph" ||
        n.content.iter().any(|v|!(v.kind=="hardBreak" || v.kind=="text" && v.text.trim().is_empty())))?;
    let compact=|s:&str|s.split_whitespace().collect::<Vec<_>>().join(" ").nfc().collect::<String>();
    (first.kind=="heading" && !ch.title.trim().is_empty() && compact(&plain(first))==compact(&ch.title)).then_some(first)
}

fn valid_xml(text:&str)->Result<()> {
    let doc=roxmltree::Document::parse_with_options(text,roxmltree::ParsingOptions{
        allow_dtd:true,nodes_limit:6_000_000,..Default::default()
    }).context("생성한 XML 문서의 구조를 확인하세요.")?;
    let mut ids=HashSet::new();
    for n in doc.descendants().filter(|n|n.is_element()) {
        if let Some(id)=n.attribute("id") {ensure!(ids.insert(id),"같은 문서에 ID가 중복됩니다.");}
    }
    Ok(())
}

struct Edition<'a> {
    project:&'a Project,
    assets:HashMap<&'a str,&'a Asset>,
    dictionary:Dictionary,
}

impl<'a> Edition<'a> {
    fn new(project:&'a Project)->Result<Self> {
        Ok(Self{project,assets:project.assets.iter().map(|a|(a.id.as_str(),a)).collect(),
            dictionary:Dictionary::new(tts::words(project)?)?})
    }

    fn asset(&self,attrs:&Value)->Result<&'a Asset> {
        self.assets.get(string(attrs,"assetId")).copied().context("연결한 자료를 찾지 못했습니다.")
    }
}

pub(crate) fn source(p:&Project,i:usize)->Result<String> {
    let ch=p.chapters.get(i).context("장이 없습니다.")?;
    ch.validate()?;
    let html=Edition::new(p)?.chapter(ch)?;
    valid_xml(&html)?;
    Ok(html)
}

impl Book {
    pub fn screen(&self,i:usize)->Result<leaf::epub::Screen> {
        let p=&self.project;
        let html=source(p,i)?;
        let ch=&p.chapters[i];
        let mut styles=vec![("EPUB/styles/book.css".into(),styles::book(p).into())];
        if !ch.css.is_empty() {styles.push((format!("EPUB/styles/{}.css",ch.id),ch.css.as_str().into()));}
        let resources=p.assets.iter().filter_map(|a|
            Some((format!("EPUB/assets/{}",a.filename()),self.resources.get(&a.id)?.clone()))).collect();
        Ok(leaf::epub::Screen{path:format!("EPUB/text/{}.xhtml",ch.id),html,styles,resources})
    }
}
