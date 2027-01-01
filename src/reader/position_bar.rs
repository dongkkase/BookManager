//! Changing a draft must not turn a page, change the reading record or
//! schedule intermediate renders. Only Enter or a pointer release commits.
use super::*;
use gpui::Focusable;

pub(super) const KNOB_RADIUS: f32 = 7.5;

// The range input inherits 12 px of horizontal padding and a 1 px border.
// Leave a usable travel distance even when the track is at its 36 px minimum.
pub(super) const RANGE_INSET: f32 = 12. + 1. + KNOB_RADIUS;

fn knob_inset(width: f32) -> f32 {
    RANGE_INSET.min(width * 0.25)
}

pub(super) struct Bar {
    pub field: f32,
    pub total: f32,
    pub gap: f32,
    pub start: f32,
    pub width: f32,
}

impl Bar {
    // The label, thumb and pointer share the same coordinates, including the
    // centered 930 px track on wide windows and the narrower mobile spacing.
    fn measure(viewport: f32, inset: (f32, f32), count: usize, font: f32) -> Self {
        let (leading, trailing, gap) = if viewport <= 720. { (10., 60., 6.) } else { (64., 64., 10.) };
        let ch = font * (7. / 12.);
        let field = ch * 7.;
        let total = ch * (2. + count.max(1).ilog10() as f32) + gap * 2. + 10.;
        let percent = ch * 5. + gap + 10.;
        let available = viewport - inset.0 - inset.1 - leading - trailing - field - total - percent;
        let width = available.clamp(36., 930.);
        let start = inset.0 + leading + (available - width).max(0.) / 2. + field + total;
        Self { field, total, gap, start, width }
    }
}

fn fraction(page:usize,count:usize)->f32 {
    page as f32/count.saturating_sub(1).max(1) as f32
}

fn position(page:usize,count:usize,width:f32,rtl:bool)->f32 {
    let inset = knob_inset(width);
    let x = inset + (width - 2. * inset) * fraction(page, count);
    if rtl {width-x}else{x}
}

fn target(x:f32,count:usize,width:f32,rtl:bool)->usize {
    let from_origin=if rtl {width-x}else{x};
    let inset = knob_inset(width);
    let ratio = ((from_origin - inset) / (width - 2. * inset).max(1.)).clamp(0., 1.);
    (count.saturating_sub(1) as f32*ratio).round() as usize
}

fn digits(input:&str,count:usize)->String {
    let limit=count.max(1).ilog10() as usize+1;
    input.chars().filter(char::is_ascii_digit).take(limit).collect()
}

impl Reader {
    pub(super) fn attach_position_bar(input:&Entity<TextInput>,w:&mut Window,cx:&mut Context<Self>) {
        let focus=input.focus_handle(cx);
        cx.on_focus(&focus,w,|s,w,cx|s.sync_position_bar(w,cx)).detach();
        cx.on_blur(&focus,w,|s,w,cx|s.sync_position_bar(w,cx)).detach();
        cx.observe_in(input,w,|s,field,w,cx|{
            let entry=field.read(cx);
            if !field.focus_handle(cx).is_focused(w) || entry.marked_range.is_some() {return;}
            let clean=digits(&entry.content,s.count());
            if clean!=entry.content.as_ref() {
                field.update(cx,|f,cx|f.set(&clean,w,cx));
            }
            cx.notify();
        }).detach();
    }

    // A background window may change its focus path without receiving an
    // activation event. Reconcile once per transition, also before drawing.
    pub(super) fn sync_position_bar(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let focused=self.page_input.focus_handle(cx).is_focused(w);
        // Selecting the page number replaces the visible browser range.
        // Keep its text available to the open selection toolbar.
        if self.selection.is_none() || matches!(self.drag, Some(Drag::Select { .. })) {
            self.lookup.range_replaced = false;
        } else if focused {
            self.lookup.range_replaced = true;
        }
        if focused==self.position_focused {return;}
        self.position_focused=focused;
        if focused {
            let value=(self.selected_page()+1).to_string();
            self.page_input.update(cx,|f,cx|f.replace_selection(&value,w,cx));
        } else {
            self.reset_position_bar(w,cx);
        }
    }

    pub(super) fn reset_position_bar(&self,w:&mut Window,cx:&mut Context<Self>) {
        let value=(self.selected_page()+1).to_string();
        if self.page_input.read(cx).content.as_ref()!=value {
            self.page_input.update(cx,|f,cx|f.set(&value,w,cx));
        }
        cx.notify();
    }

    pub(super) fn can_seek(&self)->bool {
        self.count()>0 && !self.scrolling() && !self.reflowing && !self.fatal
    }

    // Keep the selected page for the position bar and mode changes.
    // Rendering, thumbnails and reading history still start at the first leaf.
    pub(super) fn select_page(&mut self, index: usize) {
        let index = index.min(self.count().saturating_sub(1));
        self.page = self.first_of(index);
        self.selected_leaf = (self.page != index).then_some(index);
    }

    pub(super) fn selected_page(&self) -> usize {
        self.selected_leaf.unwrap_or(self.page)
    }

    pub(super) fn typed_page(&self,cx:&App)->Option<usize> {
        let value=self.page_input.read(cx).content.parse::<usize>().ok()?;
        value.min(self.count()).checked_sub(1)
    }

    pub(super) fn indicated_page(&self,cx:&App)->usize {
        if let Some(Drag::Slider(page, _))=self.drag {return page;}
        let page = self.selected_page();
        if self.position_focused { self.typed_page(cx).unwrap_or(page) } else { page }
    }

    pub(super) fn tray_rtl(&self)->bool {self.session.kind=="comic" && self.prefs.rtl}

    pub(super) fn position_bar(&self) -> Bar {
        Bar::measure(self.viewport.w, self.inset(), self.count(), 12.)
    }

    pub(super) fn slider_bounds(&self) -> (f32, f32) {
        let bar = self.position_bar();
        (bar.start, bar.width)
    }

    pub(super) fn progress_x(&self,page:usize)->f32 {
        position(page,self.count(),self.slider_bounds().1,self.tray_rtl())
    }

    fn target_at(&self,x:f32)->usize {
        let (start,width)=self.slider_bounds();
        target(x-start,self.count(),width,self.tray_rtl())
    }

    pub(super) fn start_seek(&mut self,x:f32,w:&mut Window,cx:&mut Context<Self>) {
        if !self.can_seek() || self.count()<2 {return;}
        self.cancel_motion(w,cx);
        w.focus(&self.focus,cx);
        let page = self.selected_page();
        let center = self.slider_bounds().0 + self.progress_x(page);
        if (x - center).abs() <= KNOB_RADIUS {
            self.drag = Some(Drag::Slider(page, Some(x)));
            cx.notify();
        } else {
            self.preview_seek(x, cx);
        }
    }

    pub(super) fn preview_seek(&mut self,x:f32,cx:&mut Context<Self>) {
        self.drag=Some(Drag::Slider(self.target_at(x), None));
        cx.notify();
    }

    pub(super) fn finish_seek(&mut self,x:f32,w:&mut Window,cx:&mut Context<Self>) {
        self.drag=None;
        if self.can_seek() {
            let page=self.target_at(x);
            if page != self.selected_page() { self.jump(page, w, cx); }
        }
        w.focus(&self.focus,cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_bar_matches_the_viewer_with_and_without_side_panels() {
        // Chromium's fractional text metrics vary by less than a pixel between
        // font weights. Compare its measured input bounds, then check centering
        // independently of those metrics.
        for (viewport, inset, x, length) in [
            (1280., (0., 0.), 193.42, 930.),
            (1280., (0., 340.), 156.22, 664.41),
            (1280., (340., 0.), 496.22, 664.41),
            (960., (0., 0.), 156.91, 683.72),
            (1750., (0., 0.), 428.77, 930.),
            (820., (0., 0.), 156.91, 543.72),
        ] {
            let bar = Bar::measure(viewport, inset, 7, 12.);
            assert!((bar.start - x).abs() < 1. && (bar.width - length).abs() < 1.);
            let left = bar.start - bar.field - bar.total - inset.0;
            let right = viewport - inset.1 - bar.start - bar.width - 55.;
            assert_eq!(left, right);
        }
        let compact = Bar::measure(640., (0., 0.), 7, 12.);
        assert_eq!((compact.start, compact.width), (95., 434.));
        let big = Bar::measure(960., (0., 0.), 12000, 12.);
        assert_eq!(big.start, 185.);
        assert_eq!(big.width, 656.);
    }

    #[test]
    fn range_padding_applies_to_both_the_thumb_and_pointer() {
        for (page, x) in [(0, 20.5), (3, 465.), (6, 909.5)] {
            assert_eq!(position(page, 7, 930., false), x);
            assert_eq!(position(6 - page, 7, 930., true), x);
        }
        for width in [36., 434., 930.] {
            for rtl in [false, true] {
                for page in 0..99 {
                    let x = position(page, 99, width, rtl);
                    assert_eq!(target(x, 99, width, rtl), page);
                }
            }
        }
        assert_eq!(target(14., 100, 930., false), 0);
        assert_eq!(target(916., 100, 930., false), 99);
    }

    #[test]
    fn knob_preview_matches_every_page_and_clamps_outside_in_both_directions() {
        for count in [1,2,3,121,65_536,200_000] {
            for rtl in [false,true] {
                for i in 0..count {
                    let x=position(i,count,714.,rtl);
                    assert_eq!(target(x,count,714.,rtl),i);
                }
                assert_eq!(target(-12.,count,714.,rtl),if rtl {count-1}else{0});
                assert_eq!(target(800.,count,714.,rtl),if rtl {0}else{count-1});
            }
        }
        assert_eq!(digits(" a0５386",127),"038");
        assert_eq!(digits("23",7),"2");
    }
}
