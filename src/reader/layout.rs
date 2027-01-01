use super::*;

pub const PAPER:[(&str,f32);12]=[
    ("신국판",152./225.),("A5",148./210.),("사륙판",128./188.),("문고판 A6",105./148.),
    ("시집판",128./210.),("페이퍼백",127./203.2),("크라운판",176./248.),("B5",182./257.),
    ("사륙배판",188./257.),("A4",210./297.),("정사각판",1.),("화면에 맞춤",0.),
];

pub const THEMES:[(&str,u32,u32);7]=[
    ("원본",0xffffff,0x000000),("다크",0x181818,0xededed),("블랙",0x050505,0xf1f1f1),
    ("종이",0xf2ead9,0x252018),("세피아",0xd8c3a0,0x24190d),
    ("화이트",0xf7f7f7,0x202020),("그린",0xdfeedd,0x162018),
];

pub const BACKGROUNDS:[(&str,u32);8]=[
    ("차콜",0x111111),("블랙",0x050505),("화이트",0xf7f7f7),("그레이",0x2b2b2b),
    ("네이비",0x101927),("그린",0x101d17),("와인",0x241116),("종이",0xd8c3a0),
];

pub const PAPER_LABELS:[&str;12]=[
    "신국판 (152 × 225 mm)","A5 (148 × 210 mm)","사륙판 (128 × 188 mm)","문고판 A6 (105 × 148 mm)",
    "시집판 (128 × 210 mm)","페이퍼백 (127 × 203.2 mm)","크라운판 (176 × 248 mm)","B5 (182 × 257 mm)",
    "사륙배판 (188 × 257 mm)","국배판 A4 (210 × 297 mm)","정사각판 (200 × 200 mm)","화면에 맞춤",
];

// The PDF theme preview accepts all six themes, but the surrounding window
// only accepts the eight background swatches. Other colors fall back to charcoal.
pub(super) fn theme_background(theme: usize) -> usize {
    THEMES.get(theme).and_then(|&(_, paper, _)| {
        BACKGROUNDS.iter().position(|&(_, color)| color == paper)
    }).unwrap_or_default()
}

impl Preferences {
    pub(super) fn backdrop(&self) -> u32 {
        // Older native profiles stored a theme offset here. Read it without
        // rewriting the stored choice until the user picks a new background.
        let index = self.background.checked_sub(BACKGROUNDS.len())
            .map(theme_background).unwrap_or(self.background);
        BACKGROUNDS[index].1
    }

    pub(super) fn active_theme(&self, reflowable: bool) -> Option<usize> {
        let &(_, paper, _) = THEMES.get(self.theme)?;
        (reflowable || !self.immersive && self.backdrop() == paper).then_some(self.theme)
    }

    fn spread(&self,v:Size)->bool {
        self.mode==Flow::Spread || (self.mode==Flow::Auto && v.w>0. && v.h>0. && v.w>v.h)
    }

    fn content(&self, view: Size, top: f32) -> Size {
        // The thumbnail tray overlays a scrolling document. Its height only
        // affects how far we can scroll, never the size of each chapter.
        let bottom = if self.mode != Flow::Scroll && top > 0. { 42. } else { 0. };
        Size{w:view.w,h:(view.h-top-bottom).max(120.)}
    }

    fn paper_size(&self,view:Size,toolbar:bool,epub:bool)->Size {
        let fit = epub && (self.mode == Flow::Scroll || self.paper == PAPER.len() - 1);
        let top = if toolbar { toolbar::Toolbar::new(view.w, true, fit, false).height } else { 0. };
        let v = self.content(view, top);
        let spread=self.spread(v);
        let columns=if spread {2.}else{1.};
        let ratio=PAPER[self.paper.min(PAPER.len()-1)].1;
        if self.mode==Flow::Scroll || ratio<=0. {
            let viewport = if self.mode == Flow::Scroll { v.w - 10. } else { v.w };
            let available=(((viewport-28.).max(280.)-if spread {0.}else{10.})/columns).max(220.);
            let w=if epub && self.fit==Fit::Width {available}else{available.min(if spread {680.}else{900.})};
            return Size{w,h:(v.h-28.).max(260.)};
        }
        let available=(v.w-28.).max(1.)/columns;
        let h=(v.h-28.).max(1.).min(available/ratio);
        Size{w:h*ratio,h}
    }

    pub(super) fn layout(&self,view:Size,toolbar:bool,epub:bool)->Layout {
        let paper=self.paper_size(view,toolbar,epub);
        let zoom=self.zoom.clamp(10.,500.) as f32/100.;
        let (_,bg,ink)=THEMES[self.theme.min(THEMES.len()-1)];
        // TXT wraps inside a CSS frame. Rounding even a fraction of a pixel
        // before line breaking can move a full Hangul syllable to the next line.
        let original = epub && !self.optimized;
        let extent = |side: f32| if original || epub && self.mode != Flow::Scroll { (side / zoom).floor() } else { side / zoom };
        let width = extent(paper.w).clamp(if original { 120. } else { 80. }, 8192.);
        let height = extent(paper.h).clamp(if original { 160. } else { 100. }, 8192.);
        let scroll = (self.mode == Flow::Scroll && (original || !self.text.vertical)).then(|| {
            let available = view.w - 10.;
            let article = if epub && self.fit == Fit::Width { available } else { available.min(900.) };
            leaf::epub::ScrollLayout {
                width: if original { width } else { (article / zoom).clamp(80., 8192.) },
                screen_height: view.h / zoom,
                height_fit: self.fit == Fit::Height,
            }
        });
        Layout{
            width, height, scroll,
            pad_x:self.pad_x.clamp(0,80) as f32/zoom,pad_y:self.pad_y.clamp(0,80) as f32/zoom,
            typography:self.optimized.then(||leaf::epub::Typography{
                align:self.text.align,character_wrap:self.text.character_wrap,
                language: (!epub).then(|| crate::interface::LANGUAGES[crate::interface::current()].0),
                spacing:self.text.spacing.clamp(0,20) as f32/zoom,paragraph:self.text.paragraph.clamp(0,120) as f32/zoom,
                vertical:self.text.vertical,header:self.text.header,footer:self.text.footer,unit:1./zoom,
            }),
            typeface:if self.optimized && (!self.text.font_family.is_empty() || self.sans) {
                leaf::epub::Typeface::selected(&self.text.font_family)
            }else{Default::default()},
            optimized:self.optimized,tint:self.theme!=0,sans:self.optimized && self.sans,
            font_size:if self.optimized {self.text.scale.map_or(self.font.clamp(8,42) as f32,|n|n.clamp(50,200) as f32*0.16)}else{16.},
            leading:if self.optimized {self.leading.clamp(100,300) as f32*0.01}else{1.2},
            paper:bg,ink,
        }
    }
}

#[derive(Clone,Copy,Debug)]
pub(super) struct Place {
    pub index:usize,
    pub rect:Rect,
    pub key:Key,
}

// Comic frames use a 12px inset on each side. A PDF has room for a
// page number and, when paired, a different horizontal gutter.
fn image_frame(area: Size, comic: bool, pair: bool, flip: bool) -> Size {
    let slots = if pair { 2. } else { 1. };
    if comic {
        return Size { w: ((area.w - 24.) / slots).max(120.), h: (area.h - 24.).max(120.) };
    }
    let width = if flip {
        ((area.w - 28.) * 0.5).floor().max(180.) * 2. / slots
    } else if pair { ((area.w - 24.) * 0.5).max(220.) }
    else { (area.w - 64.).max(220.) };
    Size { w: width, h: (area.h - 80.).max(220.) }
}

// The PDF shadow and ambient canvas belong to the wrapper, which can
// be narrower than the page bitmap. A scrolling row fills the viewport.
fn pdf_wrapper_width(page: f32, viewport: f32, scrolling: bool) -> f32 {
    let container = if scrolling { viewport } else { page.min(viewport - 24.) };
    page.min(container - 24.).max(1.)
}

// The book is laid out at 100% before the whole spread is scaled.
// Each leaf gets a separate box, including the blank side of a cover.
fn book_frame(stage: Size, scale: f32, pan: (f32, f32)) -> Rect {
    let w = ((stage.w - 28.) * 0.5).floor().max(160.) * 2. * scale;
    let h = (stage.h - 28.).floor().max(260.) * scale;
    Rect {
        x: (stage.w.max(w.ceil() + 24.) - w) * 0.5 + pan.0,
        y: (stage.h.max(h.ceil() + 24.) - h) * 0.5 + pan.1,
        w, h,
    }
}

impl Reader {
    pub(super) fn top(&self)->f32 {if self.toolbar {self.tool_layout().height}else{0.}}
    // Mouse events and GPUI bounds are measured from the window. Page layout
    // and floating reader panels start inside the workspace.
    pub(super) fn page_top_in_window(&self) -> f32 { self.titlebar + self.top() }
    pub(super) fn stage(&self)->Size {
        let footer=if self.scrolling() || !self.toolbar {0.}else{42.};
        Size{w:self.viewport.w,h:(self.viewport.h-self.top()-footer-if self.prefs.tray {116.}else{0.}).max(120.)}
    }
    pub(super) fn spread(&self)->bool {!self.scrolling() && self.prefs.spread(self.prefs.content(self.viewport,self.top()))}
    pub(super) fn has_fit_choices(&self)->bool {
        !self.session.reflowable() || (self.session.kind=="epub" && (self.scrolling() || self.prefs.paper==PAPER.len()-1))
    }

    pub(super) fn pdf_flipbook(&self) -> bool {
        !self.session.reflowable() && self.spread() && self.prefs.effect==Effect::Page
    }

    pub(super) fn first_of(&self,index:usize)->usize {
        let index=index.min(self.count().saturating_sub(1));
        if !self.spread() || index==0 {return index;}
        if let Some(first)=self.facing.first(index) {return first;}
        let offset=self.prefs.cover_alone as usize;
        index-(index-offset)%2
    }

    pub(super) fn end_of(&self,index:usize)->usize {
        let i=self.first_of(index);
        if self.spread() && self.facing.first(i).is_some() {
            return i+usize::from(self.facing.first(i+1)==Some(i));
        }
        if self.spread() && (i!=0 || !self.prefs.cover_alone) {(i+1).min(self.count().saturating_sub(1))}else{i}
    }

    pub(super) fn neighbor(&self,from:usize,delta:i32)->Option<usize> {
        if delta>0 {
            let next=self.end_of(from)+1;
            (next<self.count()).then_some(next)
        } else {
            self.first_of(from).checked_sub(1).map(|n|self.first_of(n))
        }
    }

    pub(super) fn scroll_viewport(&self) -> Size {
        // The scrollbar takes up 10px. The thumbnail tray overlays the content.
        Size { w: self.viewport.w - 10., h: self.viewport.h - self.top() }
    }

    pub(super) fn flipbook_bounds(&self) -> Rect {
        book_frame(self.stage(), (self.prefs.zoom.clamp(10., 500.) / 100.) as f32, self.pan)
    }

    pub(super) fn page_size(&self, i: usize) -> Size {
        let frame = self.frame_size(i);
        if self.session.kind != "comic" || !self.pdf_flipbook() || self.full_sheet(i) {
            return frame;
        }
        let image = self.meta.sizes[i];
        let scale = (frame.w / image.w.max(1.)).min(frame.h / image.h.max(1.));
        Size { w: (image.w * scale).clamp(1., frame.w), h: (image.h * scale).clamp(1., frame.h) }
    }

    fn frame_size(&self, i: usize) -> Size {
        let area=self.stage();
        if self.session.reflowable() {
            if self.scrolling() && self.layout.scroll.is_some() {
                let size = self.meta.sizes[i];
                let zoom = self.prefs.zoom.clamp(10., 500.) as f32 / 100.;
                return Size { w: size.w * zoom, h: size.h * zoom };
            }
            // The thumbnail tray scales the finished sheet, not its text columns.
            let sheet=self.prefs.paper_size(self.viewport,self.toolbar,self.session.kind=="epub");
            let k=if self.scrolling() {1.}else{((area.h-28.)/sheet.h).clamp(0.1,1.)};
            return Size{w:(sheet.w*k).round(),h:(sheet.h*k).round()};
        }
        let intrinsic=self.meta.sizes[i];
        if let Some(w)=self.strip_width() {
            return Size{w,h:(w*intrinsic.h/intrinsic.w).round().clamp(1.,1_000_000.)};
        }
        let flip = self.pdf_flipbook();
        let pair = if flip { !self.full_sheet(i) } else { !self.scrolling() && self.first_of(i) != self.end_of(i) };
        let view = if self.scrolling() { self.scroll_viewport() } else { area };
        let Size { w: max_w, h: max_h } = image_frame(view, self.session.kind == "comic", pair, flip);
        // Match Number / Math.floor in scaledPageSizeForViewMode, including
        // values a fraction below an integer after the division and product.
        let width = f64::from(intrinsic.w).max(1.);
        let height = f64::from(intrinsic.h).max(1.);
        let fit_width = f64::from(max_w) / width;
        let fit_height = f64::from(max_h) / height;
        let fit = match self.prefs.fit {
            Fit::Width => fit_width,
            Fit::Height => fit_height,
            Fit::Full => fit_width.min(fit_height),
            Fit::Actual => 1.,
        };
        let zoom = self.prefs.zoom.clamp(10., 500.) / 100.;
        let scale = (fit * if flip { 1. } else { zoom }).clamp(0.02, 10.);
        let mut size = Size {
            w: (width * scale).floor().clamp(2., 12000.) as f32,
            h: (height * scale).floor().clamp(2., if self.scrolling() { 1_000_000. } else { 12000. }) as f32,
        };
        if flip {
            size.w = (size.w * zoom as f32).max(1.);
            size.h = (size.h * zoom as f32).max(1.);
            if self.session.kind == "comic" && pair {
                let frame = self.flipbook_bounds();
                size.w = size.w.min(frame.w * 0.5);
                size.h = size.h.min(frame.h);
            }
        }
        size
    }

    pub(super) fn light_frame(&self, place: Place) -> Rect {
        let r = place.rect;
        if self.pdf_flipbook() {
            let book = self.flipbook_bounds();
            let mut size = self.frame_size(place.index);
            if self.session.kind == "comic" && self.full_sheet(place.index) {
                size.w = size.w.min(book.w);
                size.h = size.h.min(book.h);
            }
            let spine = book.x + book.w * 0.5;
            let x = if self.full_sheet(place.index) { spine - size.w * 0.5 }
                else if r.x + r.w * 0.5 < spine { spine - size.w } else { spine };
            return Rect { x, y: book.y + (book.h - size.h) * 0.5, w: size.w, h: size.h };
        }
        if self.session.kind != "pdf" || !self.scrolling() && self.first_of(place.index) != self.end_of(place.index) {
            return r;
        }
        let viewport = if self.scrolling() { self.scroll_viewport() } else { self.stage() };
        let width = pdf_wrapper_width(r.w, viewport.w, self.scrolling());
        Rect { x: r.x + (r.w - width) * 0.5, w: width, ..r }
    }

    pub(super) fn page_number_visible(&self) -> bool {
        self.session.kind == "pdf" && !self.pdf_flipbook() && !self.scrolling()
    }

    fn align_left(&self) -> bool {
        !self.scrolling() && !self.session.reflowable() && !self.pdf_flipbook()
            && (self.session.kind == "comic" || self.spread())
    }

    fn page_inset(&self) -> f32 {
        if self.session.reflowable() || self.pdf_flipbook() { 14. }
        else if self.session.kind == "pdf" && self.spread() { 24. }
        else { 12. }
    }

    fn place(&self,index:usize,x:f32,y:f32,size:Size)->Place {
        let (w,h)=Size{w:size.w*self.scale,h:size.h*self.scale}.raster();
        let search = if self.session.reflowable()
            && self.found.and_then(|i| self.results.get(i)).is_some_and(|hit| hit.page == index) {
            self.query_id
        } else { 0 };
        let key=Key{index,w:w.max(2),h:h.max(2),small:false,band:None,generation:self.generation,
            search,notes:self.notes_key(index),selection:None};
        // Repeated zoom uses this origin as the next anchor. Centered PDF
        // and comic sheets can begin between pixels even with integer sizes.
        let (x, y) = if !self.scrolling() && !self.session.reflowable() { (x, y) } else { (x.round(), y.round()) };
        Place{index,key,rect:Rect{x,y,w:size.w,h:size.h}}
    }

    pub(super) fn places(&self,start:usize)->Vec<Place> {
        if start>=self.count(){return vec![];}
        let area=self.stage();
        let mut result=vec![];
        if self.scrolling() {
            let (start, local) = if start == self.page { self.scroll_origin() } else { (start, 0.) };
            let mut y = self.scroll_padding() - local;
            for i in start..self.count() {
                let s=self.page_size(i);
                if y>area.h+12. {break;}
                let x=(area.w-10.-s.w)*0.5+self.pan.0;
                if !self.strips(i,Rect{x,y,w:s.w,h:s.h},area.h,&mut result) {
                    result.push(self.place(i,x,y,s));
                }
                y += self.scroll_step(i, s.h);
                if result.len()>=12 {break;}
            }
            return result;
        }
        let first=self.first_of(start);
        let end=self.end_of(start);
        let mut indices:Vec<_>=(first..=end).collect();
        if start == self.page && let Some((origin, visible)) = self.interaction.frame
            && origin >= first && origin <= end && visible < self.count() {
            indices[origin - first] = visible;
        }
        if self.prefs.rtl {indices.reverse();}
        let sizes:Vec<_>=indices.iter().map(|&i|self.page_size(i)).collect();
        if self.pdf_flipbook() {
            let frame = self.flipbook_bounds();
            let spine = frame.x + frame.w * 0.5;
            let single = indices.len() == 1;
            for (side, (index, size)) in indices.into_iter().zip(sizes).enumerate() {
                let right = if single { (index == 0) ^ self.prefs.rtl } else { side == 1 };
                let full = single && self.full_sheet(index);
                let x = if full { spine - size.w * 0.5 }
                    else if right { spine } else { spine - size.w };
                let centered = (frame.h - size.h) * 0.5;
                let y = frame.y + if full { centered } else { centered.max(0.) };
                result.push(self.place(index, x, y, size));
            }
            return result;
        }
        let width=sizes.iter().map(|s|s.w).sum::<f32>();
        let inset = self.page_inset();
        let mut x = (area.w - width) * 0.5;
        if self.align_left() {
            x = x.max(inset);
        }
        x += self.pan.0;
        if sizes.len()==2 && self.prefs.effect==Effect::Page {
            x=area.w*0.5-sizes[0].w+self.pan.0;
        }
        if self.spread() && self.prefs.effect==Effect::Page && indices.len()==1 && !self.full_sheet(first) {
            // The opening leaf faces the opposite way from later single leaves,
            // including when its partner was detached with the context menu.
            let on_right = (first == 0) ^ self.prefs.rtl;
            x+=width*if on_right {0.5}else{-0.5};
        }
        for (index,s) in indices.into_iter().zip(sizes) {
            let gutter = if self.page_number_visible() { 22. } else { 0. };
            let centered = (area.h - s.h - gutter) * 0.5;
            let y = if self.session.kind == "comic" && self.prefs.fit == Fit::Actual && !self.pdf_flipbook() {
                inset
            } else if self.session.kind == "pdf" && !self.spread() {
                centered
            } else { centered.max(inset) } + self.pan.1;
            result.push(self.place(index,x,y,s));
            x+=s.w;
        }
        result
    }

    pub(super) fn thumbnail(&self,index:usize)->Key {
        let size=self.meta.sizes[index].fit(Size{w:if self.spread(){51.}else{65.},h:70.});
        Key{index,w:(size.w*self.scale).round().max(2.) as u32,h:(size.h*self.scale).round().max(2.) as u32,
            generation:self.generation,band:None,small:true,search:0,notes:0,selection:None}
    }

    pub(super) fn inset(&self)->(f32,f32) {
        if self.viewport.w < 1240. { return (0., 0.); }
        (if self.sides.navigation != Panel::None { 340. } else { 0. },
            if self.sides.settings { 340. } else { 0. })
    }

    pub(super) fn jump(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.jump_at(index,0.,w,cx);
    }

    fn cancel_page_motion(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // Reflow and its asynchronous anchor restoration both reset the page.
        // Keep the settings or zoom thumb captured through both steps.
        let slider = self.drag.take().filter(|d| matches!(d, Drag::Setting(_) | Drag::Zoom(_)));
        self.cancel_motion(w, cx);
        self.drag = slider;
    }

    pub(super) fn jump_at(&mut self,index:usize,fraction:f32,w:&mut Window,cx:&mut Context<Self>) {
        self.jump_to(index, scroll::Destination::Fraction(fraction), w, cx);
    }

    pub(super) fn jump_to(&mut self, index: usize, target: scroll::Destination, w: &mut Window, cx: &mut Context<Self>) {
        if self.count()==0 || self.reflowing {return;}
        self.follow_hit=None;
        if self.voice.state().0 {self.stop_reading();}
        self.scroller.stop();
        self.cancel_page_motion(w, cx);
        let index=index.min(self.count()-1);
        let previous = self.scroll_position();
        self.facing.deferred=(self.scrolling() && self.session.kind=="comic" && !self.facing.known.contains(&index))
            .then_some((index, target));
        self.interaction.frame = None;
        self.select_page(index);
        self.facing.leading = 0.;
        self.scroll=0.;
        match target {
            scroll::Destination::Section => self.align_section(previous),
            scroll::Destination::Fraction(fraction) => self.restore_scroll(fraction),
        }
        self.pan=(0.,0.);
        self.selection=None;
        if matches!(self.panel,Panel::Selection(_)) {self.panel=Panel::None;}
        self.reset_position_bar(w, cx);
        self.follow_tray();
        self.save();
        cx.notify();
    }

    pub(super) fn pan_bounds(&self) -> Rect {
        let area = self.stage();
        if self.pdf_flipbook() {
            let frame = self.flipbook_bounds();
            let w = (frame.w.ceil() + 24. - area.w).max(0.);
            let h = (frame.h.ceil() + 24. - area.h).max(0.);
            return Rect { x: -w, y: -h, w, h };
        }
        let places = self.places(self.page);
        let width=if self.scrolling() {
            places.iter().map(|p|p.rect.w).fold(0f32, f32::max)
        } else {places.iter().map(|p|p.rect.w).sum::<f32>()};
        let inset = self.page_inset();
        let width_limit = if self.scrolling() { self.scroll_viewport().w } else { area.w - 2. * inset };
        let overflow = (width - width_limit).max(0.);
        let right = if self.align_left() { 0. } else { overflow * 0.5 };
        let footer = if self.page_number_visible() { 22. } else { 0. };
        let tall = places.iter().map(|p| p.rect.h).fold(0f32, f32::max);
        let vertical = (tall + footer - area.h + 2. * inset).max(0.);
        let down = if self.session.kind == "pdf" && !self.spread() { vertical * 0.5 } else { 0. };
        Rect { x: right - overflow, y: down - vertical, w: overflow, h: vertical }
    }

    pub(super) fn pan_by(&mut self, dx: f32, dy: f32) {
        let limit = self.pan_bounds();
        self.pan.0 = (self.pan.0 + dx).clamp(limit.x, limit.x + limit.w);
        self.pan.1 = (self.pan.1 + dy).clamp(limit.y, limit.y + limit.h);
    }

    pub(super) fn relayout(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.rebuild_layout(None,w,cx);
    }

    pub(super) fn rebuild_layout(&mut self,toggle:Option<(usize,u64)>,w:&mut Window,cx:&mut Context<Self>) {
        self.stop_reading();
        let next=self.prefs.layout(self.viewport,self.toolbar,self.session.kind=="epub");
        let (origin, local) = self.scroll_checkpoint();
        let fraction = self.restore_fraction.unwrap_or(local);
        self.scroller.stop();
        self.scroller.menu=None;
        self.cancel_page_motion(w, cx);
        self.pan=(0.,0.);
        self.scroll=0.;
        self.facing.menu=None;
        self.facing.deferred=None;
        self.index_pairs();
        self.interaction.frame = None;
        self.select_page(self.selected_leaf.unwrap_or(origin));
        self.follow_tray();
        if self.session.reflowable() && (next!=self.layout || toggle.is_some()) {
            self.layout=next;
            self.restore_fraction=Some(fraction);
            self.generation+=1;
            self.strip.requested.clear();
            self.strip.captions.clear();
            self.anchor=self.anchor.or_else(||self.loc(self.selected_page()));
            self.reflowing=true;
            self.invalid.clear();
            self.selection=None;
            self.desired.clear();
            let _=self.sender.send(Task::Layout(self.generation,Box::new(next),toggle));
            self.schedule_find(true);
        } else if self.count()>0 && !self.reflowing {
            self.index_scroll();
            self.restore_scroll(fraction);
            self.follow_tray();
            self.reset_position_bar(w, cx);
            self.save();
        }
        cx.notify();
    }

    pub(super) fn load_visible(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.count()==0 || self.reflowing || self.fatal {return;}
        self.tick+=1;
        let mut wanted=vec![];
        let mut add=|key:Key|{if !wanted.contains(&key){wanted.push(key);}};
        if self.sides.navigation != Panel::None && self.count() > 0 && self.session.kind != "pdf" {
            add(self.thumbnail(0));
        }
        if let Some((target,_))=self.facing.deferred {add(self.thumbnail(target));}
        let pages = self.places(self.page);
        for &p in &pages {
            add(p.key);
            if let Some(layer) = self.selection_key(p) { add(layer); }
        }
        if let Some(a)=&self.animation {
            for p in self.places(a.target) {add(p.key);}
        }
        let visible=wanted.len();
        if self.prefs.immersive {
            // Page bands take priority over the shared background sample.
            for p in pages {
                if p.key.band.is_none() { continue; }
                let sample = self.strip_light_key(p.index);
                if wanted.contains(&sample) { continue; }
                wanted.push(sample);
                let height = self.page_size(p.index).h;
                if let Some(tile) = self.cache.get_mut(&sample)
                    && let Some(old) = tile.ambient.take_if(|glow| glow.display_height != height) {
                    cx.drop_image(old.image, Some(w));
                }
            }
        }
        let mut budget=64u64*1024*1024;
        let cost=|k:&Key|4u64*k.w as u64*k.h as u64;
        budget=budget.saturating_sub(wanted.iter().map(cost).sum());
        let mut ahead=vec![];
        for delta in [1,-1] {
            let mut index=self.page;
            for _ in 0..2 {
                if let Some(next)=self.neighbor(index,delta) {
                    ahead.push(self.places(next));
                    index=next;
                }
            }
        }
        // Prefetch the nearest spreads in both directions first. High-DPI
        // zoom can make a single sheet 32 MB, so only pin what fits.
        ahead.sort_by_key(|places|places.first().map(|p|p.index.abs_diff(self.page)));
        for place in ahead.into_iter().flatten() {
            if !wanted.contains(&place.key) && cost(&place.key)<=budget {
                budget-=cost(&place.key);
                wanted.push(place.key);
            }
        }
        if self.session.reflowable() {
            self.request_captions();
        } else {
            for i in self.tray_pages() {
                for n in i..=self.end_of(i) {wanted.push(self.thumbnail(n));}
            }
        }
        if self.session.kind != "comic" && !self.invalid.is_empty() && self.places(self.page).iter().any(|p|self.invalid.contains(&p.key)){
            self.fatal=true;
            return;
        }
        for key in &wanted {
            if let Some(t)=self.cache.get_mut(key) {t.used=self.tick;}
        }
        if self.desired!=wanted {
            use leaf::comic::Priority;
            let tasks: Vec<_> = wanted.iter().copied().enumerate().filter(|(_,key)|!self.cache.contains_key(key) && !self.invalid.contains(key))
                .map(|(i,key)|(key,if i<visible {Priority::Visible}else if key.small {Priority::Thumbnail}else{Priority::Preview})).collect();
            self.desired=wanted;
            let plan = self.paint_plan(&tasks);
            let _=self.sender.send(Task::Pages(tasks, plan));
        }
        let mut bytes=self.cache.values().map(Tile::bytes).sum::<u64>();
        let capacity=if self.session.kind=="comic" {24}else{52};
        while self.cache.len()>capacity || bytes>64*1024*1024 {
            let Some((&key,_))=self.cache.iter().filter(|(k,_)|!self.desired.contains(k)).min_by_key(|(_,v)|v.used)
                else {break;};
            if let Some(tile)=self.cache.remove(&key) {
                bytes -= tile.bytes();
                if let Some(bg)=tile.ambient {cx.drop_image(bg.image,Some(w));}
                cx.drop_image(tile.image,Some(w));
            }
        }
    }

    pub(super) fn ready(&self,i:usize)->bool {
        !self.reflowing && self.count()>i && self.places(i).iter().all(|p|self.cache.contains_key(&p.key)
            || (self.session.kind == "comic" && self.invalid.contains(&p.key)))
    }

    pub(super) fn text_at(&self,i:usize)->Option<Arc<Text>> {
        self.cache.iter().find(|(k,_)|k.index==i && !k.small && k.selection.is_none() && k.generation==self.generation).map(|(_,t)|t.text.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_light_and_shadow_follow_the_wrapper_when_zoomed_or_scrolling() {
        assert_eq!(pdf_wrapper_width(436., 1280., false), 412.);
        assert_eq!(pdf_wrapper_width(1824., 1280., false), 1232.);
        assert_eq!(pdf_wrapper_width(549., 1270., true), 549.);
        assert_eq!(pdf_wrapper_width(1809., 1270., true), 1246.);
        assert_eq!(pdf_wrapper_width(276., 810., true), 276.);
        assert_eq!(pdf_wrapper_width(2., 820., false), 1.);
    }

    #[test]
    fn comic_and_pdf_fit_their_own_canvas_and_only_halve_paired_pages() {
        let stage = Size { w: 1280., h: 691. };
        assert_eq!(image_frame(stage, true, false, false), Size { w: 1256., h: 667. });
        assert_eq!(image_frame(stage, true, true, false), Size { w: 628., h: 667. });
        assert_eq!(image_frame(stage, false, false, false), Size { w: 1216., h: 611. });
        assert_eq!(image_frame(stage, false, true, false), Size { w: 628., h: 611. });
        assert_eq!(image_frame(stage, false, true, true), Size { w: 626., h: 611. });
        assert_eq!(image_frame(stage, false, false, true), Size { w: 1252., h: 611. });
    }

    #[test]
    fn auto_only_chooses_a_pair_in_landscape_and_manual_choices_win() {
        let mut p=Preferences::for_kind("epub");
        assert_eq!(p.mode,Flow::Single);
        for mode in [Flow::Single,Flow::Auto,Flow::Spread,Flow::Scroll] {
            p.set_mode(mode);
            for (w,h) in [(0.,0.),(799.,800.),(800.,800.),(801.,800.),(1580.,710.)] {
                assert_eq!(p.spread(Size{w,h}),mode==Flow::Spread || (mode==Flow::Auto && w>h));
            }
        }
    }

    #[test]
    fn text_wraps_at_the_fractional_paper_width_and_original_epub_uses_integer_pages() {
        let view = Size { w: 1280., h: 900. };
        let mut text = Preferences::for_kind("text");
        text.set_mode(Flow::Spread);
        let layout = text.layout(view, true, false);
        let column = layout.width - 2. * layout.pad_x;
        assert!((column - (779. * 152. / 225. - 84.)).abs() < 0.001);
        text.zoom = 125.;
        let scaled = text.layout(view, true, false);
        assert!(((scaled.width - 2. * scaled.pad_x) * 1.25 - column).abs() < 0.001);
        let original = Preferences::for_kind("epub").layout(view, true, true);
        assert_eq!((original.width, original.height), (526., 779.));
    }

    #[test]
    fn scrolling_text_wraps_in_the_article_and_paginates_in_the_inner_frame() {
        let mut prefs = Preferences::for_kind("text");
        prefs.set_mode(Flow::Scroll);
        let view = Size { w: 820., h: 560. };
        let text = prefs.layout(view, true, false);
        assert_eq!((text.width, text.height, text.scroll.unwrap().width), (772., 439., 810.));
        prefs.zoom = 125.;
        let scaled = prefs.layout(view, true, false);
        assert_eq!(scaled.scroll.unwrap().width, 648.);
        prefs.set_mode(Flow::Single);
        assert!(prefs.layout(view, true, false).scroll.is_none());
    }

    #[test]
    fn continuous_pages_use_the_same_height_when_toggling_the_thumbnail_tray() {
        let view = Size { w: 1280., h: 900. };
        for kind in ["epub", "text"] {
            let mut prefs = Preferences::for_kind(kind);
            prefs.set_mode(Flow::Scroll);
            prefs.tray = true;
            let shown = prefs.paper_size(view, true, kind == "epub");
            prefs.tray = false;
            assert_eq!(shown.h, 821.);
            assert_eq!(prefs.paper_size(view, true, kind == "epub"), shown);
            assert_eq!(prefs.paper_size(view, false, kind == "epub").h, 872.);
        }
    }

    #[test]
    fn paper_ratios_viewport_caps_and_fit_width_match_the_book_viewer() {
        let mut p=Preferences::for_kind("epub");
        let window=Size{w:1638.,h:893.};
        for mode in [Flow::Single,Flow::Spread] {
            p.set_mode(mode);
            for (paper,(_,ratio)) in PAPER.into_iter().enumerate().take(11) {
                p.paper=paper;
                let size=p.paper_size(window,true,true);
                assert!((size.w/size.h-ratio).abs()<0.001);
                assert!(size.h<=772. && size.w<=805.);
            }
        }
        p.paper=11;
        assert_eq!(p.paper_size(window,true,true).w,680.);
        p.fit=Fit::Width;
        assert_eq!(p.paper_size(window,true,true).w,805.);
        assert_eq!(p.paper_size(window,true,false).w,680.);
        p.set_mode(Flow::Single);
        assert_eq!(p.paper_size(window,true,true).w,1600.);
        p.set_mode(Flow::Scroll);
        p.paper=0;
        assert_eq!(p.paper_size(window,true,true).w,1590.);
        p.fit=Fit::Full;
        assert_eq!(p.paper_size(window,true,true).w,900.);
        for zoom in [10,25,100,350,500] {
            p.zoom=f64::from(zoom);
            let l=p.layout(window,true,true);
            assert!((80.0..=8192.).contains(&l.width) && (100.0..=8192.).contains(&l.height));
        }
    }
}
