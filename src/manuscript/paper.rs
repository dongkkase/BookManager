//! Shape only visible chapter rows. The hit-test data and the painted lines
//! share the same metrics, including headings, list offsets and media.
use super::*;
use crate::{Picture,writer::{Book,Flow,Node,Mark}};
use gpui::{FontStyle,FontWeight,StrikethroughStyle,UnderlineStyle};
use serde_json::Value;
use std::{collections::HashMap,sync::Arc};

pub(super) struct Page {
    root:Arc<Node>,
    flow:Arc<Flow>,
    style:Value,
    sources:HashMap<String,Arc<[u8]>>,
    names:HashMap<String,String>,
    images:HashMap<String,Option<Picture>>,
    loading:Option<String>,
}

pub(super) struct Object {
    pub id:String,
    pub image:Option<Picture>,
    pub width:Pixels,
    pub height:Pixels,
    pub caption:String,
}

pub(super) struct Format {
    pub indent:Pixels,
    pub width:Pixels,
    pub align:f32,
    pub step:Pixels,
    pub gap:Pixels,
    pub size:Pixels,
    pub runs:Vec<TextRun>,
    pub marker:String,
    pub object:Option<Object>,
}

fn numeric(value:&Value,fallback:f32)->f32 {value.as_f64().map(|v|v as f32).unwrap_or(fallback)}
fn color(value:&Value)->Option<u32> {u32::from_str_radix(value.as_str()?.strip_prefix('#')?,16).ok()}

impl Manuscript {
    pub fn paper(&mut self,book:&Book,i:usize,flow:Arc<Flow>,cx:&mut Context<Self>) {
        let project=&book.project;
        let old=self.page.take();
        let mut p=Page{root:project.chapters[i].content.clone(),flow,style:project.style.clone(),
            sources:book.resources.clone(),names:project.assets.iter().map(|a|(a.id.clone(),a.name.clone())).collect(),
            images:HashMap::new(),loading:None};
        if let Some(old)=old {p.images=old.images;p.loading=old.loading;}
        self.page=Some(p);
        cx.notify();
    }

    pub fn clear_paper(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(page)=self.page.take() {
            for texture in page.images.into_values().flatten() {cx.drop_image(texture,Some(w));}
        }
    }

    pub(super) fn request_images(&mut self,layout:&Layout,w:&mut Window,cx:&mut Context<Self>) {
        let Some(page)=&mut self.page else {return;};
        if page.loading.is_some() {return;}
        let visible=layout.parts.iter().filter_map(|p|p.object.as_ref()).map(|p|p.id.as_str())
            .filter(|id|!id.is_empty()).take(16).collect::<Vec<_>>();
        let Some(&id)=visible.iter().find(|&&id|!page.images.contains_key(id) && page.sources.contains_key(id)) else {return;};
        if page.images.len()>=16 && let Some(old)=page.images.keys().find(|key|!visible.contains(&key.as_str())).cloned()
            && let Some(Some(img))=page.images.remove(&old) {cx.drop_image(img,Some(w));}
        let id=id.to_owned();
        let data=page.sources[&id].clone();
        page.loading=Some(id.clone());
        cx.spawn(async move|view,cx|{
            let preview=cx.background_spawn(async move {
                let image=crate::work::bitmap::decode(&data).ok()?;
                Some(crate::art::texture(image.thumbnail(image.width().min(890),image.height().min(920)).into_rgba8()))
            }).await;
            let _=view.update(cx,|m,cx|{
                if let Some(p)=&mut m.page && p.loading.as_ref()==Some(&id) {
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
    fn object(&self,node:&Node,width:Pixels)->Object {
        let id=node.attr("assetId");
        let image=node.kind=="image";
        let preview=self.images.get(id).cloned().flatten();
        let mut width=if image {
            let n=numeric(&node.attrs["width"],100.);
            if node.attr("widthUnit")=="px" {px(n).min(width)} else {width*(n/100.)}
        } else {width};
        let height=if let Some(img)=&preview {
            let s=img.size(0);
            let (x,y):(u32,u32)=(s.width.into(),s.height.into());
            let ratio=y as f32/(x.max(1) as f32);
            let h=width*ratio;
            if h>px(520.) {width=px(520./ratio);px(520.)} else {h}
        } else if image {px(138.)} else {px(38.)};
        let caption=match node.kind.as_str() {
            "horizontalRule"=>match node.attr("dividerStyle") {
                "stars"|"asterism"=>"✶    ✶    ✶","dots"=>"•   •   •","diamonds"=>"◆   ◆   ◆",_=>"──────────",
            }.to_owned(),
            "media"=>format!("미디어   {}",if node.attr("title").is_empty() {node.attr("url")} else {node.attr("title")}),
            "audio"=>format!("오디오   {}",self.names.get(id).map_or(node.attr("title"),String::as_str)),
            _ if preview.is_some()=>node.attr("caption").to_owned(),
            _=>self.names.get(id).cloned().unwrap_or_else(||"이미지 자료가 없습니다".into()),
        };
        Object{id:if image {id.into()} else {String::new()},image:preview,width,height,caption}
    }

    pub(super) fn format(&self,span:Range<usize>,width:Pixels,mut run:TextRun)->Format {
        let row=self.flow.row(span.start);
        let node=&row.node;
        let heading=node.kind=="heading";
        let style=&self.style;
        let dark=run.color.l>0.55;
        let mut size=numeric(&style["fontSize"],17.);
        let mut indent=numeric(&node.attrs["indentLevel"],0.)*size*1.5;
        let mut marker=String::new();
        for (i,&slot) in row.path.iter().enumerate() {
            let Some(parent)=self.root.at(&row.path[..i]) else {break;};
            let kind=parent.kind.as_str();
            if matches!(kind,"orderedList"|"bulletList"|"blockquote"|"tableRow"|"columns") {
                indent+=size*1.8;
                if span.start==row.start && row.path.get(i+1).copied().unwrap_or_default()==0 {
                    marker=match kind {
                        "orderedList"=>format!("{}.",slot+parent.attrs["start"].as_u64().unwrap_or(1) as usize),
                        "bulletList"=>"•".into(),"blockquote"=>"│".into(),
                        "tableRow"=>format!("{}│",slot+1),_=>format!("{}단",slot+1),
                    };
                }
            }
        }
        if heading {
            let level=numeric(&node.attrs["level"],2.);
            size*=1.+(numeric(&style["headingScale"],1.6)-1.)*((7.-level)/6.);
            run.font.weight=FontWeight::BOLD;
        }
        if !dark && let Some(v)=color(&style["color"]) {run.color=rgb(v).into();}
        family(&mut run,if node.kind=="codeBlock" {"monospace"} else {style["font"].as_str().unwrap_or("")});
        let mut runs=vec![];
        let mut offset=row.start;
        for part in &node.content {
            let end=offset+part.inline_str().len();
            if end>span.start && offset<span.end {
                let mut piece=run.clone();
                piece.len=end.min(span.end)-offset.max(span.start);
                for m in &part.marks {
                    apply(&mut piece,m,dark);
                    if m.kind=="textStyle" && piece.len==span.len() &&
                        let Some(n)=m.attrs["fontSize"].as_str().and_then(|s|s.strip_suffix("px")).and_then(|s|s.parse::<f32>().ok()) {size=n;}
                }
                runs.push(piece);
            }
            if end>=span.end {break;}
            offset=end;
        }
        if runs.iter().map(|p|p.len).sum::<usize>()!=span.len() || runs.is_empty() {runs=vec![run];}
        let step=px((size*if heading {1.42} else {numeric(&style["lineHeight"],1.7)}).max(size+3.).round());
        let gap=if span.end==row.end {px(numeric(&style["paragraphGap"],0.65)*size)} else {px(0.)};
        let indent=px(indent).min(width*0.56);
        let width=width-indent;
        let align=match if node.textblock() {node.attr("textAlign")} else {node.attr("align")} {
            "center"=>0.5,"right"=>1.,_ if node.kind=="horizontalRule"=>0.5,_=>0.,
        };
        let object=(!node.textblock()).then(||self.object(node,width));
        Format{indent,width,align,step,gap,size:px(size),runs,marker,object}
    }
}
