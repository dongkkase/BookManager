use super::*;
use std::{cell::Cell, rc::Rc};

fn swatch_ink(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let [r, g, b] = [r, g, b].map(|v| {
        let channel = f32::from(v) / 255.;
        if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
    });
    if r * 0.2126 + g * 0.7152 + b * 0.0722 > 0.179 { 0 } else { 0xffffff }
}

impl State {
    fn preview_label(&self, control: Control) -> &'static str {
        let hover = self.hover.filter(|(group, _)| *group == control).map(|(_, i)| i);
        match control {
            Control::Accent => TONES[hover.map(|i| PICKS[i]).unwrap_or(self.current.accent)].label,
            Control::Background => {
                let at = hover.map(|i| i + if self.world { WORLD } else { 0 }).unwrap_or(self.current.background);
                BACKGROUNDS[at].label
            }
            Control::Radius => RADII[hover.unwrap_or(self.current.radius)].1,
            _ => "",
        }
    }
}

impl Desk {
    fn appearance_choice(&self, node: Div, id: &'static str, control: Control, index: usize,
        cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        click(node, (id, index), cx, move |s, w, cx| s.choose_appearance(control, index, w, cx))
            .hover(move |n| n.border_color(rgb(c.muted)))
            .on_hover(cx.listener(move |s, inside: &bool, _, cx| {
                if s.menu != Menu::Palette { return; }
                let item = Some((control, index));
                if *inside { s.appearance.hover = item; }
                else if s.appearance.hover == item { s.appearance.hover = None; }
                cx.notify();
            }))
    }

    fn appearance_caption(&self, control: Control, title: &'static str) -> Div {
        let c = self.c;
        row().w_full().gap(px(9.)).child(label(title, 12., 650., c.muted)).child(grow())
            .child(line(self.appearance.preview_label(control), 12., 560., c.muted))
    }

    fn appearance_options(&self, control: Control, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let (id, caption, options): (_, _, &[_]) = match control {
            Control::Mode => ("mode", "테마", &MODES),
            Control::Style => ("style", "스타일", &STYLES),
            Control::Group => ("pattern-group", "", &[("basic", "기본 배경"), ("world", "세계 문양")]),
            Control::Radius => ("radius", "모서리", &RADII),
            _ => unreachable!(),
        };
        let mut buttons = row().flex_none().rounded(c.round(8.)).p(px(3.)).gap(px(3.)).bg(rgb(c.soft));
        let groups = control == Control::Group;
        if !groups { buttons = buttons.w_full(); }
        for (i, &(_, title)) in options.iter().enumerate() {
            let chosen = p.cursor(control).0 == i;
            let color = if chosen { c.accent } else { c.muted };
            let height = interface::row_height(if groups { 24. } else { 29. });
            let mut option = center().h(px(height)).gap(px(6.)).border_1().rounded(c.round(6.))
                .border_color(focus_color(c, chosen && p.focus == control))
                .when(chosen, |n| n.bg(rgb(c.card)).shadow(shadow(0x12233310, 1., 2.)));
            if groups { option = option.px(px(8.)); } else { option = option.flex_1(); }
            if control == Control::Mode {
                option = option.child(icon(["Sun", "Moon", "Monitor"][i], 15., color));
            }
            if control == Control::Radius {
                option = option.child(div().w(px(32.)).h(px(16.)).rounded(px([0., 3., 6., 12.][i]))
                    .border_1().border_color(rgb(color)));
            } else {
                option = option.child(line(title, if groups { 11. } else { 12. }, if chosen { 680. } else { 550. }, color));
            }
            buttons = buttons.child(self.appearance_choice(option, id, control, i, cx));
        }
        if groups {
            return row().flex_none().w_full().gap(px(7.)).child(buttons).child(grow())
                .child(line(p.preview_label(Control::Background), 11., 560., c.muted));
        }
        col().w_full().flex_none().gap(px(6.)).child(self.appearance_caption(control, caption)).child(buttons)
    }

    fn swatches(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let cell = width / 16.;
        let mut rows = col().w_full().flex_none().gap(px(2.))
            .child(self.appearance_caption(Control::Accent, "강조색").mb(px(4.)));
        for y in 0..4 {
            let mut strip = row().w_full().flex_none();
            for x in 0..16 {
                let index = 16 * y + x;
                let tone = &TONES[PICKS[index]];
                let chosen = p.current.accent == PICKS[index];
                let ring = if p.focus == Control::Accent { c.accent } else { c.muted };
                let swatch = center().size(px(cell)).border_1().rounded_full()
                    .border_color(if chosen { rgb(ring) } else { rgba(0) })
                    .child(center().size(px(cell - 4.)).rounded_full().bg(rgb(tone.swatch))
                        .border_1().border_color(rgba(0x17242c14))
                        .when(chosen, |circle| circle.child(icon("Check", 13., swatch_ink(tone.swatch)))));
                strip = strip.child(self.appearance_choice(swatch, "color", Control::Accent, index, cx));
            }
            rows = rows.child(strip);
        }
        rows
    }

    fn background_choices(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let (count, columns) = if p.world { (5, 3) } else { (4, 5) };
        let mut rows = col().w_full().flex_none().gap(px(6.));
        let height = if p.world { (self.height * 0.045).clamp(36., 54.) }
            else if self.height <= 800. { 28. } else { interface::row_height(32.) };
        for y in 0..count {
            let mut strip = row().w_full().h(px(height)).gap(px(if p.world { 8. } else { 6. }));
            if p.world {
                strip = strip.child(line(["한국", "미국", "일본", "중국", "프랑스"][y], 11., 560., c.muted)
                    .w(px(interface::size(50.))).flex_none());
            }
            for x in 0..columns {
                let index = y * columns + x;
                let at = index + if p.world { WORLD } else { 0 };
                let chosen = p.current.background == at;
                let selected = p.focus == Control::Background && p.cursor(Control::Background).0 == index;
                let sample = center().relative().flex_1().h_full().rounded(c.round(7.).min(px(9.)))
                    .overflow_hidden().border_color(rgb(if chosen || selected { c.accent } else { c.line }))
                    .border(px(if chosen { 2. } else { 1. })).bg(rgb(c.bg))
                    .when_some(p.previews.as_ref(), |node, (_, _, images)| node.child(
                        img(images[at].clone()).absolute().top_0().left_0().size_full()
                            .object_fit(if p.world { ObjectFit::Cover } else { ObjectFit::Fill })))
                    .when(chosen, |n| n.child(center().size(px(17.)).rounded_full().bg(rgb(c.ink))
                        .child(icon("Check", 13., c.card))));
                strip = strip.child(self.appearance_choice(sample, "background", Control::Background, index, cx));
            }
            rows = rows.child(strip);
        }
        rows
    }

    fn appearance_slider(&self, slider: Slider, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let value = slider.value(p.current, c.dark);
        let (min, max, _) = slider.range();
        let fraction = f32::from(value - min) / f32::from(max - min);
        let focused = p.focus == Control::Slide(slider);
        let cell = Rc::new(Cell::new(None));
        #[cfg(feature = "visual-checks")]
        let cell = if slider == Slider::Glow { p.glow_track.clone() } else { cell };
        let bounds = cell.clone();
        let range = center().relative().flex_1().h(px(24.)).rounded(px(5.)).border_1()
            .border_color(focus_color(c, focused)).px(px(8.))
            .child(canvas(move |area, _, _| cell.set(Some(area)), |_, _, _, _| {}).absolute().size_full())
            .child(row().relative().w_full().h(px(4.)).rounded_full().bg(rgb(c.edge))
                .child(div().h_full().w(relative(fraction)).rounded_full().bg(rgb(c.accent)))
                .child(div().absolute().left(relative(fraction)).ml(px(-7.)).size(px(14.)).rounded_full()
                    .bg(rgb(c.accent)).border_1().border_color(rgb(c.card)).shadow(shadow(0x11223324, 1., 3.))))
            .id(("appearance-slider", slider as usize)).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                if let Some(area) = bounds.get() {
                    let left = f32::from(area.origin.x) + 9.;
                    let width = (f32::from(area.size.width) - 18.).max(1.);
                    s.drag = Some(Drag::AppearanceSlider(slider, left, width));
                    s.appearance_slide(slider, f32::from(e.position.x), left, width, w, cx);
                }
                cx.stop_propagation();
            }));
        row().w_full().flex_none().h(px(interface::row_height(25.))).gap(px(8.))
            .child(line(slider.label(), 11., 560., c.muted).w(relative(0.34)).flex_none())
            .child(range)
            .child(label(format!("{value}%"), 11., 560., c.ink).text_right().w(px(interface::size(40.))).flex_none())
    }

    fn pattern_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        row().w_full().flex_none().gap(px(10.))
            .child(col().flex_1().gap(px(2.))
                .when(p.current.tiled(), |n| n.child(self.appearance_slider(Slider::Scale, cx)))
                .child(self.appearance_slider(Slider::Density, cx)))
            .child(explain(button(square("RotateCcw", c).border_1()
                .border_color(focus_color(c, p.focus == Control::ResetPattern)), "pattern-reset", c, cx,
                |s, w, cx| s.choose_appearance(Control::ResetPattern, 0, w, cx)), "배경 조절값 초기화", c))
    }

    pub(crate) fn appearance_menu(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let width = (interface::size(14.) * 27.).max(376.).min((self.width - 24.).max(300.));
        let top = 55.;
        let max_h = (self.height - top - 14.).max(100.);
        let header = interface::row_height(48.);
        let reset = row().gap(px(6.)).h(px(28.)).px(px(6.)).rounded(c.round(6.)).border_1()
            .border_color(focus_color(c, p.focus == Control::Reset))
            .child(icon("RotateCcw", 14., c.muted)).child(line("기본값 복원", 12., 600., c.muted));
        let header_bar = row().h(px(header)).flex_none().px(px(13.)).gap(px(6.))
            .child(c.heading("화면 꾸미기", 14., 710.).truncate()).child(grow())
            .child(explain(button(reset, "appearance-reset", c, cx, |s, w, cx| {
                s.choose_appearance(Control::Reset, 0, w, cx);
            }), "화면 꾸미기 설정을 기본값으로 되돌립니다.", c))
            .child(button(square("X", c).border_1().border_color(focus_color(c, p.focus == Control::Close)),
                "appearance-close", c, cx, Self::close_appearance));
        let compact = self.height <= 960.;
        let body_h = (max_h - header - 3. - if p.error { interface::row_height(30.) } else { 0. }).max(30.);
        let body = col().w_full().max_h(px(body_h)).px(px(17.)).py(px(if compact { 10. } else { 15. }))
            .gap(px(if compact { 9. } else { 15. })).id("appearance-scroll")
            .overflow_y_scroll().track_scroll(&p.scroll)
            .child(self.appearance_options(Control::Mode, cx))
            .child(self.swatches(width - 36., cx))
            .child(self.appearance_options(Control::Style, cx))
            .child(self.appearance_options(Control::Group, cx))
            .child(self.background_choices(cx))
            .when(p.pattern_controls(), |n| n.child(self.pattern_options(cx)))
            .child(self.appearance_options(Control::Radius, cx))
            .child(col().w_full().flex_none().gap(px(5.)).pt(px(6.)).border_t_1().border_color(rgb(c.line))
                .children([Slider::Glow, Slider::Opacity, Slider::Brightness].map(|v| self.appearance_slider(v, cx))));
        let pane = col().absolute().w(px(width)).top(px(top)).right(px((self.width - width - 12.).clamp(12., 171.)))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(c.card_radius())
            .shadow(shadow(if c.dark { 0x00000066 } else { 0x10223222 }, 14., 48.))
            .occlude().on_mouse_move(cx.listener(Self::drag_in_panel))
            .overflow_hidden().child(header_bar).child(hairline(c.line))
            .when(p.error, |n| n.child(line("화면 꾸미기를 저장하지 못했습니다. F5로 다시 확인하세요.", 11., 590., c.danger)
                .px(px(14.)).h(px(interface::row_height(30.)))))
            .child(col().relative().w_full().max_h(px(body_h)).child(body)
                .child(self.scroll_thumb(&p.scroll, body_h, 6, cx)));
        let outside = div().absolute().size_full().occlude()
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                s.close_appearance(w, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|s, _, w, cx| {
                s.close_appearance(w, cx);
                cx.stop_propagation();
            }));
        div().absolute().top_0().left_0().size_full().child(outside).child(pane)
    }
}
