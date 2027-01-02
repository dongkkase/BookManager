//! EPUB actions are resolved against the visible page before edge turns.
//! Reflow invalidates a page index, but keeps its spine and text anchor.
use super::*;
use crate::interface;

#[derive(Default)]
pub(super) struct State {
    history:VecDeque<Spot>,
    token:u64,
    pub site: Option<Site>,
    pub photo:Option<Photo>,
    pub return_picture: Option<usize>,
    pub links: Vec<leaf::epub::ChapterLink>,
    // Logical sheet and the column revealed by focus inside its document.
    pub frame: Option<(usize, usize)>,
}

pub(super) struct Site {
    pub url: Arc<str>,
    pub native: bool,
    origin: Option<usize>,
}

struct Spot {
    page:usize,
    loc:Option<(usize,usize)>,
    fraction:f32,
    generation:u64,
}

pub(super) struct Photo {
    pub picture:Option<Picture>,
    natural: Option<Size>,
    pub alt:String,
    pub zoom:f32,
    pub pan:(f32,f32),
}

impl Photo {
    pub fn frame(&self,viewport:Size)->(Size,Size) {
        let panel = Size {
            w: (viewport.w - 56.).min(0.96 * viewport.w).clamp(80., 1280.),
            h: (viewport.h * 0.92).clamp(80., 920.),
        };
        let area = Size { w: panel.w - 38., h: panel.h - 38. };
        (panel,area)
    }

    pub fn rect(&self,viewport:Size)->Rect {
        let (_,area)=self.frame(viewport);
        let Some(natural) = self.natural else { return Rect::default(); };
        let fit = if natural.w > area.w || natural.h > area.h { natural.fit(area) } else { natural };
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
    pub(super) fn site_needs_focus(&self, w: &Window) -> bool {
        self.interaction.site.as_ref().is_some_and(|s| !s.native)
            && !matches!(self.controls.current(w), Some(("site-open" | "site-cancel", _)))
    }

    fn ask_site(&mut self, url: Arc<str>, origin: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        let reply = if self.automated { None } else {
            crate::popup::question(w, interface::tr("외부 링크 열기"),
                interface::tr("브라우저에서 외부 링크를 열까요?"), Some(&url), ["취소", "열기"], cx)
        };
        self.interaction.site = Some(Site { url: url.clone(), origin, native: reply.is_some() });
        if let Some(reply) = reply {
            cx.spawn_in(w, async move |reader, cx| {
                let accepted = reply.await;
                let _ = reader.update_in(cx, |r, w, cx| {
                    if r.interaction.site.as_ref().is_some_and(|s| s.native && Arc::ptr_eq(&s.url, &url)) {
                        r.interaction_cmd(if accepted { Cmd::Open } else { Cmd::Close }, w, cx);
                    }
                });
            }).detach();
        }
        cx.notify();
    }

    pub(super) fn interaction_cmd(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>) {
        let mut site_origin = None;
        match cmd {
            Cmd::Close|Cmd::Open=>{
                if let Some(site) = self.interaction.site.take() {
                    site_origin = site.origin;
                    if matches!(cmd, Cmd::Open) && !self.automated { cx.open_url(&site.url); }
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
        if matches!(cmd, Cmd::Zoom(_)) {
            if self.controls.current(w).is_some_and(|(name, _)| name.starts_with("epub-photo-"))
                && self.interaction.photo.as_ref().is_some_and(|p| p.zoom == 1.) {
                self.controls.focus("epub-photo-close", w, cx);
            }
        } else {
            w.focus(&self.focus, cx);
            if let Some(index) = site_origin {
                self.controls.focus_index("epub-site", index, w, cx);
            } else if matches!(cmd, Cmd::Close) && let Some(index) = self.interaction.return_picture.take() {
                self.controls.focus_index("epub-illustration", index, w, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn allow_link(&self) -> bool {
        !self.interaction.modal() && (matches!(self.panel, Panel::None | Panel::BookmarkEditor) || self.panel.side())
    }

    pub(super) fn reveal_chapter_link(&mut self, w: &Window) {
        if self.interaction.links.is_empty()
            || !matches!(self.controls.current(w), Some(("epub-link", _))) { return; }
        let Some(page) = self.controls.index(w).map(|id| id / 512) else { return; };
        let Some((chapter, _)) = self.loc(page) else { return; };
        if self.places(self.page).iter().any(|p| p.index == page) { return; }
        let origin = page.clamp(self.page, self.end_of(self.page));
        if self.loc(origin).is_some_and(|(c, _)| c == chapter) {
            // Focus scrolls the original document within its frame. Don't
            // commit a page turn, move the tray or save a new reading spot.
            self.interaction.frame = (origin != page).then_some((origin, page));
        }
    }

    pub(super) fn follow_link(&mut self, target: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.first_of(target) == self.page && !self.scrolling() { return; }
        let (page, fraction) = self.scroll_checkpoint();
        let loc = if self.session.reflowable() { self.loc(page) } else { None };
        let spot = Spot { page, loc, fraction, generation: self.generation };
        let stack = &mut self.interaction.history;
        if stack.len() == 100 { stack.pop_front(); }
        stack.push_back(spot);
        self.jump(target, w, cx);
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
                self.follow_link(*target, w, cx);
                return true;
            }
            if let Some((slot, (_, site))) = text.sites.iter().enumerate().find(|(_, (r, _))| r.contains(u, v)) {
                // body_targets registers internal links before external links.
                let slot = text.links.len() + slot;
                let origin = (slot < 512).then_some(place.index * 512 + slot);
                self.ask_site(site.clone(), origin, w, cx);
                return true;
            }
            if let Some((slot, &(_, asset))) = text.illustrations.iter().enumerate().rev().find(|(_, (r, _))| r.contains(u, v)) {
                if self.layout.optimized && slot < 512 {
                    self.controls.focus_index("epub-illustration", place.index * 512 + slot, w, cx);
                }
                self.drag = Some(Drag::Illustration { page: place.index, asset, x, y });
                return true;
            }
        }
        false
    }

    pub(super) fn enlarge(&mut self, page: usize, asset: usize, origin: Option<usize>, cx: &mut Context<Self>) {
        self.interaction.token+=1;
        if self.sender.send(Task::Illustration(self.interaction.token,self.generation,page,asset)).is_err() {
            self.notify_message(Tone::Error, "그림을 열 수 없습니다.",cx);
            return;
        }
        self.interaction.return_picture = origin;
        self.interaction.photo=Some(Photo{picture:None,natural:None,alt:String::new(),zoom:1.,pan:(0.,0.)});
        cx.notify();
    }

    pub(super) fn artwork_ready(&mut self,id:u64,picture:Option<(Picture,String,Size)>,w:&mut Window,cx:&mut Context<Self>) {
        if self.interaction.token!=id {return;}
        if let Some(photo)=&mut self.interaction.photo {
            if let Some((pic,alt,size))=picture {
                photo.natural = Some(size);
                photo.picture=Some(pic);
                photo.alt=alt;
            } else {
                self.interaction_cmd(Cmd::Close,w,cx);
                self.notify_message(Tone::Error, "그림을 열 수 없습니다.",cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_illustrations_keep_their_intrinsic_size_and_center_until_zoomed() {
        let mut photo = Photo {
            picture: None,
            natural: Some(Size { w: 720., h: 190. }),
            alt: "수평선".into(),
            zoom: 1.,
            pan: (0., 0.),
        };
        let view = Size { w: 1280., h: 900. };
        assert_eq!(photo.frame(view), (Size { w: 1224., h: 828. }, Size { w: 1186., h: 790. }));
        let r = photo.rect(view);
        assert_eq!([r.x, r.y, r.w, r.h], [233., 300., 720., 190.]);
        photo.alt.clear();
        let r = photo.rect(view);
        assert_eq!([r.x, r.y, r.w, r.h], [233., 300., 720., 190.]);
        photo.zoom = 2.;
        photo.shift(view, 1000., 300.);
        let r = photo.rect(view);
        assert_eq!([r.x, r.y, r.w, r.h], [0., 205., 1440., 380.]);
        photo.shift(view, -1000., -300.);
        let r = photo.rect(view);
        assert_eq!([r.x + r.w, r.y], [1186., 205.]);
    }
}
