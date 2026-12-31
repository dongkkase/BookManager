//! Stable page pairs for spreads and a per-book webtoon decision.
use super::*;

#[derive(Default)]
pub(super) struct State {
    pub names:Vec<String>,
    pub tiled:HashSet<usize>,
    pub known:HashSet<usize>,
    pub deferred:Option<(usize,scroll::Destination)>,
    pub menu:Option<(usize,f32,f32)>,
    pub manual:bool,
    pub leading: f32,
    scale: Option<StripScale>,
    pub reference:Option<Size>,
    pub decided:Option<bool>,
    pub pending:Option<Arc<()>>,
    pub resume:Option<(usize,f32)>,
    first:Vec<usize>,
}

fn arrange(first:&mut Vec<usize>,count:usize,isolated:impl Fn(usize)->bool) {
    first.clear();
    first.reserve(count);
    let mut i=0;
    while i<count {
        first.push(i);
        if i+1<count && !isolated(i) && !isolated(i+1) {
            first.push(i);
            i+=1;
        }
        i+=1;
    }
}

impl State {
    pub fn new(data:&BookData)->Self {
        let names=if let BookData::Comic(doc)=data {doc.page_names()}else{vec![]};
        Self{names,..Default::default()}
    }
    pub fn first(&self,i:usize)->Option<usize> {self.first.get(i).copied()}

    pub fn measured(&mut self,size:Size) {
        if size.w>1. && size.h>1. && self.reference.is_none_or(|s|size.w<s.w) {self.reference=Some(size);}
    }
}

#[derive(Clone, Copy)]
struct StripScale {
    reference: Size,
    width: f32,
    zoom: f64,
}

fn webtoon_scale(reference: Size, area: Size, prefs: &Preferences, manual: bool, previous: Option<StripScale>) -> StripScale {
    let w = f64::from((area.w - 24.).max(120.));
    let h = f64::from((area.h - 24.).max(120.));
    let width = f64::from(reference.w);
    let height = f64::from(reference.h);
    let fit = match prefs.fit {
        Fit::Full if prefs.mode != Flow::Auto => (w / width).min(h / height),
        Fit::Actual => 1.,
        Fit::Height => h / height,
        _ => w / width,
    };
    let displayed = |level: f64| (width * (fit * (level / 100.)).clamp(0.02, 10.)).floor().max(1.);
    // A new reference page starts from the requested zoom. Shrinking the
    // window or switching between scroll modes retains the previous reduction.
    let mut zoom = prefs.zoom.clamp(10., 500.);
    if !manual {
        if let Some(old) = previous.filter(|s| s.reference == reference) { zoom = old.zoom; }
        // With a very small source the 10x raster limit can apply first.
        // Resolve successive reductions here instead of relaying out each frame.
        while zoom > 10. {
            let pixels = displayed(zoom);
            if pixels <= 800. { break; }
            zoom = ((zoom * 800. / pixels * 100.).floor() / 100.).max(10.);
        }
    }
    StripScale { reference, width: displayed(zoom).clamp(2., 12000.) as f32, zoom }
}

impl Reader {
    pub(super) fn index_pairs(&mut self) {
        if !self.spread() || !(self.session.kind=="comic" || self.session.kind=="pdf" && self.prefs.mode==Flow::Auto) {
            self.facing.first.clear();
            return;
        }
        let names=&self.facing.names;
        let sizes=&self.meta.sizes;
        arrange(&mut self.facing.first,sizes.len(),|i|{
            (i==0 && self.prefs.cover_alone) || sizes[i].w>sizes[i].h
                || names.get(i).is_some_and(|name|self.session.singles.contains(name))
        });
    }

    pub(super) fn full_sheet(&self,i:usize)->bool {
        // Only a landscape image spans both leaves. An isolated portrait or
        // an odd page at the end still has a blank partner in the flipbook.
        self.facing.first(i) == Some(i) && self.end_of(i) == i
            && self.meta.sizes.get(i).is_some_and(|page| page.w > page.h)
    }

    pub(super) fn toggle_single(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(name)=self.facing.names.get(i) else {return;};
        if !self.spread() {return;}
        let singles=Arc::make_mut(&mut self.session.singles);
        if !singles.remove(name) {singles.insert(name.clone());}
        self.facing.menu=None;
        self.index_pairs();
        self.jump(i,w,cx);
        cx.notify();
    }

    pub(super) fn comic_menu(&mut self, x: f32, y: f32, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.facing.menu=None;
        if self.session.kind!="comic" || !self.spread() || self.animation.is_some() {return false;}
        if let Some(p)=self.places(self.page).iter().find(|p|p.rect.contains(x,y-self.top())) {
            self.facing.menu=Some((p.index,x,y));
            w.focus(&self.body_origin, cx);
        }
        true
    }

    pub(super) fn size_strip(&mut self) {
        if !self.scrolling() || self.facing.decided != Some(true) {
            self.facing.scale = None;
            self.facing.leading = 0.;
            return;
        }
        let reference = self.facing.reference.unwrap_or(Size { w: 720., h: 1024. });
        self.facing.scale = Some(webtoon_scale(reference, self.scroll_viewport(), &self.prefs,
            self.facing.manual, self.facing.scale));
    }

    pub(super) fn strip_width(&self) -> Option<f32> {
        self.facing.scale.map(|s| s.width)
    }

    pub(super) fn current_zoom(&self) -> f64 {
        self.facing.scale.map_or(self.prefs.zoom, |s| s.zoom)
    }

    pub(super) fn zoom_label(&self) -> String {
        format!("{}%", (self.current_zoom() * 100.).round() / 100.)
    }

    // A newly selected webtoon first fits the frame before the vertical
    // scrollbar appears. Retain the point under the center as it scales down.
    fn align_first_page(&mut self) {
        let Some(scale) = self.facing.scale else { return };
        if self.page != 0 || self.facing.manual || scale.zoom >= self.prefs.zoom { return; }
        let Size { w, h } = self.meta.sizes[0];
        let initial = webtoon_scale(scale.reference, Size { w: self.viewport.w, h: self.scroll_viewport().h },
            &self.prefs, true, None);
        let previous = (initial.width * h / w).round().max(1.);
        let center = self.scroll_viewport().h * 0.5 - self.scroll_padding();
        self.facing.leading = (center * (1. - self.page_size(0).h / previous)).max(0.);
    }

    pub(super) fn detect_strip(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.prefs.mode!=Flow::Auto {
            self.facing.pending=None;
            self.facing.resume=None;
            return;
        }
        if self.facing.names.is_empty() || self.facing.pending.is_some() || self.facing.decided.is_some()
            || self.fatal || self.saved {return;}
        let path=self.session.path().to_owned();
        let token=Arc::new(());
        let weak=Arc::downgrade(&token);
        self.facing.pending=Some(token);
        cx.spawn_in(w,async move |view,cx|{
            let background=weak.clone();
            let webtoon=cx.background_spawn(async move {
                leaf::comic::detect_webtoon(&path,||background.strong_count()==0)
            }).await;
            let _=view.update_in(cx,|s,w,cx|{
                if weak.strong_count()==0 || s.prefs.mode!=Flow::Auto || s.saved {return;}
                let resume=s.facing.resume.take().filter(|(i,_)|s.first_of(*i)==s.page);
                s.facing.pending=None;
                s.facing.decided=Some(webtoon);
                if webtoon && s.count()>0 && !s.reflowing {
                    let mut target=(s.page,0.);
                    if let Some((index,local))=resume {
                        target=(index,local);
                    }
                    s.cancel_motion(w,cx);
                    s.index_pairs();
                    s.index_scroll();
                    s.jump_at(target.0,target.1,w,cx);
                    if resume.is_none() && target == (0, 0.) { s.align_first_page(); }
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolate_the_second_page_and_never_skip_its_preceding_partner() {
        let mut first=vec![];
        for mask in 0..512 {
            arrange(&mut first,9,|i|mask&(1<<i)!=0);
            assert_eq!(first.len(),9);
            for i in 0..9 {
                assert!(first[i]==i || first[i]+1==i);
                if mask&(1<<i)!=0 {
                    assert_eq!(first[i],i);
                    assert_ne!(first.get(i+1),Some(&i));
                }
            }
            let mut last=9;
            let mut reverse=vec![];
            while last>0 {
                last=first[last-1];
                reverse.push(last);
            }
            let mut expected=first.clone();
            expected.dedup();
            expected.reverse();
            assert_eq!(reverse,expected);
        }
        arrange(&mut first,8,|i|[1,4].contains(&i));
        assert_eq!(first,[0,1,2,2,4,5,5,7]);
    }

    #[test]
    fn automatic_width_follows_the_narrowest_measured_page_and_respects_manual_zoom() {
        let mut s=State::default();
        let mut p=Preferences::for_kind("comic");
        p.mode=Flow::Auto;
        let window=Size{w:1304.,h:768.};
        for w in [1200.,830.,640.,900.] {s.measured(Size{w,h:1800.});}
        let r=s.reference.unwrap();
        assert_eq!(r.w,640.);
        let scale = |p: &Preferences, manual| {
            let s = webtoon_scale(r, window, p, manual, None);
            (s.width, s.zoom)
        };
        assert_eq!(scale(&p, false),(800.,62.5));
        assert_eq!(scale(&p, true),(1280.,100.));
        p.fit=Fit::Actual;
        assert_eq!(scale(&p, false),(640.,100.));
        p.zoom=25.;
        assert_eq!(scale(&p, false),(160.,25.));
    }

    #[test]
    fn webtoon_zoom_follows_the_width_cap_across_modes_and_resizes() {
        let mut p = Preferences::for_kind("comic");
        p.mode = Flow::Auto;
        let r = Size { w: 840., h: 1170. };
        let area = Size { w: 1270., h: 849. };
        let first = webtoon_scale(r, area, &p, false, None);
        assert_eq!((first.width, first.zoom), (799., 64.2));
        p.mode = Flow::Scroll;
        let scroll = webtoon_scale(r, area, &p, false, Some(first));
        assert_eq!((scroll.width, scroll.zoom), (380., 64.2));
        p.mode = Flow::Auto;
        let wide = webtoon_scale(r, Size { w: 1530., h: 729. }, &p, false, Some(scroll));
        assert_eq!((wide.width, wide.zoom), (800., 53.16));
        let narrow = webtoon_scale(r, area, &p, false, Some(wide));
        assert_eq!((narrow.width, narrow.zoom), (662., 53.16));
        let changed = webtoon_scale(Size { w: 640., h: 1180. }, area, &p, false, Some(narrow));
        assert_eq!(changed.zoom, 64.2);
        p.zoom = first.zoom + 5.;
        let manual = webtoon_scale(r, area, &p, true, Some(first));
        assert_eq!((manual.width, manual.zoom), (862., 69.2));
    }
}
