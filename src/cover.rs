//! Cover preview has a fixed navigation order independent of the moving viewport.
use crate::*;
use std::{cell::Cell,rc::Rc};
mod raster;
mod cache;
pub use cache::Cache;

#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Source { Shelf, Daily, Book }

#[derive(Default)]
pub struct Preview {
    anchor:Rc<Cell<Option<Bounds<Pixels>>>>,
    gallery:Option<Gallery>,
    version:u64,
}

struct Gallery {
    source:Source,
    items:Vec<(usize,usize)>,
    at:usize,
    opened:Instant,
    closing:Option<(Instant,f32)>,
    last:Instant,
    loading:bool,
    image:Option<Picture>,
    owned:bool,
    halo:Option<raster::Halo>,
    tilted:Option<Picture>,
    busy:bool,
    tilt:Spring,
    frame:[f32;2],
}

#[derive(Default)]
struct Spring {
    position:[f32;2],
    speed:[f32;2],
}

impl Spring {
    fn step(&mut self,target:[f32;2],elapsed:f32)->bool {
        let mut left=elapsed.min(0.06);
        while left>0. {
            let dt=left.min(0.006);
            for (i,&to) in target.iter().enumerate() {
                self.speed[i]+=((to-self.position[i])*180.-self.speed[i]*24.)*dt/0.7;
                self.position[i]+=self.speed[i]*dt;
            }
            left-=dt;
        }
        let moving=(0..2).any(|i|self.speed[i].abs()>0.005 || (target[i]-self.position[i]).abs()>0.001);
        if !moving {self.position=target;self.speed=[0.,0.];}
        moving
    }
}

impl Preview {
    pub fn anchor(&self)->impl IntoElement {
        let cell=self.anchor.clone();
        canvas(move |bounds,_,_|cell.set(Some(bounds)),|_,_,_,_|{}).absolute().size_full()
    }

    pub fn probe(&self)->Option<[usize;3]> {
        let g=self.gallery.as_ref()?;
        Some([g.at,g.items.len(),usize::from(g.image.is_some())])
    }

    pub fn pending(&self)->bool {
        self.gallery.as_ref().is_some_and(|g|g.loading || g.closing.is_some()
            || g.opened.elapsed()<Duration::from_millis(475))
    }
}

fn display_height(width:f32,height:f32,ratio:f32)->f32 {
    (height*0.82).min(height-136.).min((width-174.)/ratio).max(1.)
}

impl Gallery {
    fn id(&self)->usize {self.items[self.at].1}
    fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        if let Some(im)=self.image.take() && self.owned {cx.drop_image(im,Some(w));}
        if let Some(glow)=self.halo.take() {cx.drop_image(glow.image,Some(w));}
        if let Some(im)=self.tilted.take() {cx.drop_image(im,Some(w));}
        self.tilt=Spring::default();
        self.owned=false;
        self.busy=false;
        self.frame=[0.,0.];
    }

    fn amount(&self,reduced:bool)->f32 {
        if let Some((start,from))=self.closing {
            if reduced {return 0.;}
            let t=(start.elapsed().as_secs_f32()/0.22).min(1.);
            from*(1.-t*t*(3.-2.*t))
        } else if reduced {1.} else {1.-(1.-(self.opened.elapsed().as_secs_f32()/0.46).min(1.)).powi(3)}
    }

    fn pointer(&mut self,point:[f32;2],height:f32,version:u64,w:&mut Window,cx:&mut Context<Desk>) {
        let now=Instant::now();
        let animate=self.tilt.step(point,(now-self.last).as_secs_f32());
        self.last=now;
        if animate {w.request_animation_frame();}
        let current=self.tilt.position;
        if self.busy || current==self.frame {return;}
        if current==[0.,0.] {
            if let Some(image)=self.tilted.take() {cx.drop_image(image,Some(w));}
            self.frame=current;
            return;
        }
        if animate && (0..2).all(|i|(self.frame[i]-current[i]).abs()<0.007) {return;}
        let Some(image)=self.image.clone() else {return};
        self.busy=true;
        self.frame=current;
        let work=cx.background_spawn(async move {raster::tilt(image,(current[0],current[1]),height)});
        cx.spawn_in(w,async move |desk,cx|{
            let frame=work.await;
            let _=desk.update_in(cx,|s,w,cx|{
                if s.preview.version!=version {return;}
                if let Some(g)=&mut s.preview.gallery {
                    g.busy=false;
                    if let Some(old)=g.tilted.take() {cx.drop_image(old,Some(w));}
                    if g.closing.is_none() {g.tilted=frame;}
                    cx.notify();
                }
            });
        }).detach();
    }
}

impl Desk {
    fn picture_for(&self,id:usize)->Option<Picture> {
        self.lib.books[id].cover.and_then(|i|self.art.covers.get(i))
            .or_else(||self.pictures.get(&id)?.as_ref()).cloned()
    }

    pub fn has_picture(&self,id:usize)->bool {self.picture_for(id).is_some()}

    fn cover_candidate(&self,id:usize)->bool {
        let b=&self.lib.books[id];
        if b.cover.is_some() {return true;}
        if let Some(v)=self.pictures.get(&id) {return v.is_some();}
        self.lib.snapshot.as_ref().map_or_else(||matches!(b.format.as_ref(),"PDF"|"EPUB"|"CBZ"|"ZIP"),|s|s.has_cover(id))
    }

    pub fn preview_cover(&mut self,id:usize,source:Source,w:&mut Window,cx:&mut Context<Self>) {
        if !self.has_picture(id) || self.pending || self.preview.gallery.is_some() {return;}
        let items:Vec<_>=match source {
            Source::Daily=>self.lib.suggestions.iter().copied().enumerate().filter(|&(_,i)|self.has_picture(i)).collect(),
            Source::Shelf=>self.browser.entries.iter().enumerate().filter_map(|(ix,e)|{
                let book=e.book(&self.lib)?;
                self.cover_candidate(book).then_some((ix,book))
            }).collect(),
            Source::Book=>vec![(0,id)],
        };
        let Some(at)=items.iter().position(|&(ix,k)| k==id && (source!=Source::Shelf || self.browser.selection.active==Some(ix)))
            .or_else(||items.iter().position(|&(_,k)|k==id)) else {return};
        let now=Instant::now();
        self.preview.gallery=Some(Gallery {
            source,items,at,opened:now,closing:None,last:now,loading:true,owned:false,
            image:None,halo:None,tilted:None,busy:false,tilt:Spring::default(),frame:[0.,0.],
        });
        self.menu=Menu::Cover;
        self.focus.focus(w,cx);
        self.load_poster(w,cx);
    }

    fn load_poster(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(id)=self.preview.gallery.as_ref().map(Gallery::id) else {return};
        self.preview.version+=1;
        let version=self.preview.version;
        let fallback=self.picture_for(id);
        let path=self.lib.path(id);
        let saved=self.lib.snapshot.as_ref().and_then(|s|s.cover(id));
        let overridden=self.lib.overridden_covers.contains(&id);
        let (width,height)=(self.width,self.height);
        let g=self.preview.gallery.as_mut().unwrap();
        g.clear(w,cx);
        g.loading=true;
        g.image=fallback.clone();
        let task=cx.background_spawn(async move {
            let full=if overridden { saved.as_deref().and_then(art::full_bitmap) }
                else { path.as_deref().and_then(art::full_cover) }
                .or_else(||saved.as_deref().and_then(art::full_bitmap));
            let owned=full.is_some();
            let image=full.or(fallback)?;
            let (a,b)=raster::dimensions(&image);
            let h=display_height(width,height,a as f32/b.max(1) as f32);
            let halo=raster::ambient(&image,h);
            Some((image,halo,owned))
        });
        cx.spawn_in(w,async move |desk,cx|{
            let result=task.await;
            let _=desk.update(cx,|s,cx|{
                if s.preview.version!=version {return;}
                if let Some(g)=&mut s.preview.gallery {
                    g.loading=false;
                    if let Some((image,halo,owned))=result {g.image=Some(image);g.owned=owned;g.halo=halo;}
                    cx.notify();
                }
            });
        }).detach();
        cx.notify();
    }

    pub fn step_cover(&mut self,delta:isize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(g)=&mut self.preview.gallery else {return};
        if g.closing.is_some() {return;}
        let Some(at)=g.at.checked_add_signed(delta).filter(|&i|i<g.items.len()) else {return};
        g.at=at;
        let (ix,_)=g.items[at];
        if g.source==Source::Daily {
            self.change_daily(ix,cx);
        } else if g.source==Source::Shelf {
            self.browser.selection.choose(ix,false,false,&self.browser.entries,&self.lib);
            self.reveal(ix,ScrollStrategy::Center);
        }
        self.load_poster(w,cx);
    }

    pub fn close_cover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(g)=&mut self.preview.gallery else {return};
        if g.closing.is_some() {return;}
        if cx.global::<settings::Motion>().reduced(cx) {
            self.end_cover(w,cx);
        } else {
            g.closing=Some((Instant::now(),g.amount(false)));
        }
        cx.notify();
    }

    pub fn end_cover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(mut g)=self.preview.gallery.take() {
            self.preview.version+=1;
            g.clear(w,cx);
            if self.menu==Menu::Cover {
                self.menu=if g.source==Source::Book {Menu::Book(g.id())} else {Menu::None};
                if g.source==Source::Daily {self.daily.focus.focus(w,cx);}
                else {self.focus.focus(w,cx);}
            }
        }
    }
}

mod view;

#[cfg(test)]
mod tests {
    use super::{Spring,display_height};
    #[test]
    fn tilt_returns_to_rest_and_wide_books_fit_the_window() {
        let mut spring=Spring::default();
        for _ in 0..65 {spring.step([1.,-1.],0.016);}
        assert_eq!(spring.position,[1.,-1.]);
        for _ in 0..65 {spring.step([0.,0.],0.016);}
        assert_eq!(spring.position,[0.,0.]);
        assert!(display_height(974.,730.,2.1)*2.1<=800.);
    }
}
