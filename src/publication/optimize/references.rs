//! Byte-range edits are collected from the original UTF-8. Uncertain links
//! disable deletion and font changes without reserializing unrelated markup.
use super::*;
use std::ops::Range;
use roxmltree::{Document,Node};
mod css;
mod package;

#[derive(Default)]
pub(super) struct Graph {
    pub index:HashMap<String,usize>,
    pub version:String,
    pub fixed:bool,
    pub media:HashMap<String,String>,
    pub missing:BTreeSet<String>,
    pub encrypted:HashSet<String>,
    pub covers:HashSet<String>,
    pub used:HashSet<String>,
    pub uncertain:bool,
    pub skip_fonts:HashSet<String>,
    pub packages:HashSet<String>,
    folded:HashSet<String>,
    edits:HashMap<String,Vec<Edit>>,
    count:usize,
}

struct Edit {
    name:String,
    span:Range<usize>,
    value:&'static str,
}

pub(super) fn xml(text:&str)->Result<Document<'_>> {
    ensure!(!text.contains("<!ENTITY"),"XML 외부 선언은 읽지 않습니다.");
    Ok(Document::parse_with_options(text,roxmltree::ParsingOptions{
        allow_dtd:true,nodes_limit:300_000,..Default::default()
    })?)
}

fn path(base:&str,raw:&str)->Result<String> {
    let raw=raw.trim().split('#').next().unwrap_or("");
    ensure!(raw.len()<=4096 && !raw.starts_with("//") && raw.split('%').skip(1)
        .all(|s|s.as_bytes().get(..2).is_some_and(|d|d.iter().all(u8::is_ascii_hexdigit))),"잘못된 참조 주소입니다.");
    let decoded=percent_encoding::percent_decode_str(raw).decode_utf8()?;
    ensure!(!decoded.contains(['\\','?',':','#']) && !decoded.chars().any(char::is_control),"올바르지 않은 EPUB 참조입니다.");
    let mut parts=Vec::new();
    if !decoded.starts_with('/') && !base.is_empty() {
        parts.extend(base.split('/'));
        if !decoded.is_empty() {parts.pop();}
    }
    for part in decoded.split('/') {
        match part {
            "."|""=>{},
            ".."=>{parts.pop().context("EPUB 외부를 가리키는 참조입니다.")?;}
            _=>parts.push(part),
        }
    }
    ensure!(!parts.is_empty(),"비어 있는 EPUB 참조입니다.");
    Ok(parts.join("/").nfc().collect())
}

pub(super) fn encoding(text:&str)->bool {
    let start=text.trim_start_matches('\u{feff}').trim_start();
    if start.starts_with("<?xml") {
        let head=start.split("?>").next().unwrap_or("").to_ascii_lowercase();
        if let Some((_,after))=head.split_once("encoding") {
            return matches!(after.split(['\'','"']).nth(1),Some("utf-8"|"us-ascii"));
        }
    }
    true
}

impl Graph {
    pub fn new(archive:&Archive)->Self {
        let mut s=Self::default();
        for (i,entry) in archive.entries.iter().enumerate().filter(|(_,e)|!e.directory) {
            s.index.insert(entry.name.clone(),i);
            s.folded.insert(entry.name.to_lowercase());
        }
        s
    }

    fn record(&mut self,doc:&str,name:&str,span:Range<usize>,value:&'static str) {
        self.count+=1;
        if self.count>100_000 {self.uncertain=true;return;}
        self.edits.entry(doc.to_string()).or_default().push(Edit{name:name.into(),span,value});
    }

    fn link(&mut self,doc:&str,raw:&str,remote_unsafe:bool)->Option<String> {
        let raw=raw.trim();
        if raw.starts_with('#') || raw.is_empty() {return None;}
        if raw.starts_with("//") || raw.split(['#','?','/']).next().is_some_and(|s|s.contains(':')) {
            let scheme=raw.split(':').next().unwrap_or("").to_ascii_lowercase();
            if scheme=="javascript" || remote_unsafe {self.uncertain=true;}
            return None;
        }
        let target=match path(doc,raw) {
            Ok(s)=>s,
            Err(_)=>{self.uncertain=true;return None;}
        };
        if self.index.contains_key(&target) {
            self.used.insert(target.clone());
            if self.covers.contains(doc) {self.covers.insert(target.clone());}
            Some(target)
        } else {
            if self.folded.contains(&target.to_lowercase()) || remote_unsafe {self.uncertain=true;}
            None
        }
    }

    fn regular(&mut self,doc:&str,raw:&str,unsafe_remote:bool) {
        if let Some(name)=self.link(doc,raw,unsafe_remote) {
            self.skip_fonts.insert(name);
        }
    }

    fn srcset(&mut self,doc:&str,mut input:&str) {
        loop {
            input=input.trim_start_matches(|c:char|c.is_whitespace() || c==',');
            if input.is_empty() {break;}
            let end=input.find(char::is_whitespace).unwrap_or(input.len());
            let (raw,tail)=input.split_at(end);
            let url=raw.trim_end_matches(',');
            if url.is_empty() || url.contains(',') && self.link(doc,url,false).is_none() {
                self.uncertain=true;
            }
            self.regular(doc,url,false);
            input=tail;
            if raw.ends_with(',') {continue;}
            let (size,rest)=tail.split_once(',').unwrap_or((tail,""));
            let size=size.trim();
            if !size.is_empty() && !size.strip_suffix('w').is_some_and(|v|v.parse::<u32>().is_ok())
                && !size.strip_suffix('x').is_some_and(|v|v.parse::<f32>().is_ok_and(|n|n.is_finite() && n>0.)) {
                self.uncertain=true;
            }
            input=rest;
        }
    }

    pub fn markup(&mut self,name:&str,text:&str,doc:&Document<'_>,package:bool) {
        for node in doc.descendants() {
            if node.is_pi() {self.uncertain=true;}
            if !node.is_element() {continue;}
            let tag=node.tag_name().name().to_ascii_lowercase();
            if tag=="meta" && node.attribute("http-equiv").is_some_and(|v|v.eq_ignore_ascii_case("refresh")) {
                self.uncertain=true;
            }
            if matches!(tag.as_str(),"script"|"base"|"animate"|"animatetransform"|"set"|"include"|"applet"|"discard"|"iframe") {
                self.uncertain=true;
            }
            if tag=="style" {
                if node.attribute("type").is_some_and(|v|!v.trim().eq_ignore_ascii_case("text/css")) {self.uncertain=true;}
                if node.children().count()!=1 {self.uncertain=true;}
                if let Some(t)=node.first_child().filter(Node::is_text) {
                    let raw=&text[t.range()];
                    let (value,offset)=match raw.strip_prefix("<![CDATA[").and_then(|b|b.strip_suffix("]]>")) {
                        Some(v)=>(v,9),
                        None=>(raw,0),
                    };
                    self.css(name,value,t.range().start+offset,Some(t.text().unwrap_or("")));
                }
            }
            for attr in node.attributes() {
                let key=attr.name().to_ascii_lowercase();
                let val=attr.value();
                if key.starts_with("on") || matches!(key.as_str(),"base"|"srcdoc") {self.uncertain=true;}
                match key.as_str() {
                    "href" if package && tag=="item" && node.parent().is_some_and(|p|p.has_tag_name("manifest"))=>{},
                    "href"|"src"|"data"|"poster"|"background"|"longdesc"|"uri"|"full-path"|"cite"|"action"|"altimg"|"definitionurl"=>{
                        self.regular(name,val,matches!(tag.as_str(),"link"|"object"|"embed"|"use"|"script"|"iframe"));
                    }
                    "srcset"|"imagesrcset"=>self.srcset(name,val),
                    "value" if tag=="param"=>self.regular(name,val,true),
                    "style"|"fill"|"stroke"|"filter"|"clip-path"|"mask"|"cursor"|"marker"|"marker-start"|"marker-mid"|"marker-end"|"color-profile"=>{
                        let r=attr.range_value();
                        self.css(name,&text[r.clone()],r.start,Some(val));
                    }
                    _=>{}
                }
            }
        }
    }

    pub fn revise(&self,doc:&str,remove:&HashSet<String>,fonts:&HashSet<String>,
        read:impl FnOnce()->Result<Vec<u8>>)->Result<Option<Vec<u8>>> {
        let Some(edits)=self.edits.get(doc) else {return Ok(None);};
        let mut active=edits.iter().filter(|e|if e.value.is_empty() {remove.contains(&e.name)}
            else {fonts.contains(&e.name)}).collect::<Vec<_>>();
        if active.is_empty() {return Ok(None);}
        active.sort_by_key(|e|e.span.start);
        let bytes=read()?;
        let mut out=Vec::with_capacity(bytes.len());
        let mut at=0;
        for edit in active {
            ensure!(at<=edit.span.start && edit.span.end<=bytes.len(),"EPUB 편집 범위가 겹칩니다.");
            out.extend_from_slice(&bytes[at..edit.span.start]);
            out.extend_from_slice(edit.value.as_bytes());
            at=edit.span.end;
        }
        out.extend_from_slice(&bytes[at..]);
        ensure!(out.len()<=TEXT as usize,"변경된 문서가 너무 큽니다.");
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph()->Graph {
        let mut g=Graph::default();
        for (i,name) in ["img/a.png","img/b.png","img/c.png","img/d.png","img/a,b.png","img/표지.png","sound.mp3","font.otf"].iter().enumerate() {
            g.index.insert(name.to_string(),i);
            g.folded.insert(name.to_lowercase());
        }
        g.media.insert("font.otf".into(),"font/otf".into());
        g
    }

    #[test]
    fn tracks_srcset_svg_inline_styles_smil_and_an_unlisted_guide_cover()->Result<()> {
        let mut g=graph();
        let page="Text/cover.xhtml";
        g.covers.insert(page.into());
        let markup=r#"<html xmlns:xlink="http://www.w3.org/1999/xlink"><img srcset="../img/a.png 1x, ../img/b.png 2x, ../img/a,b.png 480w"/>
            <svg><image xlink:href="../img/%ED%91%9C%EC%A7%80.png#id"/></svg>
            <div style="background: url(../img/c.png)"/><style>p { cursor:url('../img/d.png'),pointer }</style>
            <audio src="../sound.mp3"/></html>"#;
        g.markup(page,markup,&xml(markup)?,false);
        assert!(!g.uncertain);
        assert_eq!(g.used.len(),7);
        assert!(g.covers.contains("img/표지.png"));
        assert!(!g.used.contains("font.otf"));
        Ok(())
    }

    #[test]
    fn uncertain_or_scripted_sources_block_deletion_and_dynamic_font_edits()->Result<()> {
        for raw in [r#"<img srcset="img/a.png 5z"/>"#,r#"<base href="/"/>"#,r#"<img src="IMG/A.PNG"/>"#,
            r#"<meta http-equiv="refresh" content="2"/>"#,r#"<img onload="paint()"/>"#,r#"<img src="../../x"/>"#,
            r#"<style>p{color:attr(title)}</style>"#,r#"<style>@import '//outside/style.css';</style>"#] {
            let mut g=graph();
            g.markup("a.xhtml",raw,&xml(raw)?,false);
            assert!(g.uncertain,"{raw}");
        }
        Ok(())
    }

    #[test]
    fn missing_hint_is_inserted_once_and_changes_only_a_matching_font()->Result<()> {
        let mut g=graph();
        let css=r#"@font-face { src: local("a"), url(font.otf); } .b{background:url(img/b.png)}"#;
        g.css("style.css",css,0,None);
        assert!(!g.uncertain);
        let empty=HashSet::new();
        let read=||Ok(css.as_bytes().to_vec());
        assert!(g.revise("style.css",&empty,&empty,read)?.is_none());
        let actual=g.revise("style.css",&empty,&HashSet::from(["font.otf".to_string()]),read)?.unwrap();
        assert_eq!(String::from_utf8(actual)?,css.replace("font.otf)","font.otf) format(\"woff\")"));
        Ok(())
    }
}
