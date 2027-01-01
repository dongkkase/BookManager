use super::*;
use gpui::Bounds;
use std::{cell::Cell, rc::Rc};

pub(super) struct Selects {
    pub(super) controls: [FocusHandle; 6],
    bounds: [Rc<Cell<Option<Bounds<Pixels>>>>; 6],
    // The template's formatting buttons use command menus. The remaining
    // fields are native selects in the legacy editor.
    format: Option<(usize, usize)>,
    popup: Option<style::SelectPopup<usize>>,
    scroll: UniformListScrollHandle,
}

impl Selects {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self {
            controls: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            bounds: Default::default(),
            format: None, popup: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn focused(&self, w: &Window) -> bool {
        self.controls.iter().any(|h| h.is_focused(w))
    }

    pub(super) fn current(&self) -> Option<(usize, usize)> {
        self.format.or_else(|| self.popup.as_ref().filter(|p| !p.motion.closing).map(|p| (p.field, p.cursor)))
    }

    #[cfg(feature = "visual-checks")]
    pub(super) fn position(&self, w: &Window) -> Option<[f32; 5]> {
        self.popup.as_ref().filter(|p| !p.motion.closing).map(|p| p.position(w))
    }

    pub(super) fn reset(&mut self) {
        self.format = None;
        self.popup = None;
    }

    pub(super) fn close(&mut self) {
        self.format = None;
        if let Some(p) = &mut self.popup { p.motion.advance(false, std::time::Instant::now()); }
    }

    fn highlight(&mut self, k: usize, i: usize, w: &Window, cx: &mut App) {
        self.popup = None;
        if self.format.is_some_and(|(field, _)| field == k) {
            crate::style::scroll::reveal_row(&self.scroll, i, px(interface::row_height(32.)), w, cx);
        } else {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        self.format = Some((k, i));
    }
}

impl Editor {
    fn format_menu(&self, k: usize) -> bool {
        self.dialog == Dialog::Presets(presets::Page::Templates) && k > 0
    }

    fn option_count(&self, k: usize) -> usize {
        if matches!(self.dialog, Dialog::Presets(_)) { return self.presets.option_count(k); }
        let second = k == 1;
        if matches!(self.dialog, Dialog::Css(_)) { return if second { 2 } else { 3 }; }
        if matches!(self.dialog, Dialog::Blank | Dialog::ImageSize) { return 2; }
        if self.dialog == Dialog::Plain {
            return if second { 2 } else { crate::writer::plain::ENCODINGS.len() };
        }
        if self.dialog != Dialog::Merge { return self.media.count(second); }
        let count = self.session.as_ref().map_or(0, |s| s.project().chapters.len());
        count.saturating_sub(if second { self.merge.first + 1 } else { 1 })
    }

    fn option_index(&self, k: usize, cx: &App) -> usize {
        if matches!(self.dialog, Dialog::Presets(_)) { return self.presets.option_index(k, cx); }
        let second = k == 1;
        if matches!(self.dialog, Dialog::Css(_)) {
            return if second { usize::from(self.sheets.replace) } else { self.sheets.filter };
        }
        if self.dialog == Dialog::Blank { return usize::from(self.blank.as_ref().is_some_and(|p| p.all)); }
        if self.dialog == Dialog::ImageSize { return usize::from(self.illustration.attributes.pixels); }
        if self.dialog == Dialog::Plain {
            return if second { usize::from(self.import.cursor) } else { self.import.file.as_ref().map_or(0, |f| f.encoding) };
        }
        if self.dialog != Dialog::Merge { return self.media.value(second); }
        if second { self.merge.last - self.merge.first - 1 } else { self.merge.first }
    }

    fn option_text(&self, k: usize, i: usize) -> String {
        if matches!(self.dialog, Dialog::Presets(_)) { return self.presets.option_text(k, i); }
        let second = k == 1;
        if matches!(self.dialog, Dialog::Css(_)) {
            let title = if second { ["기존 CSS 뒤에 추가", "전체 CSS 교체"][i] } else { ["전체", "내 프리셋", editor_label("기본 제공")][i] };
            return interface::tr(title).to_owned();
        }
        if self.dialog == Dialog::Blank { return interface::tr(if i == 0 { "현재 장" } else { "책 전체" }).to_owned(); }
        if self.dialog == Dialog::Plain { return self.import.option(second, i); }
        if self.dialog == Dialog::ImageSize { return ["%", "px"][i].to_owned(); }
        if self.dialog != Dialog::Merge { return self.media.label(second, i).to_owned(); }
        let index = if second { self.merge.first + 1 + i } else { i };
        let Some(ch) = self.session.as_ref().and_then(|s| s.project().chapters.get(index)) else { return String::new(); };
        let title = if ch.title.is_empty() { interface::tr("장") } else { &ch.title };
        format!("{}. {}", index + 1, title)
    }
}

impl Desk {
    fn choose_writer_option(&mut self, k: usize, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let second = k == 1;
        let t = self.studio_mut();
        t.selects.close();
        t.selects.controls[k].focus(w, cx);
        if i >= t.option_count(k) || !t.format_menu(k) && t.option_index(k, cx) == i {
            cx.notify();
            return;
        }
        match t.dialog {
            Dialog::Presets(_) => self.preset_option(k, i, w, cx),
            Dialog::Css(_) if second => t.sheets.replace = i == 1,
            Dialog::Css(_) => {
                t.sheets.filter = i;
                self.keys.inner.set_offset(Point::default());
            }
            Dialog::Merge => t.set_merge_range(second, i, w, cx),
            Dialog::ImageSize => {
                let paper = t.body.read(cx).paper_width();
                t.illustration.attributes.convert(i == 1, paper, w, cx);
            }
            Dialog::Blank => {
                if t.blank.as_ref().is_some_and(|plan| plan.all != (i == 1)) { self.inspect_blank(i == 1, w, cx); }
            }
            Dialog::Plain if second => {
                if i == 0 || !t.import.multiple() { t.import.cursor = i == 1; }
            }
            Dialog::Plain => {
                if t.import.file.as_ref().is_some_and(|f| f.encoding != i) { self.writer_text_read(None, i, w, cx); }
            }
            _ => self.choose_track(second, i, w, cx),
        }
        cx.notify();
    }

    fn toggle_writer_select(&mut self, k: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.keys.select_search = Default::default();
        let form = self.studio_mut();
        form.selects.controls[k].focus(w, cx);
        if form.selects.current().is_some_and(|(id, _)| id == k) {
            form.selects.close();
        } else if let Some(anchor) = form.selects.bounds[k].get() {
            let count = form.option_count(k);
            if count == 0 { return; }
            let selected = form.option_index(k, cx);
            let labels = (0..count).map(|i| form.option_text(k, i)).collect();
            let mut popup = style::SelectPopup::workspace(k, anchor, labels, selected, vec![], w, cx);
            if k == 1 && form.dialog == Dialog::Plain && form.import.multiple() {
                popup.disable_after(0);
            }
            form.selects.format = None;
            form.selects.popup = Some(popup);
        }
        cx.notify();
    }

    pub(super) fn writer_select_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let mods = e.keystroke.modifiers;
        if e.prefer_character_input || mods.control || mods.platform { return false; }
        let key = e.keystroke.key.as_str();
        let form = self.studio_mut();
        let Some(k) = form.selects.controls.iter().position(|h| h.is_focused(w)) else { return false; };
        if !form.format_menu(k) {
            if let Some((field, index)) = form.selects.current() {
                if key == "tab" || field != k {
                    form.selects.close();
                    return false;
                }
                match key {
                    "escape" | "f4" => form.selects.close(),
                    "up" if mods.alt => form.selects.close(),
                    "enter" | "space" => self.choose_writer_option(k, index, w, cx),
                    _ => if let Some(menu) = &mut form.selects.popup { menu.navigate(key, w, cx); },
                }
            } else if matches!(key, "enter" | "space" | "up" | "down" | "f4") {
                if !e.is_held { self.toggle_writer_select(k, w, cx); }
            } else if let Some(prefix) = self.keys.select_search.typed(e, w, cx) {
                let form = self.studio();
                let count = if k == 1 && form.dialog == Dialog::Plain && form.import.multiple() { 1 } else { form.option_count(k) };
                if let Some(i) = prefix.find(count, Some(form.option_index(k, cx)), |i| form.option_text(k, i)) {
                    self.choose_writer_option(k, i, w, cx);
                }
            } else { return false; }
            return true;
        }
        if mods.modified() { return false; }
        let current = form.selects.format.map_or_else(|| form.option_index(k, cx), |(_, i)| i);
        let Some(last) = form.option_count(k).checked_sub(1) else { return false; };
        match key {
            "escape" if form.selects.format.is_some() => form.selects.format = None,
            "space" | "enter" if form.selects.format.is_some() => self.choose_writer_option(k, current, w, cx),
            _ => {
                let next = match key {
                    "enter" | "space" => current,
                    "up" | "left" => current.saturating_sub(1),
                    "down" | "right" => (current + 1).min(last),
                    "pageup" => current.saturating_sub(6),
                    "pagedown" => (current + 6).min(last),
                    "home" => 0,
                    "end" => last,
                    _ => return false,
                };
                form.selects.highlight(k, next, w, cx);
            }
        }
        true
    }

    pub(super) fn writer_select(&self, second: bool, enabled: bool, cx: &Context<Self>) -> Div {
        self.writer_option(usize::from(second), enabled, cx)
    }

    pub(super) fn writer_option(&self, k: usize, enabled: bool, cx: &Context<Self>) -> Div {
        let second = k == 1;
        let c = self.c;
        let f = self.studio();
        let bounds = f.selects.bounds[k].clone();
        let merge = f.dialog == Dialog::Merge;
        let plain = f.dialog == Dialog::Plain;
        let name = match (merge, second) {
            _ if f.dialog == Dialog::Blank => "적용 범위",
            (_, false) if plain => "문자 인코딩",
            (_, true) if plain => "불러올 위치",
            (true, false) => "시작 장",
            (true, true) => "끝 장",
            (false, false) => "연결할 오디오",
            (false, true) => "오디오 용도",
        };
        let label_text = f.option_text(k, f.option_index(k, cx));
        let template = f.format_menu(k);
        let field = row().w_full().relative().h(px(self.writer_insets().2.max(interface::size(13.) * 1.4 + 2.)))
            .bg(rgb(if enabled { c.card } else { c.soft }))
            .border_1().border_color(rgb(c.edge)).rounded(px(7.)).px(px(11.)).gap(px(6.))
            .child(line(label_text, 13., 400., if enabled { c.ink } else { c.disabled }).flex_1().min_w_0()).child(icon("ChevronDown", 14., c.muted))
            .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().inset_0());
        let field = if template {
            let text = if k == 2 { interface::tr("텍스트 스타일").to_owned() } else { f.option_text(k, f.option_index(k, cx)) };
            let glyph = ["", "ToolParagraph", "ToolPalette", "ToolHighlighter"][k];
            let mut field = row().relative().h(px(interface::row_height(30.))).w_full().rounded(px(6.)).px(px(6.)).gap(px(7.))
                .child(icon(glyph, 14., c.ink));
            if k != 3 { field = field.child(line(text, 12., 400., c.ink).min_w_0().flex_1()); }
            let bounds = f.selects.bounds[k].clone();
            field.child(icon("ChevronDown", 10., c.muted))
                .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
        } else { field };
        let block = if template {
            col().w(px([0., 101., 121., 47.][k])).flex_none()
        } else if matches!(f.dialog, Dialog::Css(_) | Dialog::Presets(_) | Dialog::ImageSize) {
            col().w_full().flex_none()
        } else {
            let focus = f.selects.controls[k].clone();
            let caption = label(name, 12., 550., c.muted).line_height(px((interface::size(12.) * 1.44).round()))
                .id(("writer-select-label", k)).when(enabled, |n| n.on_click(move |_, w, cx| focus.focus(w, cx)));
            col().when_else(merge, |d| d.flex_1().min_w_0(), |d| d.w_full().flex_none()).gap(px(7.)).child(caption)
        };
        let id = match f.dialog {
            Dialog::Merge => "merge-range",
            Dialog::Plain => "import-select",
            Dialog::Blank => "blank-scope",
            Dialog::ImageSize => "image-width-unit",
            Dialog::Css(_) => "css-options",
            Dialog::Presets(_) => "preset-options",
            _ => "range-audio",
        };
        if !enabled { return block.child(field); }
        if !template {
            let control = keyboard::focusable_with_handle(field, (id, k), &f.selects.controls[k], cx)
                .cursor_pointer().on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    w.prevent_default();
                    s.toggle_writer_select(k, w, cx);
                    cx.stop_propagation();
                }));
            return block.child(control);
        }
        block.child(keyboard::click_with_focus(field, (id, k).into(), Some(&f.selects.controls[k]), cx, move |d, w, cx| {
            let form = d.studio_mut();
            form.selects.controls[k].focus(w, cx);
            form.selects.highlight(k, form.option_index(k, cx), w, cx);
        }).hover(move |n| n.bg(rgb(c.hover)))
            .active(move |n| n.bg(rgb(c.tint))))
    }
}

impl Desk {
    pub(super) fn writer_options_menu(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        if self.studio().selects.format.is_some() { return self.writer_format_menu(cx); }
        let mut popup = self.studio_mut().selects.popup.take()?;
        let k = popup.field;
        let f = self.studio();
        if !popup.anchored(f.selects.bounds[k].get(), w)
            || !popup.motion.closing && !f.selects.controls[k].is_focused(w) { return None; }
        let selected = f.option_index(k, cx);
        let anchor = popup.anchor;
        let closing = popup.motion.closing;
        let list = popup.workspace_view(selected, self, w, cx, move |s, i, w, cx| s.choose_writer_option(k, i, w, cx))?;
        self.studio_mut().selects.popup = Some(popup);
        if closing { return Some(list); }
        Some(list.on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
            if !anchor.inset(px(-1.)).contains(&e.position) {
                s.studio_mut().selects.close();
                cx.notify();
            }
        })))
    }

    fn writer_format_menu(&self, cx: &Context<Self>) -> Option<Div> {
        let f = self.studio();
        let (k, _) = f.selects.format?;
        let rect = self.content_bounds(f.selects.bounds[k].get()?);
        let count = f.option_count(k);
        let selected = f.option_index(k, cx);
        let c = self.c;
        let line_h = px(interface::row_height(32.));
        let above = rect.top() - px(10.);
        let below = px(self.height - 10.) - rect.bottom();
        let height = (line_h * count as f32 + px(10.)).min(px(265.)).min(above.max(below));
        let y = if below >= height { rect.bottom() + px(3.) } else { rect.top() - height - px(3.) };
        let rows = uniform_list("writer-options", count, cx.processor(move |d, range: Range<usize>, _, cx| {
            let form = d.studio();
            range.map(|i| {
                row().id(("writer-option", i)).w_full().h(line_h).rounded(px(6.)).gap(px(6.)).px(px(8.))
                    .cursor_pointer().when(form.selects.format == Some((k, i)), |n| n.bg(rgb(c.tint)))
                    .hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint)))
                    .child(line(form.option_text(k, i), 12., 480., if selected == i { c.accent } else { c.ink }).flex_1().min_w_0())
                    .when(selected == i, |n| n.child(icon("Check", 13., c.accent)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                        s.choose_writer_option(k, i, w, cx);
                        cx.stop_propagation();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().smooth_scroll(&f.selects.scroll);
        let width = px(242.);
        let surface = col().absolute().left(rect.left().min(px(self.width - 10.) - width)).top(y).w(width).h(height).p(px(4.)).occlude()
            .border_1().border_color(rgb(c.line)).rounded(px(8.)).shadow(c.floating_shadow()).bg(rgb(c.card))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(rows);
        Some(div().absolute().left_0().top_0().size_full().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.studio_mut().selects.close();
                cx.stop_propagation();
                cx.notify();
            })).child(surface))
    }
}
