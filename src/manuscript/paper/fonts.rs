//! Only register fonts referenced by visible text. GPUI retains memory fonts
//! for the lifetime of the process, so deduplicate by content and cap the sum.
use super::*;
use std::{borrow::Cow,sync::{LazyLock,Mutex}};
use sha2::{Digest,Sha256};

#[derive(Default)]
struct Loaded {
    names:HashMap<[u8;32],SharedString>,
    size:usize,
}

fn parse(font:&[u8])->Option<(String,Vec<u8>)> {
    let bytes=if font.starts_with(b"wOFF") || font.starts_with(b"wOF2") {leaf::epub::unpack_font(font,32<<20)?} else {font.to_vec()};
    let family=ttf_parser::Face::parse(&bytes,0).ok()?.names().into_iter()
        .filter(|v|v.name_id==ttf_parser::name_id::FAMILY).find_map(|v|v.to_string())?;
    if family.trim().is_empty() || family.len()>255 || family.chars().any(char::is_control) {return None;}
    Some((family,bytes))
}

pub(crate) fn register(font:&[u8],system:&gpui::TextSystem)->Option<SharedString> {
    static LOADED:LazyLock<Mutex<Loaded>>=LazyLock::new(Default::default);
    let key:[u8;32]=Sha256::digest(font).into();
    let mut loaded=LOADED.lock().ok()?;
    if let Some(name)=loaded.names.get(&key) {return Some(name.clone());}
    let (name,bytes)=parse(font)?;
    let size=loaded.size+bytes.len();
    if size>64<<20 || loaded.names.len()>=96 {return None;}
    system.add_fonts(vec![Cow::Owned(bytes)]).ok()?;
    let name=SharedString::from(name);
    loaded.names.insert(key,name.clone());
    loaded.size=size;
    Some(name)
}

impl Page {
    fn next_font(&self,visible:&Layout)->Option<String> {
        let missing=|v:&Value|{
            let family=v.as_str()?;
            let id=family.strip_prefix("font-")?;
            (!self.fonts.contains_key(family) && self.sources.contains_key(id)).then(||id.to_owned())
        };
        if let Some(id)=missing(&self.style["font"]) {return Some(id);}
        for part in &visible.parts {
            let row=self.flow.row(part.start);
            for piece in &row.node.content {
                if let Some(id)=piece.marks.iter().find_map(|m|missing(&m.attrs["fontFamily"])) {return Some(id);}
            }
        }
        None
    }
    pub(in crate::manuscript) fn family(&self,run:&mut TextRun,name:&str) {
        if let Some(Some(custom))=self.fonts.get(name) {run.font.family=custom.clone();}
        else {family(run,name);}
    }
}

impl Manuscript {
    pub(super) fn request_fonts(&mut self,layout:&Layout,cx:&mut Context<Self>) {
        let Some(p)=self.page.as_mut() else {return;};
        if !p.custom || p.font_loading {return;}
        let Some(id)=p.next_font(layout) else {return;};
        let data=p.sources[&id].clone();
        p.font_loading=true;
        let system=cx.text_system().clone();
        cx.spawn(async move|view,cx|{
            let src=data.clone();
            let family=cx.background_spawn(async move {register(&src,&system)}).await;
            let _=view.update(cx,|m,cx|{
                if let Some(p)=m.page.as_mut() {
                    if p.sources.get(&id).is_some_and(|bytes|Arc::ptr_eq(bytes,&data)) {
                        p.fonts.insert(format!("font-{id}"),family);
                    }
                    p.font_loading=false;
                    cx.notify();
                }
            });
        }).detach();
    }
}
