use super::*;
use crate::shell::BarButton;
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
        let hover = self.hover.filter(|(group, _)| *group == control).map(|(_, i)| i)
            .or_else(|| (self.keyboard && self.focus == control).then(|| self.cursor(control).0));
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
        click(node, (id, index), cx, move |s, w, cx| s.choose_appearance(control, index, w, cx))
            .on_hover(cx.listener(move |s, inside: &bool, _, cx| {
                if s.menu != Menu::Palette { return; }
                if control != Control::Accent {
                    s.track_bar_hover(BarButton::Palette(id, index), *inside);
                }
                let item = Some((control, index));
                if *inside { s.appearance.hover = item; }
                else if s.appearance.hover == item { s.appearance.hover = None; }
                cx.notify();
            }))
    }

    fn appearance_caption(&self, control: Control, title: &'static str) -> Div {
        let c = self.c;
        row().w_full().gap(px(6.)).child(label(title, 12., 620., c.ink)).child(grow())
            .child(line(self.appearance.preview_label(control), 12., 480., c.muted))
    }

    fn appearance_options(&self, control: Control, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let (id, caption, options): (_, _, &[_]) = match control {
            Control::Mode => ("mode", "테마", &MODES),
            Control::Style => ("style", "스타일", &STYLES),
            Control::Group(_) => ("pattern-group", "", &[("basic", "기본 배경"), ("world", "세계 문양")]),
            Control::Radius => ("radius", "모서리", &RADII),
            _ => unreachable!(),
        };
        let groups = matches!(control, Control::Group(_));
        let radius = control == Control::Radius;
        let mut buttons = row().flex_none().when(!groups, |n| n.w_full())
            .gap(px(if radius { 7. } else if groups { 2. } else { 4. }))
            .when(!radius, |n| n.p(px(if groups { 2. } else { 3. }))
                .rounded(if groups { c.round(8.).min(px(10.)) } else { c.round(8.) + px(3.) })
                .bg(rgb(c.soft)).border_1().border_color(rgb(c.line)));
        for (i, &(_, title)) in options.iter().enumerate() {
            let control = if groups { Control::Group(i) } else { control };
            let chosen = if groups { i == usize::from(p.world) } else { p.cursor(control).0 == i };
            let focused = p.keyboard && p.focus == control && (groups || chosen);
            let button = BarButton::Palette(id, i);
            let (ink, bg) = self.bar_colors(button, false);
            let color = if chosen { c.accent } else if radius { c.muted } else { ink };
            let height = if groups { interface::row_height(24.) } else if radius { header_hit().max(32.) } else { header_hit() };
            let border = if radius && chosen { rgb(c.accent) } else if radius {
                rgb(mix(c.line, c.muted, self.bar_hover.amount(button)))
            } else if chosen { rgb(c.line) } else { rgba(0) };
            let mut option = center().h(px(height)).gap(px(6.)).border_1().border_color(border)
                .rounded(if groups { c.round(8.).min(px(7.)) } else { c.round(8.) })
                .bg(if radius { rgb(c.panel) } else if chosen { rgb(c.card) } else { bg })
                .shadow(if !radius && chosen && !focused { shadow(0x0b1a2812, 1., 4.) }
                    else { choice_ring(c, radius && chosen, focused) });
            if groups { option = option.px(px(9.)); } else { option = option.flex_1(); }
            if control == Control::Mode {
                option = option.child(icon(["Sun", "Moon", "Monitor"][i], 15., color));
            }
            if radius {
                option = option.child(div().w(px(32.)).h(px(16.)).rounded(px([0., 3., 6., 12.][i]))
                    .border(px(1.5)).border_color(rgb(color)));
            } else {
                let caption = if control == Control::Style && i == 0 && interface::current() == interface::language("en") {
                    "Standard"
                } else { title };
                option = option.child(line(caption, 12., if groups { 620. } else if chosen { 700. } else { 540. }, color)
                    .when(control == Control::Style && i == 1, classic_title));
            }
            buttons = buttons.child(self.appearance_choice(option, id, control, i, cx));
        }
        if groups {
            return row().flex_none().w_full().min_h(px(interface::size(33.6))).gap(px(6.)).child(buttons).child(grow())
                .child(line(p.preview_label(Control::Background), 12., 480., c.muted)
                    .whitespace_normal().text_right());
        }
        col().w_full().flex_none().gap(px(if self.height <= 960. { 5. } else { 7. }))
            .child(self.appearance_caption(control, caption)).child(buttons)
    }

    fn swatches(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let cell = width / 16.;
        let mut rows = col().flex_none().w(px(width)).ml(px(-2.)).gap(px(2.))
            .child(self.appearance_caption(Control::Accent, "강조색").mb(px(if self.height <= 960. { 3. } else { 5. })));
        for y in 0..4 {
            let mut strip = row().w_full().flex_none();
            for x in 0..16 {
                let index = 16 * y + x;
                let tone = &TONES[PICKS[index]];
                let chosen = p.current.accent == PICKS[index];
                let focused = p.keyboard && p.focus == Control::Accent && chosen;
                let ring = if focused { c.accent } else { c.muted };
                let hovered = p.hover == Some((Control::Accent, index));
                let swatch = center().size(px(cell)).border_1().rounded_full()
                    .border_color(if chosen || hovered { rgb(ring) } else { rgba(0) })
                    .when(focused, |n| n.shadow(vec![outline_ring(c.accent, 1.)]))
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
                strip = strip.child(line(["한국", "미국", "일본", "중국", "프랑스"][y], 12., 540., c.muted)
                    .w(px(interface::size(if interface::current() == interface::language("en") { 46. } else { 36. }))).flex_none());
            }
            for x in 0..columns {
                let index = y * columns + x;
                let at = index + if p.world { WORLD } else { 0 };
                let chosen = p.current.background == at;
                let focused = p.keyboard && p.focus == Control::Background && p.cursor(Control::Background).0 == index;
                let over = self.bar_hover.amount(BarButton::Palette("background", index));
                let radius = c.round(8.).min(px(9.));
                let sample = center().relative().flex_1().h_full().rounded(radius).border_1()
                    .border_color(rgb(if chosen { c.accent } else { mix(c.line, c.muted, over) }))
                    .shadow(choice_ring(c, chosen, focused)).bg(rgb(c.panel))
                    .when_some(p.previews.as_ref(), |node, (_, _, images)| node.child(
                        img(images[at].clone()).absolute().top_0().left_0().size_full().rounded(radius)
                            .object_fit(if p.world { ObjectFit::Cover } else { ObjectFit::Fill })))
                    .when(chosen, |n| n.child(center().size(px(17.)).rounded_full().bg(rgb(if p.world { c.accent } else { c.ink }))
                        .when(p.world, |n| {
                            let mut layers = shadow(0x00000055, 1., 5.);
                            layers.insert(0, outline_ring(c.card, 2.));
                            n.shadow(layers)
                        })
                        .child(icon("Check", 13., if p.world { c.button } else { c.card }))));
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
        let focused = p.keyboard && p.focus == Control::Slide(slider);
        let cell = Rc::new(Cell::new(None));
        #[cfg(feature = "visual-checks")]
        let cell = if slider == Slider::Glow { p.glow_track.clone() } else { cell };
        let bounds = cell.clone();
        let range = center().relative().flex_1().h(px(24.)).rounded(c.round(10.))
            .shadow(choice_ring(c, false, focused))
            .child(canvas(move |area, _, _| cell.set(Some(area)), |_, _, _, _| {}).absolute().size_full())
            .child(row().relative().w_full().h(px(4.)).rounded_full().bg(rgb(c.line))
                .child(div().h_full().w(relative(fraction)).rounded_full().bg(rgb(c.accent)))
                .child(div().absolute().left(relative(fraction)).ml(px(-14. * fraction)).size(px(14.)).rounded_full()
                    .bg(rgb(c.card)).border_2().border_color(rgb(c.accent)).shadow(shadow(0x10151930, 1., 3.))))
            .id(("appearance-slider", slider as usize)).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                if let Some(area) = bounds.get() {
                    let left = f32::from(area.origin.x) + 7.;
                    let width = (f32::from(area.size.width) - 14.).max(1.);
                    s.drag = Some(Drag::AppearanceSlider(slider, left, width));
                    s.appearance_slide(slider, f32::from(e.position.x), left, width, w, cx);
                }
                cx.stop_propagation();
            }));
        row().w_full().flex_none().h(px(interface::row_height(25.))).gap(px(10.))
            .child(line(slider.label(), 12., 520., c.ink).w(relative(0.33)).flex_none())
            .child(range)
            .child(label(format!("{value}%"), 12., 520., c.muted).text_right().w(px(interface::size(40.8))).flex_none())
    }

    fn appearance_action(&self, control: Control, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let id = match control {
            Control::Reset => "appearance-reset",
            Control::ResetPattern => "pattern-reset",
            Control::Close => "appearance-close",
            _ => unreachable!(),
        };
        let (ink, bg) = self.bar_colors(BarButton::Palette(id, 0), false);
        let focused = self.appearance.keyboard && self.appearance.focus == control;
        let node = center().h(px(28.)).flex_none().rounded(c.round(8.)).bg(bg)
            .shadow(choice_ring(c, false, focused))
            .when(control != Control::Reset, |n| n.w(px(28.)))
            .when(control == Control::ResetPattern, |n| n.border_1().border_color(rgb(c.line)))
            .child(if control == Control::Close { icon("X", 16., ink) } else { icon("RotateCcw", 14., ink) })
            .when(control == Control::Reset, |n| n.px(px(6.)).gap(px(6.)).child(line("기본값 복원", 12., 400., ink)));
        self.appearance_choice(node, id, control, 0, cx)
    }

    fn pattern_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        row().w_full().flex_none().gap(px(10.))
            .child(col().flex_1().gap(px(2.))
                .when(p.current.tiled(), |n| n.child(self.appearance_slider(Slider::Scale, cx)))
                .child(self.appearance_slider(Slider::Density, cx)))
            .child(explain(self.appearance_action(Control::ResetPattern, cx), "배경 조절값 초기화", c))
    }

    pub(crate) fn appearance_menu(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let width = (interface::size(13.) * 27.).max(376.).min((self.width - 24.).max(300.));
        let top = 28. + header_hit() / 2. + 12.;
        let right = (self.width - width - 12.).clamp(12., 6. + 4. * (header_hit() + 3.));
        let max_h = (self.height - top - 14.).max(100.);
        let header = interface::row_height(48.);
        let header_bar = row().h(px(header)).flex_none().pl(px(18.)).pr(px(12.)).gap(px(6.))
            .child(c.heading("화면 꾸미기", 14.3, 720.).truncate()).child(grow())
            .child(explain(self.appearance_action(Control::Reset, cx), "화면 꾸미기 설정을 기본값으로 되돌립니다.", c))
            .child(self.appearance_action(Control::Close, cx));
        let compact = self.height <= 960.;
        let body_h = (max_h - header - 3. - if p.error { interface::row_height(30.) } else { 0. }).max(30.);
        let body = col().w_full().max_h(px(body_h)).px(px(17.)).py(px(if compact { 10. } else { 15. }))
            .gap(px(if compact { 9. } else { 15. })).id("appearance-scroll")
            .overflow_y_scroll().track_scroll(&p.scroll)
            .child(self.appearance_options(Control::Mode, cx))
            .child(self.swatches(width - 32., cx))
            .child(self.appearance_options(Control::Style, cx))
            .child(self.appearance_options(Control::Group(0), cx))
            .child(self.background_choices(cx))
            .when(p.pattern_controls(), |n| n.child(self.pattern_options(cx)))
            .child(self.appearance_options(Control::Radius, cx))
            .child(col().w_full().flex_none().gap(px(5.)).pt(px(12.)).border_t_1().border_color(rgb(c.line))
                .children([Slider::Glow, Slider::Opacity, Slider::Brightness].map(|v| self.appearance_slider(v, cx))));
        let anchor = self.palette_anchor();
        let pane = col().absolute().w(px(width)).top(px(top)).right(px(right))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(c.card_radius())
            .shadow(c.floating_shadow())
            .occlude().on_mouse_move(cx.listener(Self::drag_in_panel))
            .overflow_hidden().child(header_bar).child(hairline(c.line))
            .when(p.error, |n| n.child(line("화면 꾸미기를 저장하지 못했습니다. F5로 다시 확인하세요.", 11., 590., c.danger)
                .px(px(14.)).h(px(interface::row_height(30.)))))
            .child(col().relative().w_full().max_h(px(body_h)).child(body)
                .child(self.scroll_thumb(&p.scroll, body_h, 6, cx)))
            .on_mouse_down_out(cx.listener(move |s, event: &MouseDownEvent, w, cx| {
                if anchor.is_some_and(|bounds| bounds.contains(&event.position)) { return; }
                s.close_appearance(w, cx);
            }));
        let center = (18. + 4. * (header_hit() + 3.) + header_hit() / 2.).clamp(right + 16., right + width - 16.);
        let tip = canvas(|_, _, _| (), move |bounds, _, w, _| {
            for (inset, color) in [(0., c.line), (1.4, c.card)] {
                let mut shape = PathBuilder::fill();
                shape.move_to(bounds.origin + point(px(inset), px(10.)));
                shape.line_to(bounds.origin + point(px(10.), px(inset)));
                shape.line_to(bounds.origin + point(px(20. - inset), px(10.)));
                shape.close();
                if let Ok(path) = shape.build() { w.paint_path(path, rgb(color)); }
            }
        }).absolute().right(px(center - 10.)).top(px(top - 9.)).w(px(20.)).h(px(10.));
        div().absolute().top_0().left_0().size_full().child(pane).child(tip)
    }
}
