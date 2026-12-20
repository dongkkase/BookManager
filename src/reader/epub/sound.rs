//! EPUB audio declarations and SMIL text fragments. Only local resources
//! enter this table. Audio itself stays compressed in the book until use.
use super::container::{resolve,Archive};
use crate::Rect;
use regex::Regex;
use scraper::ElementRef;
use std::{collections::{HashMap,HashSet},sync::{Arc,LazyLock}};

// The HTML parser treats XML's self-closing audio as an opening tag,
// swallowing every subsequent paragraph as fallback content.
pub(super) fn document(html:&str)->(scraper::Html,bool) {
    static HAS:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)<audio\b").unwrap());
    static EMPTY:LazyLock<Regex>=LazyLock::new(||Regex::new(r#"(?i)(<audio\b(?:[^"'<>]|"[^"]*"|'[^']*')*)/\s*>"#).unwrap());
    if !HAS.is_match(html) {return (scraper::Html::parse_document(html),false);}
    let fixed=EMPTY.replace_all(html,"$1></audio>");
    (scraper::Html::parse_document(&fixed),true)
}

#[derive(Clone,Debug)]
pub struct Track {
    pub id:u64,
    pub title:String,
    pub repeat:bool,
    pub volume:f32,
    pub begin:f64,
    pub end:Option<f64>,
    pub sources:Vec<String>,
}

#[derive(Clone,Debug)]
pub struct Cue {
    pub rect:Rect,
    pub button:bool,
    pub active:bool,
    pub tracks:Arc<[Arc<Track>]>,
}

#[derive(Clone)]
pub(super) struct Signal {
    pub tracks:Arc<[Arc<Track>]>,
    pub button:bool,
    pub active:bool,
}

#[derive(Default)]
pub(super) struct Map {
    signals:HashMap<ego_tree::NodeId,Signal>,
}

#[derive(Default)]
pub(super) struct Overlays {
    items:HashMap<String,Vec<(String,Arc<Track>)>>,
    count:u64,
}

fn source(archive:&Archive,base:&str,src:&str)->Option<String> {
    let path=resolve(base,src)?;
    let path=archive.canonical(path.split('#').next()?)?;
    let ext=path.rsplit_once('.')?.1.to_ascii_lowercase();
    matches!(ext.as_str(),"mp3"|"mp4"|"m4a"|"m4b"|"aac"|"wav"|"ogg"|"oga"|"flac"|"aif"|"aiff"|"alac")
        .then(||path.to_owned())
}

fn clock(raw:&str)->Option<f64> {
    static CLOCK:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^(?:([0-9]+):)?([0-9]{1,2}):([0-9]{1,2}(?:\.[0-9]+)?)$").unwrap());
    static UNIT:LazyLock<Regex>=LazyLock::new(||Regex::new(r"^([0-9]*\.?[0-9]+)\s*(h|min|s|ms)?$").unwrap());
    let text=raw.trim().to_ascii_lowercase();
    let text=text.strip_prefix("npt=").unwrap_or(&text);
    let seconds=if let Some(parts)=CLOCK.captures(text) {
        let hours=parts.get(1).map_or("0",|h|h.as_str()).parse::<f64>().ok()?;
        let minutes=parts[2].parse::<f64>().ok()?;
        let seconds=parts[3].parse::<f64>().ok()?;
        if minutes>=60. || seconds>=60. {return None;}
        hours*3600.+minutes*60.+seconds
    } else {
        let unit=UNIT.captures(text)?;
        let scale=match unit.get(2).map(|m|m.as_str()) {Some("h")=>3600.,Some("min")=>60.,Some("ms")=>0.001,_=>1.};
        unit[1].parse::<f64>().ok()?*scale
    };
    (0.0..=604800.).contains(&seconds).then_some(seconds)
}

fn name(path:&str)->String {
    path.rsplit('/').next().unwrap_or("오디오").chars().take(240).collect()
}

impl Overlays {
    pub fn parse(&mut self,base:&str,xml:&str,archive:&Archive) {
        let Ok(doc)=roxmltree::Document::parse(xml) else {return;};
        for item in doc.descendants().filter(|n|n.has_tag_name("par")) {
            if self.count>=40_000 {return;}
            let Some(text)=item.children().find(|n|n.has_tag_name("text"))
                .and_then(|n|n.attribute("src")).and_then(|v|resolve(base,v)) else {continue;};
            let (page,anchor)=text.split_once('#').unwrap_or((&text,""));
            let Some(page)=archive.canonical(page) else {continue;};
            let Some(audio)=item.children().find(|n|n.has_tag_name("audio")) else {continue;};
            let Some(path)=audio.attribute("src").and_then(|v|source(archive,base,v)) else {continue;};
            let attr=|key:&str|audio.attributes().find(|a|a.name().eq_ignore_ascii_case(key)).map(|a|a.value());
            let Some(begin)=clock(attr("clipBegin").unwrap_or("0")) else {continue;};
            let end=if let Some(raw)=attr("clipEnd") {
                let Some(end)=clock(raw).filter(|v|*v>begin) else {continue;};
                Some(end)
            } else {None};
            let id=(1<<63)+self.count;
            let track=Track{id,title:name(&path),repeat:false,volume:1.,begin,end,sources:vec![path]};
            self.items.entry(page.to_owned()).or_default().push((anchor.to_owned(),Arc::new(track)));
            self.count+=1;
        }
    }
}

fn raw_id<'a>(el:ElementRef<'a>,attr:&str)->Option<&'a str> {
    el.attr(attr).map(str::trim).filter(|v|!v.is_empty() && v.len()<=512)
}

const RANGE:&str="data-bookmanager-audio-range";

impl Map {
    pub fn get(&self,el:ElementRef<'_>)->Option<&Signal> {
        if self.signals.is_empty() {return None;}
        self.signals.get(&el.id())
    }

    pub fn build(index:usize,path:&str,body:ElementRef<'_>,archive:&Archive,overlays:&Overlays,inline:bool)->Self {
        let smil=overlays.items.get(path);
        if smil.is_none() && !inline {return Self::default();}
        let mut nodes=HashMap::new();
        let mut ranges=HashMap::new();
        let mut triggers=HashMap::new();
        let mut linked=HashSet::new();
        let mut buttons=vec![];
        if inline {
            for (i,el) in body.descendent_elements().filter(|el|el.value().name()=="audio").take(4096).enumerate() {
                let mut sources=vec![];
                for src in el.attr("src").into_iter().chain(el.child_elements()
                    .filter(|el|el.value().name()=="source").filter_map(|el|el.attr("src"))).take(16) {
                    if let Some(key)=source(archive,path,src) && !sources.contains(&key) {sources.push(key);}
                }
                if sources.is_empty() {continue;}
                let title=el.attr("title").or_else(||el.attr("aria-label")).map(str::trim)
                    .filter(|v|!v.is_empty()).map(|v|v.chars().take(240).collect()).unwrap_or_else(||name(&sources[0]));
                let volume=el.attr("data-bookmanager-audio-volume").and_then(|v|v.trim().parse::<f32>().ok())
                    .filter(|v|v.is_finite()).unwrap_or(1.).clamp(0.,1.);
                let controls=match el.attr("data-bookmanager-audio-controls") {
                    Some("true")=>true,Some("false")=>false,_=>el.attr("controls").is_some(),
                };
                let track=Arc::new(Track{id:(index as u64)<<32|i as u64,title,volume,sources,
                    repeat:el.attr("loop").is_some(),begin:0.,end:None});
                if let Some(key)=raw_id(el,RANGE) {
                    ranges.entry(key).or_insert_with(||track.clone());
                    linked.insert(track.id);
                }
                if let Some(key)=raw_id(el,"id") {triggers.entry(key).or_insert_with(||track.clone());}
                buttons.push((el.id(),track,controls && el.attr("hidden").is_none()));
            }
        }
        let mut targets:HashMap<_,Vec<_>>=HashMap::new();
        if let Some(smil)=smil {
            for (anchor,track) in smil {
                targets.entry(anchor.as_str()).or_default().push(track.clone());
            }
        }
        if !ranges.is_empty() || !triggers.is_empty() || !targets.is_empty() {
            for el in std::iter::once(body).chain(body.descendent_elements()) {
                if el.value().name()=="audio" {continue;}
                let mut cues=if el==body {targets.remove("").unwrap_or_default()}else{vec![]};
                if let Some(overlay)=raw_id(el,"id").and_then(|key|targets.remove(key)) {cues.extend(overlay);}
                if let Some(track)=raw_id(el,RANGE).and_then(|key|ranges.get(key))
                    .or_else(||raw_id(el,"data-story-sound").and_then(|key|triggers.get(key))) {
                    linked.insert(track.id);
                    cues.push(track.clone());
                }
                if !cues.is_empty() {nodes.insert(el.id(),Signal{tracks:cues.into(),button:false,active:true});}
            }
        }
        for (node,track,button) in buttons {
            let active=!linked.contains(&track.id);
            if active || button {nodes.insert(node,Signal{tracks:Arc::from([track]),button,active});}
        }
        Self{signals:nodes}
    }
}
