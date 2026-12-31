use super::*;

impl Reader {
    pub(super) fn voice_range(&self, range: Range, cx: &Context<Self>) -> Div {
        let c = chrome();
        let (name, min, max) = range.spec();
        let ticks = match self.drag {
            Some(Drag::SpeechStyle(active, _, value)) if active == range => value,
            _ => range.read(&self.voice),
        };
        let ratio = (ticks - min) as f32 / (max - min) as f32;
        let id = range.id();
        let track = div().relative().w_full().h(px(18.)).flex_none().child(gpui::canvas(
            |_, _, _| (), move |rect, _, w, _| {
                let center = rect.left() + px(7.) + (rect.size.width - px(14.)) * ratio;
                let y = rect.center().y;
                let line = Bounds::new(point(rect.left(), y - px(2.)), size(rect.size.width, px(4.)));
                w.paint_quad(gpui::fill(line, rgb(c.line)));
                let amount = Bounds::new(line.origin, size(rect.size.width * ratio, px(4.)));
                w.paint_quad(gpui::fill(amount, rgb(c.accent)));
                let knob = Bounds::new(point(center - px(7.), y - px(7.)), size(px(14.), px(14.)));
                w.paint_drop_shadows(knob, px(7.).into(), &shadow(0x08132222, 1., 1.5));
                w.paint_quad(gpui::fill(knob, rgb(c.accent)).corner_radii(px(7.)));
                w.paint_quad(gpui::fill(knob.inset(px(2.)), rgb(c.card)).corner_radii(px(5.)));
            },
        ).absolute().inset_0());
        let track = Controls::bordered_target(track, ("role-range", id), 5., cx)
            .when(!crate::keyboard::is_passive(), |n| n.cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &gpui::MouseDownEvent, w, cx| {
                    if let Some(rect) = s.controls.indexed_bounds("role-range", id) {
                        s.controls.focus_index("role-range", id, w, cx);
                        s.voice.dropdown = None;
                        s.drag = Some(Drag::SpeechStyle(range, rect, range.at(e.position.x.into(), rect)));
                        cx.notify();
                    }
                    cx.stop_propagation();
                })));
        col().w_full().min_w_0().gap(px(5.)).flex_none().child(row().w_full().h(px(if range == Range::Steps { 21. } else { 20. })).flex_none()
            .child(label(name, if range == Range::Steps { 14. } else { 12. }, if range == Range::Steps { 850. } else { 600. }, c.ink)).child(grow())
            .child(center().h(px(20.)).px(px(6.)).rounded(px(5.)).bg(rgb(c.tint))
                .child(label(range.display(ticks), 12., 650., c.accent)))
            .when(!crate::keyboard::is_passive(), |n| n.on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                s.voice.dropdown = None;
                s.controls.focus_index("role-range", id, w, cx);
                cx.stop_propagation();
                cx.notify();
            })))).child(track)
    }

    pub(super) fn role_select(&self, id: usize, enabled: bool, cx: &Context<Self>) -> Div {
        let c = chrome();
        let preset = id.is_multiple_of(2);
        let current = self.voice.style_index(id);
        let title = self.voice.style_label(id, current);
        let compact = self.viewport.w <= 1050.;
        let key = Button::Panel("role-field", id);
        let ink = if enabled { c.ink } else { c.disabled };
        let border = if enabled { mix(c.line, c.edge, key.amount(self)) } else { c.line };
        let field = row().h(px(34.)).w_full().pl(px(if compact { 7. } else { 9. }))
            .pr(px(if compact { 5. } else { 8. })).gap(px(3.)).bg(rgb(if enabled { c.card } else { c.soft })).border_1()
            .border_color(rgb(border)).rounded(px(8.))
            .child(line(title.clone(), 12., 400., ink).min_w_0().flex_1())
            .child(icon("ChevronDown", 13., c.muted));
        let field = Controls::spaced_target(field, ("role-field", id), 8., true, cx)
            .when(!crate::keyboard::is_passive(), |n| n.cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    w.prevent_default();
                    s.voice_cmd(Cmd::StyleMenu(id), w, cx);
                    cx.stop_propagation();
                }))
                .on_click(cx.listener(move |s, e, w, cx| {
                    cx.stop_propagation();
                    if !matches!(e, gpui::ClickEvent::Keyboard(_)) { return; }
                    let cmd = match s.voice.active_style() {
                        Some((field, i)) if field == id => Cmd::PickStyle(id, i),
                        _ => Cmd::StyleMenu(id),
                    };
                    s.voice_cmd(cmd, w, cx);
                })));
        col().flex_1().flex_grow(if preset { 1.1 } else { 1. }).min_w_0().gap(px(5.))
            .child(label(if preset { "낭독 스타일" } else { "음성" }, 12., 600., ink).line_height(px(18.))
                .id(("role-field-label", id))
                .when(!crate::keyboard::is_passive(), |n| n.on_click(cx.listener(move |s, _, w, cx| {
                    s.voice_cmd(Cmd::StyleMenu(id), w, cx);
                    cx.stop_propagation();
                }))))
            .child(title_hint(key.watch(field, cx), title, c))
    }

    pub(in crate::reader::view) fn style_popup(&mut self, controls: &Controls, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let field = self.voice.dropdown.as_ref()?.field;
        let selected = self.voice.style_index(field);
        let popup = self.voice.dropdown.as_mut()?;
        let anchor = popup.anchor;
        if self.panel != Panel::Speech || self.voice.sheet != Sheet::Style
            || !popup.anchored(controls.indexed_bounds("role-field", field), w)
            || !popup.motion.closing && (controls.current(w).map(|(name, _)| name) != Some("role-field")
                || controls.index(w) != Some(field)) {
            self.voice.dropdown = None;
            return None;
        }
        let Some(list) = popup.view(selected, chrome(), w, cx, move |s, i, w, cx| {
            s.voice_cmd(Cmd::PickStyle(field, i), w, cx);
        }) else {
            self.voice.dropdown = None;
            return None;
        };
        let closing = popup.motion.closing;
        let scroll = popup.scroll.clone();
        let before = (scroll.bounds().size, scroll.max_offset(), scroll.offset());
        let entity = cx.entity_id();
        let list = list.child(self.list_scrollbar(&scroll, None, cx))
            .on_children_prepainted(move |_, w, _| {
                if before != (scroll.bounds().size, scroll.max_offset(), scroll.offset()) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            });
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) { s.close_style_menu(cx); }
        })))
    }
}
