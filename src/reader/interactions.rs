//! EPUB actions are resolved against the visible page before edge turns.
//! Reflow invalidates a page index, but keeps its spine and text anchor.
use super::*;

#[derive(Default)]
pub(super) struct State {
    history:VecDeque<Spot>,
    token:u64,
    pub site:Option<Arc<str>>,
    pub photo:Option<Photo>,
}

struct Spot {
    page:usize,
    loc:Option<(usize,usize)>,
    fraction:f32,
    generation:u64,
}

pub(super) struct Photo {
    pub picture:Option<Picture>,
    pub alt:String,
    pub zoom:f32,
    pub pan:(f32,f32),
}

impl Photo {
    pub fn frame(&self,viewport:Size)->(Size,Size) {
        let panel=Size{w:(viewport.w-56.).clamp(80.,1280.),h:(viewport.h-56.).clamp(80.,920.)};
        let area=Size{w:panel.w-36.,h:panel.h-if self.alt.is_empty(){36.}else{54.}};
        (panel,area)
    }

    pub fn rect(&self,viewport:Size)->Rect {
        let (_,area)=self.frame(viewport);
        let Some(pic)=&self.picture else {return Rect::default();};
        let size=pic.size(0);
        let (width,height):(u32,u32)=(size.width.into(),size.height.into());
        let natural=Size{w:width as f32,h:height as f32};
        let fit=natural.fit(area);
        let w=fit.w*self.zoom;
        let h=fit.h*self.zoom;
        let center=|diff:f32,d:f32|diff*0.5+d.clamp(diff.min(0.)*0.5,-diff.min(0.)*0.5);
        Rect{x:center(area.w-w,self.pan.0),y:center(area.h-h,self.pan.1),w,h}
    }

    pub fn shift(&mut self,v:Size,dx:f32,dy:f32) {
        self.pan.0+=dx;
        self.pan.1+=dy;
        let r=self.rect(v);
        let (_,area)=self.frame(v);
        self.pan=(r.x-(area.w-r.w)*0.5,r.y-(area.h-r.h)*0.5);
    }
}

impl State {
    pub fn modal(&self)->bool {self.site.is_some() || self.photo.is_some()}
    pub fn back(&self)->bool {!self.history.is_empty()}
}

#[derive(Clone,Copy)]
pub(super) enum Cmd {Close,Open,Zoom(i32),Back,Forget}

impl Reader {
    pub(super) fn interaction_cmd(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        match cmd {
            Cmd::Close|Cmd::Open=>{
                if let Some(url)=self.interaction.site.take() && matches!(cmd,Cmd::Open) && !self.automated {
                    cx.open_url(&url);
                }
                if let Some(photo)=self.interaction.photo.take() && let Some(pic)=photo.picture {
                    cx.drop_image(pic,Some(w));
                }
                self.drag=None;
            }
            Cmd::Zoom(step)=>{
                if let Some(photo)=&mut self.interaction.photo {
                    let prev=photo.zoom;
                    photo.zoom=if step==0 {1.}else{(prev*1.25f32.powi(step)).clamp(1.,8.)};
                    photo.pan.0*=photo.zoom/prev;
                    photo.pan.1*=photo.zoom/prev;
                    photo.shift(self.viewport,0.,0.);
                }
            }
            Cmd::Back=>{
                if !self.reflowing && let Some(spot)=self.interaction.history.pop_back() {
                    let page=if spot.generation==self.generation {spot.page}
                        else {spot.loc.map_or(spot.page,|loc|self.meta.resolve(loc))};
                    self.jump_at(page,spot.fraction,w,cx);
                }
            }
            Cmd::Forget=>self.interaction.history.clear(),
        }
        w.focus(&self.focus,cx);
        cx.notify();
    }

    pub(super) fn interact(&mut self,places:&[Place],x:f32,y:f32,w:&mut Window,cx:&mut Context<Self>)->bool {
        for &place in places {
            if !place.rect.contains(x,y) {continue;}
            let Some(text)=self.text_at(place.index) else {continue;};
            let (u,v)=self.logical_point(place,x,y);
            if let Some((_,toggle))=text.toggles.iter().find(|(r,_)|r.contains(u,v)) {
                self.rebuild_layout(Some((place.index,toggle.id)),w,cx);
                return true;
            }
            if let Some(track)=text.cues.iter().find(|c|c.button && c.rect.contains(u,v)).and_then(|c|c.tracks.first()) {
                self.drag=None;
                self.sound_cmd(sound::Cmd::Select(track.id),w,cx);
                return true;
            }
            if let Some((_,target))=text.links.iter().find(|(r,_)|r.contains(u,v)) {
                if self.first_of(*target)!=self.page || self.scrolling() {
                    let loc=if self.session.reflowable() {self.loc(self.page)}else{None};
                    let spot=Spot{page:self.page,loc,fraction:self.scroll_fraction(),generation:self.generation};
                    let stack=&mut self.interaction.history;
                    if stack.len()==100 {stack.pop_front();}
                    stack.push_back(spot);
                    self.jump(*target,w,cx);
                }
                return true;
            }
            if let Some((_,site))=text.sites.iter().find(|(r,_)|r.contains(u,v)) {
                self.drag=None;
                self.interaction.site=Some(site.clone());
                cx.notify();
                return true;
            }
            if let Some((_,asset))=text.illustrations.iter().rev().find(|(r,_)|r.contains(u,v)) {
                self.drag=Some(Drag::Illustration{page:place.index,asset:*asset,x,y});
                return true;
            }
        }
        false
    }

    pub(super) fn enlarge(&mut self,page:usize,asset:usize,cx:&mut Context<Self>) {
        self.interaction.token+=1;
        if self.sender.send(Task::Illustration(self.interaction.token,self.generation,page,asset)).is_err() {
            self.message("그림을 열 수 없습니다.",cx);
            return;
        }
        self.interaction.photo=Some(Photo{picture:None,alt:String::new(),zoom:1.,pan:(0.,0.)});
        cx.notify();
    }

    pub(super) fn artwork_ready(&mut self,id:u64,picture:Option<(Picture,String)>,w:&mut Window,cx:&mut Context<Self>) {
        if self.interaction.token!=id {return;}
        if let Some(photo)=&mut self.interaction.photo {
            if let Some((pic,alt))=picture {
                photo.picture=Some(pic);
                photo.alt=alt;
            } else {
                self.interaction_cmd(Cmd::Close,w,cx);
                self.message("그림을 열 수 없습니다.",cx);
            }
        }
    }
}
