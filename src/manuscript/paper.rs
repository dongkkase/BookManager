//! Shape only visible chapter rows. The hit-test data and the painted lines
//! share the same metrics, including headings, list offsets and media.
use super::*;
use crate::{Picture,writer::{Book,Flow,Node,Mark}};
use gpui::{FontStyle,FontWeight,StrikethroughStyle,UnderlineStyle};
use serde_json::Value;
use std::{collections::HashMap,sync::Arc};
mod fonts;
pub(crate) use fonts::register as register_font;

struct Preview {
    image: Picture,
    ratio: f32,
}

pub(super) struct Page {
    source:String,
    pub(super) root:Arc<Node>,
    pub(super) flow:Arc<Flow>,
    pub(super) style:Value,
    sources:HashMap<String,Arc<[u8]>>,
    names:HashMap<String,String>,
    images:HashMap<String,Option<Preview>>,
    loading:Option<String>,
    custom:bool,
    fonts:HashMap<String,Option<SharedString>>,
    font_loading:bool,
    pub(super) notes: Vec<(usize, Arc<Node>)>,
    pub(super) videos: Vec<usize>,
}

pub(super) struct Object {
    pub separator:Option<String>,
    pub movie:Option<video::Card>,
    pub id:String,
    pub image:Option<Picture>,
    pub width:Pixels,
    pub height:Pixels,
    pub caption:String,
}

pub(super) struct Format {
    pub indent:Pixels,
    pub first:Pixels,
    pub justify:bool,
    pub metrics:Vec<typeset::Metrics>,
    pub width:Pixels,
    pub align:f32,
    pub step:Pixels,
    pub gap:Pixels,
    pub before:Pixels,
    pub size:Pixels,
    pub runs:Vec<TextRun>,
    pub marker:String,
    pub object:Option<Object>,
}

pub(super) fn numeric(value:&Value,fallback:f32)->f32 {value.as_f64().map(|v|v as f32).unwrap_or(fallback)}
pub(super) fn color(value:&Value)->Option<u32> {u32::from_str_radix(value.as_str()?.strip_prefix('#')?,16).ok()}

impl Manuscript {
    pub fn paper(&mut self,book:&Book,i:usize,flow:Arc<Flow>,cx:&mut Context<Self>) {
        let project=&book.project;
        let old=self.page.take();
        let mut notes = Vec::new();
        let mut videos = Vec::new();
        for row in &flow.rows {
            if row.node.kind == "media" && crate::writer::video(row.node.attr("url")).is_some() { videos.push(row.start); }
            let mut pos=row.start;
            for inline in &row.node.content {
                if inline.kind=="footnote" {notes.push((pos, inline.clone()));}
                pos+=inline.inline_str().len();
            }
        }
        let mut p=Page{source:project.chapters[i].id.clone(),root:project.chapters[i].content.clone(),flow,notes,videos,style:project.style.clone(),
            sources:book.resources.clone(),names:project.assets.iter().map(|a|(a.id.clone(),a.name.clone())).collect(),
            images:HashMap::new(),loading:None,custom:project.assets.iter().any(|a|a.kind=="font"),fonts:HashMap::new(),font_loading:false};
        if let Some(old)=old {
            p.images=old.images;p.loading=old.loading;
            p.fonts=old.fonts;p.font_loading=old.font_loading;
        }
        self.check_video_source(&p);
        self.page=Some(p);
        cx.notify();
    }

    pub fn clear_paper(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.stop_video();
        self.sheet = None;
        if let Some(page)=self.page.take() {
            for texture in page.images.into_values().flatten() {cx.drop_image(texture.image,Some(w));}
        }
    }

    pub(super) fn request_images(&mut self,layout:&Layout,w:&mut Window,cx:&mut Context<Self>) {
        self.request_fonts(layout,cx);
        let selection = self.range();
        let Some(page)=&mut self.page else {return;};
        if page.loading.is_some() {return;}
        let visible=layout.parts.iter().filter_map(|p|p.object.as_ref()).map(|p|p.id.as_str())
            .filter(|id|!id.is_empty()).take(16).collect::<Vec<_>>();
        let Some(&id)=visible.iter().find(|&&id|!page.images.contains_key(id) && page.sources.contains_key(id)) else {return;};
        if page.images.len()>=16 && let Some(old)=page.images.keys().find(|key|!visible.contains(&key.as_str())).cloned()
            && let Some(Some(img))=page.images.remove(&old) {cx.drop_image(img.image,Some(w));}
        let selected = layout.parts.iter().any(|part| part.start == selection.start && part.end == selection.end
            && part.object.as_ref().is_some_and(|o| o.id == id));
        let anchor = layout.anchor;
        let id=id.to_owned();
        let data=page.sources[&id].clone();
        page.loading=Some(id.clone());
        cx.spawn(async move|view,cx|{
            let preview=cx.background_spawn(async move {
                let image=crate::work::bitmap::decode(&data).ok()?;
                // Only the texture is reduced. Page geometry uses the original image dimensions.
                Some(Preview {
                    ratio: image.height() as f32 / image.width().max(1) as f32,
                    image: crate::art::texture(image.thumbnail(image.width().min(890),image.height().min(920)).into_rgba8()),
                })
            }).await;
            let _=view.update(cx,|m,cx|{
                // A delayed decode must not move a reader who already scrolled away.
                let reveal = selected && preview.is_some() && m.range() == selection && matches!(m.jump, Jump::None)
                    && m.delta == px(0.) && m.layout.anchor.at == anchor.at && m.layout.anchor.dy == anchor.dy;
                if let Some(p)=&mut m.page && p.loading.as_ref()==Some(&id) {
                    if reveal { m.jump = Jump::Reveal; }
                    p.loading=None;
                    p.images.insert(id,preview);
                    cx.notify();
                }
            });
        }).detach();
    }
}

fn family(run:&mut TextRun,name:&str) {
    let name=match name {
        "monospace"=>if cfg!(target_os="macos") {"Menlo"} else {"Consolas"},
        "serif"=>if cfg!(target_os="macos") {"AppleMyungjo"} else {"Batang"},
        "sans-serif"=>if cfg!(target_os="macos") {"Apple SD Gothic Neo"} else {"Malgun Gothic"},
        _=>return,
    };
    run.font.family=name.into();
}

fn apply(run:&mut TextRun,m:&Mark,dark:bool) {
    let a=&m.attrs;
    match m.kind.as_str() {
        "bold"=>run.font.weight=FontWeight::BOLD,
        "italic"=>run.font.style=FontStyle::Italic,
        "underline"=>run.underline=Some(UnderlineStyle{thickness:px(1.),..Default::default()}),
        "strike"=>run.strikethrough=Some(StrikethroughStyle{thickness:px(1.),..Default::default()}),
        "link"|"audioRange"|"tts"=>{
            let c=match m.kind.as_str() {"audioRange"=>0x08927a,"tts"=>0xac779c,_=>0x497fdd};
            run.color=rgb(c).into();
            if m.kind=="audioRange" {run.background_color=Some(rgba(0x13aa891f).into());}
            run.underline=Some(UnderlineStyle{thickness:px(1.),wavy:m.kind=="tts",..Default::default()});
        }
        "textStyle"=>{
            if let Some(c)=color(&a["color"]) {run.color=rgb(c).into();}
            if let Some(c)=color(&a["backgroundColor"]) {run.background_color=Some(rgb(c).into());}
            if let Some(name)=a["fontFamily"].as_str() {family(run,name);}
        }
        "highlight"=>{
            let bg=match a["preset"].as_str() {
                Some("greenMarker")=>0xa9ecad,Some("pinkMarker")=>0xffbad6,Some("blueMarker")=>0x9ccdfa,
                Some("redPen")=>0xf09e96,Some("greenPen")=>0x84d1b6,_=>0xffed88,
            };
            run.background_color=Some(rgb(bg).into());
            run.color=rgb(0x202123).into();
        }
        "code"|"inlineStyle"=>{
            if a["preset"]=="emphasis" {run.font.weight=FontWeight::BOLD;}
            else if a["preset"]=="muted" {run.color=rgb(0x85909c).into();}
            else if m.kind=="code" || a["preset"]=="keyboard" {
                family(run,"monospace");
                run.background_color=Some(rgb(if dark {0x333945} else {0xf0f3f6}).into());
            }
        }
        _=>{}
    }
}

impl Page {
    pub(super) fn copy(&self,r:Range<usize>)->Option<String> {
        crate::writer::selection::Fragment::copy(&self.source,&self.flow,&self.root,r)
    }

    pub(super) fn styled(&self,at:usize)->bool {self.flow.row(at).node.kind!="codeBlock"}

    fn object(&self,node:&Node,width:Pixels)->Object {
        let id=node.attr("assetId");
        let image=node.kind=="image";
        let preview=self.images.get(id).and_then(Option::as_ref);
        let movie=video::Card::new(node);
        let width=if image {
            let n=numeric(&node.attrs["width"],100.);
            if node.attr("widthUnit")=="px" {px(n).min(width)} else {width*(n/100.)}
        } else {width};
        let height=if let Some(img)=preview {
            width * img.ratio
        } else if image {px(138.)} else {px(38.)};
        let caption=match node.kind.as_str() {
            "horizontalRule"=>crate::writer::elements::decoration(node.attr("dividerStyle")).to_owned(),
            "media" if movie.is_some()=>String::new(),
            "media"=>format!("미디어   {}",if node.attr("title").is_empty() {node.attr("url")} else {node.attr("title")}),
            "audio"=>format!("오디오   {}",self.names.get(id).map_or(node.attr("title"),String::as_str)),
            _ if preview.is_some()=>node.attr("caption").to_owned(),
            _=>self.names.get(id).cloned().unwrap_or_else(||"이미지 자료가 없습니다".into()),
        };
        Object{id:if image {id.into()} else {String::new()},image:preview.map(|img| img.image.clone()),width,height,caption,movie,
            separator:(node.kind=="horizontalRule").then(||node.attr("dividerStyle").to_owned())}
    }

    pub(super) fn format(&self,span:Range<usize>,width:Pixels,mut run:TextRun,template:bool)->Format {
        let row=self.flow.row(span.start);
        let node=&row.node;
        let heading=node.kind=="heading";
        let style=&self.style;
        let dark=run.color.l>0.55;
        let mut size=numeric(&style["fontSize"],17.);
        let preset=&node.attrs["paragraphFormat"];
        let mut indent=numeric(&node.attrs["indentLevel"],numeric(&preset["indentLevel"],0.))*size*2.;
        let mut marker=String::new();
        let mut cell = None;
        for (i,&slot) in row.path.iter().enumerate().skip(1) {
            let Some(parent)=self.root.at(&row.path[..i]) else {break;};
            let kind=parent.kind.as_str();
            if matches!(kind, "tableHeader" | "tableCell") { cell = Some(kind); }
            if matches!(kind,"orderedList"|"bulletList"|"blockquote") {
                indent+=size*1.8;
                if span.start==row.start && row.path.get(i+1).copied().unwrap_or_default()==0 {
                    marker=match kind {
                        "orderedList"=>format!("{}.",slot+parent.attrs["start"].as_u64().unwrap_or(1) as usize),
                        "bulletList"=>"•".into(),"blockquote"=>"│".into(),
                        _=>String::new(),
                    };
                }
            }
        }
        if cell == Some("tableHeader") { run.font.weight = FontWeight::BOLD; }
        if heading {
            let level=numeric(&node.attrs["level"],2.);
            size *= if template {
                [1.9, 1.4, 1.15, 1.05, 1., 0.9][level.clamp(1., 6.) as usize - 1]
            } else { 1. + (numeric(&style["headingScale"],1.6) - 1.) * ((7. - level) / 6.) };
            run.font.weight=FontWeight::BOLD;
        }
        if !dark && let Some(v)=color(&style["color"]) {run.color=rgb(v).into();}
        self.family(&mut run,if node.kind=="codeBlock" {"monospace"} else {style["font"].as_str().unwrap_or("")});
        let accent=color(&style["accent"]).unwrap_or(0x247f66);
        if template && heading { run.color = rgb(accent).into(); }
        match node.attr("blockStyle") {
            "subtitle" if template => {
                size *= 1.1;
                run.color = rgb(0x64748b).into();
                run.font.style = FontStyle::Italic;
            }
            "lead"=>size*=1.22,
            "subtitle"=>{size*=1.08;run.color=rgb(if dark {0xb7c3cf} else {0x667579}).into();}
            "note"|"warning"=>{
                let c=if node.attr("blockStyle")=="warning" {0xb35c1d} else {accent};
                run.background_color=Some(rgba(c<<8|0x20).into());
                if !dark {run.color=rgb(c).into();}
            }
            "quotation"=>{size*=1.08;run.font.style=FontStyle::Italic;indent+=size;}
            "signature"=>size*=0.94,
            _=>{}
        }
        if let Some(font)=preset["font"].as_str() {family(&mut run,font);}
        size=numeric(&preset["fontSize"],size);
        if let Some(v)=color(&preset["color"]) {run.color=rgb(v).into();}
        if let Some(v)=color(&preset["backgroundColor"]) {run.background_color=Some(rgb(v).into());}
        if let Some(v)=preset["bold"].as_bool() {run.font.weight=if v {FontWeight::BOLD} else {FontWeight::NORMAL};}
        if let Some(v)=preset["italic"].as_bool() {run.font.style=if v {FontStyle::Italic} else {FontStyle::Normal};}
        let mut runs=vec![];
        let mut metrics=vec![];
        let mut max_size=size;
        let mut offset=row.start;
        for part in &node.content {
            let end=offset+part.inline_str().len();
            if end>span.start && offset<span.end {
                let mut piece=run.clone();
                piece.len=end.min(span.end)-offset.max(span.start);
                let mut font_size=size;
                let mut scale=1.;
                let mut shift=0.;
                for m in &part.marks {
                    apply(&mut piece,m,dark);
                    if m.kind=="textStyle" && let Some(family)=m.attrs["fontFamily"].as_str() {self.family(&mut piece,family);}
                    if m.kind=="textStyle" &&
                        let Some(n)=m.attrs["fontSize"].as_str().and_then(|s|s.strip_suffix("px")).and_then(|s|s.parse::<f32>().ok()) {font_size=n;}
                    if m.kind=="inlineStyle" && m.attrs["preset"]=="small" {scale*=0.82;}
                    if m.kind=="superscript" {scale*=0.72;shift = -0.36;}
                    if m.kind=="subscript" {scale*=0.72;shift=0.22;}
                }
                let note = if part.kind == "footnote" {
                    scale = 0.72;
                    shift = -0.32;
                    piece.color = rgb(accent).into();
                    self.notes.binary_search_by_key(&offset, |(pos, _)| *pos).ok().map(|i| i + 1)
                } else { None };
                max_size=max_size.max(font_size);
                metrics.push(typeset::Metrics{size:px(font_size*scale),shift:px(font_size*shift),note});
                runs.push(piece);
            }
            if end>=span.end {break;}
            offset=end;
        }
        if runs.iter().map(|p|p.len).sum::<usize>()!=span.len() || runs.is_empty() {
            runs=vec![run];
            metrics=vec![typeset::Metrics{size:px(size),shift:px(0.),note:None}];
        }
        let height=numeric(&preset["lineHeight"],if template && heading || cell.is_some() && !heading {1.35} else if heading {1.42} else {numeric(&style["lineHeight"],1.7)});
        let step=px((max_size*height).max(max_size+3.).round());
        let above = if node.kind == "image" { 0.75 } else if template && heading && span.start != 0 { 1.3 } else { 0. };
        let below = if node.kind == "image" { 0.75 } else if template && heading { 0.65 } else { numeric(&style["paragraphGap"], 0.65) };
        let before=if span.start==row.start {px(numeric(&preset["spaceBefore"],above)*size)} else {px(0.)};
        let gap=if span.end==row.end {px(numeric(&preset["spaceAfter"],below)*size)} else {px(0.)};
        let default=if node.kind=="paragraph" && cell.is_none() {numeric(&style["indent"],0.)} else {0.};
        let amount=numeric(&node.attrs["firstLineIndent"],numeric(&preset["firstLineIndent"],default))*size;
        indent+=(-amount).max(0.);
        let indent=px(indent).min(width*0.56);
        let width=width-indent;
        let first=if span.start==row.start {px(amount).clamp(-indent,width*0.65)} else {px(0.)};
        let position=if node.textblock() {
            node.attrs["textAlign"].as_str().or(preset["alignment"].as_str()).unwrap_or(if node.attr("blockStyle")=="signature" {"right"} else if cell == Some("tableHeader") { "center" } else {""})
        } else {node.attr("align")};
        let align=match position {
            "center"=>0.5,"right"=>1.,_ if node.kind=="horizontalRule"=>0.5,_=>0.,
        };
        let object=(!node.textblock()).then(||self.object(node,width));
        Format{indent,width,align,step,gap,before,size:px(size),runs,marker,object,first,metrics,justify:position=="justify"}
    }
}
