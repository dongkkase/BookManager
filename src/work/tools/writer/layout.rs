use super::*;

fn rack_height(height:f32,search:bool)->f32 {
    height*if search {0.36} else if height<=790. {0.20} else {0.26}
}

impl Desk {
    fn writer_footer(&self, s: &Session, cx: &Context<Self>) -> Div {
        let i = s.i;
        let count = s.project().chapters.len();
        let t = self.studio();
        let c = self.c;
        let narrow = self.width < 1200. && !t.compact && t.left.is_some() && t.right.is_some()
            || self.width < interface::size(670.);
        let button_h = (interface::size(10.) * 1.5 + 12.).max(interface::size(24.));
        let arrow = |forward: bool| {
            let enabled = if forward { i + 1 < count } else { i > 0 };
            let title = if forward { "다음 장" } else { "이전 장" };
            let item = center().flex_none().rounded(px(7.)).gap(px(6.)).px(px(if narrow { 4. } else { 10. }))
                .h(px(button_h))
                .when(!forward, |n| n.child(icon("ToolChevronLeft", 11., c.muted)))
                .when(!narrow, |n| n.child(label(title, 10., 400., c.muted)))
                .when(forward, |n| n.child(icon("ToolChevronRight", 11., c.muted)));
            if !enabled { return item.opacity(0.38); }
            let b = button(item, ("write-next", usize::from(forward)), c, cx, move |s, w, cx| {
                if s.studio().device.open { s.device_move(forward, w, cx); }
                else { s.writer_choose(if forward { i + 1 } else { i.saturating_sub(1) }, w, cx); }
            });
            div().flex_none().child(explain(b, title, c))
        };
        let chars = t.panels.count(s.current());
        row().w_full().h(px(button_h + if self.height > 790. { 15. } else { 1. }))
            .border_t_1().border_color(rgb(c.line)).bg(rgb(c.card)).flex_none().px(px(15.)).gap(px(8.))
            .child(arrow(false)).child(grow())
            .child(line(format!("{} / {count} · {}", i + 1, s.current().name()), 10., 400., c.muted).min_w_0())
            .child(grow()).child(label(format!("{} {}", number(chars), interface::tr("자")), 10., 400., c.muted))
            .when(!narrow, |n| n.child(rule(c.line, 9.).mx(px(2.))).child(label("EPUB 3", 10., 400., c.muted)))
            .child(grow()).child(arrow(true))
    }

    fn writer_body(&self, w: &Window, cx: &Context<Self>) -> Div {
        let owner = cx.entity();
        let controls = canvas(move |bounds, w, cx| {
            // This overlay is laid out after the manuscript has measured the selection.
            // Its buttons must participate in keyboard dispatch even at prepaint time.
            let tools = owner.update(cx, |desk, cx| desk.controls(keyboard::Area::ChapterTools, |s| {
                let session = s.studio().session.as_ref()?;
                s.chapter_tools(session, w, cx)
            }))?;
            let mut layer = tools.into_any_element();
            layer.layout_as_root(bounds.size.map(gpui::AvailableSpace::Definite), w, cx);
            layer.prepaint_at(bounds.origin, w, cx);
            Some(layer)
        }, |_, mut layer, w, cx| {
            if let Some(node) = layer.as_mut() { node.paint(w, cx); }
        });
        col().relative().w_full().flex_1().min_h_0().overflow_hidden().bg(rgb(self.c.soft))
            .child(self.writer_drop(w, cx)).child(controls.absolute().size_full())
    }

    pub(crate) fn writer_toolbar_scroll(&self)->ScrollHandle {self.studio().toolbar.rack.clone()}

    fn writer_rack(&self,s:&Session,w:&Window,cx:&Context<Self>)->Div {
        let t=self.studio();
        let scroll=&t.toolbar.rack;
        let geometry=|s:&ScrollHandle|(s.bounds().size.height,s.max_offset().y,s.offset().y);
        let measured=geometry(scroll);
        let check=scroll.clone();
        let entity=cx.entity_id();
        let rack=col().w_full().max_h(px(rack_height(self.height,t.find.open)))
            .child(self.writer_tools(s, w, cx))
            .when(t.find.open,|r|r.child(self.writer_find_bar(w, cx)))
            .id("writer-tool-rack").smooth_scroll(scroll).overflow_y_scroll()
            .on_scroll(cx.listener(|_,_,_,cx|cx.notify()));
        col().w_full().relative().flex_none().bg(rgb(self.c.card))
            .on_children_prepainted(move|_,w,_|{
                if geometry(&check)!=measured{w.on_next_frame(move|_,cx|cx.notify(entity));}
            })
            .child(rack)
            .child(self.scroll_thumb(scroll,f32::from(measured.0),7,cx))
    }

    pub(in crate::work::tools) fn writer_workspace(&self,w:&Window,cx:&Context<Self>)->Div {
        let t=self.studio();
        let Some(s)=&t.session else {return self.writer_home(w, cx);};
        let c=self.c;
        let mode = t.mode();
        let hp = if t.compact { 8. } else if self.width <= 1190. { 9. } else { 16. };
        let vp = if t.compact { 8. } else if self.height <= 790. { 6. } else if self.width <= 1190. { 9. } else { 13. };
        let mut main = row().w_full().relative().flex_1().min_h_0().gap(px(12.)).px(px(hp)).py(px(vp)).overflow_hidden();
        if !t.compact { main = main.children(self.writer_side(s, false, w, cx)); }
        let content = match mode {
            header::View::Edit => self.writer_body(w, cx),
            header::View::Source => self.source_area(cx),
            header::View::Preview => self.device_area(s, w, cx),
        };
        let center = col().h_full().flex_1().min_h_0().min_w_0().rounded(px(11.)).overflow_hidden()
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).child(content).child(self.writer_footer(s, cx));
        main = main.child(center);
        if t.compact { main = main.children(self.writer_side(s, false, w, cx)); }
        main = main.children(self.writer_side(s, true, w, cx));
        let mut layout = col().size_full().relative().bg(rgb(c.panel))
            .child(div().absolute().size_0().track_focus(&t.project_origin))
            .child(self.writer_top(s, w, cx))
            .child(div().absolute().size_0().track_focus(&t.notice_origin))
            .children(self.writer_notice(cx))
            .children(self.asset_import_result(cx)).child(self.writer_modes(w, cx));
        if mode == header::View::Edit { layout = layout.child(self.writer_rack(s, w, cx)); }
        layout.child(main).child(self.writer_checks(s, w, cx))
            .child(div().absolute().size_0().track_focus(&t.press.export_origin))
            .children(self.export_result(s, w, cx))
    }

    pub(super) fn writer_notice(&self, cx: &Context<Self>) -> Option<Div> {
        let t = self.studio();
        let c = self.c;
        let error = !t.error.is_empty();
        let (text, ink): (&str, _) = if error {
            if t.error_hidden { return None; }
            (&t.error, c.danger)
        } else if t.press.blocked() {
            ("검사에 표시된 오류를 먼저 수정하세요.", c.danger)
        } else if !t.status.is_empty() {
            (&t.status, c.good)
        } else {
            return None;
        };
        let key = crate::shell::BarButton::ToolAction("writer-notice-close", 0);
        let background = mix(c.card, ink, 0.09);
        let close = center().w(px(29.)).h(px(editor_icon_height())).flex_none()
            .bg(rgb(mix(background, c.tint, self.bar_hover.amount(key))))
            .rounded(px(5.)).child(icon("ToolXmark", 14. * interface::scale(), ink));
        let close = click(close, "writer-notice-close", cx, move |s, w, cx| {
            let t = s.studio_mut();
            if error { t.error_hidden = true; }
            else if t.press.blocked() { t.press.dismiss_blocked(); }
            else { t.status.clear(); }
            if t.active() { t.notice_origin.focus(w, cx); }
            else { s.focus_writer_record(s.studio().active_record, w, cx); }
            cx.notify();
        });
        let close = self.bar_button(close, key, cx);
        Some(row().w_full().flex_none().px(px(16.)).py(px(5.)).gap(px(10.))
            .bg(rgb(background))
            .child(label(interface::tr(text).to_owned(), 12., 400., ink).flex_1().whitespace_normal())
            .child(style::title_hint(close, "닫기", c)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rack_reserves_space_for_the_manuscript_at_both_breakpoints() {
        for (height,normal,search) in [(600.,120.,216.),(790.,158.,284.4),(800.,208.,288.)] {
            assert!((super::rack_height(height,false)-normal).abs()<0.01);
            assert!((super::rack_height(height,true)-search).abs()<0.01);
        }
    }
}
