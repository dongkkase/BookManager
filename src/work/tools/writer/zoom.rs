use super::*;

impl Desk {
    pub(super) fn writer_zoom(&mut self,value:f32,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        t.zoom_menu=false;
        t.body.update(cx,|m,cx|m.set_zoom(value,None,cx));
        t.body.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn chapter_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(forward)=t.body.read(cx).chapter_turn() else {return;};
        t.body.update(cx,|m,_|m.end_turn());
        self.writer_turn(forward,w,cx);
    }

    fn writer_turn(&mut self,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if self.menu!=Menu::None || t.leaving || s.composing || t.device.open || t.press.source.is_some() {return;}
        let Some(i)=s.i.checked_add_signed(if forward {1} else {-1}).filter(|&i|i<s.project().chapters.len()) else {return;};
        self.writer_choose(i,w,cx);
        self.studio().body.update(cx,|m,cx|m.enter_chapter(forward,w,cx));
    }

    pub(super) fn chapter_zoom_bar(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let z=t.body.read(cx).chapter_zoom();
        let c=self.c;
        row().gap(px(2.)).flex_none()
            .child(button(toggle(false,"−",c),"write-reduce",c,cx,move|s,w,cx|s.writer_zoom(z-5.,w,cx)))
            .child(button(toggle(t.zoom_menu,format!("{z:.0}%"),c),"write-zoom",c,cx,|s,_,cx|{
                s.studio_mut().zoom_menu = !s.studio().zoom_menu;
                cx.notify();
            }))
            .child(button(toggle(false,"+",c),"write-expand",c,cx,move|s,w,cx|s.writer_zoom(z+5.,w,cx)))
    }

    pub(super) fn zoom_options(&self,cx:&Context<Self>)->Option<Div> {
        let t=self.studio();
        if !t.zoom_menu {return None;}
        let z=t.body.read(cx).chapter_zoom() as usize;
        let mut list=row().flex_wrap().gap(px(4.)).w_full().pb(px(6.)).justify_center();
        for step in [50,75,90,100,110,125,150,175,200] {
            list=list.child(button(toggle(z==step,format!("{step}%"),self.c),("editor-zoom",step),self.c,cx,move|s,w,cx|s.writer_zoom(step as f32,w,cx)));
        }
        Some(list)
    }

    pub(super) fn edge_buttons(&self,s:&Session,cx:&Context<Self>)->Option<Div> {
        let m=self.studio().body.read(cx);
        let c=self.c;
        let mut bar=row().w_full().flex_none().h(px(32.)).px(px(7.)).gap(px(7.));
        let i=s.i;
        let prev=i>0 && m.chapter_edge(false);
        let next=i+1<s.project().chapters.len() && m.chapter_edge(true);
        if s.project().chapters.len()==1 {return None;}
        if !prev && !next {return Some(bar.justify_center().child(muted(format!("{} / {}",i+1,s.project().chapters.len()),c)));}
        if prev {
            let item=line(format!("↑  {}",s.project().chapters[i-1].name()),12.,570.,c.muted);
            bar=bar.child(button(item.max_w(px(164.)),"wheel-prev-chapter",c,cx,|d,w,cx|d.writer_turn(false,w,cx)));
        }
        bar=bar.child(grow());
        if self.width>1090. {bar=bar.child(muted("다시 스크롤해 장 이동",c)).child(grow());}
        if next {
            let item=line(format!("{}  ↓",s.project().chapters[i+1].name()),12.,570.,c.muted);
            bar=bar.child(button(item.max_w(px(164.)),"wheel-next-chapter",c,cx,|d,w,cx|d.writer_turn(true,w,cx)));
        }
        Some(bar)
    }
}
