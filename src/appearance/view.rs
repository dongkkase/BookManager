use super::*;
use crate::shell::BarButton;
use std::{cell::Cell, rc::Rc};

const COUNTRIES: [&str; 5] = ["한국", "미국", "일본", "중국", "프랑스"];

struct PaletteLayout {
    width: f32,
    top: f32,
    right: f32,
    header: f32,
    body_h: f32,
    compact: bool,
    label_gap: f32,
    section_gap: f32,
    gutter: f32,
    sliders: [f32; 5],
}

fn caption_height() -> f32 { leading(interface::size(12.), 1.4) }

fn swatch_ink(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let [r, g, b] = [r, g, b].map(|v| {
        let channel = f32::from(v) / 255.;
        if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
    });
    if r * 0.2126 + g * 0.7152 + b * 0.0722 > 0.179 { 0 } else { 0xffffff }
}

impl Control {
    fn hint(self) -> Option<&'static str> {
        match self {
            Self::Reset => Some("화면 꾸미기 설정을 기본값으로 되돌립니다."),
            Self::ResetPattern => Some("배경 조절값 초기화"),
            _ => None,
        }
    }
}

impl State {
    pub(super) fn preview_label(&self, control: Control) -> &'static str {
        match control {
            Control::Accent => TONES[self.captions.accent.map(|i| PICKS[i]).unwrap_or(self.current.accent)].label,
            Control::Background => {
                let at = self.captions.background.map(|i| i + if self.world { WORLD } else { 0 }).unwrap_or(self.current.background);
                // The viewer's solid background uses a different translation of the same Korean caption.
                match (at, interface::current()) {
                    (0, 1) => "Plain",
                    (0, 2) => "無地",
                    _ => BACKGROUNDS[at].label,
                }
            }
            Control::Radius => RADII[self.captions.radius.unwrap_or(self.current.radius)].1,
            _ => "",
        }
    }
}

impl Desk {
    // Match scrolling on browser focus. Only reveal a clipped control, never its whole radio group.
    fn reveal_appearance(&self, node: Div, control: Control, index: usize, cx: &Context<Self>) -> Div {
        let p = &self.appearance;
        if !p.reveal.get() || p.focus != control || p.cursor(control).0 != index { return node; }
        let scroll = p.scroll.clone();
        let reveal = p.reveal.clone();
        let entity = cx.entity_id();
        node.relative().child(canvas(move |rect, w, _| {
            if !reveal.replace(false) { return; }
            let viewport = scroll.bounds();
            if rect.top() >= viewport.top() + px(10.) && rect.bottom() <= viewport.bottom() - px(10.) { return; }
            let y = (scroll.offset().y + viewport.center().y - rect.center().y).clamp(-scroll.max_offset().y, px(0.));
            if y != scroll.offset().y {
                scroll.set_offset(point(px(0.), y));
                w.on_next_frame(move |_, cx| cx.notify(entity));
            }
        }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
    }

    fn appearance_choice(&self, node: Div, id: &'static str, control: Control, index: usize,
        cx: &Context<Self>) -> Stateful<Div> {
        let cursor = if matches!(control, Control::Group(_)) { 0 } else { index };
        let node = self.reveal_appearance(node, control, cursor, cx);
        #[cfg(feature = "visual-checks")]
        let node = self.appearance.targets.measure(node, control, index);
        click(node, (id, index), cx, move |s, w, cx| s.choose_appearance(control, index, w, cx))
            .on_hover(cx.listener(move |s, inside: &bool, _, cx| {
                if s.menu != Menu::Palette { return; }
                if control != Control::Accent {
                    s.track_bar_hover(BarButton::Palette(id, index), *inside);
                }
                if *inside { s.appearance.captions.set(control, Some(index)); }
                cx.notify();
            }))
    }

    fn appearance_group(&self, node: Div, id: &'static str, control: Control, cx: &Context<Self>) -> Stateful<Div> {
        node.id(id).on_hover(cx.listener(move |s, inside: &bool, _, cx| {
            if !inside && s.menu == Menu::Palette {
                s.appearance.captions.set(control, None);
                cx.notify();
            }
        }))
    }

    fn appearance_caption(&self, control: Control, title: &'static str, height: f32) -> Div {
        let c = self.c;
        row().w_full().h(px(height)).flex_none().gap(px(6.))
            .child(label(title, 12., interface::list_weight(620.), c.ink)).child(grow())
            .child(line(self.appearance.preview_label(control), 12., 480., c.muted))
    }

    fn appearance_options(&self, control: Control, edge: &mut f32, w: &Window, cx: &Context<Self>) -> Div {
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
            let height = if groups { (caption_height() + 2.).max(24.) } else if radius { header_hit().max(32.) } else { header_hit() };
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
                let weight = if groups { 620. } else if chosen { 700. } else { 540. };
                option = if control == Control::Style && i == 1 {
                    option.child(classic_title(line(caption, 12., weight, color)))
                } else {
                    let face = Lettering::listing(12., weight, color);
                    option.child(shaped_caption(face.shape(interface::tr(caption), w), caption_height()))
                };
            }
            buttons = buttons.child(self.appearance_choice(option, id, control, i, cx));
        }
        let height = snapped_height(edge, caption_height() * if groups { 2. } else { 1. }, w.scale_factor());
        if groups {
            return row().flex_none().w_full().min_h(px(height)).gap(px(6.)).child(buttons).child(grow())
                .child(line(p.preview_label(Control::Background), 12., 480., c.muted)
                    .whitespace_normal().line_height(px(caption_height())).text_right());
        }
        let group = col().w_full().flex_none().gap(px(if self.height <= 960. { 5. } else { 7. }))
            .child(self.appearance_caption(control, caption, height));
        if radius { group.child(self.appearance_group(buttons, "appearance-radii", control, cx)) }
        else { group.child(buttons) }
    }

    fn swatches(&self, width: f32, edge: &mut f32, scale: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let cell = width / 16.;
        let caption = snapped_height(edge, caption_height(), scale);
        let mut rows = col().w_full().flex_none().gap(px(2.));
        for y in 0..4 {
            let height = snapped_height(edge, cell, scale);
            let mut strip = row().w_full().h(px(height)).flex_none();
            for x in 0..16 {
                let index = 16 * y + x;
                let tone = &TONES[PICKS[index]];
                let chosen = p.current.accent == PICKS[index];
                let focused = p.keyboard && p.focus == Control::Accent && chosen;
                let ring = if focused { c.accent } else { c.muted };
                let swatch = center().flex_1().min_w_0().h_full().border_1().p(px(1.)).rounded_full()
                    .border_color(if chosen { rgb(ring) } else { rgba(0) })
                    .when(focused, |n| n.shadow(vec![outline_ring(c.accent, 2.)]))
                    .child(center().size_full().rounded_full().bg(rgb(tone.swatch))
                        .border_1().border_color(rgba(0x17242c14))
                        .when(chosen, |circle| circle.child(icon("Check", 13., swatch_ink(tone.swatch)))));
                strip = strip.child(self.appearance_choice(swatch, "color", Control::Accent, index, cx)
                    .hover(move |n| n.border_color(rgb(ring))));
            }
            rows = rows.child(strip);
        }
        col().flex_none().w(px(width)).ml(px(-2.)).gap(px(if self.height <= 960. { 5. } else { 7. }))
            .child(self.appearance_caption(Control::Accent, "강조색", caption).px(px(2.)))
            .child(self.appearance_group(rows, "appearance-swatches", Control::Accent, cx))
    }

    fn pattern_height(&self, world: bool) -> f32 {
        if world { (self.height * 0.045).clamp(36., 54.) }
        else if self.height <= 800. { 28. } else { header_hit().max(32.) }
    }

    fn background_choices(&self, edge: &mut f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let p = &self.appearance;
        let (count, columns) = if p.world { (5, 3) } else { (4, 5) };
        let mut rows = col().w_full().flex_none().gap(px(6.));
        let height = self.pattern_height(p.world);
        let gutter = if p.world { Self::country_width(w) } else { 0. };
        for (y, country) in COUNTRIES.into_iter().take(count).enumerate() {
            let row_h = snapped_height(edge, height, w.scale_factor());
            let mut strip = row().w_full().h(px(row_h)).flex_none().gap(px(if p.world { 8. } else { 6. }));
            if p.world {
                strip = strip.child(line(country, 12., 540., c.muted).w(px(gutter)).flex_none());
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
                    .when_some(p.previews.as_ref(), |node, (_, images)| node.child(
                        img(images[at].clone()).absolute().top_0().left_0().size_full().rounded(radius)
                            .object_fit(ObjectFit::Fill)))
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
        self.appearance_group(rows, "appearance-patterns", Control::Background, cx)
    }

    fn appearance_slider(&self, slider: Slider, heights: &[f32; 5], cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let p = &self.appearance;
        let value = slider.value(p.current, c.dark);
        let (min, max, _) = slider.range();
        let fraction = f32::from(value - min) / f32::from(max - min);
        let focused = p.keyboard && p.focus == Control::Slide(slider);
        let cell = Rc::new(Cell::new(None));
        #[cfg(feature = "visual-checks")]
        let cell = match slider {
            Slider::Glow => p.targets.glow.clone(),
            Slider::Opacity => p.targets.opacity.clone(),
            _ => cell,
        };
        let bounds = cell.clone();
        let range = center().relative().flex_1().h(px(24.)).rounded(c.round(10.))
            .shadow(choice_ring(c, false, focused))
            .child(canvas(move |area, _, _| cell.set(Some(area)), |_, _, _, _| {}).absolute().size_full())
            .child(row().relative().w_full().h(px(4.)).rounded_full().bg(rgb(c.line))
                .child(div().h_full().w(relative(fraction)).rounded_full().bg(rgb(c.accent)))
                .child(div().absolute().left(relative(fraction)).ml(px(-14. * fraction)).size(px(14.)).rounded_full()
                    .bg(rgb(c.card)).border_2().border_color(rgb(c.accent)).shadow(shadow(0x10151930, 1., 3.))));
        let range = self.reveal_appearance(range, Control::Slide(slider), 0, cx)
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
        row().w_full().flex_none().h(px(heights[slider as usize])).gap(px(10.))
            .id(("appearance-slider-label", slider as usize))
            .on_click(cx.listener(move |s, _, _, cx| {
                s.appearance.focus_slider(slider);
                cx.notify();
            }))
            .child(line(slider.label(), 12., 520., c.ink).w(relative(0.33)).flex_none())
            .child(range)
            .child(label(format!("{value}%"), 12., 520., c.muted).text_right().w(px(interface::size(12.) * 3.4)).flex_none())
    }

    pub(crate) fn appearance_hint(&self, w: &Window) -> Option<Anchored> {
        let p = &self.appearance;
        let bounds = p.hint_bounds.get()?;
        if !p.keyboard || p.focus == Control::ResetPattern && !p.scroll.bounds().contains(&bounds.center()) {
            return None;
        }
        Some(placed_tooltip(bounds, interface::tr(p.focus.hint()?).into(), self.c, w))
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
        let node = self.appearance_choice(node, id, control, 0, cx);
        let Some(hint) = control.hint() else { return node; };
        let node = node.when(focused, |node| {
            let anchor = self.appearance.hint_bounds.clone();
            let entity = cx.entity_id();
            node.child(canvas(move |bounds, w, _| {
                if anchor.replace(Some(bounds)) != Some(bounds) {
                    w.on_next_frame(move |_, cx| cx.notify(entity));
                }
            }, |_, _, _, _| {}).absolute().inset_0())
        });
        explain(node, hint, c)
    }

    fn pattern_options(&self, heights: &[f32; 5], cx: &Context<Self>) -> Div {
        let p = &self.appearance;
        row().w_full().flex_none().gap(px(10.))
            .child(col().flex_1().gap(px(2.))
                .when(p.current.tiled(), |n| n.child(self.appearance_slider(Slider::Scale, heights, cx)))
                .child(self.appearance_slider(Slider::Density, heights, cx)))
            .child(self.appearance_action(Control::ResetPattern, cx))
    }

    fn palette_layout(&self, w: &Window) -> PaletteLayout {
        let p = &self.appearance;
        let width = (interface::size(13.) * 27.).max(376.).min((self.width - 24.).max(300.));
        let top = (workspace_header_height() - 1. + header_hit()) * 0.5 + 12.;
        let right = (self.width - width - 12.).clamp(12., 6. + 4. * (header_hit() + 3.));
        let max_h = (self.height - top - 12.).max(100.);
        let header = (interface::size(13.) * 1.1 * 1.45).round().max(28.) + 20.;
        let compact = self.height <= 960.;
        let body_h = (max_h - header - 3. - if p.error { interface::row_height(30.) } else { 0. }).round().max(30.);
        let label_gap = if compact { 5. } else { 7. };
        let section_gap = if compact { 9. } else { 15. };
        // Measure at the full width first. Reserving a scrollbar shortens the square swatches,
        // so deriving this from the previous scroll extent would oscillate near the breakpoint.
        let patterns = if p.world { 5. } else { 4. };
        // Localized range labels can use a taller fallback face than their percentage.
        let face = Lettering::workspace(12., 520., 0);
        let sliders = [Slider::Scale, Slider::Density, Slider::Glow, Slider::Opacity, Slider::Brightness]
            .map(|slider| shaped_height(&face.shape(interface::tr(slider.label()), w), w).max((face.size * 1.44).round()).max(25.));
        let [scale, density, glow, opacity, brightness] = sliders;
        let pattern_options = if !p.pattern_controls() { 0. }
            else if p.current.tiled() { 12. + scale + density } else { 10. + density.max(28.) };
        let natural = if compact { 20. } else { 30. } + 5. * section_gap
            + 4. * (caption_height() + label_gap) + 2. * (8. + header_hit()) + header_hit().max(32.)
            + (width - 32.) / 4. + 6. + 2. * caption_height() + label_gap
            + patterns * (self.pattern_height(p.world) + 6.) - 6. + pattern_options + 23. + glow + opacity + brightness;
        let gutter = if natural.round() > body_h { 10. } else { 0. };
        PaletteLayout { width, top, right, header, body_h, compact, label_gap, section_gap, gutter, sliders }
    }

    fn country_width(w: &Window) -> f32 {
        let face = Lettering::workspace(12., 540., 0);
        COUNTRIES.iter().map(|name| f32::from(face.shape(interface::tr(name), w).width) + 4.).fold(0., f32::max)
    }

    pub(super) fn preview_sizes(&self, w: &Window) -> [[u16; 2]; 2] {
        let layout = self.palette_layout(w);
        let inner = layout.width - 36. - layout.gutter;
        // Render the pattern inside the button's frame. The repeating tiles use logical pixels.
        let cell = |width: f32, world| [width, self.pattern_height(world)].map(|n| (n - 2.).round().max(1.) as u16);
        [cell((inner - 24.) / 5., false), cell((inner - Self::country_width(w) - 24.) / 3., true)]
    }

    pub(crate) fn appearance_menu(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.appearance;
        let PaletteLayout { width, top, right, header, body_h, compact, label_gap, section_gap, gutter, sliders } = self.palette_layout(w);
        let title_weight = if cfg!(target_os = "macos") && interface::uses_bundled_face() && !c.classic { 400. } else { 720. };
        let header_bar = row().h(px(header)).flex_none().pl(px(18.)).pr(px(12.)).gap(px(6.))
            .child(c.heading("화면 꾸미기", 14.3, title_weight).truncate()).child(grow())
            .child(self.appearance_action(Control::Reset, cx))
            .child(self.appearance_action(Control::Close, cx));
        // Keep fractional label and tile heights from accumulating across the scroll area.
        let mut edge = 0.;
        let body = col().w_full().max_h(px(body_h)).pl(px(17.)).pr(px(17. + gutter))
            .pt(px(if compact { 10. } else { 14. })).pb(px(if compact { 10. } else { 16. }))
            .gap(px(section_gap)).id("appearance-scroll")
            .overflow_y_scroll()
            .child(self.appearance_options(Control::Mode, &mut edge, w, cx))
            .child(self.swatches(width - 32. - gutter, &mut edge, w.scale_factor(), cx))
            .child(self.appearance_options(Control::Style, &mut edge, w, cx))
            .child(col().w_full().flex_none()
                .child(self.appearance_options(Control::Group(0), &mut edge, w, cx))
                .child(self.background_choices(&mut edge, w, cx).mt(px(label_gap)))
                .when(p.pattern_controls(), |n| n.child(self.pattern_options(&sliders, cx).mt(px(10.)))))
            .child(self.appearance_options(Control::Radius, &mut edge, w, cx))
            .child(col().w_full().flex_none().gap(px(5.)).pt(px(12.)).border_t_1().border_color(rgb(c.line))
                .children([Slider::Glow, Slider::Opacity, Slider::Brightness].map(|v| self.appearance_slider(v, &sliders, cx))));
        let anchor = self.palette_anchor();
        let pane = col().absolute().w(px(width)).top(px(top)).right(px(right))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(c.card_radius())
            .shadow(c.floating_shadow())
            .occlude().on_mouse_move(cx.listener(Self::drag_in_panel))
            .overflow_hidden().child(header_bar).child(hairline(c.line))
            .when(p.error, |n| n.child(line("화면 꾸미기를 저장하지 못했습니다. F5로 다시 확인하세요.", 11., 590., c.danger)
                .px(px(14.)).h(px(interface::row_height(30.)))))
            .child(self.scroll_region(body, &p.scroll, 6, cx).flex().flex_col().flex_initial())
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
