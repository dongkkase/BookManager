use super::*;
use gpui::Bounds;
use std::{cell::Cell, rc::Rc};

pub(super) struct Selects {
    pub(super) controls: [FocusHandle; 6],
    bounds: [Rc<Cell<Option<Bounds<Pixels>>>>; 6],
    pub(super) cursor: Option<(usize, usize)>,
    scroll: UniformListScrollHandle,
}

impl Selects {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self {
            controls: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            bounds: Default::default(),
            cursor: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn focused(&self, w: &Window) -> bool {
        self.controls.iter().any(|h| h.is_focused(w))
    }

    fn highlight(&mut self, k: usize, i: usize) {
        self.cursor = Some((k, i));
        self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
    }
}

impl Editor {
    fn option_count(&self, k: usize) -> usize {
        if matches!(self.dialog, Dialog::Presets(_)) { return self.presets.option_count(k); }
        let second = k == 1;
        if matches!(self.dialog, Dialog::Css(_)) { return if second { 2 } else { 3 }; }
        if self.dialog == Dialog::Blank { return 2; }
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
        t.selects.cursor = None;
        t.selects.controls[k].focus(w, cx);
        match t.dialog {
            Dialog::Presets(_) => self.preset_option(k, i, w, cx),
            Dialog::Css(_) if second => t.sheets.replace = i == 1,
            Dialog::Css(_) => {
                t.sheets.filter = i;
                self.keys.inner.set_offset(Point::default());
            }
            Dialog::Merge => t.set_merge_range(second, i, w, cx),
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

    pub(super) fn writer_select_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = self.studio_mut();
        let Some(k) = form.selects.controls.iter().position(|h| h.is_focused(w)) else { return false; };
        let second = k == 1;
        let current = form.selects.cursor.map_or_else(|| form.option_index(k, cx), |(_, i)| i);
        let Some(mut last) = form.option_count(k).checked_sub(1) else { return false; };
        if second && form.dialog == Dialog::Plain && form.import.multiple() { last = 0; }
        match key {
            "escape" if form.selects.cursor.is_some() => form.selects.cursor = None,
            "space" | "enter" if form.selects.cursor.is_some() => self.choose_writer_option(k, current, w, cx),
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
                form.selects.highlight(k, next);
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
        let template = f.dialog == Dialog::Presets(presets::Page::Templates) && k != 0;
        let field = row().w_full().relative().h(px(if f.dialog == Dialog::Media { 34. } else { self.writer_insets().2 })).bg(rgb(c.card))
            .border_1().border_color(rgb(c.edge)).rounded(px(7.)).px(px(11.)).gap(px(6.))
            .child(line(label_text, 13., 460., c.ink).flex_1().min_w_0()).child(icon("ChevronDown", 13., c.muted))
            .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().size_full());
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
        } else if matches!(f.dialog, Dialog::Css(_) | Dialog::Presets(_)) {
            col().w_full().flex_none()
        } else if f.dialog != Dialog::Media {
            col().when_else(merge, |d| d.flex_1().min_w_0(), |d| d.w_full().flex_none()).gap(px(7.)).child(label(name, 12., 550., c.muted).line_height(px((interface::size(12.) * 1.44).round())))
        } else {
            col().w_full().gap(px(6.)).child(label(name, 12., 450., c.muted).line_height(px(interface::size(18.))))
        };
        let id = match f.dialog {
            Dialog::Merge => "merge-range",
            Dialog::Plain => "import-select",
            Dialog::Blank => "blank-scope",
            Dialog::Css(_) => "css-options",
            Dialog::Presets(_) => "preset-options",
            _ => "range-audio",
        };
        if !enabled { return block.child(field); }
        block.child(keyboard::click_with_focus(field, (id, k).into(), Some(&f.selects.controls[k]), cx, move |d, w, cx| {
            let form = d.studio_mut();
            form.selects.controls[k].focus(w, cx);
            form.selects.highlight(k, form.option_index(k, cx));
        }).hover(move |n| if template { n.bg(rgb(c.hover)) } else { n.border_color(rgb(c.accent)) })
            .active(move |n| n.bg(rgb(c.tint))))
    }
}

impl Desk {
    pub(super) fn writer_options_menu(&self, cx: &Context<Self>) -> Option<Div> {
        let f = self.studio();
        let (k, _) = f.selects.cursor?;
        let second = k == 1;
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
                let disabled = form.dialog == Dialog::Plain && second && i == 1 && form.import.multiple();
                row().id(("writer-option", i)).w_full().h(line_h).rounded(px(6.)).gap(px(6.)).px(px(8.))
                    .when_else(disabled, |n| n.opacity(0.45), |n| n.cursor_pointer()).when(form.selects.cursor == Some((k, i)), |n| n.bg(rgb(c.tint)))
                    .hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint)))
                    .child(line(form.option_text(k, i), 12., 480., if selected == i { c.accent } else { c.ink }).flex_1().min_w_0())
                    .when(selected == i, |n| n.child(icon("Check", 13., c.accent)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                        if !disabled { s.choose_writer_option(k, i, w, cx); }
                        cx.stop_propagation();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&f.selects.scroll);
        let width = if f.dialog == Dialog::Presets(presets::Page::Templates) && k > 0 { px(242.) } else { rect.size.width };
        let surface = col().absolute().left(rect.left().min(px(self.width - 10.) - width)).top(y).w(width).h(height).p(px(4.)).occlude()
            .border_1().border_color(rgb(c.line)).rounded(px(8.)).shadow(c.floating_shadow()).bg(rgb(c.card))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(rows);
        Some(div().absolute().left_0().top_0().size_full().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                s.studio_mut().selects.cursor = None;
                cx.stop_propagation();
                cx.notify();
            })).child(surface))
    }
}
