use super::*;
use super::tags::{Counts, Panel, LABELS};

impl Desk {
    pub fn open_tags(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let ticket = self.find.tags.ticket.wrapping_add(1);
        self.find.tags = Panel { ticket, draft:self.browser.tags.clone(), waiting:true, ..Default::default() };
        self.menu = Menu::Genres;
        self.tag_text.update(cx, |t,cx| t.reset(w,cx));
        self.tag_text.focus_handle(cx).focus(w,cx);
        let generation = self.generation;
        let length = self.lib.registered().len();
        cx.spawn(async move |desk,cx| {
            let mut counts = Counts::default();
            for start in (0..length).step_by(1536) {
                let more = desk.update(cx, |s,_| {
                    if s.menu != Menu::Genres || s.generation != generation || s.find.tags.ticket != ticket { return false; }
                    for i in start..(start+1536).min(length) {
                        counts.add(&s.lib, i);
                    }
                    true
                });
                if !matches!(more,Ok(true)) { return; }
                cx.background_executor().timer(Duration::from_millis(1)).await;
            }
            let catalog = cx.background_executor().spawn(async move { counts.finish() }).await;
            let _ = desk.update(cx, |s,cx| {
                if s.menu != Menu::Genres || s.generation != generation || s.find.tags.ticket != ticket { return; }
                s.find.tags.catalog = catalog;
                s.find.tags.waiting = false;
                s.find.tags.filter(&s.tag_text.read(cx).content);
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn apply_tags(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.find.tags.waiting { return; }
        self.browser.tags.clone_from(&self.find.tags.draft);
        self.refresh(w,cx);
    }

    pub(crate) fn tag_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let mut body = self.folder_card("태그 검색", 980., cx).h(px((self.height - 40.).min(760.)))
            .child(self.tag_search_bar(w, cx))
            .child(row().w_full().flex_none().px(px(14.)).py(px(8.)).border_b_1().border_color(rgb(c.line))
                .child(line("라이브러리 DB에 저장된 메타데이터를 기준으로 태그를 생성합니다.", 11., 400., c.muted)));
        if p.draft.active() {
            body = body.child(self.tag_selections(cx));
        }
        let hits = &p.matches[p.category];
        let area = row().flex_1().min_h_0().w_full();
        if hits.is_empty() || p.waiting {
            let text = if p.waiting { "DB 메타데이터를 불러오는 중..." }
                else if !p.query.is_empty() { "검색어와 일치하는 태그가 없습니다." }
                else { "라이브러리 DB에서 검색할 메타데이터를 찾지 못했습니다." };
            body = body.child(area.justify_center().child(label(text, 12., 400., c.muted)));
        } else {
            body = body.child(area.child(self.tag_categories(cx)).child(self.tag_results(cx)));
        }
        let note = interface::translated!("DB 파일 {}개에서 검색", number(p.catalog.total));
        let cancel = center().flex_none().bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
            .min_w(px(80.)).h(px(33.)).px(px(13.)).rounded(px(8.)).child(label("취소", 12., 600., c.ink));
        let apply = center().flex_none().bg(rgb(c.accent)).rounded(px(8.)).min_w(px(80.)).h(px(33.))
            .px(px(13.)).child(label("필터 적용", 12., 600., c.button));
        let footer = row().w_full().h(px(63.)).flex_none().rounded_b(px(13.)).px(px(20.)).gap(px(8.)).bg(rgb(c.panel))
            .border_t_1().border_color(rgb(c.line)).child(line(note, 11., 450., c.muted)).child(grow())
            .child(button(cancel, "cancel-tags", c, cx, Self::close_folder_dialog));
        body.child(if p.waiting { footer.child(apply.opacity(0.5)) }
            else { footer.child(click(apply, "apply-tags", cx, Self::apply_tags).hover(|n| n.opacity(0.9))) })
    }

    fn tag_search_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let focused = self.tag_text.focus_handle(cx).is_focused(w);
        let field = row().flex_1().min_w_0().rounded(px(4.)).h(px(32.)).px(px(10.)).bg(rgb(c.panel))
            .border_1().border_color(rgb(if focused && !p.waiting { c.accent } else { c.edge }))
            .text_size(px(interface::size(12.))).child(div().min_w_0().flex_1().child(self.tag_text.clone()));
        let mut mode = row().flex_none().p(px(2.)).rounded(px(5.)).bg(rgb(c.bg)).border_1().border_color(rgb(c.line));
        for (any, text) in [(false, "모두 일치"), (true, "하나 이상 일치")] {
            let on = p.draft.any == any;
            let node = center().h(px(26.)).rounded(px(3.)).px(px(10.)).when(on, |n| n.bg(rgb(c.tint)))
                .child(label(text, 12., 500., if on { c.accent } else { c.muted }));
            mode = if p.waiting { mode.child(node.opacity(0.5)) } else {
                mode.child(click(node, ("tag-mode", usize::from(any)), cx, move |s,_,_| s.find.tags.draft.any = any))
            };
        }
        row().w_full().flex_none().px(px(16.)).py(px(12.)).gap(px(12.)).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(field).child(mode)
    }

    fn tag_selections(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let mut list = row().flex_wrap().w_full().flex_none().gap(px(6.));
        for (i, v) in p.draft.selected.iter().enumerate() {
            let node = row().flex_none().max_w_full().h(px(interface::row_height(25.))).px(px(7.)).gap(px(5.))
                .rounded(px(13.)).bg(rgb(c.tint)).border_1().border_color(rgb(c.accent))
                .child(label(LABELS[v.category], 11., 600., c.accent))
                .child(line(v.name.clone(), 12., 650., c.ink)).child(icon("X", 11., c.ink));
            list = if p.waiting { list.child(node.opacity(0.5)) } else {
                list.child(click(node, ("unpick-tag", i), cx, move |s,_,_| {
                    let values = &mut s.find.tags.draft.selected;
                    if i < values.len() { values.remove(i); }
                }))
            };
        }
        let total = interface::translated!("{}개 조건 선택됨", number(p.draft.selected.len()));
        let clear = label("전체 해제", 11., 500., c.accent);
        let header = row().w_full().h(px(24.)).child(label(total, 11., 450., c.muted)).child(grow());
        let scroll = &p.scroll[2];
        col().w_full().flex_none().px(px(14.)).py(px(10.)).gap(px(7.)).bg(rgb(c.tint))
            .border_b_1().border_color(rgb(c.edge))
            .child(if p.waiting { header.child(clear.opacity(0.5)) } else {
                header.child(click(clear, "clear-picks", cx, |s,_,_| s.find.tags.draft.selected.clear()))
            })
            .child(div().relative().w_full()
                .child(col().id("selected-tags").w_full().max_h(px(64.)).overflow_y_scroll()
                    .track_scroll(scroll).on_scroll(cx.listener(|_,_,_,cx| cx.notify())).child(list))
                .child(self.scroll_thumb(scroll, 64., 75, cx)))
    }

    fn tag_categories(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let mut list = col().id("tag-categories").size_full().px(px(12.)).pb(px(12.)).overflow_y_scroll();
        let mut total = 0;
        for (i, category) in LABELS.iter().enumerate() {
            if p.matches[i].is_empty() { continue; }
            total += 1;
            let count = p.draft.selected.iter().filter(|v| v.category == i).count();
            let on = i == p.category;
            let text = text_style(13., if on { 650. } else { 500. }, if on { c.accent } else { c.ink })
                .truncate().min_w_0().flex_1().child(interface::tr(category).to_owned())
                .when(!on, |n| n.group_hover("tag-category", move |n| n.text_color(rgb(c.accent))));
            let node = row().group("tag-category").w_full().flex_none().h(px(interface::row_height(36.)))
                .gap(px(7.)).px(px(11.)).rounded(c.round(8.)).when(on, |n| n.bg(rgb(c.tint)))
                .child(text).child(label(number(p.matches[i].len()), 11., 500., if on { c.accent } else { c.muted }))
                .when(count > 0, |n| n.child(center().min_w(px(18.)).h(px(18.)).px(px(4.)).rounded(px(9.))
                    .bg(rgb(c.accent)).child(label(number(count), 10., 650., c.button))));
            list = list.child(click(node, ("tag-category", i), cx, move |s,_,_| {
                let panel = &mut s.find.tags;
                if panel.category != i {
                    panel.category = i;
                    panel.sort();
                }
            }).when(!on, |n| n.hover(move |n| n.bg(rgb(c.hover)))));
        }
        let width = (self.width - 40.).clamp(0., 700.) * 0.3;
        col().w(px(width.round())).h_full().flex_none().bg(rgb(c.soft)).border_r_1().border_color(rgb(c.line))
            .child(row().h(px(44.)).w_full().px(px(22.)).flex_none()
                .child(label("카테고리", 12., 500., c.muted)).child(grow()).child(label(number(total), 12., 500., c.muted)))
            .child(self.scroll_region(list, &p.scroll[0], 73, cx))
    }

    fn tag_results(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let hits = &p.matches[p.category];
        let mut sort = row().flex_none().gap(px(2.)).rounded(px(8.)).bg(rgb(c.card)).border_1()
            .border_color(rgb(c.line)).p(px(2.));
        for (i, name) in ["빈도순", "이름순"].into_iter().enumerate() {
            let on = p.order == i;
            let tone = if on { c.accent } else { c.muted };
            let icon_name = if p.desc[i] { "ArrowDown" } else { "ArrowUp" };
            let node = center().gap(px(5.)).rounded(px(6.)).h(px(28.)).px(px(9.)).when(on, |n| n.bg(rgb(c.tint)))
                .child(label(name, 12., if on { 650. } else { 500. }, tone)).child(icon(icon_name, 14., tone));
            sort = sort.child(click(node, ("tag-sort", i), cx, move |s,_,_| s.find.tags.choose_order(i))
                .when(!on, |n| n.hover(move |n| n.bg(rgb(c.hover)))));
        }
        let count = interface::translated!("{}개 태그", number(hits.len()));
        let bar = row().w_full().flex_none().px(px(14.)).py(px(7.)).gap(px(8.)).bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).child(line(LABELS[p.category], 13., 650., c.ink))
            .child(label(count, 11., 500., c.muted)).child(grow()).child(sort);
        let mut values = row().w_full().flex_none().flex_wrap().gap(px(7.)).px(px(14.)).pt(px(12.)).pb(px(16.));
        for (slot, &i) in hits.iter().take(p.shown).enumerate() {
            let (tag, count) = &p.catalog.values[p.category][i];
            let on = p.draft.selected.iter().any(|v| v.category == p.category && v.normalized == tag.normalized);
            let tone = if on { c.accent } else { c.ink };
            let node = row().flex_none().max_w_full().px(px(7.)).gap(px(5.)).rounded(px(4.))
                .h(px(interface::row_height(26.))).border_1().border_color(rgb(if on { c.accent } else { c.edge }))
                .bg(rgb(if on { c.tint } else { c.card })).child(line(tag.name.clone(), 12., 500., tone))
                .child(label(number(*count), 10., 450., c.muted));
            let value = tag.clone();
            values = values.child(click(node, ("choose-tag", slot), cx, move |s,_,_| s.find.tags.draft.toggle(value.clone()))
                .when(!on, |n| n.hover(move |n| n.bg(rgb(c.hover)))));
        }
        if hits.len() > p.shown {
            let more = interface::translated!("더 보기 · {}개 남음", number(hits.len() - p.shown));
            let node = center().w_full().h(px(34.)).mt(px(5.)).bg(rgb(c.soft)).rounded(px(4.))
                .border_1().border_color(rgb(c.edge)).child(label(more, 12., 500., c.accent));
            values = values.child(button(node, "tag-more", c, cx, |s,_,_| s.find.tags.shown += 120)
                .hover(move |n| n.border_color(rgb(c.accent))));
        }
        let list = col().id("tag-results").size_full().overflow_y_scroll().child(values);
        col().h_full().flex_1().min_w_0().child(bar).child(self.scroll_region(list, &p.scroll[1], 74, cx))
    }
}
