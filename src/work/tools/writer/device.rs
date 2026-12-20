//! On-demand proof of one chapter. No reader storage, publication files or browser.
use super::*;
use crate::writer::wheel::Gesture;
use geometry::{Camera,Position,dimension};
use std::{cell::Cell,rc::Rc,sync::Mutex};

mod geometry;
mod load;
mod events;
mod panel;
#[cfg(feature="visual-checks")]
mod probe;

const SIZES:[(&str,[u16;2]);6]=[
    ("반응형",[768,1024]),("휴대폰 소형",[375,667]),("휴대폰 대형",[430,932]),
    ("태블릿",[768,1024]),("노트북",[1366,768]),("데스크톱",[1920,1080]),
];

#[derive(Clone,Copy,PartialEq,Eq)]
enum Popup {Device,Zoom,Chapters}

#[derive(Clone,PartialEq,Eq)]
struct Request {
    project:String,
    revision:u64,
    chapter:String,
    screen:[u16;2],
    dark:bool,
}

struct Pages {
    source:Arc<Mutex<leaf::epub::Document>>,
    offsets:Vec<f32>,
    pictures:HashMap<usize,Picture>,
}

pub(super) struct Device {
    pub open:bool,
    preset:usize,
    size:[u16;2],
    zoom:Option<f32>,
    dark:bool,
    fields:[Entity<TextInput>;2],
    typing:Option<usize>,
    popup:Option<Popup>,
    bounds:Rc<Cell<Bounds<Pixels>>>,
    position:Position,
    positions:HashMap<String,Position>,
    entry:Option<bool>,
    turning:Gesture,
    zooming:Gesture,
    current:Option<Request>,
    pages:Option<Pages>,
    error:Option<String>,
    serial:u64,
    busy:bool,
}

impl Device {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let fields=["너비","높이"].map(|hint|{
            let v=cx.new(|cx|TextInput::new(hint,cx));
            cx.observe(&v,|_,_,cx|cx.notify()).detach();
            v
        });
        Self{open:false,preset:0,size:SIZES[0].1,zoom:None,dark:false,fields,typing:None,popup:None,
            bounds:Rc::new(Cell::new(Bounds::default())),position:Position::default(),positions:HashMap::new(),entry:None,
            turning:Gesture::default(),zooming:Gesture::default(),current:None,pages:None,error:None,serial:0,busy:false}
    }

    pub fn waiting(&self)->bool {
        self.open && self.error.is_none() && (self.busy || self.entry.is_some() ||
            self.pages.as_ref().is_none_or(|p|self.visible(p).any(|i|!p.pictures.contains_key(&i))))
    }

    fn camera(&self)->Camera {
        let b=self.bounds.get();
        let space=[b.size.width.into(),b.size.height.into()];
        let height=self.pages.as_ref().and_then(|p|p.offsets.last()).copied().unwrap_or_default();
        Camera::new(space,self.size,height,self.zoom)
    }

    fn visible(&self,p:&Pages)->Range<usize> {
        let top=self.position.top;
        let n=p.offsets.len()-1;
        let first=p.offsets.partition_point(|v|*v<=top).saturating_sub(1).min(n-1);
        let last=p.offsets.partition_point(|v|*v<top+f32::from(self.size[1])).min(n);
        first..last.max(first+1)
    }

    fn remember(&mut self) {
        if let Some(key)=&self.current && self.pages.is_some() && self.entry.is_none() {
            self.positions.insert(key.chapter.clone(),self.position);
        }
    }

    fn unload(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.remember();
        self.serial=self.serial.wrapping_add(1);
        self.current=None;
        self.busy=false;
        self.error=None;
        if let Some(p)=self.pages.take() {
            for picture in p.pictures.into_values() {cx.drop_image(picture,Some(w));}
        }
    }

    pub fn close(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.unload(w,cx);
        self.open=false;
        self.entry=None;
        self.typing=None;
        self.popup=None;
        self.zooming=Gesture::default();
        self.turning=Gesture::default();
    }

    pub fn reset(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.close(w,cx);
        self.preset=0;
        self.size=SIZES[0].1;
        self.zoom=None;
        self.dark=false;
        self.positions.clear();
        self.position=Position::default();
    }

    fn scale(&mut self,zoom:Option<f32>,pointer:Option<[f32;2]>) {
        let old=self.camera();
        self.zoom=zoom;
        self.popup=None;
        let next=self.camera();
        old.rescale(&mut self.position,next,pointer);
    }

    fn sync(&self,w:&mut Window,cx:&mut Context<Desk>) {
        for (v,field) in self.size.iter().zip(&self.fields) {
            field.update(cx,|t,cx|t.set(&v.to_string(),w,cx));
        }
    }

    fn finish_input(&mut self,index:usize,cancel:bool,w:&mut Window,cx:&mut Context<Desk>) {
        let field=&self.fields[index];
        let v=self.size[index];
        let next=if cancel {v} else {dimension(&field.read(cx).content,v)};
        if next!=v {self.size[index]=next;self.preset=0;}
        field.update(cx,|t,cx|t.set(&next.to_string(),w,cx));
        self.typing=None;
    }
}
