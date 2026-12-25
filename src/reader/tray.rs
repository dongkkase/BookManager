//! A bounded strip of visible thumbnails. The first visible group and its
//! clipped pixels are independent of the page that is actually being read.
use super::*;

#[derive(Default)]
pub(super) struct Strip {
    pub first:usize,
    pub offset:f32,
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
        let (left,right)=self.inset();
        // Four navigation buttons, gaps, outer padding and 24px on each edge.
        (self.viewport.w-left-right-248.).max(1.)
    }

    pub(super) fn tray_step(&self,i:usize)->f32 {
        if self.end_of(i)==i {78.}else{120.}
    }

    pub(super) fn tray_pages(&self)->Vec<usize> {
        if !self.prefs.tray || self.count()==0 {return vec![];}
        let mut i=self.first_of(self.strip.first);
        let mut x= -self.strip.offset;
        let mut pages=vec![];
        while x<self.tray_width() {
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
        let delta=if dx.abs()>dy.abs() {horizontal}else{dy};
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

    pub(super) fn follow_tray(&mut self) {
        if !self.prefs.tray || self.count()==0 {return;}
        self.clamp_strip();
        let current=self.first_of(self.page);
        let mut x= -self.strip.offset;
        for i in self.tray_pages() {
            let next=x+self.tray_step(i);
            if current==i && x>=0. && next-10.<=self.tray_width() {return;}
            x=next;
        }
        self.strip.first=current;
        self.strip.offset=0.;
        let center=(self.tray_width()-self.tray_step(current)+10.)*0.5;
        self.move_strip(0.,center.max(0.));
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
        if let Some(title)=self.meta.toc.iter().find(|c|c.page==page && !c.title.trim().is_empty()) {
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
