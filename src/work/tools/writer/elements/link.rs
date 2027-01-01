use super::*;
use gpui::{Bounds, point, size};

struct Target {
    chapter: usize,
    path: Vec<usize>,
    title: String,
}

pub(super) struct Options {
    targets: Vec<Target>,
    resume_on_turn: bool,
    selected: usize,
    cursor: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl Options {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self {
            targets: vec![], resume_on_turn: false, selected: 0, cursor: None,
            scroll: UniformListScrollHandle::new(), focus: cx.focus_handle().tab_stop(true),
        }
    }

    fn label(&self, i: usize) -> &str {
        if i == 0 { return interface::tr("책 안의 장"); }
        &self.targets[i - 1].title
    }

    fn load(&mut self, project: &Project, href: &str) {
        fn headings(node: &Node, chapter: usize, title: &str, path: &mut Vec<usize>, out: &mut Vec<Target>) {
            if node.kind == "heading" {
                let text = node.flatten();
                let text = if text.trim().is_empty() { interface::tr("제목") } else { text.trim() };
                out.push(Target { chapter, path: path.clone(), title: format!("{title} › {text}") });
            }
            for (i, child) in node.content.iter().enumerate() {
                if child.content.is_empty() && child.kind != "heading" { continue; }
                path.push(i);
                headings(child, chapter, title, path, out);
                path.pop();
            }
        }
        self.targets.clear();
        self.resume_on_turn = false;
        self.cursor = None;
        self.selected = 0;
        let inside = href.strip_prefix("epub:").map(|s| s.split_once('#').unwrap_or((s, "")));
        for (i, item) in project.chapters.iter().enumerate() {
            let start = self.targets.len();
            self.targets.push(Target { chapter: i, path: vec![], title: item.name().to_owned() });
            headings(&item.content, i, item.name(), &mut vec![], &mut self.targets);
            if let Some((id, fragment)) = inside && id == item.id {
                self.selected = 1 + start;
                if !fragment.is_empty() && let Some(offset) = self.targets[start..].iter().position(|target|
                    item.content.at(&target.path).is_some_and(|v| v.attr("id") == fragment)) {
                    self.selected += offset;
                }
            }
        }
    }

    fn row_height() -> f32 { 34_f32.max(interface::size(13.) * 1.4 + 2.) }

    fn highlight(&mut self, i: usize, w: &Window, cx: &mut App) {
        if self.cursor.is_some() {
            crate::style::scroll::reveal_row(&self.scroll, i, px(Self::row_height()), w, cx);
        } else {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        self.cursor = Some(i);
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn author_link(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio_mut();
        let Some(s) = &t.session else { return; };
        let at = t.body.read(cx).range().start;
        let href = s.flow.marked(at, "link").and_then(|(m, _)| m.attrs["href"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "https://".into());
        t.inline.links.load(s.project(), &href);
        t.inline.address.update(cx, |v, cx| v.set(if href.starts_with("epub:") { "" } else { &href }, w, cx));
        self.writer_prompt(Dialog::Link, w, cx);
        self.studio_mut().toolbar.take();
        self.studio().inline.address.focus_handle(cx).focus(w, cx);
    }

    pub(in crate::work::tools::writer) fn link_navigation(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = &e.keystroke;
        let reverse = key.modifiers.shift;
        let activate = !key.modifiers.modified() && matches!(key.key.as_str(), "enter" | "space") && !e.is_held;
        if !self.studio().inline.links.resume_on_turn && (self.menu != Menu::Writer || self.studio().dialog != Dialog::Link) { return false; }
        let from_boundary = std::mem::take(&mut self.studio_mut().inline.links.resume_on_turn);
        let t = self.studio();
        let Some(session) = &t.session else { return false; };
        let prev = session.i > 0;
        let next = session.i + 1 < session.project().chapters.len();
        // The editor keeps the link draft when a chapter boundary scrolls it out of view.
        if from_boundary && self.menu == Menu::None && activate && next && t.body.read(cx).focused_boundary(w) == Some(true) {
            self.turn_with_link(true, w, cx);
        } else {
            if self.menu != Menu::Writer || t.dialog != Dialog::Link
                || t.inline.links.cursor.is_some() || t.inline.address.read(cx).marked_range.is_some() { return false; }
            let first = t.inline.address.focus_handle(cx).is_focused(w);
            let last = self.option_target(w).is_some_and(|(id, _)| id == "link-close");
            let footer = match self.keys.page_focus(w) {
                Some(ElementId::NamedInteger(id, i)) if id == "write-next" => Some(i != 0),
                _ => None,
            };
            if activate && let Some(forward) = footer {
                self.turn_with_link(forward, w, cx);
            } else if key.key != "tab" || key.modifiers.platform || key.modifiers.control || key.modifiers.alt {
                return false;
            } else if reverse && first {
                self.close_writer_prompt(w, cx);
                if next {
                    self.studio_mut().inline.links.resume_on_turn = true;
                    self.studio().body.update(cx, |m, cx| m.focus_boundary(true, w, cx));
                }
            } else if !reverse && last {
                if prev || next { self.focus_tool_control(("write-next", usize::from(!prev)).into(), w, cx); }
                else {
                    self.close_writer_prompt(w, cx);
                    self.writer_panel_tab(false, w, cx);
                }
            } else if let Some(forward) = footer {
                if reverse && forward != prev { self.focus_popup_option("link-close", w, cx); }
                else if reverse || !forward && next { self.focus_tool_control(("write-next", usize::from(!reverse)).into(), w, cx); }
                else {
                    self.dismiss_tool_menu(w, cx);
                    self.focus_tool_control(("write-next", usize::from(forward)).into(), w, cx);
                    self.writer_panel_tab(false, w, cx);
                }
            } else { return false; }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn turn_with_link(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Menu::Writer { self.dismiss_tool_menu(w, cx); }
        self.writer_turn(forward, w, cx);
        self.writer_prompt(Dialog::Link, w, cx);
        self.studio_mut().toolbar.take();
        self.studio().inline.address.focus_handle(cx).focus(w, cx);
    }

    fn choose_destination(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let input = &mut self.studio_mut().inline;
        if i > input.links.targets.len() { return; }
        input.address.update(cx, |v, cx| v.set("", w, cx));
        input.links.selected = i;
        input.links.cursor = None;
        input.links.focus.focus(w, cx);
        cx.notify();
    }

    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools::writer) fn link_report(&self, cx: &App) -> serde_json::Value {
        let input = &self.studio().inline;
        json!([input.address.read(cx).content.as_ref(), input.links.selected,
            input.links.cursor, input.links.targets.len()])
    }

    #[cfg(feature = "visual-checks")]
    pub(in crate::work::tools::writer) fn link_target_for_test(&mut self, chapter: usize, path: &[usize], w: &mut Window, cx: &mut Context<Self>) {
        let options = &self.studio().inline.links;
        let index = options.targets.iter().position(|target| target.chapter == chapter && target.path == path);
        self.choose_destination(index.expect("missing link target") + 1, w, cx);
    }

    pub(in crate::work::tools::writer) fn save_link(&mut self, remove: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        let input = &t.inline;
        let href = if remove { String::new() } else { input.address.read(cx).content.trim().to_owned() };
        let target = input.links.selected.checked_sub(1).filter(|_| !remove && href.is_empty())
            .and_then(|i| input.links.targets.get(i));
        if !remove && target.is_none() && !crate::writer::valid_link(&href) {
            self.message("https://, http://, mailto: 또는 책 안의 장을 선택하세요.", cx);
            return;
        }
        let r = t.body.read(cx).range();
        if remove && r.is_empty() && t.session.as_ref().is_none_or(|s| s.flow.marked(r.start, "link").is_none()) {
            self.close_writer_prompt(w, cx);
            return;
        }
        let dest = target.map(|item| (item.chapter, item.path.clone()));
        let display = target.map_or_else(String::new, |item| item.title.clone());
        self.writer_edit(w, cx, |s, r| s.set_link(r, dest, href, display));
    }

    pub(super) fn author_link_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let input = &mut self.studio_mut().inline;
        let options = &mut input.links;
        let key = e.keystroke.key.as_str();
        if options.focus.is_focused(w) {
            let end = options.targets.len();
            let i = options.cursor.unwrap_or(options.selected);
            match key {
                "enter" | "space" if !e.is_held => {
                    if options.cursor.is_some() { self.choose_destination(i, w, cx); }
                    else { options.highlight(i, w, cx); }
                }
                "escape" if options.cursor.is_some() => options.cursor = None,
                "down" => options.highlight((i + 1).min(end), w, cx),
                "up" => options.highlight(i.saturating_sub(1), w, cx),
                "home" => options.highlight(0, w, cx),
                "end" => options.highlight(end, w, cx),
                _ => return false,
            }
        } else if input.address.focus_handle(cx).is_focused(w) && key == "enter" && !e.is_held {
            self.save_link(false, w, cx);
        } else { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn sync_link(&mut self, w: &Window, cx: &App) {
        let input = &mut self.studio_mut().inline;
        if !input.address.read(cx).content.is_empty() { input.links.selected = 0; }
        if !input.links.focus.is_focused(w) { input.links.cursor = None; }
    }

    fn author_link_options(&self, rect: Bounds<Pixels>, line_h: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let options = &self.studio().inline.links;
        let count = options.targets.len() + 1;
        let height = px((count as f32 * line_h + 12.).min(250.));
        let width = (rect.size.width - px(32.)).clamp(px(140.), px(330.));
        let below = px(self.height - 10.) - rect.bottom();
        let above = rect.top() - px(10.);
        let h = height.min(below.max(above));
        let top = if below >= height || below >= above { rect.bottom() - px(12.) } else { rect.top() - h + px(12.) };
        let rows = uniform_list("writer-link-destinations", count, cx.processor(move |d, range: Range<usize>, _, cx| {
            let options = &d.studio().inline.links;
            range.map(|i| {
                let selected = options.selected == i;
                row().id(("destination", i)).w_full().h(px(line_h)).rounded(px(6.)).gap(px(6.)).px(px(8.))
                    .cursor_pointer().when(options.cursor == Some(i), |n| n.bg(rgb(c.tint)))
                    .hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint)))
                    .child(line(options.label(i).to_owned(), 12., 480., if selected { c.accent } else { c.ink }).flex_1().min_w_0())
                    .when(selected, |n| n.child(icon("Check", 13., c.accent)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                        s.choose_destination(i, w, cx);
                        cx.stop_propagation();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().smooth_scroll(&options.scroll);
        col().absolute().left(rect.left() + px(16.)).top(top).w(width).h(h).p(px(5.)).rounded(px(9.))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).occlude().child(rows)
    }

    pub(in crate::work::tools::writer) fn link_window(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let input = &t.inline;
        let options = &input.links;
        let body = t.body.read(cx);
        let stage = self.content_bounds(body.tool_stage());
        let at = body.range().start;
        let block = t.session.as_ref().is_some_and(|s| s.flow.marked(at, "link").is_none()
            && s.flow.marked(at, "audioRange").is_none());
        let anchor = body.link_anchor(block).map(|r| self.content_bounds(r)).unwrap_or(stage);
        let h = Options::row_height();
        let action_h = 32_f32.max(interface::size(12.) * 1.4 + 14.);
        let close = 29_f32.max(interface::size(10.) + 14.);
        let compact = stage.size.width.min(px(492.)) < px(interface::size(172.) + 148.);
        let buttons_h = action_h.max(close);
        let height = 38. + h + if compact { buttons_h + h + 6. } else { buttons_h.max(h) };
        let rect = surface::place(stage, anchor, 476., height).filter(|r| r.size.height >= px(height) && r.size.width >= px(235.))
            .or_else(|| surface::place(stage, stage, 476., height).filter(|r| r.size.height >= px(height) && r.size.width >= px(235.)))
            .unwrap_or_else(|| {
                let width = (self.width - 36.).min(476.);
                Bounds::new(point(px((self.width - width) * 0.5), px((self.height - height) * 0.5)), size(px(width), px(height)))
            });
        let field = |focused: bool| row().h(px(h)).gap(px(6.)).px(px(11.)).rounded(px(7.))
            .border_1().border_color(rgb(c.edge)).bg(rgb(c.card))
            .when(focused, |n| n.shadow(crate::style::choice_ring(c, false, true)));
        let address = field(input.address.focus_handle(cx).is_focused(w)).w_full().flex_none()
            .text_size(px(interface::size(13.))).child(input.address.clone());
        let pick = field(false).min_w_0()
            .when(compact, |n| n.w_full()).when(!compact, |n| n.flex_1())
            .child(line(options.label(options.selected).to_owned(), 13., 450., c.ink).min_w_0().flex_1())
            .child(icon("ChevronDown", 14., c.muted));
        let pick = keyboard::click_with_focus(pick, "link-select".into(), Some(&options.focus), cx, |s, w, cx| {
            let f = &mut s.studio_mut().inline.links;
            f.focus.focus(w, cx);
            if let Some(i) = f.cursor { s.choose_destination(i, w, cx); } else { f.highlight(f.selected, w, cx); }
        }).hover(move |n| n.border_color(rgb(c.muted)));
        let action = |text| center().flex_none().h(px(action_h)).px(px(11.)).rounded(px(7.)).border_1().border_color(rgb(c.line))
            .child(label(text, 12., 470., c.ink));
        let controls = row().w_full().gap(px(6.)).flex_wrap()
            .child(pick).when(compact, |n| n.child(grow()))
            .child(button(action("적용"), "link-apply", c, cx, |s, w, cx| s.save_link(false, w, cx)))
            .child(button(action("링크 제거"), "link-remove", c, cx, |s, w, cx| s.save_link(true, w, cx)))
            .child(explain(button(center().size(px(close)).rounded(px(5.)).child(icon("X", interface::size(12.), c.ink)), "link-close", c, cx,
                Self::close_writer_prompt), interface::tr("닫기").to_owned(), c));
        let panel = surface::shell(c, rect).p(px(15.)).gap(px(6.)).child(address).child(controls)
            .on_mouse_down_out(cx.listener(|s, _, w, cx| {
                if s.menu == Menu::Writer && s.studio().dialog == Dialog::Link && s.studio().inline.links.cursor.is_none() {
                    s.close_writer_prompt(w, cx);
                }
            }));
        let mut layer = div().absolute().top_0().left_0().size_full().child(self.keys.wrap_dialog(panel));
        if options.cursor.is_some() {
            let dismiss = div().absolute().top_0().left_0().size_full().occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, _, cx| {
                    s.studio_mut().inline.links.cursor = None;
                    cx.stop_propagation();
                    cx.notify();
                }));
            layer = layer.child(dismiss).child(self.author_link_options(rect, h, cx));
        }
        layer
    }
}
