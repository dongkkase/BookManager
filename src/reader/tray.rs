//! A bounded strip of visible thumbnails. The first visible group and its
//! clipped pixels are independent of the page that is actually being read.
use super::*;

#[derive(Default)]
pub(super) struct Strip {
    pub first:usize,
    pub offset:f32,
    pub width:f32,
    aligned:Option<(usize, bool, bool, usize, f32)>,
    pub requested:Vec<usize>,
    pub captions:HashMap<usize,String>,
}

pub(super) fn excerpt(body:&str)->String {
    // Avoid traversing a full chapter for a tiny preview, including for books
    // with long unbroken strings or only whitespace on the page.
    let sample:String=body.chars().take(320).collect();
    sample.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect()
}

impl Reader {
    pub(super) fn tray_width(&self)->f32 {
        let (left,right)=self.tray_inset();
        // Each edge has a pair of buttons (82), a gap (4) and a 24 px fade.
        (self.viewport.w-left-right-220.).max(1.)
    }

    pub(super) fn tray_inset(&self) -> (f32, f32) {
        let (left, right) = if self.toolbar && !self.scrolling() { self.inset() } else { (0., 0.) };
        let padding = ((self.viewport.w - left - right - 1380.) / 2.).max(12.);
        (left + padding, right + padding)
    }

    pub(super) fn tray_step(&self,i:usize)->f32 {
        if self.end_of(i)==i {78.}else{120.}
    }

    pub(super) fn tray_pages(&self)->Vec<usize> {
        if !self.prefs.tray { return vec![]; }
        self.strip_cells()
    }

    pub(super) fn strip_start(&self) -> (usize, f32) {
        let first = self.first_of(self.strip.first);
        // Account for the 24px fades independently of the scroll anchor and the 10px gap.
        if self.strip.offset < 14. && let Some(prev) = self.neighbor(first, -1) {
            (prev, -self.strip.offset - self.tray_step(prev))
        } else {
            (first, -self.strip.offset)
        }
    }

    pub(super) fn strip_cells(&self) -> Vec<usize> {
        if self.count()==0 {return vec![];}
        let (mut i, mut x) = self.strip_start();
        let mut pages=vec![];
        while x < self.tray_width() + 24. {
            pages.push(i);
            x+=self.tray_step(i);
            let Some(next)=self.neighbor(i,1) else {break;};
            i=next;
        }
        pages
    }

    fn clamp_strip(&mut self) {
        let mut last=self.first_of(self.count().saturating_sub(1));
        let width=self.tray_width();
        let mut used=self.tray_step(last)-10.;
        while used<width && let Some(prev)=self.neighbor(last,-1) {
            used+=self.tray_step(prev);
            last=prev;
        }
        let limit=(used-width).max(0.);
        self.strip.first=self.first_of(self.strip.first);
        if self.strip.first>last || self.strip.first==last && self.strip.offset>limit {
            self.strip.first=last;
            self.strip.offset=limit;
        }
    }

    pub(super) fn move_strip(&mut self,dx:f32,dy:f32) {
        if !self.prefs.tray || self.count()==0 || !dx.is_finite() || !dy.is_finite() {return;}
        let horizontal=if self.tray_rtl() {-dx}else{dx};
        let delta=if dy != 0. {dy}else{horizontal};
        self.strip.offset-=delta.clamp(-self.tray_width()*3.,self.tray_width()*3.);
        while self.strip.offset<0. {
            let Some(prev)=self.neighbor(self.strip.first,-1) else {self.strip.offset=0.;break;};
            self.strip.first=prev;
            self.strip.offset+=self.tray_step(prev);
        }
        while self.strip.offset>=self.tray_step(self.strip.first) {
            let Some(next)=self.neighbor(self.strip.first,1) else {break;};
            self.strip.offset-=self.tray_step(self.strip.first);
            self.strip.first=next;
        }
        self.clamp_strip();
    }

    pub(super) fn thumbnail_key(&mut self, key: &str, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.prefs.tray || self.count() == 0 { return false; }
        let Some(page) = self.controls.index(w) else { return false; };
        let next = match key {
            "home" => Some(0),
            "end" => Some(self.first_of(self.count() - 1)),
            "left" | "right" => self.neighbor(page, if (key == "right") != self.tray_rtl() { 1 } else { -1 }),
            "tab" => self.neighbor(page, if reverse { -1 } else { 1 }),
            _ => return false,
        };
        let Some(next) = next else { return key != "tab"; };
        let width = self.tray_width();
        let step = self.tray_step(next) - 10.;
        if let Some(bounds) = self.controls.indexed_bounds("tray", next) {
            let (left, right) = self.tray_inset();
            let start = left + 110.;
            let end = self.viewport.w - right - 110.;
            let delta = (start - f32::from(bounds.left())).max(0.) + (end - f32::from(bounds.right())).min(0.);
            self.move_strip(if self.tray_rtl() { -delta } else { delta }, 0.);
            self.controls.focus_index("tray", next, w, cx);
        } else {
            self.strip.first = next;
            self.strip.offset = 0.;
            if next > page { self.move_strip(0., (width - step).max(0.)); }
            else { self.clamp_strip(); }
            cx.on_next_frame(w, move |s, w, cx| {
                if s.prefs.tray && s.panel == Panel::None { s.controls.focus_index("tray", next, w, cx); }
            });
        }
        cx.notify();
        true
    }

    pub(super) fn follow_tray(&mut self) {
        self.strip.width = self.tray_width();
        if !self.prefs.tray || self.count() == 0 {
            self.strip.aligned = None;
            return;
        }
        let current = self.first_of(self.page);
        let rtl = self.tray_rtl();
        let spread = self.spread();
        // Recenter on navigation. A resize or late image measurement must not undo manual scrolling.
        let manual = self.strip.aligned.is_some_and(|(page, reverse, paired, first, offset)| {
            (page, reverse, paired) == (current, rtl, spread)
                && (first != self.strip.first || (offset - self.strip.offset).abs() >= 1.)
        });
        if manual {
            self.clamp_strip();
            return;
        }
        self.strip.first = current;
        self.strip.offset = 0.;
        let center = (self.tray_width() - self.tray_step(current) + 10.) * 0.5;
        self.move_strip(0., center.max(0.));
        self.strip.aligned = Some((current, rtl, spread, self.strip.first, self.strip.offset));
    }

    pub(super) fn request_captions(&mut self) {
        let pages:Vec<_>=self.tray_pages().into_iter().flat_map(|i|i..=self.end_of(i)).collect();
        if self.strip.requested==pages {return;}
        self.strip.captions.retain(|p,_|pages.contains(p));
        let missing=pages.iter().copied().filter(|p|!self.strip.captions.contains_key(p)).collect();
        self.strip.requested=pages;
        let _=self.sender.send(Task::Captions(missing));
    }

    pub(super) fn tray_caption(&self,page:usize)->String {
        if self.session.kind == "epub"
            && let Some(title) = self.meta.toc.iter().find(|c| c.page == page && !c.title.trim().is_empty()) {
            return excerpt(&title.title);
        }
        match self.strip.captions.get(&page) {
            None=>String::new(),
            Some(text) if text.is_empty()=>crate::interface::tr("내용 없음").to_owned(),
            Some(text)=>text.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_previews_keep_unicode_and_condense_paragraphs() {
        assert_eq!(excerpt("  \n 가\t 나\u{a0}다\n\n라  "), "가 나 다 라");
        assert_eq!(excerpt(&"漢글".repeat(5_000)), "漢글".repeat(30));
        assert!(excerpt(&"\n".repeat(1_000)).is_empty());
    }
}
