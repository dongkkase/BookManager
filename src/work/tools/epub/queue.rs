use super::*;

impl Desk {
    pub(in crate::work::tools) fn epub_tool_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Tools || self.work.tools.current!=Tool::Epub || self.work_busy() {return;}
        let t=&mut self.work.tools.epub;
        t.sync_numbers(w, cx);
        let number = t.focused_number(w, cx);
        t.number_focus = number.map(|(field, _)| field.entity_id());
        t.focus_ring = self.keys.focus_visible(&t.queue_focus, w);
        t.table_ring = self.keys.focus_visible(&t.table_focus, w);
        t.quality_ring = self.keys.focus_visible(&t.quality, w);
    }

    pub(crate) fn epub_remove_hint(&self, w: &Window) -> Option<(&FocusHandle, Bounds<Pixels>)> {
        let t = &self.work.tools.epub;
        if self.work.tab != Tab::Tools || self.work.tools.current != Tool::Epub || !t.queue_focus.is_focused(w) {
            return None;
        }
        let (index, bounds) = t.remove_bounds.get()?;
        (t.queue_button == Some((index, true))).then_some((&t.queue_focus, bounds))
    }

    fn epub_book_row(&self, i: usize, cards: bool, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.epub;
        let b = &t.books[i];
        let selected = t.active == Some(i);
        let ink = if b.data.is_none() { c.gold } else if selected { c.accent } else { c.ink };
        let note = epub_label(if b.error.is_empty() { b.outcome.unwrap_or("분석 완료") } else { "실패" });
        let sidebar = !cards && !t.compare;
        let compact = sidebar && panel::Layout::new(self).queue < 22. * interface::size(12.) + 2.;
        let status = b.outcome.is_some() || b.data.is_none();
        let focused = t.focus_ring && t.queue_button.is_some_and(|(id, _)| id == i);
        let path = b.path.to_string_lossy().nfc().collect::<String>();
        let ring = |n: Div, remove| n.when(t.focus_ring && t.queue_button == Some((i, remove)), |n| {
            n.shadow(vec![
                style::outline_ring(c.accent, 4.),
                style::outline_ring(if selected { c.tint } else { c.card }, 2.),
            ])
        });
        let check = ring(center().group("checkbox-label").size(px(interface::size(15.))).flex_none()
            .child(style::native_checkbox(interface::size(15.), b.checked, c)), false)
            .id(("compact-check", i)).cursor_pointer().on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                let t = &mut s.work.tools.epub;
                t.queue_focus.focus(w, cx);
                t.queue_button = Some((i, false));
                t.toggle_button(i, w.modifiers().shift, w, cx);
                cx.stop_propagation();
                cx.notify();
            }));
        let (cw, ch) = if cards { (31., 46.) } else if t.compare { (21., 30.) } else { (25., 36.) };
        let cover = self.tool_artwork(self.lib.lookup(&b.path), cw, ch, "BookOpen", if cards { 16. } else { 14. });
        let title = line(b.name.clone(), if t.compare { 12. } else { 13. },
            interface::list_weight(if cards { 650. } else if sidebar { 620. } else { 530. }), ink);
        let mut node = row().min_w_0().flex_none().pl(px(if cards { 10. } else { 12. }))
            .pr(px(if t.compare { 4. } else if sidebar { 3. } else { 5. }))
            .gap(px(if sidebar { 9. } else { 8. })).child(check).child(cover);
        if t.compare {
            node = node.child(title.flex_1()).child(comparison(b, note, width, c));
        } else {
            let mut info = col().min_w_0().flex_1().gap(px(if cards { 2. } else { 0. })).child(title);
            let mut sizes = row().gap(px(if cards { 5. } else { 9. })).min_w_0();
            if b.data.is_some() && !(compact && status) {
                let amount = b.estimate.likely;
                sizes = sizes.child(line(format!("{} → {}", bytes(b.size()), bytes(b.size().saturating_sub(amount))), 11., 480., c.muted));
                if cards || !status && !compact && amount > 0 {
                    sizes = sizes.child(line(format!("−{}", bytes(amount)), 11., 550., if cards { c.muted } else { c.good }));
                }
            }
            let color = if !b.error.is_empty() { c.danger } else if b.outcome == Some("저장됨") { c.good } else { c.muted };
            if cards {
                info = info.child(sizes).child(line(note, 11., 460., color));
            } else {
                info = info.child(sizes.mt(px(3.)).when(status, |n| n.child(line(note, 11., 590., color))));
            }
            node = node.child(info);
        }
        let target = t.remove_bounds.clone();
        let key = shell::BarButton::ToolAction("compact-remove", i);
        let hover = self.bar_hover.amount(key);
        let danger = mix(c.card, c.danger, 0.11);
        let remove = ring(center().relative().size(px(27.)).flex_none().rounded(px(6.))
            .bg(rgba((danger << 8) | (255. * hover).round() as u32))
            .child(icon("Trash2Outline", 15., mix(c.muted, c.danger, hover)))
            .when(focused && t.queue_button == Some((i, true)), |n| n.child(canvas(move |bounds, w, _| {
                let next = Some((i, bounds));
                if target.replace(next) != next { w.refresh(); }
            }, |_, _, _, _| {}).absolute().size_full())), true)
            .id(("compact-remove", i)).cursor_pointer()
            .when(sidebar && !focused, |n| n.opacity(0.).group_hover("epub-book-row", |n| n.opacity(1.)))
            .on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                s.work.tools.epub.exclude(Some(i), w, cx);
                cx.stop_propagation();
                cx.notify();
            }));
        let remove = explain(self.bar_button(remove, key, cx), "목록에서 제거", c);
        let node = node.group("epub-book-row")
            .h(px(if cards { 68_f32.max(interface::size(50.) + 14.) } else { t.queue_row_height() }))
            .when(cards, |n| n.rounded(px(9.)).flex_1().min_w_0())
            .when(!cards, |n| n.w_full().border_b_1().border_color(rgb(c.line)))
            .when(selected, |n| n.bg(rgb(c.tint)))
            .child(center().w(px(if t.compare { 5. * interface::size(11.) - 12. } else { 26. })).flex_none().child(remove))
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
        div().min_w_0().when(cards, |n| n.flex().flex_row())
            .when(!cards, |n| n.w_full().h(px(t.queue_row_height()))).child(explain(node, hint, c))
    }

    fn epub_backup(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = &self.work.tools.epub;
        let c = self.c;
        let field = row().group("checkbox-label").flex_none().gap(px(7.)).rounded(px(4.))
            .child(style::native_checkbox(interface::size(15.), t.backup, c))
            .child(label("원본 파일 백업", 12., interface::list_weight(600.), c.ink));
        explain(button(field, "compact-backup", c, cx, |s, _, _| {
            let t = &mut s.work.tools.epub;
            t.backup = !t.backup;
        }), "최적화 결과를 저장하기 전에 원본을 같은 폴더의 bak 폴더에 백업합니다.", c)
    }

    fn epub_reset_books(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.epub;
        t.book_reset_origin.focus(w, cx);
        t.clear_query(w, cx);
    }

    pub(super) fn epub_books(&self, layout: panel::Layout, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let cards = t.count() <= 4;
        let checked = t.visible.iter().filter(|&&i| t.books[i].checked).count();
        let filtered = !cards && (t.filters.condition != 0 || !t.filters.books.read(cx).content.trim().is_empty());
        let count = interface::translated!("{}개 체크", number(t.checked));
        let heading = if cards {
            (interface::size(11.) * 1.5 + if layout.short { 15. } else { 23. }).max(if layout.short { 38. } else { 44. })
        } else { control_height() + 17. };
        let title = row().flex_none().gap(px(if cards { 8. } else { 6. })).px(px(if cards { layout.inset } else { 12. }))
            .min_h(px(heading))
            .border_b_1().border_color(rgb(c.line)).child(icon("ListTree", 16., c.muted))
            .child(label(epub_label("작업 목록"), 14., interface::list_weight(670.), c.ink))
            .child(label(number(t.count()), 11., interface::list_weight(600.), c.accent).bg(rgb(c.tint)).px(px(6.)).py(px(2.)).rounded(px(6.)));
        let pane = layout::surface(c).overflow_hidden().flex_none();
        let toggle = |cards| {
            let side = interface::size(15.);
            let all = checked > 0 && checked == t.visible.len();
            let check = style::native_checkbox(side, all, c).when(checked > 0 && !all, |n| {
                let color = if c.dark { 0x858585 } else { 0x767676 };
                n.child(div().w(px(side * 0.6)).h(px(side * 0.16)).rounded(px(1.)).bg(rgb(color)))
            });
            let n = row().group("checkbox-label").min_h(px(21.)).gap(px(8.)).rounded(px(4.))
                .child(check)
                .when(cards, |n| n.child(label(count.clone(), 12., interface::list_weight(600.), c.ink)));
            let label = if filtered {
                if checked == t.visible.len() { interface::translated!("검색 결과 {}개 해제", number(t.visible.len())) }
                else { interface::translated!("검색 결과 {}개 체크", number(t.visible.len())) }
            } else { crate::work::panel::queue_label(if t.checked == t.count() { "전체 해제" } else { "전체 체크" }).into() };
            if t.visible.is_empty() { return div().child(n.opacity(0.5)); }
            div().child(explain(button(n, "compact-all", c, cx, move |s, _, cx| s.work.tools.epub.check_all(filtered, false, cx)), label, c))
        };
        let focus = |n: Div| n.track_focus(&t.queue_focus).relative()
            .when(t.removed_row.is_some(), |n| n.child(div().absolute().size_0().track_focus(&t.removed_origin)))
            .when(t.focus_ring && t.queue_button.is_none(), |n| {
                n.child(div().absolute().inset_0().border_2().border_color(rgb(c.accent)))
            });
        if cards {
            let title = title.child(line("책을 선택하면 설정을 볼 수 있습니다. 체크한 책만 최적화합니다.", 11., 400., c.muted).flex_1())
                .child(self.epub_backup(cx)).child(div().w(px(1.)).h(px(16.)).bg(rgb(c.line)).mx(px(5.))).child(toggle(true));
            let min = if layout.width <= 932. { 310. } else { 224. };
            let columns = (((layout.width - 10.) / (min + 6.)) as usize).max(1).min(t.count());
            let card = (layout.width - 10.) / columns as f32 - 6.;
            let cards = row().w_full().gap(px(6.)).p(px(7.)).flex_wrap().id("epub-cards").track_scroll(&t.cards)
                .children((0..t.count()).map(|i| self.epub_book_row(i, true, card, cx).w(px(card))));
            return pane.w_full().child(title).child(focus(div().w_full().child(cards)));
        }
        let switch = if t.compare { "설정 보기" } else { "용량 비교" };
        let compare = control(c).when(t.compare, |n| n.bg(rgb(c.tint)).border_color(rgb(c.tint)))
            .child(icon(if t.compare { "PanelRight" } else { "Columns3" }, 14., if t.compare { c.accent } else { c.muted }))
            .when(t.compare || layout.queue >= 19. * interface::size(12.) + 2.,
                |n| n.child(line(switch, 12., interface::list_weight(600.), if t.compare { c.accent } else { c.ink })));
        let hint = "책을 선택하면 설정이 열립니다. Shift를 누르고 체크하면 직전 체크 위치부터 연속으로 바뀝니다. 방향키로 이동하고 Space로 체크하세요.";
        let title = title.child(explain(keyboard::focusable(center().size(px(16.)).child(icon("CircleHelp", 14., c.muted)), "epub-help", cx), hint, c)).child(grow())
            .child(explain(self.epub_button(compare, "compact-compare", None, t.compare, cx, |s, _, _| {
                let t = &mut s.work.tools.epub;
                t.compare_books(!t.compare);
            }), if t.compare { "책을 두 번 클릭하거나 Enter를 누르면 해당 책의 설정으로 돌아갑니다." } else { switch }, c));
        let controls = row().flex_none().gap(px(9.)).when(t.compare, |n| n.w(px(25. * interface::size(12.)))).child(toggle(false))
            .child(self.tool_select(ToolChoice::Epub(2), t.filters.condition, 4, true, cx).flex_1())
            .child(self.tool_select(ToolChoice::Epub(3), t.filters.sort, 5, true, cx).flex_1().flex_grow(1.2));
        let search = self.epub_search("epub-clear-books", &t.filters.books, w, cx);
        // CSS places the check controls on the left in comparison mode.
        // The search field is still the first stop in the Tab sequence.
        let mut tools = if t.compare {
            let fields = row().flex_row_reverse().gap(px(16.)).flex_1().min_w_0()
                .max_w(px(25. * interface::size(12.) + 16. + 460.))
                .child(search.flex_1().min_w(px(154.)).max_w(px(460.))).child(controls);
            row().gap_x(px(16.)).gap_y(px(8.)).flex_wrap().child(fields)
        } else { col().gap(px(8.)).child(search).child(controls) };
        if filtered {
            let only = queue_action("결과만 체크", c);
            let mut matches = row().gap(px(6.)).flex_wrap().when(t.compare, |n| n.ml_auto())
                .child(label(interface::translated!("{}개 표시", t.visible.len()), 11., 400., c.muted).mr_auto());
            if !t.visible.is_empty() {
                matches = matches.child(explain(self.epub_button(only, "epub-just", None, false, cx, |s, _, cx| s.work.tools.epub.check_all(true, true, cx)),
                    "지금 보이는 결과를 모두 체크하고, 목록에서 숨겨진 책은 체크 해제합니다.", c));
            }
            tools = tools.child(matches.child(explain(button(square("RotateCcw", c).size(px(interface::size(24.))), "epub-all-books", c, cx,
                Self::epub_reset_books), "필터 초기화", c)));
        }
        tools = tools.child(div().absolute().size_0().track_focus(&t.book_reset_origin));
        let mut panel = pane.w(px(if t.compare { layout.width } else { layout.queue })).h_full().child(title)
            .child(tools.px(px(12.)).py(px(10.)).border_b_1().border_color(rgb(c.line)).flex_none());
        let scroll = t.scroll.0.borrow().base_handle.clone();
        let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let width = compare_width(layout.width - gutter);
        let rows = uniform_list("compact-queue", t.visible.len(), cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
            let t = &s.work.tools.epub;
            range.filter_map(|n| t.visible.get(n).map(|&i| s.epub_book_row(i, false, width, cx))).collect::<Vec<_>>()
        })).track_scroll(&t.scroll).size_full();
        let body = div().relative().flex_1().min_h_0().pr(px(gutter)).overflow_hidden().on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        let mut body = if t.visible.is_empty() {
            body.flex().flex_col().items_center().justify_center().gap(px(8.)).child(label("조건에 맞는 책이 없습니다.", 12., 500., c.muted))
                .child(button(control(c).child(label("필터 초기화", 12., interface::list_weight(620.), c.ink)), "epub-reset-query", c, cx,
                    Self::epub_reset_books))
        } else { body.child(rows) };
        if scroll.max_offset().y > px(0.) {
            body = body.child(self.scroll_thumb(&scroll, f32::from(scroll.bounds().size.height), 45, cx));
        }
        let minimum = (t.visible.len().clamp(1, 2) as f32 * t.queue_row_height()).max(82.);
        let body = if t.compare {
            let wide = col().min_w(px(width + gutter)).size_full().flex_none()
                .child(compare_head(c).mr(px(gutter))).child(body);
            let table = col().id("epub-comparison-table").flex_1().min_h_0().w_full().child(wide);
            self.horizontal_strip(shell::Strip::EpubComparison, table, cx)
                .flex_1().min_h(px(minimum + interface::size(59.) + 10.))
        } else { body.min_h(px(t.queue_row_height())) };
        panel = panel.child(focus(body));
        let hidden = t.active.is_some_and(|i| !t.visible.contains(&i));
        if filtered && (hidden || t.checked > checked) {
            let warning = row().px(px(12.)).py(px(8.)).gap(px(6.)).justify_between().flex_wrap().flex_none()
                .bg(rgb(mix(c.card, c.gold, 0.1)))
                .when(t.checked > checked, |n| n.child(line(interface::translated!("결과 밖 {}개도 체크됨", t.checked - checked), 11., interface::list_weight(600.), c.gold)))
                .when(hidden, |n| n.child(button(queue_action("선택한 책 보기", c), "epub-reveal-book", c, cx,
                    Self::epub_reset_books)));
            panel = panel.child(warning);
        }
        let panel = panel.child(row().flex_none().flex_wrap().justify_between().gap_x(px(2.)).gap_y(px(6.)).border_t_1()
            .border_color(rgb(c.line)).px(px(12.)).py(px(12.))
            .child(self.epub_backup(cx)).child(label(count, 12., interface::list_weight(600.), c.accent)))
            .id("epub-queue-panel").overflow_y_scroll();
        self.scroll_region(panel, &t.queue_panel, 81, cx)
            .flex_none().w(px(if t.compare { layout.width } else { layout.queue })).h_full()
    }
}

fn queue_action(text: &'static str, c: Colors) -> Div {
    control(c).h(px(interface::size(24.))).px(px(7.)).py(px(2.))
        .child(line(text, 11., interface::list_weight(580.), c.ink))
}

fn compare_width(width: f32) -> f32 {
    (width - 2.).max(700.).max(55. * interface::size(12.))
}

const COLUMNS: [f32; 5] = [0.12, 0.13, 0.12, 0.15, 0.13];

fn compare_head(c: Colors) -> Div {
    let mut head = row().min_h(px(style::header_hit().max(34.))).py(px(3.5)).flex_none().bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line))
        .child(line(["파일명", "Name", "ファイル名"][interface::current()], 11., 540., c.muted).flex_1().pl(px(15.)));
    for (width, title) in COLUMNS.into_iter().zip(["원본 용량", "예상 결과 용량", "예상 절감량", "예상 절감률", "상태"]) {
        head = head.child(center().w(relative(width)).flex_none().px(px(10.))
            .child(label(title, 11., interface::list_weight(600.), c.muted).min_w_0().text_center()
                .line_height(px(interface::size(11.) * 1.35)).whitespace_normal()));
    }
    head.child(center().w(px(5. * interface::size(11.))).flex_none().child(label("제거", 11., 550., c.muted)))
}

fn comparison(book: &Book, note: &'static str, width: f32, c: Colors) -> Div {
    let amount = book.estimate.likely;
    let mut data = row().flex_none();
    for (column, n) in COLUMNS.into_iter().zip([book.size(), book.size().saturating_sub(amount), amount]) {
        let value = if book.data.is_none() { "—".to_owned() } else { bytes(n) };
        data = data.child(center().w(px(width * column)).child(line(value, 12., 480., c.ink)));
    }
    let rate = center().w(px(width * COLUMNS[3]));
    let rate = if book.data.is_some() {
        rate.gap(px(4.)).px(px(8.))
            .child(div().flex_1().max_w(px(7. * interface::size(12.))).h(px(5.)).rounded_full().bg(rgb(c.line))
                .when(book.rate() >= 0.0005, |n| n.child(div().h_full().w(relative(book.rate() as f32)).rounded_full().bg(rgb(c.accent)))))
            .child(label(percent(book.size(), amount), 12., 500., c.ink).w(px(4. * interface::size(12.))).text_right())
    } else { rate.child(label("—", 11., 500., c.muted)) };
    data.child(rate)
        .child(center().w(px(width * COLUMNS[4])).child(line(note, 12., 550., if book.review() { c.gold } else { c.ink })))
}
