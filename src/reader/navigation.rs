use super::*;
use gpui::Focusable;
use std::ops::Range;

const TOC_HEIGHT: f32 = 40.;

fn visible(count: usize, height: f32, viewport: f32, offset: f32) -> Range<usize> {
    let first = ((-offset / height).floor() as usize).min(count.saturating_sub(1));
    first.saturating_sub(5)..(first + (viewport / height).ceil() as usize + 6).min(count)
}

fn empty(message: &'static str) -> Div {
    center().w_full().min_h(px(120.)).flex_none()
        .child(label(message, 12., 400., chrome().muted).whitespace_normal().text_center())
}

fn page_label(page: usize, active: bool) -> Div {
    let c = chrome();
    label(format!("{}p", page + 1), 11., if active { 650. } else { 400. }, if active { c.accent } else { c.muted }).flex_none()
}

fn excerpt(text: String) -> Div {
    let leading = crate::interface::size(13.) * 1.45;
    text_style(13., 400., chrome().ink).flex_1().min_w_0().line_height(px(leading))
        .line_clamp(2).text_ellipsis().whitespace_normal().max_h(px(2. * leading)).overflow_hidden().child(text)
}

impl Reader {
    fn navigation_header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let mut cover = center().w(px(74.)).h(px(96.)).flex_none().rounded(c.round(6.)).bg(rgb(c.soft)).shadow(c.card_shadow())
            .border_1().border_color(rgb(c.line)).overflow_hidden();
        if let Some(art) = &self.navigation_art {
            cover = cover.child(img(art.clone()).size_full().rounded(c.round(6.)).object_fit(ObjectFit::Cover));
        } else if self.count() > 0 && self.session.kind == "comic" && let Some(t) = self.cache.get(&self.thumbnail(0)) {
            cover = cover.child(img(t.image.clone()).size_full().rounded(c.round(6.)).object_fit(ObjectFit::Cover));
        } else if let Some(art) = self.navigation_placeholder.picture(false) {
            cover = cover.bg(crate::shelves::placeholder::surface(c))
                .child(img(art).size(px(72.)).flex_none().object_fit(ObjectFit::Contain));
        } else {
            cover = cover.child(icon("BookOpen", 36., c.accent));
        }
        let focus = self.search.focus_handle(cx).is_focused(w);
        let mut input = row().group("reader-search").w_full().h(px(crate::interface::row_height(30.))).flex_none().rounded(c.round(8.))
            .border_1().border_color(rgb(if focus { c.accent } else { c.line })).bg(rgb(c.bg))
            .when(focus, |n| n.shadow(vec![outline_ring(c.accent, 3.), outline_ring(c.tint, 1.)]))
            .pl(px(9.)).pr(px(5.)).child(self.search.clone());
        if !self.search.read(cx).content.is_empty() {
            let clear = center().id("clear-reader-search").size(px(20.)).flex_none().cursor_pointer()
                .when(!focus, |n| n.opacity(0.).group_hover("reader-search", |n| n.opacity(1.)))
                .child(icon("ToolXmark", 11., if c.dark { c.accent } else { 0x2b5eac }))
                .on_mouse_down(MouseButton::Left, |_, w, cx| { w.prevent_default(); cx.stop_propagation(); })
                .on_click(cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    if s.search.read(cx).marked_range.is_some() { return; }
                    s.search.update(cx, |field, cx| field.set("", w, cx));
                    s.search.focus_handle(cx).focus(w, cx);
                    // As with typing, keep the previous results until the form is submitted.
                    cx.notify();
                }));
            input = input.child(title_hint(clear, "검색어 지우기", c));
        }
        let author = if self.author.is_empty() { " ".to_string() } else { self.author.clone() };
        let name = self.session.name();
        let title = line(name.clone(), 14., 700., c.ink).w_full().line_height(px(crate::interface::size(18.9)));
        let main = col().flex_1().min_w_0().min_h(px(96.)).gap(px(7.))
            .child(title_hint(title.id("navigation-title"), name, c))
            .child(line(author, 12., 400., c.muted).w_full().line_height(px(crate::interface::size(17.))))
            .child(input);
        let key = Button::Panel("close-panel", 0);
        let hover = key.amount(self);
        let close = center().size_full().rounded(c.round(8.)).bg(rgb(mix(c.soft, c.hover, hover)))
            .child(icon("ReaderXmark", 15., mix(c.muted, c.ink, hover)));
        row().w_full().items_start().relative().flex_none().pt(px(20.)).pb(px(18.)).pl(px(18.)).pr(px(48.)).gap(px(16.))
            .border_b_1().border_color(rgb(c.line)).child(cover).child(main)
            .child(at(299., 12., 28., 28.).child(title_hint(key.watch(tap(cx, "close-panel", Action::CloseSide(self.sides.navigation), close), cx), "닫기", c)))
    }

    fn navigation_tabs(&self, panel: Panel, cx: &Context<Self>) -> Div {
        let c = chrome();
        let mut tabs = row().w_full().flex_none().min_h(px(36.)).items_stretch().bg(rgb(c.soft))
            .rounded(c.round(9.)).p(px(3.)).gap(px(2.));
        for (i, (tab, name)) in [(Panel::Contents, "목차"), (Panel::Highlights, "하이라이트"), (Panel::Find, "검색결과")]
            .into_iter().enumerate() {
            let active = panel == tab;
            let tab_view = center().flex_1().min_w_0().min_h(px(30.)).py(px(3.)).rounded(c.round(7.)).group("nav-tab")
                .when(active, |n| n.bg(rgb(c.card)).shadow(c.card_shadow()))
                .child(label(panel_text(name), 12., 600., if active { c.accent } else { c.muted }).text_center().whitespace_normal()
                    .when(!active, |n| n.group_hover("nav-tab", move |n| n.text_color(rgb(c.ink)))));
            tabs = tabs.child(tap(cx, ("nav-tab", i), Action::NavTab(tab), tab_view));
        }
        div().w_full().flex_none().px(px(14.)).child(tabs)
    }


    pub(in crate::reader) fn chapter_key(&self, key: &str, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let count = self.meta.toc.len();
        if count == 0 { return false; }
        let h = TOC_HEIGHT;
        let height = f32::from(self.sides.left.bounds().size.height);
        let step = ((height / h).floor() as usize).saturating_sub(1).max(1);
        let index = self.controls.index(w);
        let next = match self.controls.current(w).map(|v| v.0) {
            Some("nav-tab") if key == "tab" && !reverse && index == Some(2) => 0,
            Some("nav-entry") => {
                let i = index.unwrap_or_default();
                match key {
                    "tab" if reverse && i > 0 => i - 1,
                    "tab" if !reverse && i + 1 < count => i + 1,
                    "home" => 0,
                    "end" => count - 1,
                    "up" => i.saturating_sub(1),
                    "down" => (i + 1).min(count - 1),
                    "pageup" => i.saturating_sub(step),
                    "pagedown" => (i + step).min(count - 1),
                    _ => return false,
                }
            }
            _ => return false,
        };
        let top = next as f32 * h;
        let offset = -f32::from(self.sides.left.offset().y);
        let target = offset.clamp((top + h - height).min(top), top);
        self.sides.left.set_offset(point(px(0.), px(-target)));
        if self.controls.indexed_bounds("nav-entry", next).is_some() {
            self.controls.focus_index("nav-entry", next, w, cx);
        } else {
            // Off-screen rows get a focus handle on the first frame after the scroll.
            cx.on_next_frame(w, move |s, w, cx| {
                if s.panel == Panel::Contents { s.controls.focus_index("nav-entry", next, w, cx); }
            });
        }
        cx.notify();
        true
    }

    pub(super) fn navigation(&self, panel: Panel, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let scrollable = self.sides.left.max_offset().y > px(0.);
        let mut list = col().id("nav-list").w_full().flex_1().min_h_0().pl(px(14.))
            .pr(px(if scrollable { 24. } else { 14. })).pb(px(14.))
            .overflow_y_scroll().track_scroll(&self.sides.left);
        match panel {
            Panel::Contents => {
                let count = self.meta.toc.len();
                if count == 0 { list = list.child(empty("목차가 없습니다.")); }
                let current = self.meta.toc.iter().enumerate().filter(|(_, c)| c.page <= self.page)
                    .max_by_key(|(_, c)| c.page).or_else(|| self.meta.toc.iter().enumerate().min_by_key(|(_, c)| c.page))
                    .map_or(0, |(i, _)| i);
                let h = TOC_HEIGHT;
                let viewport = f32::from(self.sides.left.bounds().size.height);
                let range = visible(count, h, viewport.max(self.viewport.h), self.sides.left.offset().y.into());
                if range.start != 0 {
                    list = list.child(div().flex_none().h(px(range.start as f32 * h)));
                }
                for i in range.clone() {
                    let chapter = &self.meta.toc[i];
                    let active = i == current;
                    let title = line(chapter.title.clone(), 13., if active { 650. } else { 400. },
                        if active { c.accent } else { c.ink }).flex_1();
                    let item = row().w_full().h(px(h)).flex_none().pl(px(8. + 14. * chapter.depth.min(12) as f32))
                        .pr(px(8.)).gap(px(8.)).rounded(c.round(8.)).when(active, |n| n.bg(rgb(c.tint)))
                        .child(title).child(page_label(chapter.page, active));
                    let key = Button::Panel("nav-entry", i);
                    let item = item.when(!active, |n| n.bg(rgb(mix(c.card, c.hover, key.amount(self)))));
                    list = list.child(key.watch(tap(cx, ("nav-entry", i), Action::Page(chapter.page), item), cx));
                }
                if range.end < count {
                    list = list.child(div().flex_none().h(px((count - range.end) as f32 * h)));
                }
            }
            Panel::Highlights | Panel::Bookmarks => {
                let high = panel == Panel::Highlights;
                let marks = if high { &self.session.highlights } else { &self.session.marks };
                if marks.is_empty() {
                    list = list.child(empty(if high { "하이라이트가 없습니다." } else { "저장된 책갈피가 없습니다." }));
                }
                for (i, m) in marks.iter().enumerate() {
                    let mut item = row().flex_1().min_w_0().min_h(px(40.)).px(px(8.)).py(px(7.)).gap(px(6.)).rounded(c.round(8.));
                    if high {
                        let indicator = match m.color {
                            crate::notes::UNDERLINE => center().size(px(14.)).child(icon("ReaderUnderline", 14., c.ink)),
                            crate::notes::STRIKE => center().size(px(14.)).child(icon("ReaderStrikethrough", 14., c.ink)),
                            _ => {
                                let color = MARKS.get(m.marker_color.unwrap_or(m.color)).copied().unwrap_or(MARKS[0]);
                                center().size(px(12.)).rounded_full().bg(rgb(color)).border_1().border_color(rgb(c.card))
                                    .shadow(vec![outline_ring(c.line, 1.)])
                            }
                        };
                        item = item.child(indicator.flex_none());
                    }
                    let text = m.extra.get("snippet").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(&m.text);
                    let item = item.child(excerpt(text.replace('\n', " "))).child(page_label(m.page_index, false));
                    let key = Button::Panel("nav-entry", i);
                    let item = item.bg(rgb(mix(c.card, c.hover, key.amount(self))));
                    let remove_key = Button::Panel("remove", i);
                    let hover = remove_key.amount(self);
                    let remove = center().size(px(28.)).flex_none().border_1().border_color(rgb(mix(c.line, c.danger, hover)))
                        .bg(rgb(mix(c.card, c.danger, hover))).rounded(c.round(5.))
                        .child(icon("ReaderXmark", 14., mix(c.ink, WHITE, hover)));
                    let target = Controls::bordered_target(remove, ("remove", i), 5., cx);
                    let delete = remove_key.watch(activate(target, Action::RemoveMark(high, i), cx), cx);
                    list = list.child(row().w_full().flex_none().border_1().border_color(rgb(c.line))
                        .rounded(c.round(9.)).p(px(8.)).gap(px(4.)).mb(px(6.))
                        .child(key.watch(tap(cx, ("nav-entry", i), Action::SelectMark(high, i), item), cx))
                        .child(div().w(px(30.)).flex_none().child(title_hint(delete, panel_text("삭제"), c))));
                }
            }
            Panel::Find if self.finding => list = list.child(empty(panel_text("검색 중..."))),
            Panel::Find if self.results.is_empty() => list = list.child(empty(panel_text("검색 결과가 없습니다."))),
            Panel::Find => {
                let mut snippets = self.sides.snippets.borrow_mut();
                snippets.prepare(self.query_id, scrollable);
                let mut edge = 0.;
                for (i, hit) in self.results.iter().enumerate() {
                    let (body, height) = snippets.row(i, hit, &self.submitted, scrollable, &mut edge, w);
                    let item = row().w_full().flex_none().h(px(height)).mb(px(6.)).border_1().border_color(rgb(c.line))
                        .rounded(c.round(9.)).p(px(8.)).gap(px(8.))
                        .child(body).child(page_label(hit.page, false));
                    let key = Button::Panel("nav-entry", i);
                    let item = item.bg(rgb(mix(c.card, c.hover, key.amount(self))));
                    let target = Controls::bordered_target(item, ("nav-entry", i), 9., cx);
                    list = list.child(key.watch(activate(target, Action::Result(i), cx), cx));
                }
            }
            _ => {}
        }
        col().size_full().gap(px(12.)).border_r_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .child(self.navigation_header(w, cx)).child(self.navigation_tabs(panel, cx))
            .child(self.scrolling_section(list, panel, cx).min_h_0())
    }
}
