use super::*;
use super::tags::{BookTags, Counts, LABELS, category_label};
use crate::shell::BarButton;
use crate::style::SelectionHighlight as Highlight;

fn caption(text: &str, points: f32, weight: f32, ink: u32, w: &Window) -> Div {
    let face = Lettering::listing(points, weight, ink);
    shaped_caption(face.shape(text, w), leading(face.size, 1.25))
}

fn tag_label(face: Lettering, text: &str, w: &Window) -> (Div, Pixels) {
    // CSS nowrap collapses ordinary spaces but preserves non-breaking spaces.
    let mut label = String::with_capacity(text.len());
    for part in text.split_ascii_whitespace() {
        if !label.is_empty() { label.push(' '); }
        label.push_str(part);
    }
    let width = face.shape(&label, w).width;
    (face.ellipsis(label, leading(face.size, 1.25)).w(width), width)
}

// At large font sizes a row can be 29.25px. Snap successive row edges
// rather than losing the fraction separately on every wrapped line.
fn tag_heights(width: Pixels, gap: Pixels, line: f32, scale: f32) -> impl FnMut(Pixels) -> Pixels {
    let mut edge = 0.;
    let mut height = px(0.);
    let mut x = px(0.);
    move |item| {
        if x == px(0.) || x + item > width {
            height = px(snapped_height(&mut edge, line, scale));
            x = px(0.);
        }
        x += item + gap;
        height
    }
}

fn tag_button(kind: &'static str, id: usize) -> BarButton {
    BarButton::Context(Menu::Genres, kind, id)
}

#[derive(Default)]
pub(super) struct Highlights {
    any: Highlight,
    by_name: Highlight,
    categories: [Highlight; LABELS.len()],
    values: Vec<Highlight>,
}

impl tags::Panel {
    pub(super) fn reset_value_highlights(&mut self) {
        self.highlights.values.clear();
    }

    fn update_highlights(&mut self, reduced: bool, w: &Window) {
        let state = &mut self.highlights;
        state.any.update(self.draft.any, reduced, w);
        state.by_name.update(self.order == 1, reduced, w);
        for (i, highlight) in state.categories.iter_mut().enumerate() {
            if self.matches[i].is_empty() {
                *highlight = Highlight::default();
            } else {
                highlight.update(self.category == i, reduced, w);
            }
        }
        // Only the displayed page needs transition state. A new result order
        // starts at its actual selection, without inheriting the previous rows.
        let hits = &self.matches[self.category];
        let selected = self.draft.selected.iter().filter(|tag| tag.category == self.category)
            .map(|tag| tag.normalized.as_str()).collect::<std::collections::HashSet<_>>();
        state.values.resize_with(hits.len().min(self.shown), Highlight::default);
        for (&id, highlight) in hits.iter().zip(&mut state.values) {
            let tag = &self.catalog.values[self.category][id].0;
            highlight.update(selected.contains(tag.normalized.as_str()), reduced, w);
        }
    }
}

impl Desk {
    pub fn open_tags(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let length = self.lib.registered().len();
        let revision = self.lib.catalog_revision;
        self.find.tags.open(self.browser.tags.clone(), revision, length);
        self.menu = Menu::Genres;
        let waiting = self.find.tags.waiting;
        self.tag_text.update(cx, |t, cx| {
            t.set_read_only(waiting);
            t.reset(w, cx);
        });
        self.tag_text.focus_handle(cx).focus(w, cx);
        cx.notify();
        if !waiting { return; }
        let ticket = self.find.tags.ticket;
        let generation = self.generation;
        cx.spawn(async move |desk,cx| {
            let mut counts = Counts::default();
            for start in (0..length).step_by(1536) {
                let Ok(Some(batch)) = desk.update(cx, |s, _| {
                    if s.menu != Menu::Genres || s.generation != generation || s.find.tags.ticket != ticket { return None; }
                    Some((start..(start + 1536).min(length)).map(|i| BookTags::read(&s.lib, i)).collect::<Vec<_>>())
                }) else { return; };
                counts = cx.background_executor().spawn(async move {
                    for book in batch { counts.add(book); }
                    counts
                }).await;
            }
            let catalog = cx.background_executor().spawn(async move { counts.finish() }).await;
            let _ = desk.update(cx, |s,cx| {
                if s.menu != Menu::Genres || s.generation != generation || s.find.tags.ticket != ticket { return; }
                s.find.tags.catalog = catalog;
                s.find.tags.revision = Some(revision);
                s.find.tags.waiting = false;
                s.tag_text.update(cx, |field, _| field.set_read_only(false));
                s.find.tags.filter(&s.tag_text.read(cx).content);
                cx.notify();
            });
        }).detach();
    }

    pub fn apply_tags(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.find.tags.waiting { return; }
        self.browser.tags.clone_from(&self.find.tags.draft);
        self.refresh(w,cx);
    }

    pub(crate) fn tag_options(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        self.find.tags.update_highlights(cx.global::<settings::Motion>().reduced(cx), w);
        let p = &self.find.tags;
        let note = Lettering::workspace(11., 400., c.muted);
        let mut body = self.folder_card("태그 검색", 980., cx).h(px((self.height - 40.).min(760.)))
            .child(self.tag_search_bar(w, cx))
            .child(row().w_full().flex_none().px(px(14.)).py(px(8.)).border_b_1().border_color(rgb(c.line))
                .child(note.ellipsis(interface::tr("라이브러리 DB에 저장된 메타데이터를 기준으로 태그를 생성합니다.").to_owned(),
                    leading(note.size, 1.5)).flex_1()));
        if p.draft.active() {
            body = body.child(self.tag_selections(w, cx));
        }
        let hits = &p.matches[p.category];
        let area = row().flex_1().min_h_0().w_full();
        if hits.is_empty() || p.waiting {
            let text = if p.waiting { "DB 메타데이터를 불러오는 중..." }
                else if !p.query.is_empty() { "검색어와 일치하는 태그가 없습니다." }
                else { "라이브러리 DB에서 검색할 메타데이터를 찾지 못했습니다." };
            body = body.child(area.justify_center().child(label(text, 12., 400., c.muted)));
        } else {
            body = body.child(area.child(self.tag_categories(w, cx)).child(self.tag_results(w, cx)));
        }
        let status = interface::translated!("DB 파일 {}개에서 검색", number(p.catalog.total));
        use crate::popup::FolderAction;
        let footer = row().w_full().h(px(63.)).flex_none().rounded_b(px(13.)).px(px(20.)).gap(px(8.)).bg(rgb(c.panel))
            .border_t_1().border_color(rgb(c.line)).child(note.ellipsis(status, leading(note.size, 1.5)).flex_1())
            .child(self.folder_action(("cancel-tags", "취소"), FolderAction::Normal, true, w, cx, Self::close_folder_dialog))
            .child(self.folder_action(("apply-tags", "필터 적용"), FolderAction::Primary, !p.waiting, w, cx, Self::apply_tags));
        body.child(footer)
    }

    fn tag_search_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let focus = self.tag_text.focus_handle(cx);
        let focused = focus.is_focused(w);
        let field = row().relative().flex_1().min_w_0().rounded(px(4.)).h(px(32.)).px(px(10.)).bg(rgb(c.panel))
            .border_1().border_color(rgb(c.line))
            .when(!p.waiting, |n| n.cursor_text().on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| focus.focus(w, cx))))
            .when(focused && !p.waiting, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(8.))
                .border_2().border_color(rgb(c.accent))))
            .when(p.waiting, |n| n.opacity(0.5))
            .text_size(px(interface::size(12.))).child(self.inline_search("clear-tag-query", &self.tag_text, 12., w, cx));
        // Draw the group border behind the keyboard outline of either option.
        let mut mode = row().relative().flex_none().p(px(3.))
            .child(div().absolute().inset_0().rounded(px(5.)).bg(rgb(c.bg)).border_1().border_color(rgb(c.line)));
        for (any, text) in [(false, "모두 일치"), (true, "하나 이상 일치")] {
            let amount = p.highlights.any.amount;
            let selected = if any { amount } else { 1. - amount };
            let node = center().h(px(26.)).rounded(px(3.)).px(px(10.)).bg(rgb(mix(c.bg, c.tint, selected)))
                .child(caption(interface::tr(text), 11., 400., mix(c.muted, c.accent, selected), w));
            mode = if p.waiting { mode.child(node.opacity(0.5)) } else {
                mode.child(click(node, ("tag-mode", usize::from(any)), cx, move |s,_,_| s.find.tags.draft.any = any))
            };
        }
        row().w_full().flex_none().px(px(16.)).py(px(12.)).gap(px(12.)).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(field).child(mode)
    }

    fn remove_tag_pick(&mut self, at: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.find.tags;
        let selected = &mut panel.draft.selected;
        if let Some(i) = at {
            if i >= selected.len() { return; }
            selected.remove(i);
        } else {
            selected.clear();
        }
        // Removing the focused DOM node leaves a tab position, not a new delete target.
        panel.removed_pick = Some(at.unwrap_or(0));
        self.keys.focus_dialog_root(w, cx);
    }

    pub(crate) fn tag_tab_target(&mut self, back: bool) -> Option<ElementId> {
        let panel = &mut self.find.tags;
        let Some(i) = panel.removed_pick.take() else {
            return panel.revealed_edge(back).map(|n| ("choose-tag", n).into());
        };
        let id = if back && i == 0 {
            if panel.draft.active() { "clear-picks".into() } else { ("tag-mode", 1usize).into() }
        } else if back || i < panel.draft.selected.len() {
            ("unpick-tag", i - usize::from(back)).into()
        } else if let Some(category) = panel.matches.iter().position(|items| !items.is_empty()) {
            ("tag-category", category).into()
        } else {
            "cancel-tags".into()
        };
        Some(id)
    }

    fn tag_selections(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let gap = px(6.);
        let mut list = row().flex_wrap().w_full().flex_none().gap(gap);
        let chip = Lettering::listing(11., 700., c.ink);
        let label = Lettering::listing(11., 400., c.accent);
        let remove = Lettering::listing(11., 400., c.ink).shape("×", w);
        let line_height = leading(chip.size, 1.25);
        let mut height = tag_heights(p.scroll[2].bounds().size.width, gap, (line_height + 6.).max(25.), w.scale_factor());
        for (i, v) in p.draft.selected.iter().enumerate() {
            let (name, width) = tag_label(chip, &v.name, w);
            let category = label.shape(category_label(v.category), w);
            let item = width + category.width + remove.width + px(26.);
            let node = row().flex_none().max_w_full().h(height(item)).py(px(2.)).px(px(7.)).gap(px(5.))
                .rounded(px(13.)).bg(rgb(c.tint)).border_1().border_color(rgb(c.accent))
                .child(shaped_caption(category, line_height))
                .child(name).child(shaped_caption(remove.clone(), line_height));
            list = if p.waiting { list.child(node.opacity(0.5)) } else {
                let item = click(node, ("unpick-tag", i), cx, move |s,w,cx| s.remove_tag_pick(Some(i), w, cx));
                list.child(title_hint(item, "조건 제거", c))
            };
        }
        let total = interface::translated!("{}개 조건 선택됨", number(p.draft.selected.len()));
        let clear = center().min_h(px(interface::size(24.))).child(caption(interface::tr("전체 해제"), 11., 400., c.accent, w));
        let header = row().w_full().flex_none().min_h(px(leading(interface::size(11.), 1.5)))
            .child(caption(&total, 11., 700., c.muted, w)).child(grow());
        let scroll = &p.scroll[2];
        col().w_full().flex_none().px(px(14.)).py(px(10.)).gap(px(7.)).bg(rgb(c.tint))
            .border_b_1().border_color(rgb(c.edge))
            .child(if p.waiting { header.child(clear.opacity(0.5)) } else {
                header.child(click(clear, "clear-picks", cx, |s,w,cx| s.remove_tag_pick(None, w, cx)))
            })
            .child(div().relative().w_full()
                .child(col().id("selected-tags").w_full().max_h(px(64.)).overflow_y_scroll()
                    .smooth_scroll(scroll).on_scroll(cx.listener(|_,_,_,cx| cx.notify())).child(list))
                .child(self.scroll_thumb(scroll, 64., 75, cx)))
    }

    fn tag_categories(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let surface = if c.dark { c.soft } else { 0xf2f6f7 };
        let p = &self.find.tags;
        let mut list = col().id("tag-categories").size_full().px(px(12.)).pb(px(12.)).overflow_y_scroll()
            .when(p.scroll[0].max_offset().y > px(0.), |n| n.pr(px(22.)));
        let mut total = 0;
        for i in 0..LABELS.len() {
            if p.matches[i].is_empty() { continue; }
            total += 1;
            let count = p.draft.selected.iter().filter(|v| v.category == i).count();
            let on = i == p.category;
            let key = tag_button("category", i);
            let hover = self.bar_hover.amount(key);
            let selected = p.highlights.categories[i].amount;
            let ink = mix(c.ink, c.accent, hover.max(selected));
            let weight = if on { 650. } else { 500. };
            let face = Lettering::listing(13., weight, ink);
            let step = leading(face.size, 1.25);
            let node = row().w_full().flex_none().h(px(36f32.max(18. + step)))
                .gap(px(7.)).px(px(11.)).rounded(c.round(8.))
                .bg(rgb(mix(mix(surface, c.hover, hover), c.tint, selected)))
                .child(face.ellipsis(category_label(i).to_owned(), step).flex_1())
                .child(caption(&number(p.matches[i].len()), 11., weight, mix(c.muted, c.accent, selected), w))
                .when(count > 0, |n| {
                    let badge = center().min_w(px(18.)).h(px(18.)).px(px(5.)).rounded(px(9.))
                        .bg(rgb(c.accent)).child(caption(&number(count), 10., 700., c.button, w));
                    n.child(title_hint(badge.id(("tag-selected-count", i)),
                        interface::translated!("이 카테고리에서 {}개 선택", number(count)), c))
                });
            let category = click(node, ("tag-category", i), cx, move |s,_,_| {
                s.find.tags.choose_category(i);
            });
            list = list.child(self.bar_button(category, key, cx));
        }
        let width = (self.width - 40.).clamp(0., 700.) * 0.3;
        col().w(px(width.round())).h_full().flex_none().bg(rgb(surface)).border_r_1().border_color(rgb(c.line))
            .child(row().h(px(44.)).w_full().px(px(22.)).flex_none()
                .child(caption(interface::tr("카테고리"), 12., 700., c.muted, w)).child(grow())
                .child(caption(&number(total), 12., 400., c.muted, w)))
            .child(self.scroll_region(list, &p.scroll[0], 73, cx))
    }

    fn show_more_tags(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.find.tags.show_more() {
            // The final page removes the button. Leave the next choice to Tab or Shift+Tab.
            self.keys.focus_dialog_root(w, cx);
        }
    }

    fn tag_results(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let hits = &p.matches[p.category];
        let mut sort = row().relative().flex_none().gap(px(2.)).p(px(3.))
            .child(div().absolute().inset_0().rounded(px(8.)).bg(rgb(c.card)).border_1().border_color(rgb(c.line)));
        for (i, name) in ["빈도순", "이름순"].into_iter().enumerate() {
            let on = p.order == i;
            let amount = p.highlights.by_name.amount;
            let selected = if i == 1 { amount } else { 1. - amount };
            let tone = mix(c.muted, c.accent, selected);
            let icon_name = if p.desc[i] { "ArrowDown" } else { "ArrowUp" };
            let key = tag_button("sort", i);
            let bg = mix(mix(c.card, c.hover, self.bar_hover.amount(key)), c.tint, selected);
            let node = center().gap(px(5.)).rounded(px(6.)).h(px(28.)).px(px(9.)).bg(rgb(bg))
                .child(caption(interface::tr(name), 12., if on { 650. } else { 500. }, tone, w)).child(icon(icon_name, 14., tone));
            let tip = if on { interface::tr("오름차순/내림차순 전환").to_owned() } else {
                format!("{} · {}", interface::tr(name), interface::tr(if p.desc[i] { "내림차순" } else { "오름차순" }))
            };
            let action = click(node, ("tag-sort", i), cx, move |s,_,_| s.find.tags.choose_order(i));
            sort = sort.child(title_hint(self.bar_button(action, key, cx), tip, c));
        }
        let count = interface::translated!("{}개 태그", number(hits.len()));
        let title = Lettering::listing(12., 700., c.ink);
        let text = category_label(p.category);
        let bar = row().w_full().flex_none().px(px(14.)).py(px(7.)).gap(px(8.)).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(title.ellipsis(text.to_owned(), leading(title.size, 1.5)).w(title.shape(text, w).width))
            .child(caption(&count, 11., 400., c.muted, w)).child(grow()).child(sort);
        let gutter = if p.scroll[1].max_offset().y > px(0.) { 10. } else { 0. };
        let width = p.scroll[1].bounds().size.width - px(28. + gutter);
        let counter = Lettering::listing(10., 400., c.muted);
        let gap = px(7.);
        let line = leading(interface::size(11.), 1.25);
        let mut height = tag_heights(width, gap, (line + 8.).max(26.), w.scale_factor());
        let mut values = row().w_full().flex_none().flex_wrap().gap(gap).px(px(14.)).pt(px(12.)).pb(px(16.));
        for (slot, &i) in hits.iter().take(p.shown).enumerate() {
            let (tag, count) = &p.catalog.values[p.category][i];
            let selected = p.highlights.values[slot].amount;
            let tone = mix(c.ink, c.accent, selected);
            let face = Lettering::workspace(11., 400., tone);
            let (name, label_width) = tag_label(face, &tag.name, w);
            let count = counter.shape(&number(*count), w);
            let item = label_width + count.width + px(21.); // padding, border and gap
            let key = tag_button("value", slot);
            let bg = mix(mix(c.card, c.hover, self.bar_hover.amount(key)), c.tint, selected);
            let node = row().flex_none().max_w_full().px(px(7.)).py(px(3.)).gap(px(5.)).rounded(px(4.))
                .h(height(item)).border_1().border_color(rgb(mix(c.edge, c.accent, selected))).bg(rgb(bg))
                .child(name)
                .child(shaped_caption(count, leading(counter.size, 1.25)));
            let value = tag.clone();
            let item = click(node, ("choose-tag", slot), cx, move |s,_,_| s.find.tags.draft.toggle(value.clone()));
            values = values.child(self.bar_button(item, key, cx));
        }
        if hits.len() > p.shown {
            let more = interface::translated!("더 보기 · {}개 남음", number(hits.len() - p.shown));
            let key = tag_button("more", 0);
            let hover = self.bar_hover.amount(key);
            let node = center().w_full().h(px(34.)).mt(px(5.)).bg(rgb(mix(c.soft, c.hover, hover))).rounded(px(4.))
                .border_1().border_color(rgb(mix(c.edge, c.accent, hover))).child(caption(&more, 11., 400., c.accent, w));
            values = values.child(self.bar_button(click(node, "tag-more", cx, Self::show_more_tags), key, cx));
        }
        let list = col().id("tag-results").size_full().overflow_y_scroll()
            .pr(px(gutter)).child(values);
        col().h_full().flex_1().min_w_0().child(bar).child(self.scroll_region(list, &p.scroll[1], 74, cx))
    }
}
