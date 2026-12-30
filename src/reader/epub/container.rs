//! Bounded in-memory EPUB container. Hrefs are ZIP keys, never OS paths.
use anyhow::{Context, Result, ensure};
use percent_encoding::percent_decode_str;
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::sync::{Arc,OnceLock};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

enum Storage {
    Zip(ZipArchive<Cursor<crate::BookBytes>>),
    Editing(Vec<Arc<[u8]>>),
}

pub struct Archive {
    storage: Storage,
    entries: HashMap<String,usize>,
    folded: HashMap<String,Option<String>>,
    image_names:OnceLock<HashMap<String,Option<String>>>,
    remaining: usize,
    package_path: String,
}

pub fn resolve(base: &str, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.len()>4096 || raw.starts_with("//") {return None;}
    let (file, fragment)=raw.split_once('#').unwrap_or((raw,""));
    let file=file.split('?').next().unwrap_or("");
    let name=percent_decode_str(file).decode_utf8().ok()?.replace('\\',"/");
    if name.contains([':', '\0']) || name.starts_with("//") {return None;}
    let mut result=vec![];
    if !name.starts_with('/') {
        result.extend(base.split('/').filter(|s|!s.is_empty()));
        if !name.is_empty(){result.pop();}
    }
    for piece in name.split('/') {
        match piece {
            ""|"."=>{},
            ".."=>{result.pop()?;}
            _=>result.push(piece),
        }
    }
    if result.is_empty(){return None;}
    let mut key=result.join("/");
    if !fragment.is_empty() {
        key.push('#');
        key.push_str(&percent_decode_str(fragment).decode_utf8_lossy());
    }
    Some(key.nfc().collect())
}

fn decode(bytes: &[u8]) -> String {
    if let Some((enc, offset))=encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(&bytes[offset..]).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(val)=>val.to_string(),
        Err(_)=>encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

impl Archive {
    pub fn new(bytes: impl Into<crate::BookBytes>) -> Result<Self> {
        let mut zip=ZipArchive::new(Cursor::new(bytes.into()))?;
        ensure!(zip.len()<=32_768,"EPUB에 파일이 너무 많습니다.");
        let mut entries=HashMap::new();
        let mut folded=HashMap::new();
        for i in 0..zip.len() {
            let ent=zip.by_index_raw(i)?;
            if ent.is_dir() || ent.name().len()>4096 {continue;}
            let path=ent.name().replace('\\',"/");
            let name:String=path.trim_start_matches("./").trim_start_matches('/').nfc().collect();
            folded.entry(name.to_lowercase()).and_modify(|v: &mut Option<String>| {
                if v.as_ref() != Some(&name) { *v = None; }
            }).or_insert_with(|| Some(name.clone()));
            entries.entry(name).or_insert(i);
        }
        Ok(Self{storage:Storage::Zip(zip),entries,folded,image_names:OnceLock::new(),remaining:256*1024*1024,package_path:String::new()})
    }

    /// Keys are local publication paths. No lookup on the host filesystem.
    pub(super) fn editing(files:Vec<(String,Arc<[u8]>)>)->Self {
        let (entries,values)=files.into_iter().enumerate().map(|(i,(name,data))|((name,i),data)).unzip();
        Self{storage:Storage::Editing(values),entries,folded:HashMap::new(),
            image_names:OnceLock::new(),remaining:256*1024*1024,package_path:"EPUB/package.opf".into()}
    }

    // Prefer an exact ZIP entry. Only repair a case mismatch when unambiguous.
    pub fn names(&self)->impl Iterator<Item=&str> {self.entries.keys().map(String::as_str)}

    pub fn canonical(&self, path:&str) -> Option<&str> {
        // An encoded %23 in a ZIP name is data. Check that exact name first.
        if let Some((key,_)) = self.entries.get_key_value(path) { return Some(key); }
        let name = path.split('#').next()?;
        if let Some((key,_)) = self.entries.get_key_value(name) { return Some(key); }
        self.folded.get(&name.to_lowercase())?.as_deref()
    }

    pub fn picture(&self, chapter:&str, src:&str) -> Option<String> {
        self.picture_origin(chapter,src).map(|(path,_)|path)
    }

    pub fn picture_origin(&self, chapter:&str, src:&str) -> Option<(String,bool)> {
        let src=src.trim().split('#').next()?.trim();
        if src.is_empty() || src.starts_with('?') {return None;}
        let target = resolve(chapter,src)?;
        if let Some(found) = self.canonical(&target) { return Some((found.to_owned(),false)); }
        // Some converted books use the OPF folder for all image URLs, even in
        // nested chapters. Try that exact ZIP key without searching by filename.
        let from_package = resolve(&self.package_path,src)?;
        self.canonical(&from_package).map(|found|(found.to_owned(),true))
    }

    // Only after all explicit candidate paths fail, try a single unambiguous
    // filename inside this book. Editing must still reveal broken resource paths.
    pub(super) fn image_by_name(&self,chapter:&str,src:&str)->Option<String> {
        if matches!(&self.storage,Storage::Editing(_)) || src.len()>4096 {return None;}
        let file=src.trim().split(['#','?']).next()?;
        if file.is_empty() || file.ends_with(['/','\\']) || file.chars().any(char::is_control) {return None;}
        let path=resolve(chapter,file)?;
        let name=path.rsplit('/').next()?.to_lowercase();
        let supported=|name:&str|matches!(name.rsplit_once('.').map(|(_,ext)|ext),
            Some("png"|"jpeg"|"jpg"|"gif"|"svg"|"webp"|"bmp"));
        if !supported(&name) {return None;}
        let index=self.image_names.get_or_init(||{
            let mut names=HashMap::new();
            for key in self.entries.keys() {
                let name=key.rsplit('/').next().unwrap_or_default().to_lowercase();
                if !supported(&name) || key.contains([':', '\0']) || key.split('/').any(|s|s=="..") {continue;}
                names.entry(name).and_modify(|value|*value=None).or_insert_with(||Some(key.clone()));
            }
            names
        });
        index.get(&name)?.clone()
    }

    pub(super) fn reserve_bitmap(&mut self,size:usize)->Option<()> {
        self.remaining=self.remaining.checked_sub(size)?;
        Some(())
    }

    pub fn data(&mut self, path:&str, max:usize) -> Result<Vec<u8>> {
        let key=self.canonical(path).context("책의 내부 리소스가 없습니다.")?;
        let index=*self.entries.get(key).context("책의 내부 리소스가 없습니다.")?;
        let limit=max.min(self.remaining);
        let zip=match &mut self.storage {
            Storage::Zip(zip)=>zip,
            Storage::Editing(values)=>{
                let bytes=values.get(index).context("미리보기 자료를 찾지 못했습니다.")?;
                ensure!(bytes.len()<=limit,"EPUB 내부 리소스가 제한 크기를 초과했습니다.");
                self.remaining-=bytes.len();
                return Ok(bytes.to_vec());
            }
        };
        let file=zip.by_index(index)?;
        ensure!(file.size()<=limit as u64,"EPUB 내부 리소스가 제한 크기를 초과했습니다.");
        let mut out=Vec::with_capacity(file.size() as usize);
        file.take(limit as u64+1).read_to_end(&mut out)?;
        ensure!(out.len()<=limit,"압축을 풀 수 없습니다.");
        self.remaining-=out.len();
        Ok(out)
    }

    // A clip is owned by the playback worker, never retained by layout.
    // Reading the same cue twice must not deplete the page resource budget.
    pub fn sound(&mut self,key:&str)->Result<Vec<u8>> {
        let remaining=std::mem::replace(&mut self.remaining,256<<20);
        let result=self.data(key,256<<20);
        self.remaining=remaining;
        result
    }

    pub fn string(&mut self,path:&str) -> Result<String> {
        let bytes=self.data(path,8*1024*1024)?;
        Ok(decode(&bytes))
    }
}

pub struct Section {
    pub path:String,
    pub html:Arc<str>,
    pub leading_bom:bool,
    pub(super) layout:super::fixed::Metadata,
}

/// Read the visible text in spine order without opening a window or rasterizing the book.
pub fn spine_text(bytes: crate::BookBytes, mut receive: impl FnMut(&str) -> bool) -> Result<()> {
    use scraper::{Html,Selector};
    let package = Package::new(bytes)?;
    let body = Selector::parse("body").unwrap();
    for chapter in package.spine {
        let document = Html::parse_document(&chapter.html);
        let Some(root) = document.select(&body).next() else { continue; };
        let mut text = String::new();
        for node in root.descendants() {
            if let Some(el) = node.value().as_element() {
                if matches!(el.name(), "br" | "p" | "div" | "li" | "section" | "tr" | "td" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                    text.push('\n');
                }
            } else if let Some(part) = node.value().as_text() {
                let hidden = node.ancestors().filter_map(|n| n.value().as_element()).any(|e| {
                    matches!(e.name(), "title" | "script" | "style" | "noscript" | "template" | "rt" | "rp")
                        || e.attr("hidden").is_some() || e.attr("aria-hidden") == Some("true")
                        || e.attr("style").is_some_and(|css| css.split(';').any(|rule| {
                            let Some((key,val)) = rule.split_once(':') else { return false; };
                            key.trim().eq_ignore_ascii_case("display") && val.trim().eq_ignore_ascii_case("none")
                        }))
                });
                if !hidden { text.push_str(part); }
            }
        }
        if !receive(&text) { break; }
    }
    Ok(())
}

pub struct Package {
    pub(super) author: String,
    pub(super) overlays:super::sound::Overlays,
    pub added_cover:bool,
    pub toc:Vec<(String,String,u8)>,
    pub spine:Vec<Section>,
    pub archive:Archive,
    pub styles:Vec<(String,Arc<str>)>,
}

fn nav_links(path:&str, doc:&str) -> Vec<(String,String,u8)> {
    use scraper::{Html, Selector};
    let html=Html::parse_document(doc);
    let nav=Selector::parse("nav").unwrap();
    let anchors=Selector::parse("a[href]").unwrap();
    let headings=html.select(&nav).find(|n| n.attr("epub:type")==Some("toc") || n.attr("role")==Some("doc-toc"))
        .or_else(||html.select(&nav).next()).unwrap_or_else(||html.root_element());
    headings.select(&anchors).take(15_000).filter_map(|a|{
        let key=resolve(path,a.attr("href")?)?;
        let title=a.text().collect::<String>();
        let title=title.split_whitespace().collect::<Vec<_>>().join(" ");
        let depth=a.ancestors().filter_map(scraper::ElementRef::wrap)
            .filter(|el|matches!(el.value().name(),"ul"|"ol")).count().saturating_sub(1).min(12) as u8;
        (!title.is_empty()).then(||(key,title.chars().take(256).collect(),depth))
    }).collect()
}

fn ncx_links(path:&str,doc:&str) -> Vec<(String,String,u8)> {
    let opts=roxmltree::ParsingOptions{allow_dtd:true,nodes_limit:200_000,..Default::default()};
    let Ok(xml)=roxmltree::Document::parse_with_options(doc,opts) else {return vec![]};
    xml.descendants().filter(|n| n.has_tag_name("navPoint")).take(15_000).filter_map(|el|{
        let src=el.children().find(|n|n.has_tag_name("content"))?.attribute("src")?;
        let title=el.descendants().find(|n|n.has_tag_name("text"))?.text()?.trim();
        let depth=el.ancestors().skip(1).filter(|p|p.has_tag_name("navPoint")).count().min(12) as u8;
        Some((resolve(path,src)?,title.chars().take(256).collect(),depth))
    }).collect()
}

fn cover_item(node: roxmltree::Node, cover_id: Option<&str>) -> bool {
    node.attribute("media-type").is_some_and(|v| v.starts_with("image/")) && (
        cover_id.is_some_and(|id| node.attribute("id") == Some(id))
            || node.attribute("properties").is_some_and(|p| p.split_whitespace().any(|v| v == "cover-image"))
    )
}

// Large EPUBs can have many chapters. Read just the two manifests before
// choosing a thumbnail, without loading the whole book into the dashboard.
pub fn declared_cover<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Option<String> {
    inspect_cover(zip, |_| {})
}

/// Share the bounded package read with the shelf, including EPUBs with no cover item.
pub fn inspect_cover<R: Read + Seek>(zip: &mut ZipArchive<R>, inspect: impl FnOnce(&roxmltree::Document<'_>)) -> Option<String> {
    let mut read = |name: &str, limit: u64| {
        let entry = zip.by_name(name).ok()?;
        if entry.size() > limit { return None; }
        let mut buffer = Vec::new();
        entry.take(limit + 1).read_to_end(&mut buffer).ok()?;
        (buffer.len() as u64 <= limit).then(|| decode(&buffer))
    };
    let container = read("META-INF/container.xml", 128 * 1024)?;
    let document = roxmltree::Document::parse(&container).ok()?;
    let opf = resolve("", document.descendants().find_map(|n| n.attribute("full-path"))?)?;
    let package = read(&opf, 2 * 1024 * 1024)?;
    let opts = roxmltree::ParsingOptions { nodes_limit: 100_000, ..Default::default() };
    let xml = roxmltree::Document::parse_with_options(&package, opts).ok()?;
    inspect(&xml);
    let id = xml.descendants().find(|n| n.has_tag_name("meta") && n.attribute("name") == Some("cover"))
        .and_then(|n| n.attribute("content"));
    let item = xml.descendants().filter(|n| n.has_tag_name("item") && cover_item(*n, id))
        .min_by_key(|n| n.attribute("id") != id)?;
    resolve(&opf, item.attribute("href")?)
}

impl Package {
    pub fn new(bytes: crate::BookBytes) -> Result<Self> {
        Self::read(bytes, false)
    }

    pub(super) fn read(bytes: crate::BookBytes, preview: bool) -> Result<Self> {
        let mut archive=Archive::new(bytes)?;
        if preview { archive.remaining = 12 * 1024 * 1024; }
        let container=archive.string("META-INF/container.xml")?;
        let xml=roxmltree::Document::parse(&container)?;
        let opf=xml.descendants().find_map(|n|n.attribute("full-path"))
            .and_then(|path|resolve("",path)).context("EPUB 목차 파일을 찾지 못했습니다.")?;
        archive.package_path=opf.clone();
        let package=archive.string(&opf)?;
        let opts=roxmltree::ParsingOptions{allow_dtd:true,nodes_limit:200_000,..Default::default()};
        let xml=roxmltree::Document::parse_with_options(&package,opts)?;
        let author = xml.descendants().find(|n| n.has_tag_name("metadata")).into_iter()
            .flat_map(|n| n.children()).filter(|n| n.has_tag_name("creator"))
            .filter_map(|n| n.text()).map(str::trim).filter(|v| !v.is_empty())
            .take(16).map(|v| v.chars().take(128).collect::<String>()).collect::<Vec<_>>().join(", ");
        let cover_id=xml.descendants().find(|n|n.has_tag_name("meta") && n.attribute("name")==Some("cover"))
            .and_then(|n|n.attribute("content"));
        let mut cover=None;
        let mut manifest=HashMap::new();
        let mut audio_paths=vec![];
        let mut paths=vec![];
        let mut nav=None;
        let mut ncx=None;
        for item in xml.descendants().filter(|n|n.has_tag_name("item")) {
            let Some(id)=item.attribute("id") else {continue};
            let Some(path)=item.attribute("href").and_then(|p|resolve(&opf,p)) else {continue};
            let mime=item.attribute("media-type").unwrap_or_default();
            if item.attribute("properties").is_some_and(|p|p.split_whitespace().any(|v|v=="nav")) {
                nav=Some(path.clone());
            }
            if mime.contains("ncx") || path.ends_with(".ncx") {ncx=Some(path.clone());}
            let Some(actual) = archive.canonical(&path) else {continue};
            if (cover.is_none() || cover_id == Some(id)) && cover_item(item, cover_id) {
                cover=Some(actual.to_string());
            }
            if mime=="text/css" || actual.to_ascii_lowercase().ends_with(".css") {
                paths.push(actual.to_owned());
            }
            if !preview && (mime=="application/smil+xml" || actual.to_ascii_lowercase().ends_with(".smil"))
                && audio_paths.len()<4096 {
                audio_paths.push(actual.to_string());
            }
            manifest.insert(id,(actual.to_string(),mime));
        }
        let mut toc=vec![];
        if !preview && let Some(path)=nav && let Ok(doc)=archive.string(&path) {toc=nav_links(&path,&doc);}
        if !preview && toc.is_empty() && let Some(path)=ncx && let Ok(doc)=archive.string(&path) {toc=ncx_links(&path,&doc);}
        let layout=super::fixed::Metadata::read(&xml);
        let mut spine=vec![];
        let mut total=0;
        for item in xml.descendants().filter(|n|n.has_tag_name("itemref")) {
            if preview && (!spine.is_empty() || cover.is_some()) { break; }
            let Some((path,mime))=item.attribute("idref").and_then(|k|manifest.get(k)) else {continue};
            let mut leading_bom = false;
            let html=if mime.starts_with("image/") {
                let src=path.replace('%',"%25").replace('#',"%23").replace('?',"%3F")
                    .replace('&',"&amp;").replace('"',"&quot;");
                format!("<body style=\"margin:0;text-align:center\"><img src=\"/{src}\"/></body>")
            } else {
                let bytes = archive.data(path, if preview { 128 * 1024 } else { 8 * 1024 * 1024 })
                    .context("본문을 읽지 못했습니다. 암호화되거나 손상된 EPUB인지 확인하세요.")?;
                leading_bom = bytes.starts_with(&[0xef, 0xbb, 0xbf]);
                decode(&bytes)
            };
            total+=html.len();
            ensure!(spine.len()<10000 && total<=48*1024*1024,"EPUB의 본문이 너무 큽니다.");
            let layout=layout.item(item.attribute("properties").unwrap_or_default());
            spine.push(Section{path:path.clone(),html:html.into(),leading_bom,layout});
        }
        let mut added_cover=false;
        if let Some(path)=cover {
            let selector=scraper::Selector::parse("img,image,svg").unwrap();
            let present=spine.iter().any(|section|{
                if section.path==path {return true;}
                if !section.html.as_bytes().windows(4).any(|s|s.eq_ignore_ascii_case(b"<img") ||
                    s.eq_ignore_ascii_case(b"<svg") || s.eq_ignore_ascii_case(b"<ima")) { return false; }
                let dom=scraper::Html::parse_document(&section.html);
                dom.select(&selector).any(|node|super::sources::first(node,|src|archive.picture(&section.path,src))
                    .or_else(||super::sources::first(node,|src|archive.image_by_name(&section.path,src)))
                    .as_ref()==Some(&path))
            });
            if !present {
                let src=path.replace('%',"%25").replace('#',"%23").replace('?',"%3F")
                    .replace('&',"&amp;").replace('"',"&quot;");
                let html=format!(r#"<body style="margin:0"><img src="/{src}" style="display:block;width:100%;margin:auto"/></body>"#);
                added_cover=true;
                spine.insert(0,Section{path,html:html.into(),leading_bom:false,layout:Default::default()});
            }
        }
        ensure!(!spine.is_empty(),"표시할 장이 없습니다.");
        let mut styles=vec![];
        let mut style_size=0;
        let mut distinct = std::collections::HashSet::<Arc<str>>::new();
        // A few merged EPUBs repeat a manifest ID for several distinct linked stylesheets.
        paths.extend(archive.entries.keys().filter(|name|name.to_ascii_lowercase().ends_with(".css")).cloned());
        paths.sort();
        paths.dedup();
        // A long series can have a separate CSS path for every chapter. Limit
        // decompressed and retained bytes independently of the number of paths.
        let mut css_budget=if preview { 512 * 1024 } else { 32 * 1024 * 1024 };
        for path in paths {
            if preview && (css_budget == 0 || styles.len() == 16) { break; }
            if let Ok(bytes)=archive.data(&path,(8*1024*1024).min(css_budget)) {
                css_budget-=bytes.len();
                let mut data=decode(&bytes);
                // The original reader injects CSS into a style element after
                // removing @charset. An initial U+FEFF is part of its first token.
                if bytes.starts_with(&[0xef,0xbb,0xbf]) {
                    if data.trim_start().starts_with("@charset") && let Some((_,rest))=data.split_once(';') {
                        data=rest.to_string();
                    }
                    data.insert(0,'\u{feff}');
                }
                let css = if let Some(existing) = distinct.get(data.as_str()) {
                    existing.clone()
                } else {
                    style_size+=data.len();
                    ensure!(style_size<8*1024*1024,"스타일시트가 너무 큽니다.");
                    let css: Arc<str> = data.into();
                    distinct.insert(css.clone());
                    css
                };
                styles.push((path,css));
            }
        }
        let mut overlays=super::sound::Overlays::default();
        for path in audio_paths {
            if let Ok(xml)=archive.string(&path) {overlays.parse(&path,&xml,&archive);}
        }
        Ok(Self{archive,spine,toc,styles,added_cover,overlays,author})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_inside_zip_only() {
        assert_eq!(resolve("OPS/ch/doc.html","../img/a%20b.png?x#part").as_deref(),Some("OPS/img/a b.png#part"));
        assert_eq!(resolve("OPS/ch.xhtml","#끝").as_deref(),Some("OPS/ch.xhtml#끝"));
        for bad in ["../../secret","/%2e%2e/private","file:///tmp/123","//host/a","https%3A//site.example/a","javascript:foo"] {
            assert_eq!(resolve("OPS/page",bad),None);
        }
    }
}
