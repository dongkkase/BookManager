use super::*;
use std::{cell::Cell, rc::Rc};

const FONTS: [(&str, &str); 3] = [("serif", "명조 계열"), ("sans-serif", "고딕 계열"), ("monospace", "고정폭")];
const MODES: [(&str, &str); 3] = [("design", "타이포그래피 표지"), ("image", "이미지 표지"), ("none", "표지 없음")];

impl Desk {
    fn book_assets(&self, pick: Choice) -> impl Iterator<Item = &crate::writer::Asset> {
        let kind = if pick == Choice::BookFont { "font" } else { "image" };
        self.studio().session.iter().flat_map(|s| &s.project().assets).filter(move |a| a.kind == kind)
    }

    pub(in crate::work::tools::writer) fn book_count(&self, pick: Choice) -> usize {
        match pick {
            Choice::BookFont => FONTS.len() + self.book_assets(pick).count(),
            Choice::CoverMode => MODES.len(),
            Choice::CoverImage => 1 + self.book_assets(pick).count(),
            Choice::Date => 10,
            Choice::AudioKind | Choice::ImageUnit => 2,
            Choice::CellAlign => 3,
            Choice::Ink(_) => 5,
            _ => 0,
        }
    }

    pub(in crate::work::tools::writer) fn book_option(&self, pick: Choice, i: usize) -> String {
        let title = match pick {
            Choice::BookFont if i < FONTS.len() => FONTS[i].1,
            Choice::CoverMode => MODES[i].1,
            Choice::AudioKind => ["효과음", "배경음"][i],
            Choice::ImageUnit => ["%", "px"][i],
            Choice::CellAlign if i == 1 => return ["가운데", "Middle", "中央"][interface::current()].to_owned(),
            Choice::CellAlign => ["위", "가운데", "아래"][i],
            Choice::CoverImage if i == 0 => "—",
            _ => {
                let offset = if pick == Choice::BookFont { FONTS.len() } else { 1 };
                return self.book_assets(pick).nth(i - offset).map(|a| a.name.clone()).unwrap_or_default();
            }
        };
        interface::tr(title).to_owned()
    }

    pub(in crate::work::tools::writer) fn book_selected(&self, pick: Choice) -> Option<usize> {
        let p = self.studio().session.as_ref()?.project();
        match pick {
            Choice::AudioKind | Choice::ImageUnit | Choice::CellAlign => self.detail_selected(pick),
            Choice::CoverMode => MODES.iter().position(|(v, _)| p.cover["mode"] == *v),
            Choice::CoverImage => self.book_assets(pick).position(|a| p.cover["assetId"] == a.id).map(|i| i + 1).or(Some(0)),
            Choice::BookFont => FONTS.iter().position(|(v, _)| p.style["font"] == *v).or_else(||
                self.book_assets(pick).position(|a| p.style["font"].as_str().and_then(|v| v.strip_prefix("font-")) == Some(&a.id))
                    .map(|i| i + FONTS.len())),
            _ => None,
        }
    }

    pub(in crate::work::tools::writer) fn apply_book_option(&mut self, pick: Choice, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let (key, value) = match pick {
            Choice::AudioKind | Choice::ImageUnit | Choice::CellAlign => return self.detail_option(pick, i, w, cx),
            Choice::CoverMode => ("mode", MODES[i].0.to_owned()),
            Choice::CoverImage if i == 0 => ("image", String::new()),
            Choice::BookFont if i < FONTS.len() => ("font", FONTS[i].0.to_owned()),
            _ => {
                let font = pick == Choice::BookFont;
                let offset = if font { FONTS.len() } else { 1 };
                let Some(asset) = self.book_assets(pick).nth(i - offset) else { return; };
                if font { ("font", format!("font-{}", asset.id)) } else { ("image", asset.id.clone()) }
            }
        };
        self.set_book(key, &value, w, cx);
    }

    pub(super) fn book_dropdown(&self, pick: Choice, id: &'static str, title: &'static str, cx: &Context<Self>) -> Div {
        let c = self.c;
        let menu = Menu::ToolChoice(ToolChoice::Writer(pick));
        let current = self.book_selected(pick).unwrap_or_default();
        let select = row().w_full().h(px(interface::size(28.).max(34.))).pl(px(13.)).pr(px(3.)).gap(px(5.)).rounded(px(5.))
            .bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
            .when(self.menu == menu, |v| v.shadow(crate::style::choice_ring(c, false, true)))
            .child(Lettering::workspace(11., 400., c.ink).ellipsis(self.book_option(pick, current), inspector_step()).flex_1())
            .child(icon("ToolAngleDown", 12., c.ink));
        let title = label(title, 11., 400., c.muted).line_height(px(inspector_step()));
        let field = click(select, id, cx, move |d, w, cx| d.pop(menu, w, cx));
        col().w_full().flex_none().gap(px(7.)).child(self.tool_control_label(title, id, cx))
            .child(self.tool_select_input(field, menu, cx))
    }

    pub(in crate::work::tools::writer) fn book_ink(&self, i: Option<usize>, cx: &Context<Self>) -> Div {
        let c = self.c;
        let input = match i {
            Some(i) => &self.studio().inspector.fields[i],
            None => self.cell_color_field(),
        };
        let current = typography::color::hex(&input.read(cx).content);
        let mut palette = row().flex_wrap().w_full().gap(px(5.)).p(px(4.));
        for (index, rgb_value) in typography::color::BASIC.iter().enumerate() {
            let hex = format!("#{rgb_value:06x}");
            let selected = current.as_ref().is_some_and(|v| v.eq_ignore_ascii_case(&hex));
            let swatch = center().size(px(39.)).p(px(3.)).rounded(px(6.)).when(selected, |v| v.bg(rgb(c.tint)))
                .child(div().size_full().border_1().border_color(rgb(c.line)).rounded(px(4.)).bg(rgb(*rgb_value)));
            let caption = hex.clone();
            let action = button(swatch, ("book-ink", index), c, cx, move |d, w, cx| {
                d.menu = Menu::None;
                d.restore_control(true, w, cx);
                match i {
                    Some(i) => d.studio().inspector.fields[i].update(cx, |v, cx| v.set(&hex, w, cx)),
                    None => d.apply_cell_color(hex.clone(), w, cx),
                }
            });
            keyboard::checked(selected);
            palette = palette.child(explain(action, caption, c));
        }
        palette
    }

    fn style_value(&self, j: usize, target: f64, w: &mut Window, cx: &mut Context<Self>) {
        let (_, _, lo, hi, step) = NUMBERS[j];
        let snapped = lo + ((target - lo) / step).round() * step;
        let n = ((snapped * 100.).round() / 100.).clamp(lo, hi);
        let field = &self.studio().inspector.fields[j + 11];
        if field.read(cx).content.parse::<f64>().ok() != Some(n) {
            field.update(cx, |v, cx| v.set(&n.to_string(), w, cx));
        }
    }

    pub(crate) fn slide_writer_style(&mut self, j: usize, fraction: f32, w: &mut Window, cx: &mut Context<Self>) {
        if !self.in_studio() { return; }
        if j == IMAGE_SIZE_SLIDER { self.slide_image_width(fraction, w, cx); return; }
        if j >= 8 { self.slide_track(j, fraction, cx); return; }
        if j >= 5 { self.slide_detail(j, fraction, w, cx); return; }
        if self.studio().right != Some(Panel::Styles) { return; }
        let (_, _, lo, hi, _) = NUMBERS[j];
        self.style_value(j, lo + (hi - lo) * f64::from(fraction.clamp(0., 1.)), w, cx);
    }

    pub(super) fn style_slider_key(&self, j: usize, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(s) = &self.studio().session else { return false; };
        let (_, _, lo, hi, step) = NUMBERS[j];
        let current = read(s.project(), j + 11).as_f64().unwrap_or(lo);
        let page = step.max((hi - lo) / 10.);
        let value = match e.keystroke.key.as_str() {
            "up" | "right" => current + step, "down" | "left" => current - step,
            "pageup" => current + page, "pagedown" => current - page,
            "home" => lo, "end" => hi,
            _ => return false,
        };
        self.style_value(j, value, w, cx);
        cx.stop_propagation();
        true
    }

    pub(super) fn style_slider(&self, p: &Project, j: usize, cx: &Context<Self>) -> Div {
        let (_, title, lo, hi, _) = NUMBERS[j];
        let value = read(p, j + 11).as_f64().unwrap_or(lo);
        let fraction = ((value - lo) / (hi - lo)).clamp(0., 1.) as f32;
        self.inspector_range(j, title, fraction, Some(value.to_string()), cx)
    }

    pub(in crate::work::tools::writer) fn inspector_range(&self, j: usize, title: &'static str, fraction: f32, value: Option<String>, cx: &Context<Self>) -> Div {
        let c = self.c;
        let bounds = Rc::new(Cell::new(None));
        let target = bounds.clone();
        let handle = if j == IMAGE_SIZE_SLIDER { self.studio().illustration.attributes.slider.clone() }
            else if j >= 8 { self.studio().media.sliders[j - 8].clone() }
            else { self.studio().inspector.sliders[j].clone() };
        let focus = handle.clone();
        let pressed = matches!(self.drag, Some(Drag::WriterStyle(i, ..)) if i == j);
        let padding = if j < 8 || j == IMAGE_SIZE_SLIDER { 13. } else { 0. };
        let slider = style::inset_slider(c, fraction, pressed, ("book-thumb", j), padding, move |b| target.set(Some(b)));
        let track = center().relative().flex_1().min_w_0().h(px(34.)).rounded(px(4.))
            .child(slider.w_full()).cursor_default();
        let outlined = self.keys.keyboard_focus.as_ref().is_some_and(|f| f == &handle);
        let track = keyboard::focusable_with_handle(track, ("book-range", j), &handle, cx)
            .on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_down(MouseButton::Left, cx.listener(move |d, e: &MouseDownEvent, w, cx| {
                if let Some(area) = bounds.get() {
                    let left = f32::from(area.left());
                    let width = f32::from(area.size.width).max(1.);
                    if outlined && handle.is_focused(w) { d.keys.keyboard_focus = Some(handle.downgrade()); }
                    handle.focus(w, cx);
                    d.drag = Some(Drag::WriterStyle(j, left, width));
                    // Pressing the thumb starts a drag without jumping to the pointer.
                    let x = f32::from(e.position.x) - left;
                    if (x - width * fraction).abs() > 7.5 || (e.position.y - area.center().y).abs() > px(7.5) {
                        d.slide_writer_style(j, x / width, w, cx);
                    }
                    cx.notify();
                }
                cx.stop_propagation();
            }));
        if j == 9 || j == IMAGE_SIZE_SLIDER { return row().flex_1().min_w_0().child(track); }
        let title = label(title, 11., 400., c.muted).line_height(px(inspector_step()));
        let title = if j == 5 { title.id("image-size-heading") } else {
            title.id(("book-range-label", j)).on_click(move |_, w, cx| focus.focus(w, cx))
        };
        col().flex_none().w_full().gap(px(7.)).child(title)
            .child(row().w_full().gap(px(9.)).child(track)
                .when_some(value, |n, text| n.child(label(text, 11., 500., c.ink).w(px(if j == 6 || j == 8 { interface::size(45.) } else { 30. })).text_right())))
    }
}
