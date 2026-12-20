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
        let only = if !self.browser.can_search_all() {
            Some(self.browser.export_rows().iter().filter_map(|e|e.book(&self.lib)).collect::<HashSet<_>>())
        } else { None };
        cx.spawn(async move |desk,cx| {
            let mut counts = Counts::default();
            for start in (0..length).step_by(1536) {
                let more = desk.update(cx, |s,_| {
                    if s.menu != Menu::Genres || s.generation != generation || s.find.tags.ticket != ticket { return false; }
                    for i in start..(start+1536).min(length) {
                        if only.as_ref().is_none_or(|ids| ids.contains(&i)) { counts.add(&s.lib,i); }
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

    pub fn tag_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.find.tags;
        let mut body = col().w_full().flex_none().gap(px(10.)).p(px(9.));
        let filter = row().flex_1().min_w_0().rounded(px(7.)).bg(rgb(c.soft)).gap(px(7.)).px(px(11.))
            .h(px(37.)).border_1().border_color(rgb(c.line)).child(icon("Search",14.,c.muted))
            .child(div().min_w_0().flex_1().child(self.tag_text.clone()));
        let mut bar = row().w_full().gap(px(7.)).child(filter);
        for (any,text) in [(false,"모두 일치"),(true,"하나 이상 일치")] {
            let on = p.draft.any == any;
            bar = bar.child(button(outline(c).h(px(34.)).when(on,|n|n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
                .child(label(text,12.,620.,if on {c.accent} else {c.muted})),
                ("tag-mode",usize::from(any)),c,cx,move |s,_,_|s.find.tags.draft.any=any));
        }
        body = body.child(bar);
        let mut selected = row().id("selected-tags").flex_1().h(px(33.)).gap(px(5.)).overflow_x_scroll();
        for (i,v) in p.draft.selected.iter().enumerate() {
            let label = format!("{} · {}",LABELS[v.category],v.name);
            selected = selected.child(button(chip("X",&label,c).h(px(26.)).max_w(px(254.)).overflow_hidden(),
                ("unpick-tag",i),c,cx,move |s,_,_| {
                    let values = &mut s.find.tags.draft.selected;
                    if i<values.len() { values.remove(i); }
                }));
        }
        body = body.child(row().w_full().gap(px(8.))
            .child(label(crate::interface::translated!("선택 {}개",p.draft.selected.len()),12.,650.,c.ink))
            .child(selected)
            .child(button(chip("RotateCcw","선택 해제",c),"clear-picks",c,cx,|s,_,_| s.find.tags.draft.selected.clear())));
        let height = (self.height - 290.).clamp(146.,404.);
        let mut cats = col().id("tag-categories").w(px(159.)).h_full().flex_none().gap(px(2.)).pr(px(7.)).overflow_y_scroll();
        for (i,category) in LABELS.iter().enumerate() {
            if p.matches[i].is_empty() { continue; }
            let count = p.draft.selected.iter().filter(|v| v.category==i).count();
            let on = i==p.category;
            let node = row().w_full().flex_none().h(px(32.)).px(px(9.)).rounded(px(6.))
                .when(on,|n| n.bg(rgb(c.tint))).child(label(*category,12.,if on {670.} else {540.},if on {c.accent}else{c.ink}))
                .child(grow()).when(count>0, |n|n.child(label(format!("{count} /"),11.,620.,c.accent).mr(px(4.))))
                .child(label(number(p.matches[i].len()),11.,520.,c.muted));
            cats = cats.child(button(node,("tag-category",i),c,cx,move |s,_,_| {
                s.find.tags.category=i;
                s.find.tags.sort();
            }));
        }
        let active = p.category;
        let hits = &p.matches[active];
        let mut values = col().h_full().flex_1().min_w_0().gap(px(6.));
        let mut sort = row().w_full().h(px(32.)).gap(px(5.)).flex_none()
            .child(label(LABELS[active],13.,670.,c.ink))
            .child(label(crate::interface::translated!("{}개",number(hits.len())),11.,550.,c.muted)).child(grow());
        for (i,text) in ["빈도순","이름순"].into_iter().enumerate() {
            let on = i == p.order;
            let ink = if on { c.accent } else { c.muted };
            sort = sort.child(button(row().h(px(27.)).px(px(9.)).gap(px(5.)).rounded(px(6.))
                .when(on, |n|n.bg(rgb(c.tint))).child(label(text,12.,600.,ink))
                .child(icon(if p.desc[i] { "ArrowDown" } else { "ArrowUp" },12.,ink)),
                ("tag-sort",i),c,cx,move |s,_,_| s.find.tags.choose_order(i)));
        }
        let visible = p.shown.min(hits.len());
        let per_row = if self.width < 740. { 2 } else { 3 };
        let rows = visible.div_ceil(per_row);
        let scroll = uniform_list(("tag-values",p.revision),rows,cx.processor(move |s,range:std::ops::Range<usize>,_,cx| {
            let data = &s.find.tags;
            range.map(|y| {
                let mut line_row = row().w_full().h(px(38.)).gap(px(6.));
                for x in 0..per_row {
                    let slot = y*per_row+x;
                    let Some(&i) = data.matches[active].get(slot).filter(|_|slot<visible) else {
                        line_row = line_row.child(grow());
                        continue;
                    };
                    let (value, count) = &data.catalog.values[active][i];
                    let tag = value.clone();
                    let on = data.draft.selected.iter().any(|v|v.category==active && v.normalized==tag.normalized);
                    let tone = if on { c.accent } else { c.ink };
                    let node = row().flex_1().min_w_0().px(px(8.)).rounded(px(6.)).h(px(31.)).gap(px(5.))
                        .border_1().border_color(rgb(if on {c.accent} else {c.line}))
                        .when(on, |n| n.bg(rgb(c.tint)).child(icon("Check",12.,tone)))
                        .child(line(tag.name.clone(),12.,570.,tone)).child(grow())
                        .child(label(number(*count),11.,550.,c.muted));
                    line_row = line_row.child(button(node,("choose-tag",slot),c,cx,
                        move |s,_,_| s.find.tags.draft.toggle(tag.clone())));
                }
                line_row
            }).collect::<Vec<_>>()
        })).w_full().flex_1();
        if hits.is_empty() {
            let text = if p.waiting { "서재에서 태그를 불러오는 중입니다." }
                else if !p.query.is_empty() { "검색 조건에 맞는 태그가 없습니다." } else { "표시할 태그가 없습니다." };
            values = values.child(center().size_full().child(label(text,13.,600.,c.muted)));
        } else {
            values = values.child(sort).child(scroll);
            if visible<hits.len() {
                values = values.child(button(chip("ChevronDown",&crate::interface::translated!("더 보기 · {}개 남음",number(hits.len()-visible)),c),
                    "tag-more",c,cx,|s,_,_| s.find.tags.shown+=120));
            }
        }
        let note = crate::interface::translated!("{}권에서 찾기",number(p.catalog.total));
        body.child(hairline(c.line))
            .child(row().w_full().h(px(height)).flex_none().gap(px(10.)).child(cats).child(rule(c.line,height)).child(values))
            .child(hairline(c.line)).child(row().w_full().gap(px(9.)).child(label(note,12.,560.,c.muted)).child(grow())
                .child(button(outline(c).child(label("취소",12.,600.,c.ink)),"cancel-tags",c,cx,
                    |s,w,cx| {s.menu=Menu::None; s.focus.focus(w,cx);}))
                .child(button(center().rounded(px(7.)).h(px(32.)).px(px(18.)).bg(rgb(c.accent))
                    .when(p.waiting,|n|n.opacity(0.5)).child(label("적용",12.,650.,c.button)),"apply-tags",c,cx,Self::apply_tags)))
    }
}
