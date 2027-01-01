use super::*;

pub(in crate::work::tools) fn levels(current: u16) -> Vec<u16> {
    let mut options = vec![50, 75, 90, 100, 110, 125, 150, 175, 200];
    if let Err(i) = options.binary_search(&current) { options.insert(i, current); }
    options
}

impl Desk {
    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools) fn writer_zoom(&mut self,value:f32,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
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

    pub(super) fn writer_turn(&mut self,forward:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio();
        let Some(s)=&t.session else {return;};
        if self.menu!=Menu::None || t.leaving || s.composing || t.device.open || t.press.source.is_some() {return;}
        let Some(i)=s.i.checked_add_signed(if forward {1} else {-1}).filter(|&i|i<s.project().chapters.len()) else {return;};
        self.writer_choose(i,w,cx);
        self.studio().body.update(cx,|m,cx|m.enter_chapter(forward,w,cx));
    }

    pub(super) fn chapter_zoom_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let z = self.studio().body.read(cx).chapter_zoom().round() as u16;
        let c = self.c;
        let menu = Menu::ToolChoice(ToolChoice::Writer(Choice::Zoom(z)));
        let item = row().w(px(78.)).pl(px(9.)).pr(px(4.)).h(px(interface::size(28.).max(28.))).rounded(px(6.))
            .when(self.menu == menu && w.last_input_was_keyboard(), |n| n
                .shadow(style::choice_ring(c, false, true)).bg(rgb(c.card)))
            .child(label(format!("{z}%"), 10., 400., c.ink)).child(grow()).child(icon("ToolAngleDown", 12., c.ink));
        let b = button(item, "write-zoom", c, cx, move |s, w, cx| s.pop(menu, w, cx));
        let b = self.tool_select_input(b, menu, cx);
        div().flex_none().child(style::title_hint(b, "⌘(Mac) 또는 Ctrl 키를 누르고 위로 스크롤하면 확대, 아래로 스크롤하면 축소합니다. 편집: 50~200%, 미리보기: 5~200% 및 창에 맞춤.", c))
    }
}
