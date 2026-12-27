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
                let amount = Bounds::new(line.origin, size(center - rect.left(), px(4.)));
                w.paint_quad(gpui::fill(amount, rgb(c.accent)));
                let knob = Bounds::new(point(center - px(7.), y - px(7.)), size(px(14.), px(14.)));
                w.paint_quad(gpui::fill(knob, rgb(c.accent)).corner_radii(px(7.)));
                w.paint_quad(gpui::fill(knob.inset(px(2.)), rgb(c.card)).corner_radii(px(5.)));
            },
        ).absolute().inset_0());
        let track = Controls::target(track, ("role-range", id), cx)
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
        col().w_full().min_w_0().gap(px(4.)).flex_none().child(row().w_full().h(px(20.)).flex_none()
            .child(label(name, if range == Range::Steps { 14. } else { 12. }, 600., c.ink)).child(grow())
            .child(center().h(px(20.)).px(px(6.)).rounded(px(5.)).bg(rgb(c.tint))
                .child(label(range.display(ticks), 12., 650., c.accent)))).child(track)
    }

    pub(super) fn role_select(&self, id: usize, cx: &Context<Self>) -> Div {
        let c = chrome();
        let preset = id.is_multiple_of(2);
        let current = self.voice.style_index(id);
        let field = row().h(px(34.)).w_full().px(px(9.)).gap(px(5.)).bg(rgb(c.card)).border_1()
            .border_color(rgb(c.line)).rounded(px(8.))
            .child(line(self.voice.style_label(id, current), 12., 400., c.ink).min_w_0().flex_1())
            .child(icon("ChevronDown", 13., c.muted));
        let mut host = col().relative().flex_1().min_w_0().gap(px(5.))
            .child(label(if preset { "낭독 스타일" } else { "음성" }, 12., 600., c.ink))
            .child(tap(cx, ("role-field", id), Voice(Cmd::StyleMenu(id)), field)
                .hover(move |n| n.border_color(rgb(c.edge))));
        if let Some((active, cursor)) = self.voice.dropdown && active == id && !crate::keyboard::is_passive() {
            let mut options = col().p(px(4.)).w(px(178.)).bg(rgb(c.card)).rounded(px(8.))
                .border_1().border_color(rgb(c.edge)).shadow(c.floating_shadow()).occlude()
                .on_mouse_down_out(cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                    if s.controls.indexed_bounds("role-field", id).is_some_and(|b| b.contains(&e.position)) { return; }
                    s.voice.dropdown = None;
                    cx.notify();
                }));
            for i in 0..=option_limit(id) {
                let option = row().w_full().h(px(26.)).flex_none().px(px(6.)).gap(px(6.)).rounded(px(5.))
                    .when(cursor == i, |n| n.bg(rgb(c.tint)))
                    .child(center().w(px(14.)).when(current == i, |n| n.child(icon("Check", 13., c.accent))))
                    .child(line(self.voice.style_label(id, i), 12., 500., c.ink));
                options = options.child(option.id(("role-choice", id * 32 + i)).cursor_pointer()
                    .hover(move |n| n.bg(rgb(c.hover)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.voice_cmd(Cmd::PickStyle(id, i), w, cx);
                        cx.stop_propagation();
                    })));
            }
            host = host.child(div().absolute().top(gpui::relative(1.)).left_0().child(gpui::deferred(
                gpui::anchored().snap_to_window_with_margin(px(6.)).child(options))));
        }
        host
    }
}
