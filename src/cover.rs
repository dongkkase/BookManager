//! Cover preview follows the order of the shelf, including items without a cached image.
use crate::*;
use std::{cell::Cell,rc::Rc};
mod raster;
mod projection;
mod resample;
pub(crate) use resample::Thumbnails;
mod cache;
pub use cache::Cache;
pub(crate) use raster::{Halo, journey_art, journey_height, page_ambient, strip_ambient};

#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Source { Shelf, Daily, Book }

#[derive(Default)]
pub struct Preview {
    anchor:Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) trigger: std::cell::OnceCell<FocusHandle>,
    gallery:Option<Gallery>,
    version:u64,
}

#[derive(PartialEq)]
enum Origin {
    Library(Source),
    Metadata { title: String, author: String },
}

struct Gallery {
    source:Origin,
    item: Option<Entry>,
    picture: Option<usize>,
    count: usize,
    dialog: FocusHandle,
    controls: [FocusHandle; 3],
    at:usize,
    opened: Option<Instant>,
    closing:Option<(Instant,f32)>,
    last:Instant,
    loading:bool,
    image:Option<Picture>,
    owned:bool,
    halo:Option<raster::Halo>,
    refit: Option<(f32, Task<()>)>,
    tilt:Spring,
    zoom: Spring,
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
    pub(crate) fn book_dialog(&self) -> Option<Menu> {
        let gallery = self.gallery.as_ref()?;
        match (&gallery.source, gallery.item) {
            (Origin::Library(Source::Book), Some(Entry::Book(id))) => Some(Menu::Book(id)),
            _ => None,
        }
    }

    pub fn anchor(&self)->impl IntoElement {
        let cell=self.anchor.clone();
        // The jacket is an in-flow child. An unpositioned absolute canvas
        // would use its static position one whole cover below the trigger.
        canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
            .absolute().inset_0()
    }

    pub fn probe(&self)->Option<[usize;3]> {
        let g=self.gallery.as_ref()?;
        Some([g.at,g.count,usize::from(g.image.is_some())])
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn focused(&self, w: &Window) -> Option<usize> {
        self.gallery.as_ref()?.controls.iter().position(|handle| handle.is_focused(w))
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn source_bounds(&self) -> Option<Bounds<Pixels>> {
        self.anchor.get()
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn ambient_height(&self) -> Option<f32> {
        Some(self.gallery.as_ref()?.halo.as_ref()?.display_height)
    }

    pub fn pending(&self)->bool {
        self.gallery.as_ref().is_some_and(|g|g.loading || g.refit.is_some() || g.closing.is_some()
            || g.opened.is_some_and(|start| start.elapsed() < Duration::from_millis(475)))
    }
}

fn max_height(width: f32, height: f32) -> f32 {
    let margin = if width <= 600. { 168. } else if width <= 900. { 146. } else { 136. };
    (height * 0.82).min(height - margin).max(1.)
}

pub(crate) fn magnifier(c: Colors, over: f32) -> (Div, u32) {
    let alpha = (153. + over * 102.).round() as u32;
    let shade = rgba((style::mix(0x101627, c.accent, over) << 8) | alpha);
    let ink = style::mix(0xffffff, c.button, over);
    (center().absolute().rounded(px(6.)).bg(shade), ink)
}

fn arrow_size(width: f32) -> f32 { if width <= 600. { 40. } else { 54. } }

fn arrow_gap(width: f32) -> f32 { (width * 0.01).clamp(8., 16.) }

fn display_height(width: f32, height: f32, ratio: f32) -> f32 {
    let available = width - 2. * (arrow_size(width) + 2. * arrow_gap(width));
    max_height(width, height).min(available / ratio).max(1.)
}

impl Gallery {
    fn controls(w: &mut Window, cx: &mut Context<Desk>) -> [FocusHandle; 3] {
        let controls: [FocusHandle; 3] = std::array::from_fn(|_| cx.focus_handle());
        controls[0].focus(w, cx);
        controls
    }

    fn destination(&self, delta: isize) -> Option<usize> {
        if self.closing.is_some() || self.count < 2 { return None; }
        if self.source == Origin::Library(Source::Daily) {
            return Some((self.at as isize + delta).rem_euclid(self.count as isize) as usize);
        }
        self.at.checked_add_signed(delta).filter(|&i| i < self.count)
    }

    // CSS blurs by 74 logical pixels, independent of the window size. Keep
    // drawing the previous light while resizing and only filter the last size.
    fn fit_ambient(&mut self, height: f32, w: &mut Window, cx: &mut Context<Desk>) {
        let (Some(glow), Some(image)) = (&self.halo, &self.image) else { return; };
        if self.closing.is_some() || (glow.display_height - height).abs() < 0.5 {
            self.refit = None;
            return;
        }
        if self.refit.as_ref().is_some_and(|(target, _)| *target == height) { return; }
        let image = image.clone();
        let source = image.id;
        let task = cx.spawn_in(w, async move |desk, cx| {
            cx.background_executor().timer(Duration::from_millis(80)).await;
            let next = cx.background_spawn(async move { raster::ambient(&image, height) }).await;
            let _ = desk.update_in(cx, |desk, w, cx| {
                let Some(g) = &mut desk.preview.gallery else { return; };
                if g.image.as_ref().map(|im| im.id) != Some(source)
                    || g.refit.as_ref().map(|r| r.0) != Some(height) { return; }
                g.refit = None;
                if let Some(next) = next {
                    if let Some(old) = g.halo.replace(next) { cx.drop_image(old.image, Some(w)); }
                    cx.notify();
                }
            });
        });
        self.refit = Some((height, task));
    }

    fn clear(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.refit = None;
        if let Some(im)=self.image.take() && self.owned {cx.drop_image(im,Some(w));}
        if let Some(glow)=self.halo.take() {cx.drop_image(glow.image,Some(w));}
        self.tilt=Spring::default();
        self.zoom=Spring::default();
        self.owned=false;
    }

    fn amount(&self,reduced:bool)->f32 {
        if let Some((start,from))=self.closing {
            if reduced {return 0.;}
            let t=(start.elapsed().as_secs_f32()/0.22).min(1.);
            from * (1. - bezier(t, [0.22, 1., 0.36, 1.]))
        } else if !reduced && let Some(start) = self.opened {
            bezier((start.elapsed().as_secs_f32() / 0.46).min(1.), [0.22, 1., 0.36, 1.])
        } else { 1. }
    }

    fn opacity(&self, reduced: bool) -> f32 {
        if reduced { return 1.; }
        let incoming = self.opened.map_or(1., |start| {
            let entered = self.closing.map_or_else(|| start.elapsed(), |(t, _)| t.duration_since(start));
            (entered.as_secs_f32() / 0.24).min(1.)
        });
        let outgoing = self.closing.map_or(0., |(t, _)| (t.elapsed().as_secs_f32() / 0.12).min(1.));
        incoming * (1. - outgoing)
    }

    fn pointer(&mut self, point: [f32; 2], over: bool, w: &mut Window) {
        let now=Instant::now();
        let elapsed = (now - self.last).as_secs_f32();
        let animate = self.tilt.step(point, elapsed);
        let scaling = self.zoom.step(if over { [1., 0.] } else { [0., 0.] }, elapsed);
        self.last=now;
        if animate || scaling {w.request_animation_frame();}
    }
}

impl Desk {
    pub(crate) fn picture_for(&self,id:usize)->Option<Picture> {
        self.lib.books[id].cover.and_then(|i|self.art.covers.get(i))
            .or_else(||self.pictures.get(&id)?.as_ref()).cloned()
    }

    pub fn has_picture(&self,id:usize)->bool {self.picture_for(id).is_some()}

    pub(crate) fn cover_candidate(&self,id:usize)->bool {
        let b=&self.lib.books[id];
        if b.cover.is_some() {return true;}
        if let Some(v)=self.pictures.get(&id) {return v.is_some();}
        self.lib.snapshot.as_ref().is_some_and(|s|s.has_cover(id)) || cache::native_candidate(&self.lib,id)
    }

    pub fn preview_cover(&mut self,id:usize,source:Source,w:&mut Window,cx:&mut Context<Self>) {
        if !self.has_picture(id) || self.pending || self.preview.gallery.is_some() {return;}
        let (at, count, item) = match source {
            Source::Daily => {
                let Some(at) = self.lib.suggestions.iter().position(|&book| book == id) else { return; };
                (at, self.lib.suggestions.len(), Entry::Book(id))
            }
            Source::Shelf => {
                let Some(at) = self.browser.selection.active else { return; };
                let Some(&entry) = self.browser.entries.get(at) else { return; };
                if entry.book(&self.lib) != Some(id) && !matches!(entry, Entry::Folder(_)) { return; }
                (at, self.browser.entries.len(), entry)
            }
            Source::Book => (0, 1, Entry::Book(id)),
        };
        let now=Instant::now();
        self.preview.gallery=Some(Gallery {
            source:Origin::Library(source), item:Some(item), picture:Some(id), at, count, dialog: cx.focus_handle(), controls:Gallery::controls(w, cx),
            opened:Some(now),closing:None,last:now,loading:true,owned:false,
            image:None,halo:None,refit:None,tilt:Spring::default(),zoom:Spring::default(),
        });
        self.menu=Menu::Cover;
        self.load_poster(w,cx);
    }

    pub(crate) fn preview_metadata_cover(&mut self, image: Picture, original: Option<crate::publication::artwork::Candidate>,
        title: String, author: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.preview.gallery.is_some() { return; }
        let menu = match self.menu {
            Menu::MetaSearch => Menu::MetaCover,
            Menu::None => Menu::Cover,
            _ => return,
        };
        self.preview.version += 1;
        let version = self.preview.version;
        let now = Instant::now();
        self.preview.gallery = Some(Gallery {
            source: Origin::Metadata { title, author },
            item: None, picture: None, dialog: cx.focus_handle(), controls: Gallery::controls(w, cx), count: 1, at: 0, opened: Some(now), closing: None, last: now, loading: true,
            image: Some(image.clone()), owned: false, halo: None, refit: None,
            tilt: Spring::default(), zoom: Spring::default(),
        });
        self.menu = menu;
        let (a,b) = raster::dimensions(&image);
        let h = display_height(self.width,self.height,a as f32/b.max(1) as f32);
        let task = cx.background_spawn(async move {
            // Use the same artwork as the editor, including an unsaved replacement.
            let full = original.and_then(|asset| art::decode_cover(asset.bytes().ok()?, true));
            let halo = raster::ambient(full.as_ref().unwrap_or(&image), h);
            (full, halo)
        });
        cx.spawn(async move |desk,cx| {
            let (full, halo) = task.await;
            let _ = desk.update(cx, |s,cx| {
                if s.preview.version == version && let Some(g) = &mut s.preview.gallery {
                    g.loading = false;
                    if let Some(picture) = full {
                        g.image = Some(picture);
                        g.owned = true;
                    }
                    g.halo = halo;
                    cx.notify();
                }
            });
        }).detach();
        cx.notify();
    }

    fn load_poster(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(g) = self.preview.gallery.as_mut() else { return; };
        self.preview.version+=1;
        g.clear(w, cx);
        let Some(id) = g.picture else {
            g.loading = false;
            cx.notify();
            return;
        };
        let version=self.preview.version;
        let fallback=self.picture_for(id);
        let path=self.lib.path(id);
        let saved=self.lib.snapshot.as_ref().and_then(|s|s.cover(id));
        let overridden=self.lib.overridden_covers.contains(&id);
        let usage = if self.lib.snapshot.is_some() { art::CoverUse::Poster } else { art::CoverUse::Large };
        let (width,height)=(self.width,self.height);
        let g=self.preview.gallery.as_mut().unwrap();
        g.loading=true;
        g.image=fallback.clone();
        let task=cx.background_spawn(async move {
            let full=if overridden { saved.as_deref().and_then(art::full_bitmap) }
                else { path.as_deref().and_then(|path| art::cover_preview(path, usage).picture) }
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
        let Some(g) = &self.preview.gallery else { return; };
        let Some(mut at) = g.destination(delta) else { return; };
        let entry = match g.source {
            Origin::Library(Source::Daily) => {
                let Some(&id) = self.lib.suggestions.get(at) else { return; };
                self.change_daily(at, delta < 0, cx);
                Entry::Book(id)
            }
            Origin::Library(Source::Shelf) => {
                while matches!(self.browser.entries.get(at), Some(Entry::Collection(_))) {
                    let Some(next) = at.checked_add_signed(delta) else { return; };
                    at = next;
                }
                let Some(&entry) = self.browser.entries.get(at) else { return; };
                self.browser.selection.choose(at, false, false, &self.browser.entries, &self.lib);
                self.reveal_selection(at, w, cx);
                entry
            }
            _ => return,
        };
        let picture = self.loaded_covers(entry).first().copied().or_else(|| entry.sample(&self.lib));
        let Some(g) = &mut self.preview.gallery else { return; };
        g.at = at;
        g.item = Some(entry);
        g.picture = picture;
        for (i, step) in [(1, -1), (2, 1)] {
            if g.controls[i].is_focused(w) && g.destination(step).is_none() {
                g.controls[0].focus(w, cx);
            }
        }
        self.load_poster(w,cx);
    }

    pub(crate) fn cover_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(g) = self.preview.gallery.as_ref() else { return; };
        let mods = event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform || event.prefer_character_input || g.closing.is_some() { return; }
        let current = g.controls.iter().position(|handle| handle.is_focused(w));
        match event.keystroke.key.as_str() {
            "tab" => {
                w.prevent_default();
                // A native dialog receives focus between the last and first
                // enabled button, even when the close button is the only one.
                let mut buttons = g.controls.iter().enumerate().filter(|(i, _)| {
                    *i == 0 || g.destination(if *i == 1 { -1 } else { 1 }).is_some()
                });
                let next = if mods.shift {
                    buttons.rfind(|(i, _)| current.is_none_or(|at| *i < at))
                } else {
                    buttons.find(|(i, _)| current.is_none_or(|at| *i > at))
                };
                next.map_or(&g.dialog, |(_, handle)| handle).focus(w, cx);
            }
            _ if mods.shift => {}
            "left" | "up" => self.step_cover(-1, w, cx),
            "right" | "down" => self.step_cover(1, w, cx),
            "escape" => self.close_cover(w, cx),
            "space" | "enter" => {
                w.prevent_default();
                if event.is_held { return; }
                match current {
                    Some(0) => self.close_cover(w, cx),
                    Some(1) => self.step_cover(-1, w, cx),
                    Some(_) => self.step_cover(1, w, cx),
                    None => {}
                }
            }
            _ => {}
        }
    }

    pub fn close_cover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(g)=&mut self.preview.gallery else {return};
        if g.closing.is_some() {return;}
        if cx.global::<settings::Motion>().reduced(cx) || (!g.loading && g.image.is_none()) {
            self.end_cover(w,cx);
        } else {
            g.closing=Some((Instant::now(),g.amount(false)));
        }
        cx.notify();
    }

    // Restore the parent before its controls are built, including on the last
    // frame of an animated close. Focus can then return to the opener.
    pub(crate) fn advance_cover(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.preview.gallery.as_mut() else { return };
        // Resizing invalidates the source and destination rectangles. Finish
        // the transition without another frame at the old coordinates.
        let settle = titlebar::viewport(w) != size(px(self.width), px(self.height))
            || cx.global::<settings::Motion>().reduced(cx) || (!g.loading && g.image.is_none());
        if settle { g.opened = None; }
        if !matches!(self.menu, Menu::Cover | Menu::MetaCover)
            || g.closing.is_some() && (settle || g.amount(false) <= 0.) {
            self.end_cover(w,cx);
        }
    }

    fn end_cover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(mut g)=self.preview.gallery.take() {
            self.preview.version+=1;
            g.clear(w,cx);
            if self.menu == Menu::MetaCover {
                self.menu = Menu::MetaSearch;
                self.focus.focus(w,cx);
                self.restore_result_focus(w,cx);
            } else if self.menu==Menu::Cover {
                if let (Origin::Library(Source::Book), Some(Entry::Book(id))) = (g.source, g.item) {
                    self.menu = Menu::Book(id);
                    self.keys.restore_parent_controls();
                    self.focus_popup_option("info-cover", w, cx);
                } else {
                    self.menu = Menu::None;
                    self.restore_control(false, w, cx);
                }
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
        assert!((display_height(974., 730., 2.1) * 2.1 - 827.04).abs() < 0.01);
        assert_eq!(display_height(1440., 875., 1.), 717.5);
        assert_eq!(display_height(818., 581., 1.), 435.);
        assert_eq!(display_height(580., 610., 1.), 442.);
    }
}
