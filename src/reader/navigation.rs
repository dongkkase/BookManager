use super::*;
use gpui::Focusable;
use std::ops::Range;

const TOC_HEIGHT: f32 = 40.;

// Keep both tab boundaries and the focused chapter with its neighbours even
// when the scroll keys move the viewport thousands of rows away.
fn chapter_ranges(count: usize, viewport: f32, offset: f32, focus: Option<usize>) -> [Range<usize>; 4] {
    let first = ((-offset / TOC_HEIGHT).floor() as usize).min(count.saturating_sub(1));
    let end = (first + (viewport / TOC_HEIGHT).ceil() as usize + 6).min(count);
    let mut ranges = [
        0..count.min(1),
        first.saturating_sub(5)..end,
        focus.filter(|&i| i < count).map_or(0..0, |i| i.saturating_sub(1)..(i + 2).min(count)),
        count.saturating_sub(1)..count,
    ];
    ranges.sort_unstable_by_key(|r| r.start);
    let mut previous = 0;
    for range in &mut ranges {
        range.start = range.start.max(previous);
        range.end = range.end.max(previous);
        previous = range.end;
    }
    ranges
}

fn empty(message: &'static str) -> Div {
    center().w_full().min_h(px(120.)).flex_none()
        .child(label(message, 12., 400., chrome().muted).whitespace_normal().text_center())
}

fn page_label(page: usize, selected: f32) -> Div {
    let c = chrome();
    label(format!("{}p", page + 1), 11., 400. + 250. * selected, mix(c.muted, c.accent, selected)).flex_none()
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
            .pl(px(9.)).pr(px(5.))
            .child(TextInput::padded(&self.search, row().h_full().flex_1().min_w_0()));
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
        let title = chrome_type(14., 700., c.ink).ellipsis(name.clone(), 18.9).w_full();
        let main = col().flex_1().min_w_0().min_h(px(96.)).gap(px(7.))
            .child(title_hint(title.id("navigation-title"), name, c))
            .child(chrome_type(12., 400., c.muted).ellipsis(author, 17.).w_full())
            .child(input);
        let key = Button::Panel("close-panel", 0);
        let hover = key.amount(self);
        let close = center().size_full().rounded(c.round(8.)).bg(rgb(mix(c.soft, c.hover, hover)))
            .child(icon("ReaderXmark", 15., mix(c.muted, c.ink, hover)));
        row().w_full().items_start().relative().flex_none().pt(px(20.)).pb(px(18.)).pl(px(18.)).pr(px(48.)).gap(px(16.))
            .border_b_1().border_color(rgb(c.line)).child(cover).child(main)
            .child(at(299., 12., 28., 28.).child(title_hint(key.watch(tap(cx, "close-panel", Action::CloseSide(self.sides.navigation), close), cx), "닫기", c)))
    }

    fn navigation_tabs(&self, panel: Panel, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let mut tabs = row().w_full().flex_none().min_h(px(36.)).items_stretch().bg(rgb(c.soft))
            .rounded(c.round(9.)).p(px(3.)).gap(px(2.));
        for (i, (tab, name)) in [(Panel::Contents, "목차"), (Panel::Highlights, "하이라이트"), (Panel::Find, "검색결과")]
            .into_iter().enumerate() {
            let key = Button::Panel("nav-tab", i);
            let selected = self.chrome_motion.buttons.selection("nav-tab", i, panel == tab, w);
            let ink = mix(mix(c.muted, c.ink, key.amount(self)), c.accent, selected);
            let tab_view = center().flex_1().min_w_0().min_h(px(30.)).py(px(3.)).rounded(c.round(7.))
                .when(i > 0, |n| n.ml(px(-1.)))
                .when(selected > 0., |n| {
                    let mut shadows = c.card_shadow();
                    for layer in &mut shadows { layer.color = layer.color.opacity(selected); }
                    n.bg(rgb(mix(c.soft, c.card, selected))).shadow(shadows)
                })
                .child(label(panel_text(name), 12., 600., ink).text_center().whitespace_normal());
            let target = Controls::rounded_target(tab_view, ("nav-tab", i), 10., cx);
            // The negative margin belongs to the button inside each equal grid cell.
            tabs = tabs.child(row().flex_1().min_w_0().items_stretch()
                .child(key.watch(activate(target, Action::NavTab(tab), cx), cx)));
        }
        div().w_full().flex_none().px(px(14.)).child(tabs)
    }


    pub(super) fn navigation(&self, panel: Panel, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        // Text and EPUB searches replace the rows in a single browser update.
        // Keep the loading placeholder from scrolling the shared list to zero
        // while the native worker collects the replacement rows.
        let loading = panel == Panel::Find && self.finding && self.session.reflowable();
        let scrollable = !loading && self.sides.left.max_offset().y > px(0.);
        let right = if scrollable { 24. } else { 14. };
        // The browser includes the last row's 6px margin in the scroll extent.
        let rows = match panel {
            Panel::Highlights => !self.session.highlights.is_empty(),
            Panel::Bookmarks => !self.session.marks.is_empty(),
            Panel::Find => !self.finding && !self.results.is_empty(),
            _ => false,
        };
        let mut list = col().id("nav-list").w_full().flex_1().min_h_0().pl(px(14.))
            .pr(px(right)).pb(px(if rows { 20. } else { 14. })).when(rows, |n| n.gap(px(6.)))
            .overflow_y_scroll().when(!loading, |n| n.smooth_scroll(&self.sides.left));
        match panel {
            Panel::Contents => {
                let count = self.meta.toc.len();
                let outlined = self.sides.focused_chapter.filter(|&i| i < count
                    && crate::keyboard::was_focus_visible(("nav-entry", i), w));
                if count == 0 { list = list.child(empty("목차가 없습니다.")); }
                let current = self.meta.toc.iter().enumerate().filter(|(_, c)| c.page <= self.page)
                    .max_by_key(|(_, c)| c.page).or_else(|| self.meta.toc.iter().enumerate().min_by_key(|(_, c)| c.page))
                    .map_or(0, |(i, _)| i);
                let h = TOC_HEIGHT;
                let viewport = f32::from(self.sides.left.bounds().size.height);
                let ranges = chapter_ranges(count, viewport.max(self.viewport.h),
                    self.sides.left.offset().y.into(), self.sides.focused_chapter);
                let mut next = 0;
                for i in ranges.into_iter().flatten() {
                    if i > next {
                        list = list.child(div().flex_none().h(px((i - next) as f32 * h)));
                    }
                    next = i + 1;
                    let chapter = &self.meta.toc[i];
                    let selected = self.chrome_motion.buttons.selection("chapter", i, i == current, w);
                    let title = chrome_type(13., 400. + 250. * selected, mix(c.ink, c.accent, selected))
                        .ellipsis(chapter.title.clone(), 19.).flex_1();
                    let key = Button::Panel("nav-entry", i);
                    let hover = key.amount(self);
                    let item = row().w_full().h(px(h)).flex_none().pl(px(8. + 14. * chapter.depth.min(12) as f32))
                        .pr(px(8.)).gap(px(8.)).rounded(c.round(8.))
                        .when(hover > 0. || selected > 0., |n| n.bg(rgb(mix(mix(c.card, c.hover, hover), c.tint, selected))))
                        .child(title).child(page_label(chapter.page, selected));
                    let target = Controls::focus_target(item, ("nav-entry", i), false, cx);
                    list = list.child(key.watch(activate(target, Action::Page(chapter.page), cx), cx));
                }
                // Draw the outline after all rows so the current chapter and
                // hover backgrounds cannot cover the next row's focus edge.
                if !crate::keyboard::is_passive() && let Some(i) = outlined {
                    let radius = f32::from(c.round(8.));
                    list = list.child(gpui::canvas(|_, _, _| (), move |rect, _, w, _| {
                        paint_focus(w, rect.inset(px(-3.)), c.accent, 2., if radius > 0. { radius + 3. } else { 0. });
                    }).absolute().top(px(i as f32 * h)).h(px(h)).left(px(14.)).right(px(right)));
                }
            }
            Panel::Highlights | Panel::Bookmarks => {
                let high = panel == Panel::Highlights;
                let marks = if high { &self.session.highlights } else { &self.session.marks };
                if marks.is_empty() {
                    list = list.child(empty(if high { "하이라이트가 없습니다." } else { "저장된 책갈피가 없습니다." }));
                }
                let mut snippets = self.sides.snippets.borrow_mut();
                if high {
                    snippets.prepare(snippets::List::Highlights { notes: self.notes_version, generation: self.generation }, scrollable);
                }
                let mut edge = 0.;
                for (i, m) in marks.iter().enumerate() {
                    let item = row().flex_1().min_w_0().min_h(px(40.)).px(px(8.)).py(px(7.)).gap(px(8.)).rounded(c.round(8.));
                    let item = if high {
                        let indicator = match m.color {
                            crate::notes::UNDERLINE => center().size(px(14.)).child(icon("ReaderUnderline", 14., c.ink)),
                            crate::notes::STRIKE => center().size(px(14.)).child(icon("ReaderStrikethrough", 14., c.ink)),
                            _ => {
                                let color = MARKS.get(m.marker_color.unwrap_or(m.color)).copied().unwrap_or(MARKS[0]);
                                center().size(px(12.)).rounded_full().bg(rgb(color)).border_1().border_color(rgb(c.card))
                                    .shadow(vec![outline_ring(c.line, 1.)])
                            }
                        };
                        let (body, height) = snippets.highlight(i, m, scrollable, &mut edge, w);
                        let y = if matches!(m.color, crate::notes::UNDERLINE | crate::notes::STRIKE) { 2. } else { 4. };
                        item.h(px(height - 18.)).child(body.child(indicator.absolute().left_0().top(px(y))))
                    } else {
                        let text = m.extra.get("snippet").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(&m.text);
                        item.child(excerpt(text.replace('\n', " ")))
                    };
                    let item = item.child(page_label(m.page_index, 0.));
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
                        .rounded(c.round(9.)).p(px(8.)).gap(px(4.))
                        .child(key.watch(tap(cx, ("nav-entry", i), Action::SelectMark(high, i), item), cx))
                        .child(div().w(px(30.)).flex_none().child(title_hint(delete, panel_text("삭제"), c))));
                }
            }
            Panel::Find if self.finding => list = list.child(empty(panel_text("검색 중..."))),
            Panel::Find if self.results.is_empty() => list = list.child(empty(panel_text("검색 결과가 없습니다."))),
            Panel::Find => {
                let mut snippets = self.sides.snippets.borrow_mut();
                snippets.prepare(snippets::List::Results(self.query_id), scrollable);
                let mut edge = 0.;
                for (i, hit) in self.results.iter().enumerate() {
                    let (body, height) = snippets.row(i, hit, &self.submitted, scrollable, &mut edge, w);
                    let item = row().w_full().flex_none().h(px(height)).border_1().border_color(rgb(c.line))
                        .rounded(c.round(9.)).p(px(8.)).gap(px(8.))
                        .child(body).child(page_label(hit.page, 0.));
                    let key = Button::Panel("nav-entry", i);
                    let item = item.bg(rgb(mix(c.card, c.hover, key.amount(self))));
                    let target = Controls::bordered_target(item, ("nav-entry", i), 9., cx);
                    list = list.child(key.watch(activate(target, Action::Result(i), cx), cx));
                }
            }
            _ => {}
        }
        col().size_full().gap(px(12.)).border_r_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .child(self.navigation_header(w, cx)).child(self.navigation_tabs(panel, w, cx))
            .child(if loading {
                list.into_any_element()
            } else {
                self.scrolling_section(list, panel, cx).min_h_0().into_any_element()
            })
    }
}

#[test]
fn virtual_chapters_keep_tab_neighbours_and_edges_without_duplicate_rows() {
    let rows = |n, y, focus| chapter_ranges(n, 640., y, focus).into_iter().flatten().collect::<Vec<_>>();
    assert!(rows(0, 0., Some(0)).is_empty());
    assert_eq!(rows(3, 0., Some(2)), [0, 1, 2]);
    for (y, focus) in [(-68000., 1), (-2680., 67), (0., 1718), (-1200., 800)] {
        let drawn = rows(1720, y, Some(focus));
        assert_eq!(drawn.first(), Some(&0));
        assert_eq!(drawn.last(), Some(&1719));
        assert!(drawn.windows(2).all(|w| w[0] < w[1]));
        assert!(drawn.windows(3).any(|w| w == [focus - 1, focus, focus + 1]));
        assert!(drawn.contains(&((-y / TOC_HEIGHT) as usize)));
        assert!(drawn.len() <= 32);
    }
}
