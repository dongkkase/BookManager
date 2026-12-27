use super::*;

impl Editor {
    pub(super) fn reset_covers(&mut self,w:&mut Window,cx:&mut Context<Desk>) {
        self.covers.cancelled.store(true,Ordering::Release);
        for pic in self.covers.pictures.drain().filter_map(|(_,p)|p) {cx.drop_image(pic,Some(w));}
        self.covers=Covers::default();
    }
}

impl Desk {
    pub(in crate::work::tools) fn epub_tool_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Tools || self.work.tools.current!=Tool::Epub || self.work_busy() {return;}
        let t=&mut self.work.tools.epub;
        t.sync_numbers(w, cx);
        t.focus_ring = w.last_input_was_keyboard() && t.queue_focus.is_focused(w);
        let top = (-f32::from(t.scroll.0.borrow().base_handle.offset().y) / t.queue_row_height()) as usize;
        let n = t.visible.len().min(50);
        let first = ((top / 10) * 10).saturating_sub(8).min(t.visible.len().saturating_sub(n));
        let range=t.visible.iter().skip(first).take(n).copied().collect::<Vec<_>>();
        t.covers.pictures.retain(|index,image|{
            if range.contains(index) {return true;}
            if let Some(old)=image.take() {cx.drop_image(old,Some(w));}
            false
        });
        for &i in &range {
            if t.covers.loading.len()>=2 {break;}
            let Some(book)=t.books[i].data.clone() else {continue;};
            if t.covers.pictures.contains_key(&i) || !t.covers.loading.insert(i) {continue;}
            let cancel=t.covers.cancelled.clone();
            cx.spawn(async move|view,cx|{
                let flag=cancel.clone();
                let picture=cx.background_spawn(async move {
                    if flag.load(Ordering::Acquire) {return None;}
                    art::decode_cover(book.cover()?,false)
                }).await;
                let _=view.update(cx,|s,cx|{
                    let t=&mut s.work.tools.epub;
                    if !Arc::ptr_eq(&t.covers.cancelled,&cancel) {return;}
                    t.covers.loading.remove(&i);
                    t.covers.pictures.insert(i,picture);
                    cx.notify();
                });
            }).detach();
        }
    }

    fn epub_book_row(&self, i: usize, cards: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.epub;
        let b = &t.books[i];
        let selected = t.active == Some(i);
        let ink = if b.data.is_none() { c.gold } else if selected { c.accent } else { c.ink };
        let note = if b.error.is_empty() { b.outcome.unwrap_or("분석 완료") } else { "실패" };
        let path = b.path.to_string_lossy().nfc().collect::<String>();
        let ring = |n: Div, remove| n.when(t.focus_ring && t.queue_button == Some((i, remove)), |n| {
            n.border_2().border_color(rgb(c.accent)).rounded(px(4.))
        });
        let check = ring(center().w(px(21.)).flex_none().min_h(px(21.)).child(archive_check(usize::from(b.checked), 1, c)), false)
            .id(("compact-check", i)).cursor_pointer().on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                let t = &mut s.work.tools.epub;
                t.queue_focus.focus(w, cx);
                t.queue_button = Some((i, false));
                t.toggle(i, w.modifiers().shift, cx);
                if !t.visible.contains(&i) { t.queue_button = None; }
                cx.stop_propagation();
                cx.notify();
            }));
        let (cw, ch) = if cards { (31., 45.) } else if t.compare { (19., 27.) } else { (22., 32.) };
        let mut cover = center().w(px(cw)).h(px(ch)).rounded(px(4.)).overflow_hidden().flex_none().bg(rgb(c.panel))
            .border_1().border_color(rgb(c.line));
        if let Some(Some(image)) = t.covers.pictures.get(&i) {
            cover = cover.child(img(image.clone()).object_fit(ObjectFit::Contain).size_full());
        } else { cover = cover.child(icon("BookOpen", if cards { 16. } else { 14. }, c.muted)); }
        let title = line(b.name.clone(), 12., 600., ink);
        let mut node = row().min_w_0().flex_none().px(px(7.)).gap(px(6.)).child(check).child(cover);
        if t.compare {
            node = node.child(title.flex_1()).child(comparison(b, note, c));
        } else {
            let mut info = col().min_w_0().flex_1().gap(px(if cards { 2. } else { 0. })).child(title);
            if b.data.is_some() {
                let amount = b.estimate.likely;
                let diff = row().min_w_0().gap(px(4.))
                    .child(line(format!("{} → {}", bytes(b.size()), bytes(b.size().saturating_sub(amount))), 11., 480., c.muted))
                    .child(line(format!("−{}", bytes(amount)), 11., 550., if cards { c.muted } else { c.good }));
                info = info.child(diff);
            }
            if cards || b.data.is_none() { info = info.child(line(note, 11., 460., c.muted)); }
            node = node.child(info);
        }
        let remove = ring(center().size(px(25.)).flex_none().rounded(px(6.)).child(icon("Trash2Outline", 15., c.muted)), true)
            .id(("compact-remove", i)).cursor_pointer().hover(move |n| n.bg(rgb(c.hover)))
            .active(move |n| n.bg(rgb(c.tint))).on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                s.work.tools.epub.exclude(Some(i), w, cx);
                cx.stop_propagation();
                cx.notify();
            }));
        let node = node.h(px(if cards { interface::row_height(69.) } else { t.queue_row_height() }))
            .when(cards, |n| n.rounded(px(10.)).flex_1().min_w(px(184.)))
            .when(!cards, |n| n.w_full().border_b_1().border_color(rgb(c.line)))
            .when(selected, |n| n.bg(rgb(c.tint))).child(explain(remove, "목록에서 제거", c))
            .id(("compact-book", i)).cursor_pointer().when(!selected, |n| n.hover(move |n| n.bg(rgb(c.hover))))
            .active(move |n| n.bg(rgb(c.tint))).on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                let t = &mut s.work.tools.epub;
                t.queue_focus.focus(w, cx);
                t.queue_button = None;
                t.activate(i, w, cx);
                if t.compare && e.click_count() == 2 { t.compare_books(false); }
                cx.stop_propagation();
                cx.notify();
            }));
        let hint = if b.error.is_empty() { path } else { format!("{path}\n{}", b.error) };
        div().min_w_0().when(cards, |n| n.flex_1().min_w(px(184.)).flex().flex_row())
            .when(!cards, |n| n.w_full().h(px(t.queue_row_height()))).child(explain(node, hint, c))
    }

    fn epub_backup(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = &self.work.tools.epub;
        let c = self.c;
        let field = row().flex_none().gap(px(8.)).rounded(px(4.)).child(archive_check(usize::from(t.backup), 1, c))
            .child(label("원본 파일 백업", 12., 600., c.ink));
        explain(button(field, "compact-backup", c, cx, |s, _, _| {
            let t = &mut s.work.tools.epub;
            t.backup = !t.backup;
        }), "최적화 결과를 저장하기 전에 원본을 같은 폴더의 bak 폴더에 백업합니다.", c)
    }

    pub(super) fn epub_books(&self, layout: panel::Layout, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let cards = t.count() <= 4;
        let checked = t.visible.iter().filter(|&&i| t.books[i].checked).count();
        let filtered = !cards && (t.filters.condition != 0 || !t.filters.books.read(cx).content.trim().is_empty());
        let count = interface::translated!("{}개 체크", number(t.checked));
        let title = row().flex_none().gap(px(8.)).px(px(if cards { layout.inset } else { 12. }))
            .h(px(interface::row_height(if cards { if layout.short { 38. } else { 44. } } else { 49. })))
            .border_b_1().border_color(rgb(c.line)).child(icon("ListTree", 16., c.muted))
            .child(label("작업 목록", 14., 670., c.ink))
            .child(label(number(t.count()), 11., 600., c.accent).bg(rgb(c.tint)).px(px(6.)).py(px(2.)).rounded(px(6.)));
        let pane = layout::surface(c).overflow_hidden().flex_none();
        let toggle = |cards| {
            let n = row().min_h(px(21.)).gap(px(8.)).rounded(px(4.)).child(archive_check(checked, t.visible.len(), c))
                .when(cards, |n| n.child(label(count.clone(), 12., 600., c.ink)));
            let label = if filtered {
                if checked == t.visible.len() { interface::translated!("검색 결과 {}개 해제", number(t.visible.len())) }
                else { interface::translated!("검색 결과 {}개 체크", number(t.visible.len())) }
            } else { interface::tr(if t.checked == t.count() { "전체 해제" } else { "전체 체크" }).into() };
            if t.visible.is_empty() { return div().child(n.opacity(0.5)); }
            div().child(explain(button(n, "compact-all", c, cx, move |s, _, cx| s.work.tools.epub.check_all(filtered, false, cx)), label, c))
        };
        let focus = |n: Div| n.track_focus(&t.queue_focus).relative().when(t.focus_ring && t.queue_button.is_none(), |n| {
            n.child(div().absolute().inset_0().border_2().border_color(rgb(c.accent)))
        });
        if cards {
            let title = title.child(line("책을 선택하면 설정을 볼 수 있습니다. 체크한 책만 최적화합니다.", 11., 400., c.muted).flex_1())
                .child(self.epub_backup(cx)).child(div().w(px(1.)).h(px(16.)).bg(rgb(c.line)).mx(px(5.))).child(toggle(true));
            let cards = row().w_full().gap(px(7.)).p(px(7.)).id("epub-cards").overflow_x_scroll().track_scroll(&t.cards)
                .children((0..t.count()).map(|i| self.epub_book_row(i, true, cx)));
            return pane.w_full().child(title).child(focus(div().w_full().child(cards)));
        }
        let switch = if t.compare { "설정 보기" } else { "용량 비교" };
        let compare = control(c).when(t.compare, |n| n.bg(rgb(c.tint)).border_color(rgb(c.tint)))
            .child(icon(if t.compare { "PanelRight" } else { "Columns3" }, 14., if t.compare { c.accent } else { c.muted }))
            .child(line(switch, 12., 600., if t.compare { c.accent } else { c.ink }));
        let hint = "책을 선택하면 설정이 열립니다. Shift를 누르고 체크하면 직전 체크 위치부터 연속으로 바뀝니다. 방향키로 이동하고 Space로 체크하세요.";
        let title = title.child(explain(center().size(px(16.)).child(icon("CircleHelp", 14., c.muted)).id("epub-help"), hint, c)).child(grow())
            .child(explain(button(compare, "compact-compare", c, cx, |s, _, _| {
                let t = &mut s.work.tools.epub;
                t.compare_books(!t.compare);
            }), if t.compare { "책을 두 번 클릭하거나 Enter를 누르면 해당 책의 설정으로 돌아갑니다." } else { switch }, c));
        let controls = row().flex_none().gap(px(9.)).when(t.compare, |n| n.w(px(300.))).child(toggle(false))
            .child(self.tool_select(ToolChoice::Epub(2), t.filters.condition, 4, true, cx).flex_1())
            .child(self.tool_select(ToolChoice::Epub(3), t.filters.sort, 5, true, cx).flex_1());
        let search = field(c).child(icon("Search", 14., c.muted)).child(t.filters.books.clone());
        let mut tools = if t.compare { row().gap(px(14.)).child(controls).child(search.flex_1().max_w(px(460.))) }
            else { col().gap(px(8.)).child(search).child(controls) };
        if filtered {
            let only = control(c).child(line("결과만 체크", 12., 600., c.ink));
            let mut matches = row().gap(px(6.)).child(line(interface::translated!("{}개 표시", t.visible.len()), 11., 500., c.muted));
            if !t.visible.is_empty() {
                matches = matches.child(explain(button(only, "epub-just", c, cx, |s, _, cx| s.work.tools.epub.check_all(true, true, cx)),
                    "지금 보이는 결과를 모두 체크하고, 목록에서 숨겨진 책은 체크 해제합니다.", c));
            }
            tools = tools.child(matches.child(explain(button(square("RotateCcw", c), "epub-all-books", c, cx,
                |s, w, cx| s.work.tools.epub.clear_query(w, cx)), "필터 초기화", c)));
        }
        let mut panel = pane.w(px(if t.compare { layout.width } else { layout.queue })).h_full().child(title)
            .child(tools.px(px(12.)).py(px(10.)).border_b_1().border_color(rgb(c.line)).flex_none());
        if t.compare { panel = panel.child(compare_head(c)); }
        let scroll = t.scroll.0.borrow().base_handle.clone();
        let rows = uniform_list("compact-queue", t.visible.len(), cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
            let t = &s.work.tools.epub;
            range.filter_map(|n| t.visible.get(n).map(|&i| s.epub_book_row(i, false, cx))).collect::<Vec<_>>()
        })).track_scroll(&t.scroll).size_full();
        let body = div().relative().flex_1().min_h_0().overflow_hidden().on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        let mut body = if t.visible.is_empty() {
            body.flex().flex_col().items_center().justify_center().gap(px(8.)).child(label("조건에 맞는 책이 없습니다.", 12., 500., c.muted))
                .child(button(control(c).child(label("필터 초기화", 12., 620., c.ink)), "epub-reset-query", c, cx,
                    |s, w, cx| s.work.tools.epub.clear_query(w, cx)))
        } else { body.child(rows) };
        if scroll.max_offset().y > px(0.) {
            body = body.child(self.scroll_thumb(&scroll, f32::from(scroll.bounds().size.height), 45, cx));
        }
        panel = panel.child(focus(body));
        let hidden = t.active.is_some_and(|i| !t.visible.contains(&i));
        if filtered && (hidden || t.checked > checked) {
            let warning = row().px(px(12.)).py(px(5.)).gap(px(5.)).justify_between()
                .when(t.checked > checked, |n| n.child(line(interface::translated!("결과 밖 {}개도 체크됨", t.checked - checked), 11., 600., c.gold)))
                .when(hidden, |n| n.child(button(control(c).child(line("선택한 책 보기", 11., 630., c.ink)), "epub-reveal-book", c, cx,
                    |s, w, cx| s.work.tools.epub.clear_query(w, cx))));
            panel = panel.child(warning);
        }
        panel.child(row().flex_none().border_t_1().border_color(rgb(c.line)).px(px(12.)).h(px(interface::row_height(42.)))
            .child(self.epub_backup(cx)).child(grow()).child(line(count, 12., 600., c.accent)))
    }
}

fn compare_head(c: Colors) -> Div {
    let mut head = row().h(px(interface::row_height(33.))).flex_none().bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line))
        .child(line("파일명", 11., 540., c.muted).flex_1().pl(px(15.)));
    for title in ["원본 용량", "예상 결과 용량", "예상 절감량", "예상 절감률", "상태"] {
        head = head.child(center().w(relative(0.13)).flex_none().child(line(title, 11., 560., c.muted)));
    }
    head.child(center().w(px(39.)).child(label("제거", 11., 550., c.muted)))
}

fn comparison(book: &Book, note: &'static str, c: Colors) -> Div {
    let amount = book.estimate.likely;
    let mut data = row().w(relative(0.65)).flex_none();
    for n in [book.size(), book.size().saturating_sub(amount), amount] {
        let value = if book.data.is_none() { "—".to_owned() } else { bytes(n) };
        data = data.child(center().w(relative(0.2)).child(line(value, 12., 480., c.ink)));
    }
    data.child(center().w(relative(0.2)).gap(px(6.)).px(px(6.))
        .child(div().flex_1().h(px(5.)).rounded_full().bg(rgb(c.line))
            .child(div().h_full().w(relative(book.rate() as f32)).rounded_full().bg(rgb(c.accent))))
        .child(label(percent(book.size(), amount), 11., 500., c.ink)))
        .child(center().w(relative(0.2)).child(line(note, 12., 550., if book.review() { c.gold } else { c.ink })))
}
