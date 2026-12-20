//! Only GitHub release attachments near the visible region are fetched.
//! Keep intrinsic dimensions after eviction so a card never collapses.
use super::*;
use markup::Illustration;
use std::cell::RefCell;
use crate::art::Picture;

const BUDGET:usize=12*1024*1024;
const MAX_ITEMS:usize=96;

struct Loaded {picture:Picture,pixels:usize,width:u32,height:u32}

fn decode(bytes:&[u8])->Option<Loaded>{
    use ::image::{ImageDecoder,ImageReader,DynamicImage};
    let mut file=ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits=::image::Limits::default();
    limits.max_alloc=Some(80<<20);
    limits.max_image_width=Some(8192);
    limits.max_image_height=Some(8192);
    file.limits(limits);
    let decoder=file.into_decoder().ok()?;
    let (width,height)=decoder.dimensions();
    if width==0 || height==0 || decoder.total_bytes()>64<<20 {return None;}
    let image=DynamicImage::from_decoder(decoder).ok()?;
    let thumb=image.thumbnail(1280.min(width),960.min(height)).into_rgba8();
    let pixels=(thumb.width()*thumb.height()) as usize;
    Some(Loaded{picture:crate::art::texture(thumb),pixels,width,height})
}

fn fetch(src:&str)->Option<Loaded>{
    let mut link=markup::web(src)?;
    for _ in 0..=3 {
        if !markup::image_source(link.as_str()){return None;}
        let mut response=crate::net::agent().get(link.as_str()).call().ok()?;
        if response.status().is_redirection(){
            let next=response.headers().get("location")?.to_str().ok()?;
            link=link.join(next).ok()?;
            continue;
        }
        if !response.status().is_success(){return None;}
        let bytes=response.body_mut().with_config().limit(8<<20).read_to_vec().ok()?;
        return decode(&bytes);
    }
    None
}

#[derive(Default)]
struct Entry {
    areas:Rc<RefCell<HashMap<usize,Bounds<Pixels>>>>,
    pending:bool,
    failed:bool,
    size:Option<(u32,u32)>,
    loaded:Option<Loaded>,
    age:u64,
}

impl Entry {
    fn near(&self,viewport:Bounds<Pixels>)->bool{
        self.areas.borrow().values().any(|r|r.bottom()>=viewport.top()-px(480.) && r.top()<=viewport.bottom()+px(480.))
    }
}

#[derive(Default)]
pub(super) struct Pictures {
    entries:HashMap<String,Entry>,
    tick:u64,
    generation:u64,
    running:usize,
}

impl Pictures {
    #[cfg(feature="visual-checks")]
    pub(super) fn fixture(&mut self){
        let src="https://user-images.githubusercontent.com/fixture/screen.png";
        let image=decode(include_bytes!("../../../assets/books.png"));
        assert!(image.is_some() && self.complete(src,self.generation,image));
    }

    pub fn retain(&mut self,notes:&[feed::Note]){
        self.generation=self.generation.wrapping_add(1);
        let mut old=std::mem::take(&mut self.entries);
        for block in notes.iter().flat_map(|n|&n.article.blocks) {
            let markup::Block::Image(img)=block else{continue;};
            if self.entries.len()>=MAX_ITEMS {break;}
            self.entries.entry(img.src.clone()).or_insert_with(||{
                let mut entry=old.remove(&img.src).unwrap_or_default();
                entry.areas.borrow_mut().clear();
                entry.pending=false;
                entry.failed=false;
                entry
            });
        }
    }

    fn next(&mut self,viewport:Bounds<Pixels>)->Option<String>{
        if self.running>=2{return None;}
        self.tick=self.tick.wrapping_add(1);
        let mut candidate=None;
        let mut bytes=0;
        for (src,e) in &mut self.entries{
            if !e.near(viewport){continue;}
            e.age=self.tick;
            if let Some(p)=&e.loaded {bytes+=p.pixels;}
            else if !e.failed && !e.pending && candidate.is_none(){candidate=Some(src.clone());}
        }
        let key=candidate?;
        if bytes+1280*960>BUDGET{return None;}
        self.entries.get_mut(&key)?.pending=true;
        self.running+=1;
        Some(key)
    }

    fn complete(&mut self,link:&str,generation:u64,loaded:Option<Loaded>)->bool{
        self.running=self.running.saturating_sub(1);
        if generation!=self.generation{return false;}
        let Some(entry)=self.entries.get_mut(link) else{return false;};
        entry.pending=false;
        entry.failed=loaded.is_none();
        entry.size=loaded.as_ref().map(|i|(i.width,i.height));
        entry.loaded=loaded;
        let mut total=self.entries.values().filter_map(|e|e.loaded.as_ref().map(|v|v.pixels)).sum::<usize>();
        while total>BUDGET {
            let Some(old)=self.entries.iter_mut().filter(|(key,e)|key.as_str()!=link && e.loaded.is_some())
                .min_by_key(|(_,e)|e.age) else{break;};
            total-=old.1.loaded.take().unwrap().pixels;
        }
        true
    }
}

fn fit(img:&Illustration,natural:Option<(u32,u32)>,max:f32)->(f32,f32){
    let mut width=img.width.or(natural.map(|v|v.0)).unwrap_or(max as u32) as f32;
    let mut height=img.height.map(|v|v as f32).or_else(||natural.map(|(w,h)|h as f32*width/w as f32)).unwrap_or(54.);
    if img.width.is_none() && img.height.is_some() && let Some((w,h))=natural {width=height*w as f32/h as f32;}
    let factor=(max/width.max(1.)).min(900./height.max(1.)).min(1.);
    width=(width*factor).round().clamp(1.,max.max(1.));
    height=(height*factor).round().clamp(1.,900.);
    (width,height)
}

impl Desk {
    pub(super) fn load_release_pictures(&mut self,cx:&mut Context<Self>){
        let r=&mut self.work.releases;
        while let Some(link)=r.pictures.next(r.scroll.body.bounds()){
            let src=link.clone();
            let epoch=r.pictures.generation;
            let task=cx.background_spawn(async move{fetch(&src)});
            cx.spawn(async move|view,cx|{
                let data=task.await;
                let _=view.update(cx,|s,cx|{
                    let r=&mut s.work.releases;
                    if r.pictures.complete(&link,epoch,data){r.scroll.pin();}
                    cx.notify();
                });
            }).detach();
        }
    }

    pub(super) fn release_photo(&self,i:usize,p:&Illustration,max:f32,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let r=&self.work.releases;
        let entry=r.pictures.entries.get(&p.src);
        let title=if p.alt.is_empty(){interface::tr("이미지 원문 열기").to_string()}else{p.alt.clone()};
        let (width,height)=fit(p,entry.and_then(|v|v.size),max);
        let loaded=entry.and_then(|e|e.loaded.as_ref());
        let area=entry.map(|e|e.areas.clone());
        let content=if let Some(texture)=loaded {
            div().w(px(width)).h(px(height)).child(img(texture.picture.clone()).size_full().object_fit(ObjectFit::Contain))
        } else if !r.enabled || entry.is_none_or(|e|e.failed) {
            row().gap(px(7.)).h(px(40.)).child(icon("ArrowUpRight",14.,c.accent)).child(line(title.clone(),12.,580.,c.accent))
        } else {
            center().w(px(width)).h(px(height)).bg(rgb(c.soft)).child(icon("Image",20.,c.muted))
        };
        let url=p.src.clone();
        let entity=cx.entity_id();
        let holder=div().rounded(px(6.)).overflow_hidden().max_w(px(max)).child(content)
            .on_children_prepainted(move|bounds,w,_|{
                if let Some(area)=&area && let Some(&b)=bounds.first() && area.borrow_mut().insert(i,b)!=Some(b){
                    w.on_next_frame(move|_,cx|cx.notify(entity));
                }
            });
        explain(button(holder,("release-image",i),c,cx,move|s,_,cx|s.open_help_link(&url,cx)),title,c)
    }
}

#[cfg(test)]
mod tests {
    use super::{Illustration,decode,fit};

    #[test]
    fn decode_and_layout_respect_requested_width_and_safe_bounds(){
        assert!(decode(b"invalid image").is_none());
        let picture=decode(include_bytes!("../../../assets/books.png")).unwrap();
        assert!(picture.pixels<=1280*960);
        let img=Illustration{width:Some(800),..Default::default()};
        assert_eq!(fit(&img,Some((1600,800)),480.),(480.,240.));
        assert_eq!(fit(&img,Some((400,1600)),480.),(225.,900.));
    }
}
