//! Changing a draft must not turn a page, change the reading record or
//! schedule intermediate renders. Only Enter or a pointer release commits.
use super::*;
use gpui::Focusable;

const KNOB_RADIUS:f32=7.;

fn fraction(page:usize,count:usize)->f32 {
    page as f32/count.saturating_sub(1).max(1) as f32
}

fn position(page:usize,count:usize,width:f32,rtl:bool)->f32 {
    let x=KNOB_RADIUS+(width-2.*KNOB_RADIUS).max(0.)*fraction(page,count);
    if rtl {width-x}else{x}
}

fn target(x:f32,count:usize,width:f32,rtl:bool)->usize {
    let from_origin=if rtl {width-x}else{x};
    let ratio=((from_origin-KNOB_RADIUS)/(width-2.*KNOB_RADIUS).max(1.)).clamp(0.,1.);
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
        if focused==self.position_focused {return;}
        self.position_focused=focused;
        if focused {
            let value=(self.page+1).to_string();
            self.page_input.update(cx,|f,cx|f.replace_selection(&value,w,cx));
        } else {
            self.reset_position_bar(w,cx);
        }
    }

    pub(super) fn reset_position_bar(&self,w:&mut Window,cx:&mut Context<Self>) {
        let value=(self.page+1).to_string();
        if self.page_input.read(cx).content.as_ref()!=value {
            self.page_input.update(cx,|f,cx|f.set(&value,w,cx));
        }
        cx.notify();
    }

    pub(super) fn can_seek(&self)->bool {
        self.count()>0 && !self.scrolling() && !self.reflowing && !self.fatal
    }

    pub(super) fn typed_page(&self,cx:&App)->Option<usize> {
        let value=self.page_input.read(cx).content.parse::<usize>().ok()?;
        value.min(self.count()).checked_sub(1)
    }

    pub(super) fn indicated_page(&self,cx:&App)->usize {
        if let Some(Drag::Slider(page))=self.drag {return page;}
        if self.position_focused {self.typed_page(cx).unwrap_or(self.page)}else{self.page}
    }

    pub(super) fn tray_rtl(&self)->bool {self.session.kind=="comic" && self.prefs.rtl}

    pub(super) fn position_widths(&self)->(f32,f32) {
        let extra=self.count().max(1).ilog10().saturating_sub(3) as f32*8.;
        (49.+extra,44.+extra)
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
        self.preview_seek(x,cx);
    }

    pub(super) fn preview_seek(&mut self,x:f32,cx:&mut Context<Self>) {
        self.drag=Some(Drag::Slider(self.target_at(x)));
        cx.notify();
    }

    pub(super) fn finish_seek(&mut self,x:f32,w:&mut Window,cx:&mut Context<Self>) {
        self.drag=None;
        if self.can_seek() {
            let page=self.target_at(x);
            if self.first_of(page)!=self.page {self.jump(page,w,cx);}
        }
        w.focus(&self.focus,cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
