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

impl Preferences {
    pub(super) fn backdrop(&self)->u32 {
        if let Some((_,color))=BACKGROUNDS.get(self.background) {return *color;}
        THEMES.get(self.background-BACKGROUNDS.len()).map_or(BACKGROUNDS[0].1,|t|t.1)
    }

    fn spread(&self,v:Size)->bool {
        self.mode==Flow::Spread || (self.mode==Flow::Auto && v.w>0. && v.h>0. && v.w>v.h)
    }

    fn content(&self,view:Size,toolbar:bool)->Size {
        let top=if toolbar {51.}else{0.};
        let bottom=if self.mode==Flow::Scroll {if self.tray {116.}else{0.}}else{42.};
        Size{w:view.w,h:(view.h-top-bottom).max(120.)}
    }

    fn paper_size(&self,view:Size,toolbar:bool,epub:bool)->Size {
        let v=self.content(view,toolbar);
        let spread=self.spread(v);
        let columns=if spread {2.}else{1.};
        let ratio=PAPER[self.paper.min(PAPER.len()-1)].1;
        if self.mode==Flow::Scroll || ratio<=0. {
            let available=(((v.w-28.).max(280.)-if spread {0.}else{10.})/columns).max(220.);
            let w=if epub && self.fit==Fit::Width {available}else{available.min(if spread {680.}else{900.})};
            return Size{w,h:(v.h-28.).max(260.)};
        }
        let available=(v.w-28.).max(1.)/columns;
        let h=(v.h-28.).max(1.).min(available/ratio);
        Size{w:h*ratio,h}
    }

    pub(super) fn layout(&self,view:Size,toolbar:bool,epub:bool)->Layout {
        let paper=self.paper_size(view,toolbar,epub);
        let zoom=self.zoom.clamp(10,500) as f32/100.;
        let (_,bg,ink)=THEMES[self.theme.min(THEMES.len()-1)];
        Layout{
            width:(paper.w/zoom).floor().clamp(80.,8192.),height:(paper.h/zoom).floor().clamp(100.,8192.),
            pad_x:self.pad_x.clamp(0,80) as f32/zoom,pad_y:self.pad_y.clamp(0,80) as f32/zoom,
            typography:self.optimized.then(||leaf::epub::Typography{
                align:self.text.align,character_wrap:self.text.character_wrap,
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

impl Reader {
    pub(super) fn top(&self)->f32 {if self.toolbar {51.}else{0.}}
    pub(super) fn stage(&self)->Size {
        let footer=if self.scrolling() {0.}else{42.};
        Size{w:self.viewport.w,h:(self.viewport.h-self.top()-footer-if self.prefs.tray {116.}else{0.}).max(120.)}
    }
    pub(super) fn spread(&self)->bool {!self.scrolling() && self.prefs.spread(self.prefs.content(self.viewport,self.toolbar))}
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

    pub(super) fn page_size(&self,i:usize)->Size {
        let area=self.stage();
        if self.session.reflowable() {
            // The thumbnail tray scales the finished sheet, not its text columns.
            let sheet=self.prefs.paper_size(self.viewport,self.toolbar,self.session.kind=="epub");
            let k=if self.scrolling() {1.}else{((area.h-28.)/sheet.h).clamp(0.1,1.)};
            return Size{w:(sheet.w*k).round(),h:(sheet.h*k).round()};
        }
        let intrinsic=self.meta.sizes[i];
        if let Some((w,_))=self.strip_width() {
            return Size{w,h:(w*intrinsic.h/intrinsic.w).round().clamp(1.,1_000_000.)};
        }
        let max_w=if self.scrolling() {(area.w-64.).max(220.)}else{(area.w-48.)/if self.spread() && !self.full_sheet(i){2.}else{1.}};
        let max_h=if self.scrolling() {(self.viewport.h-self.top()-80.).max(220.)}else{(area.h-80.).max(100.)};
        let scale=match self.prefs.fit {
            Fit::Width=>max_w/intrinsic.w,
            Fit::Height=>max_h/intrinsic.h,
            Fit::Full=>(max_w/intrinsic.w).min(max_h/intrinsic.h),
            Fit::Actual=>1.,
        }*(self.prefs.zoom.clamp(10,500) as f32/100.);
        Size{w:(intrinsic.w*scale+0.001).floor().clamp(2.,12000.),
            h:(intrinsic.h*scale+0.001).floor().clamp(2.,if self.scrolling() {1_000_000.}else{12000.})}
    }

    fn place(&self,index:usize,x:f32,y:f32,size:Size)->Place {
        let (w,h)=Size{w:size.w*self.scale,h:size.h*self.scale}.raster();
        let key=Key{index,w:w.max(2),h:h.max(2),small:false,band:None,generation:self.generation};
        Place{index,key,rect:Rect{x:x.round(),y:y.round(),w:size.w,h:size.h}}
    }

    pub(super) fn places(&self,start:usize)->Vec<Place> {
        if start>=self.count(){return vec![];}
        let area=self.stage();
        let mut result=vec![];
        if self.scrolling() {
            let mut y=self.scroll_padding()-if start==self.page {self.scroll}else{0.};
            for i in start..self.count() {
                let s=self.page_size(i);
                if y>area.h+12. {break;}
                let x=(area.w-10.-s.w)*0.5+self.pan.0;
                if !self.strips(i,Rect{x,y,w:s.w,h:s.h},area.h,&mut result) {
                    result.push(self.place(i,x,y,s));
                }
                y+=s.h;
                if result.len()>=12 {break;}
            }
            return result;
        }
        let first=self.first_of(start);
        let end=self.end_of(start);
        let mut indices:Vec<_>=(first..=end).collect();
        if self.prefs.rtl {indices.reverse();}
        let sizes:Vec<_>=indices.iter().map(|&i|self.page_size(i)).collect();
        let width=sizes.iter().map(|s|s.w).sum::<f32>();
        let mut x=(area.w-width)*0.5+self.pan.0;
        if sizes.len()==2 && self.prefs.effect==Effect::Page {
            x=area.w*0.5-sizes[0].w+self.pan.0;
        }
        if self.spread() && self.prefs.effect==Effect::Page && indices.len()==1 && !self.full_sheet(first) {
            let on_right=(first==0 && self.prefs.cover_alone)^self.prefs.rtl;
            x+=width*if on_right {0.5}else{-0.5};
        }
        for (index,s) in indices.into_iter().zip(sizes) {
            let gutter=if self.session.reflowable() || self.pdf_flipbook() {0.}else{22.};
            let pad=if self.session.reflowable(){14.}else{24.};
            let y=((area.h-s.h-gutter)*0.5).max(pad)+self.pan.1;
            result.push(self.place(index,x,y,s));
            x+=s.w;
        }
        result
    }

    pub(super) fn thumbnail(&self,index:usize)->Key {
        let size=self.meta.sizes[index].fit(Size{w:if self.spread(){51.}else{65.},h:70.});
        Key{index,w:(size.w*self.scale).round().max(2.) as u32,h:(size.h*self.scale).round().max(2.) as u32,
            generation:self.generation,band:None,small:true}
    }

    pub(super) fn inset(&self)->(f32,f32) {
        match self.panel {
            Panel::Settings=>(0.,340.),
            Panel::Contents|Panel::Find|Panel::Bookmarks|Panel::Highlights=>(340.,0.),
            _=>(0.,0.),
        }
    }

    pub(super) fn tray_count(&self)->usize {
        let (l,r)=self.inset();
        ((self.viewport.w-l-r-244.)/if self.spread(){120.}else{78.}).floor().max(1.) as usize
    }

    pub(super) fn tray_pages(&self)->Vec<usize> {
        if !self.prefs.tray || self.count()==0 {return vec![];}
        let mut index=self.first_of(self.tray_start);
        let mut tray=vec![];
        for _ in 0..self.tray_count() {
            tray.push(index);
            if let Some(next)=self.neighbor(index,1){index=next;}else{break;}
        }
        tray
    }

    pub(super) fn follow_tray(&mut self) {
        if self.tray_pages().contains(&self.first_of(self.page)) {return;}
        let mut at=self.page;
        for _ in 0..self.tray_count()/2 {
            if let Some(prev)=self.neighbor(at,-1){at=prev;}else{break;}
        }
        self.tray_start=at;
    }

    pub(super) fn jump(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.jump_at(index,0.,w,cx);
    }

    pub(super) fn jump_at(&mut self,index:usize,fraction:f32,w:&mut Window,cx:&mut Context<Self>) {
        if self.count()==0 || self.reflowing {return;}
        self.follow_hit=None;
        if self.voice.state().0 {self.stop_reading();}
        self.scroller.stop();
        self.cancel_motion(w,cx);
        let index=index.min(self.count()-1);
        self.facing.deferred=(self.scrolling() && self.session.kind=="comic" && !self.facing.known.contains(&index))
            .then_some((index,fraction.clamp(0.,1.)));
        self.page=self.first_of(index);
        self.scroll=0.;
        self.restore_scroll(fraction);
        self.pan=(0.,0.);
        self.selection=None;
        if matches!(self.panel,Panel::Selection(_)) {self.panel=Panel::None;}
        self.page_input.update(cx,|el,cx|el.set(&(self.page+1).to_string(),w,cx));
        self.follow_tray();
        self.save();
        cx.notify();
    }

    pub(super) fn pan_by(&mut self,dx:f32,dy:f32) {
        let area=self.stage();
        let places=self.places(self.page);
        let width=if self.scrolling() {
            places.iter().map(|p|p.rect.w).fold(0f32, f32::max)
        } else {places.iter().map(|p|p.rect.w).sum::<f32>()};
        let max_x=((width-area.w)*0.5+24.).max(0.);
        let max_y=(places.iter().map(|p|p.rect.h).fold(0f32,f32::max)-area.h+48.).max(0.);
        self.pan.0=(self.pan.0+dx).clamp(-max_x,max_x);
        self.pan.1=(self.pan.1+dy).clamp(-max_y,0.);
    }

    pub(super) fn relayout(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.rebuild_layout(None,w,cx);
    }

    pub(super) fn rebuild_layout(&mut self,toggle:Option<(usize,u64)>,w:&mut Window,cx:&mut Context<Self>) {
        self.stop_reading();
        let next=self.prefs.layout(self.viewport,self.toolbar,self.session.kind=="epub");
        let fraction=self.restore_fraction.unwrap_or_else(||self.scroll_fraction());
        self.scroller.stop();
        self.scroller.menu=None;
        self.cancel_motion(w,cx);
        self.pan=(0.,0.);
        self.scroll=0.;
        self.facing.menu=None;
        self.facing.deferred=None;
        self.index_pairs();
        self.page=self.first_of(self.page);
        self.follow_tray();
        if self.session.reflowable() && (next!=self.layout || toggle.is_some()) {
            self.layout=next;
            self.restore_fraction=Some(fraction);
            self.generation+=1;
            self.anchor=self.anchor.or_else(||self.loc(self.page));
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
            self.page_input.update(cx,|el,cx|el.set(&(self.page+1).to_string(),w,cx));
            self.save();
        }
        cx.notify();
    }

    pub(super) fn load_visible(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.count()==0 || self.reflowing || self.fatal {return;}
        self.tick+=1;
        let mut wanted=vec![];
        let mut add=|key:Key|{if !wanted.contains(&key){wanted.push(key);}};
        if let Some((target,_))=self.facing.deferred {add(self.thumbnail(target));}
        for p in self.places(self.page) {add(p.key);}
        if let Some(a)=&self.animation {
            for p in self.places(a.target) {add(p.key);}
        }
        let visible=wanted.len();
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
        if !self.session.reflowable() {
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
            let tasks=wanted.iter().copied().enumerate().filter(|(_,key)|!self.cache.contains_key(key) && !self.invalid.contains(key))
                .map(|(i,key)|(key,if i<visible {Priority::Visible}else if key.small {Priority::Thumbnail}else{Priority::Preview})).collect();
            self.desired=wanted;
            let _=self.sender.send(Task::Pages(tasks));
        }
        let mut bytes=self.cache.keys().map(|k|k.w as u64*k.h as u64*4).sum::<u64>();
        let capacity=if self.session.kind=="comic" {24}else{52};
        while self.cache.len()>capacity || bytes>64*1024*1024 {
            let Some((&key,_))=self.cache.iter().filter(|(k,_)|!self.desired.contains(k)).min_by_key(|(_,v)|v.used)
                else {break;};
            if let Some(tile)=self.cache.remove(&key) {
                if let Some(bg)=tile.ambient {cx.drop_image(bg,Some(w));}
                cx.drop_image(tile.image,Some(w));
                bytes-=key.w as u64*key.h as u64*4;
            }
        }
    }

    pub(super) fn ready(&self,i:usize)->bool {
        !self.reflowing && self.count()>i && self.places(i).iter().all(|p|self.cache.contains_key(&p.key)
            || (self.session.kind == "comic" && self.invalid.contains(&p.key)))
    }

    pub(super) fn text_at(&self,i:usize)->Option<Arc<Text>> {
        self.cache.iter().find(|(k,_)|k.index==i && !k.small && k.generation==self.generation).map(|(_,t)|t.text.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(p.paper_size(window,true,true).w,1600.);
        p.fit=Fit::Full;
        assert_eq!(p.paper_size(window,true,true).w,900.);
        for zoom in [10,25,100,350,500] {
            p.zoom=zoom;
            let l=p.layout(window,true,true);
            assert!((80.0..=8192.).contains(&l.width) && (100.0..=8192.).contains(&l.height));
        }
    }
}
