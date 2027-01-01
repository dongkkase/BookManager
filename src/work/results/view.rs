use super::*;

fn tools_height() -> f32 {
    style::header_hit().max(interface::size(28.) + 2.)
}

// The result dialog balances its short two-line caption. Keep the target
// name together when both halves fit, even near the wrap threshold.
fn handoff_lines(face: Lettering, title: &str, width: f32, w: &Window) -> Vec<ShapedLine> {
    let width = px(width);
    let lines = face.keep_all_lines(title, width, w);
    if lines.len() != 2 { return lines; }
    let split = if title.contains(' ') {
        title.match_indices(' ').nth(title.matches(' ').count() / 2)
            .map(|(at, _)| at)
    } else {
        title.char_indices().nth(title.chars().count().div_ceil(2)).map(|(at, _)| at)
    };
    if let Some(at) = split {
        let first = face.localized(&title[..at], w);
        let second = face.localized(title[at..].trim_start(), w);
        if first.width <= width && second.width <= width { return vec![first, second]; }
    }
    lines
}

fn row_height(plain: bool) -> f32 {
    let em = interface::size(12.);
    if plain { (em * 1.55).max(22.) } else { (em * 4.7).max(61.) }
}

impl Desk {
    fn result_control(&self, kind: Control, node: Div, cx: &Context<Self>) -> Stateful<Div> {
        let p = &self.work.results;
        let c = self.c;
        let key = shell::BarButton::Result(self.menu, kind as usize);
        let t = self.bar_hover.amount(key);
        let primary = kind == Control::Continue || (kind == Control::Close && self.menu == Menu::MetaDone);
        let node = node.flex_none().when(p.keyboard && p.focus == kind, |n| n.shadow(style::choice_ring(c, false, true)));
        let face = if primary {
            node.bg(rgb(mix(c.accent, c.ink, t * 0.14))).border_color(rgba(0))
        } else if kind == Control::Format && p.plain {
            node.bg(rgb(mix(c.tint, c.hover, t))).border_color(rgba(0))
        } else if kind == Control::Dismiss {
            node
        } else {
            node.bg(rgb(mix(c.card, c.hover, t)))
        };
        #[cfg(feature="visual-checks")]
        let face = {
            let targets = p.targets.clone();
            face.on_children_prepainted(move |items, _, _| {
                if let Some(child) = items.first() { targets.borrow_mut().insert(kind, child.center()); }
            })
        };
        let action = click(face, ("log-control", kind as usize), cx, move |s, w, cx| s.activate_result(kind, w, cx))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                s.focus_result(kind, w, cx);
                cx.stop_propagation();
            }));
        self.bar_button(action, key, cx).active(|n| n.border_color(rgba(0)))
    }

    fn result_overview(&self, r: &Report, w: &Window) -> Div {
        let c = self.c;
        let [saved, skipped, errors] = r.counts();
        let n = number(r.entries.len());
        let ok = number(saved);
        let (total, successes) = if interface::current() == 1 { (&ok, &n) } else { (&n, &ok) };
        let (glyph, text, color) = if r.cancelled {
            ("AlertCircle", interface::tr("작업이 중단되었습니다").to_string(), c.gold)
        } else if r.entries.is_empty() {
            ("Info", interface::tr("작업 결과").to_string(), c.accent)
        } else if errors > 0 {
            ("AlertCircle", interface::translated!("오류 발생 · {}건 중 {}건 성공", total, successes), c.danger)
        } else if skipped > 0 {
            ("AlertCircle", interface::translated!("건너뛴 항목 있음 · {}건 중 {}건 성공", total, successes), c.gold)
        } else if self.menu == Menu::MetaDone {
            ("CircleCheck", interface::translated!("{}개 저장 완료", ok), c.accent)
        } else {
            ("CircleCheck", interface::translated!("작업 완료 · {} / {}건", ok, n), c.accent)
        };
        let counts = interface::translated!("성공 {}건  ·  건너뜀 {}건  ·  오류 {}건", ok, number(skipped), number(errors));
        let title = Lettering::listing(14., 680., c.ink);
        let detail = Lettering::workspace(12., 460., c.muted);
        let mut content = col().flex_1().gap(px(4.))
            .child(shaped_caption(title.localized(&text, w), leading(title.size, 1.5)))
            .child(shaped_caption(detail.localized(&counts.replace("  ·  ", " · "), w), leading(detail.size, 1.5)));
        for warning in &r.warnings { content = content.child(line(warning.clone(), 12., 600., c.gold)); }
        let summary = row().w_full().flex_none().rounded(px(10.)).bg(rgb(mix(c.card, c.line, 0.32)))
            .gap(px(13.)).px(px(17.)).py(px(if self.height <= 630. { 9. } else { 14. }))
            .min_h(px(if self.height <= 630. { 61. } else { 71. }))
            .child(if glyph == "CircleCheck" {
                center().size(px(24.)).flex_none().border_2().border_color(rgb(color)).rounded_full()
                    .child(icon("Check", 14., color))
            } else { center().flex_none().child(icon(glyph, 26., color)) }).child(content);
        if r.summary.is_empty() { summary }
        else { div().flex_none().child(explain(summary.id("log-summary"), r.summary.clone(), c)) }
    }

    fn result_tools(&self, r: &Report, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.work.results;
        let h = px(style::header_hit());
        let field = row().min_w_0().flex_1().flex_basis(px(156.)).gap(px(8.)).rounded(c.round(8.)).bg(rgb(c.panel))
            .border_1().border_color(rgb(if p.focus == Control::Search { c.accent } else { c.line })).h(px(tools_height())).px(px(10.))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                s.focus_result(Control::Search, w, cx);
                cx.stop_propagation();
            }))
            .when(p.focus == Control::Search, |n| n.shadow(vec![style::outline_ring(c.tint, 2.)]))
            .child(icon("Search", 15., c.muted))
            .child(self.inline_search("clear-log-search", &p.input, 12., w, cx).text_size(px(interface::size(12.))))
            .when(!p.query.trim().is_empty(), |n| n.child(
                shaped_caption(Lettering::workspace(11., 450., c.muted)
                    .localized(&format!("{} / {}", number(p.filtered.rows.len()), number(r.entries.len())), w), leading(interface::size(11.), 1.5))));
        let mut tools = row().flex_none().w_full().flex_wrap().justify_end().gap(px(8.)).child(field);
        for (action, glyph, title) in [
            (Control::Format, if p.plain { "List" } else { "FileText" }, if p.plain { "목록 보기" } else { "원문 보기" }),
            (Control::Copy, "Files", "전체 복사"),
        ] {
            let ink = if action == Control::Format && p.plain {
                self.bar_colors(shell::BarButton::Result(self.menu, action as usize), true).0
            } else { c.ink };
            let node = outline(c).h(h).px(px(12.)).gap(px(7.)).child(icon(glyph, 15., ink))
                .child(shaped_caption(Lettering::workspace(12., 580., ink).localized(interface::tr(title), w),
                    leading(interface::size(12.), 1.25)));
            if r.entries.is_empty() { tools = tools.child(node.opacity(0.5)); continue; }
            let button = self.result_control(action, node, cx);
            tools = tools.child(if action == Control::Format { title_hint(button, title, c) } else { button });
        }
        tools
    }

    fn log_entry_row(&self, index: usize, width: f32, w: &Window, cx: &Context<Self>) -> Option<(Div, f32)> {
        let c = self.c;
        let p = &self.work.results;
        let virtualized = p.filtered.size(p.plain) > VIRTUAL_LIMIT;
        let h = px(row_height(p.plain));
        let selected = p.all_selected && p.focus == Control::Rows;
        let area = Passage::ResultLog(p.serial);
        if p.plain {
            let text = p.filtered.lines.get(index)?.clone();
            let entry = div().text_size(px(interface::size(12.))).font_family(interface::code_family())
                .font_weight(FontWeight::NORMAL).text_color(rgb(c.ink)).line_height(h).whitespace_nowrap();
            let content = if selected && !virtualized && !text.is_empty() {
                let selection = HighlightStyle {
                    color: Some(rgb(c.button).into()), background_color: Some(rgb(c.accent).into()), ..Default::default()
                };
                let marks = vec![(0..text.len(), selection)];
                let (field, text) = self.selectable_rich(entry, area, index, text.into(), marks, cx);
                field.child(text)
            } else {
                self.selectable(entry, area, index, text, cx)
            };
            let row = row().h(h).flex_none().min_w_full().px(px(12.))
                .when(selected && virtualized, |n| n.bg(rgb(c.tint))).child(content);
            return Some((row, f32::from(h)));
        }
        let r = p.report.as_ref()?;
        let entry = r.entries.get(*p.filtered.rows.get(index)?)?;
        let color = match entry.kind { Outcome::Saved => c.good, Outcome::Skipped => c.gold, Outcome::Error => c.danger };
        let label = Lettering::listing(11., 620., color);
        let badge_text = label.localized(interface::tr(entry.kind.name()), w);
        let badge_width = f32::from(badge_text.width) + 14.;
        let alpha = if matches!(entry.kind, Outcome::Error) { 0.11 } else { 0.10 };
        let badge = center().rounded(px(5.)).px(px(7.)).py(px(4.)).flex_none()
            .bg(rgb(mix(c.card, color, alpha))).child(shaped_caption(badge_text, leading(label.size, 1.4)));
        let format = (self.menu == Menu::MetaDone).then(|| {
            let mut face = Lettering::listing(11., 620., c.accent);
            face.spacing = 0.04;
            face.shape(&intake::ext(&entry.path).to_uppercase(), w)
        });
        let (name, detail) = entry.display_lines(self.menu == Menu::EpubLog);
        let tip = if detail.is_empty() { name.clone() } else { format!("{name}\n{detail}") };
        let mut details = col().min_w_0().flex_1().gap(px(3.));
        let mut height = 19. + if !name.is_empty() && !detail.is_empty() { 3. } else { 0. };
        let mut available = width - 20.;
        if !virtualized {
            available -= badge_width;
            if let Some(format) = &format { available -= f32::from(format.width) + 18.; }
        }
        for (part, text) in [name, detail].into_iter().enumerate() {
            if text.is_empty() { continue; }
            let weight = if part == 0 { interface::list_weight(630.) } else { 450. };
            let ink = if part == 0 { c.ink } else { c.muted };
            let block = if virtualized {
                let style = style::text_style(12., weight, ink).w_full().line_height(px(interface::size(12.) * 1.5)).truncate();
                self.selectable(style, area, index * 2 + part, text.replace('\n', " "), cx)
            } else {
                let face = Lettering::workspace(12., weight, ink);
                let paragraph = style::Paragraph::file_lines(&text, face, available, face.size * 1.5, w);
                height += paragraph.height();
                self.selectable_paragraph(area, index * 2 + part, paragraph, cx)
            };
            details = details.child(block);
        }
        let details = title_hint(details.id(("log-item", index)), tip, c);
        let row = row().w_full().min_h(h).py(px(9.)).px(px(6.)).gap(px(8.)).flex_none()
            .when(virtualized, |n| n.h(h).overflow_hidden()).border_b_1().border_color(rgb(c.line))
            .when(selected, |n| n.bg(rgb(c.tint)));
        let row = if let Some(format) = format {
            row.child(center().flex_none().rounded(px(4.)).bg(rgb(c.tint)).px(px(5.)).py(px(2.))
                .child(shaped_caption(format, leading(label.size, 1.4))))
                .child(details).child(badge)
        } else { row.child(badge).child(details) };
        let row = div().w_full().flex_none().child(row.id(("log-row", index)).when(!selected, |n| n.hover(move |n| n.bg(rgb(c.panel)))));
        Some((row, height.max(f32::from(h))))
    }

    pub(crate) fn result_scroll(&self) -> ScrollHandle {
        self.work.results.scroll.0.borrow().base_handle.clone()
    }

    fn result_list(&self, width: f32, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let p = &self.work.results;
        let c = self.c;
        let len = p.filtered.size(p.plain);
        let handle = self.result_scroll();
        let plain = p.plain && len > 0;
        let mut panel = col().w_full().flex_1().relative().overflow_hidden().max_h(px(366.))
            .when(plain, |n| n.border_1().border_color(rgb(if p.textarea() && p.focus == Control::Rows { c.accent } else { c.line }))
                .bg(rgb(c.panel)).rounded(c.round(8.)))
            .when(p.keyboard && p.focus == Control::Rows, |n| n.shadow(style::choice_ring(c, false, true)))
            .when(len > 0, |n| n.cursor_text().on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                s.select_result_text(w, cx);
                cx.stop_propagation();
            })));
        if len == 0 {
            let text = if p.pending { "검색 중…" } else if p.query.trim().is_empty() { "작업 내역이 없습니다" } else { "일치하는 내역이 없습니다" };
            let glyph = if p.query.trim().is_empty() { "FileText" } else { "Search" };
            return (panel.child(col().size_full().items_center().justify_center().gap(px(10.))
                .child(icon(glyph, 24., c.muted)).child(shaped_caption(Lettering::workspace(12., 450., c.muted)
                    .localized(interface::tr(text), w), leading(interface::size(12.), 1.5)))), 126.);
        }
        if len <= VIRTUAL_LIMIT {
            // Use the painted lines for dialog height and drag selection, including long paths.
            let mut height = 0.;
            let rows = (0..len).filter_map(|i| self.log_entry_row(i, width, w, cx)).map(|(row, h)| {
                height += h;
                row
            });
            let body = col().id("log-wrapped").size_full().overflow_y_scroll().when(p.plain, |n| n.overflow_x_scroll().py(px(12.)))
                .children(rows);
            let list_height = if p.plain { 320. } else { height.clamp(61., 366.) };
            return (panel.child(self.scroll_region(body, &handle, 5, cx)), list_height);
        }
        let before = (handle.bounds().size.height, handle.max_offset().y);
        let id = cx.entity_id();
        let bar = self.scroll_thumb(&handle, f32::from(before.0), 5, cx);
        let body = uniform_list(if p.plain { "plain-results" } else { "row-results" }, len,
            cx.processor(move |s, range: std::ops::Range<usize>, w, cx| range.filter_map(|i| {
                s.log_entry_row(i, width, w, cx).map(|(row, _)| row)
            }).collect::<Vec<_>>()))
            .smooth_scroll(&p.scroll).size_full().pr(px(8.)).on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        panel = panel.on_children_prepainted(move |_, w, _| {
            if before != (handle.bounds().size.height, handle.max_offset().y) { w.on_next_frame(move |_, cx| cx.notify(id)); }
        });
        (panel.child(body).child(bar), if p.plain { 320. } else { 366. })
    }

    fn result_footer(&self, inset: f32, width: f32, min_height: f32, w: &Window, cx: &Context<Self>) -> (Div, f32) {
        let c = self.c;
        let p = &self.work.results;
        let meta = self.menu == Menu::MetaDone;
        let height = style::header_hit().max(36.);
        let face = Lettering::workspace(12., 580., if meta { c.button } else { c.ink });
        let line_height = leading(face.size, 1.25);
        let label = face.localized(interface::tr(if meta { "확인" } else { "닫기" }), w);
        let message = if p.missing_output { Some((MISSING_OUTPUT, c.danger)) }
            else if p.copied { Some(("복사됨", c.muted)) } else { None };
        let mut footer_height = min_height;
        let mut room = width - 2. * (inset + 1.) - f32::from(label.width) - 26. - 8.;
        let close = outline(c).h(px(height)).px(px(12.)).child(shaped_caption(label, line_height));
        let mut actions = row().flex_none().gap(px(8.)).child(self.result_control(Control::Close, close, cx));
        if p.has_next() && !self.transfer_locked()
            && let Some((tab, _)) = p.report.as_ref().and_then(|r| r.next.as_ref()) {
            let title = if *tab == Tab::Renamer { "내부 파일명 변경 이어서 하기" } else { "메타데이터 관리 이어서 하기" };
            let face = Lettering { ink: c.button, ..face };
            let title = interface::tr(title);
            let label = face.localized(title, w);
            // The close button keeps its natural width. Only the status and
            // the inner content of the next button share any deficit.
            let inner = f32::from(label.width) + 25.;
            room -= 26. + 8.;
            let notice = message.map_or(0., |(text, ink)| {
                f32::from(Lettering::workspace(12., 450., ink).localized(interface::tr(text), w).width)
            });
            let shrink = (room / (inner + notice)).min(1.);
            let button_width = inner * shrink;
            room -= button_width;
            let lines = if shrink == 1. { vec![label] }
                else { handoff_lines(face, title, (button_width - 25.).max(1.), w) };
            let button_height = height.max(lines.len() as f32 * line_height + 14.);
            footer_height += button_height - height;
            let n = outline(c).h(px(button_height)).w(px(button_width + 26.)).px(px(12.)).gap(px(9.))
                .child(icon("ArrowRight", 16., c.button))
                .child(col().items_center().flex_1().children(lines.into_iter().map(|line| shaped_caption(line, line_height))));
            actions = if p.checking.is_some() {
                actions.child(n.bg(rgb(c.accent)).border_color(rgba(0)).opacity(0.5))
            } else { actions.child(self.result_control(Control::Continue, n, cx)) };
        }
        let mut status = col().min_w_0().flex_1();
        if let Some((text, ink)) = message {
            let face = Lettering::workspace(12., 450., ink);
            let lines = face.normal_lines(interface::tr(text), px(room.max(1.)), None, w);
            let h = leading(face.size, 1.5);
            footer_height = footer_height.max(min_height - height + h * lines.len() as f32);
            status = status.children(lines.into_iter().map(|line| shaped_caption(line, h)));
        }
        let footer = row().w_full().flex_none().h(px(footer_height)).px(px(inset)).gap(px(8.))
            .border_t_1().border_color(rgb(c.line)).child(status).child(actions);
        (footer, footer_height)
    }

    pub(crate) fn result_window(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let panel = &self.work.results;
        let Some(report) = &panel.report else { return div(); };
        let epub = self.menu == Menu::EpubLog;
        let meta = self.menu == Menu::MetaDone;
        let compact = self.height <= 630.;
        let inset = if compact { 12. } else { (self.width * 0.02).clamp(14., 22.) };
        let gap = if compact && epub { 7. } else if compact { 10. } else { 14. };
        let width = (if epub { 760_f32 } else if meta { 590. } else { 650. }).min(self.width - 32.);
        let cap = if compact { interface::row_height(if epub { 49. } else { 51. }) }
            else { 29. + style::header_hit().max(interface::size(17.) * 1.5).max(36.) };
        let footer = if compact { interface::row_height(if epub { 51. } else { 55. }) }
            else { 29. + style::header_hit().max(36.) };
        let (actions, footer) = self.result_footer(inset, width, footer, w, cx);
        let summary = (interface::size(14.) + interface::size(12.)) * 1.5
            + report.warnings.len() as f32 * (interface::size(17.) + 4.)
            + if compact { 22. } else { 32. };
        let fixed = cap + footer + 2. * (inset + gap) + summary + tools_height() + 2.;
        let (rows, measured) = self.result_list(width - 2. * (inset + 1.), w, cx);
        let list = if report.entries.len() >= 6 { 366. } else { measured };
        let height = (if epub { 740. } else { fixed + list }).min(self.height - 32.);
        let title = if epub || meta { report.title } else { "상세 작업 결과 로그" };
        let mut face = Lettering::listing(17., 680., c.ink);
        face.spacing = -0.035;
        let dismiss = self.bar_icon("X", shell::BarButton::Result(self.menu, Control::Dismiss as usize), false);
        let header = row().w_full().flex_none().px(px(inset)).h(px(cap)).border_b_1().border_color(rgb(c.line))
            .child(row().flex_1().overflow_hidden().child(shaped_caption(face.localized(interface::tr(title), w),
                leading(face.size, 1.5))))
            .child(self.result_control(Control::Dismiss, dismiss, cx));
        let mut content = col().w_full().flex_1().gap(px(gap)).p(px(inset)).child(self.result_overview(report, w));
        if epub && panel.query.trim().is_empty() {
            let ideal = self.compact_overview_height();
            let max = ((height - cap - footer - 2. * inset) * if compact { 0.48 } else { 0.47 }).min(height - fixed - gap - 76.);
            if max > 60. { content = content.child(self.compact_overview(ideal.min(max), &panel.overview, cx)); }
        }
        content = content.child(self.result_tools(report, w, cx)).child(rows);
        let pane = col().w(px(width)).h(px(height)).rounded(c.card_radius()).overflow_hidden()
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(c.floating_shadow())
            .child(header).child(content).child(actions);
        center().absolute().top_0().left_0().size_full().occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.focus_result(Control::Dialog, w, cx)))
            .child(style::backdrop(c.scrim(), 5.)).child(pane)
    }
}
