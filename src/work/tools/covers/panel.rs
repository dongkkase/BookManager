use super::*;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub compact: bool,
    pub stacked: bool,
    pub width: f32,
    pub main: f32,
    pub preview: f32,
    pub preview_height: f32,
    pub gap: f32,
    pub height: f32,
    pub minimum: f32,
    pub maximum: f32,
    pub files: f32,
}

impl Layout {
    pub(super) fn tab_height(self) -> f32 {
        if self.compact { style::header_hit().max(38.) } else { interface::size(34.).max(44.) }
    }

    pub(super) fn new(s: &Desk) -> Self {
        let extra = (interface::size(17.) - 17.).max(0.);
        let stacked = s.width <= 870.;
        let compact = stacked || s.width <= 1240. || s.height < 760.;
        let width = s.width - if stacked { 34. } else if compact { 24. } else { 40. };
        let gap = if compact { 9. } else { 12. };
        let preview = if stacked { (width - gap) / 2. } else if compact { (s.width * 0.2).max(204.) }
            else { (s.width * 0.192).clamp(238., 330.) };
        let main = if stacked { width } else { width - preview - gap };
        let editor = &s.work.tools.covers;
        // Use the rendered workspace and wrapped options, including localized controls.
        let height = if stacked { (s.height * 0.8).max(510. + extra * 16.) }
            else if editor.panel_height.get() > 0. { editor.panel_height.get() }
            else { (s.height - if compact { 211. } else { 235. } - if s.audio.is_some() { 64. } else { 0. }).max(366.) };
        let preview_height = if stacked { 240. + extra * 6. } else { (height - gap) / 2. };
        let chrome = editor.table_chrome.get();
        let minimum = 90. + if chrome > 0. { chrome.ceil() } else { style::header_hit() + if compact { 42. } else { 50. } };
        let maximum = (height - 188.).max(minimum);
        let ratio = s.work.tools.height;
        let files = if ratio <= 0. {
            let body = if stacked { 130. } else if compact { (s.height * 0.23).clamp(125., 315.) }
                else { (s.height * 0.27).clamp(150., 315.) };
            minimum - 90. + body
        } else { (height - 8.) * ratio };
        Self { compact, stacked, width, main, preview, gap, height, preview_height, minimum, maximum,
            files: files.clamp(minimum, maximum) }
    }
}

pub(super) fn box_panel(c: Colors) -> Div { layout::surface(c).overflow_hidden() }

pub(super) fn storage(method: Method) -> &'static str {
    match method {
        Method::Replace | Method::Append => "파일에 저장",
        Method::Linked | Method::Text => "DB 전용",
        Method::Convert => "변환 파일",
    }
}

impl Desk {
    pub(crate) fn resize_tool_height(&mut self, height: f32) {
        let l = Layout::new(self);
        self.work.tools.height = height.clamp(l.minimum, l.maximum) / (l.height - 8.);
    }

    pub(in crate::work::tools) fn art_scroll(&self, index: usize) -> ScrollHandle {
        let t = &self.work.tools.covers;
        match index {
            47 => t.body.clone(),
            48 => self.work.queues[SLOT].scroll.0.borrow().base_handle.clone(),
            49 => t.sources.clone(),
            50 => t.gallery_scroll.clone(),
            84 => t.table.clone(),
            88 => t.drop_scroll.clone(),
            91 => t.names_scroll.clone(),
            _ => t.help_scroll.clone(),
        }
    }

    pub(in crate::work::tools) fn reveal_art_control(&self, target: Option<(ElementId, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
        let t = &self.work.tools.covers;
        let animate = crate::style::scroll::capture([&t.gallery_scroll, &t.drop_scroll, &t.sources, &t.body]);
        let body = &t.body;
        if let Some((id, mut bounds)) = target {
            let name = match &id {
                ElementId::NamedInteger(n, 8) if n == "tool-choice" => "art-source-engine",
                ElementId::NamedInteger(n, _) | ElementId::Name(n) => n.as_ref(),
                _ => return,
            };
            if matches!(name, "art-gallery-item" | "art-source-card") {
                let list = if name == "art-gallery-item" { &t.gallery_scroll } else { &t.sources };
                let view = list.bounds();
                let mut target = bounds;
                // A card taller than the pane can already cover the entire
                // viewport. Keep its position when tabbing along that row.
                if target.size.height > view.size.height && target.top() < view.bottom() && target.bottom() > view.top() {
                    target.origin.y = view.top().clamp(bounds.top(), bounds.bottom() - view.size.height);
                    target.size.height = view.size.height;
                }
                bounds.origin.y += keyboard::reveal_navigation(list, target);
            } else if name.starts_with("art-source-") && self.split_web() {
                if name == "art-source-pick" { bounds.origin.y += keyboard::reveal(&t.drop_scroll, bounds); }
                bounds.origin.y += keyboard::reveal(&t.sources, bounds);
            }
            if name.starts_with("art-") || matches!(name, "tool-choice" | "tool-check-all") {
                keyboard::reveal(body, bounds);
            }
        } else if t.drop_focus.is_focused(w) {
            let mut bounds = t.drop_scroll.bounds();
            bounds.origin.y += keyboard::reveal(&t.sources, bounds);
            keyboard::reveal(body, bounds);
        } else if t.queue_focus.is_focused(w) {
            let bounds = t.table.bounds();
            keyboard::reveal(body, bounds);
        } else if t.split_focus.is_focused(w) {
            let mut bounds = t.table.bounds();
            bounds.origin.y = bounds.bottom() + px(27.);
            bounds.size.height = px(10.);
            keyboard::reveal(body, bounds);
        } else if t.picker.focus_handle(cx).is_focused(w) && let Some(mut bounds) = t.picker.read(cx).rendered_bounds() {
            if self.split_web() { bounds.origin.y += keyboard::reveal(&t.sources, bounds); }
            keyboard::reveal(body, bounds);
        }
        animate(w, cx);
    }

    fn art_split(&self, l: Layout, cx: &Context<Self>) -> impl IntoElement {
        let c = self.c;
        let t = &self.work.tools.covers;
        let on = t.split_ring || matches!(self.drag, Some(Drag::ToolHeight(..)));
        let key = shell::BarButton::ToolAction("art-grip", 0);
        let amount = if on { 1. } else { self.bar_hover.amount(key) };
        let grip = center().relative().h(px(8.)).w_full().flex_none().id("art-grip").track_focus(&t.split_focus).cursor_row_resize()
            .child(div().absolute().top(px(3.)).w_full().h(px(2.)).rounded_full().bg(rgb(c.accent)).opacity(amount))
            .child(div().w(px(48.)).h(px(3.)).rounded_full().bg(rgb(mix(c.edge, c.ink, amount))).opacity(0.75 + amount * 0.25))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                s.work.tools.covers.split_focus.focus(w, cx);
                if e.click_count == 2 { s.work.tools.height = 0.; }
                else { s.drag = Some(Drag::ToolHeight(f32::from(e.position.y), l.files)); }
                cx.stop_propagation();
                cx.notify();
            }));
        explain(self.bar_button(grip, key, cx), "드래그 또는 위아래 방향키로 크기 조절 · 두 번 클릭하여 초기화", c)
    }

    pub(in crate::work::tools) fn cover_composing(&self, cx: &App) -> bool {
        self.work.tools.covers.picker.read(cx).marked_range.is_some()
    }

    pub(in crate::work::tools) fn cover_workspace(&self, window: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[SLOT];
        let t = &self.work.tools.covers;
        let l = Layout::new(self);
        let empty = q.files.is_empty();
        let state = layout::FileActions { has_files: !empty, eligible: q.files.len(), checked: q.checked, busy: false };
        let help = center().size(px(28.)).rounded(px(7.)).child(icon("CircleHelp", 15., c.muted));
        let extra = row().gap(px(6.)).child(explain(button(help, "art-help", c, cx, |s, w, cx| {
            s.work.tools.covers.help_scroll.set_offset(Point::default());
            s.pop(Menu::ArtHelp, w, cx);
        }), "표지 변경 도움말", c));
        let extra = extra.when(!q.omitted.is_empty() || q.duplicates > 0, |n| {
            let text = interface::translated!("제외 {}", number(q.omitted.len() + q.duplicates));
            n.child(button(chip("AlertCircle", &text, c), "work-excluded", c, cx, |s, w, cx| s.pop(Menu::WorkReport, w, cx)))
        });
        let bar = self.file_toolbar(state, Some(extra), window, cx, |s, i, w, cx| {
            let q = &mut s.work.queues[SLOT];
            if i == 0 { q.check_all(q.checked != q.files.len()); }
            else {
                q.remove(i == 2);
                s.work.tools.covers.group_selected = false;
                s.work.tools.covers.report = None;
            }
            s.cover_tool_tick(w, cx);
        });
        let body = col().relative().size_full().min_h_0().bg(c.surface(c.panel)).child(bar)
            .child(arrival::measure(&t.anchors.panel));
        let content = if empty { self.art_queue(l, window, cx).size_full() } else {
            let comparison = if l.stacked { row().h(px(l.preview_height)).w_full() }
                else { col().w(px(l.preview)).h_full() };
            let comparison = comparison.flex_none().gap(px(l.gap))
                .child(self.compare_art(false, l, cx)).child(self.compare_art(true, l, cx));
            let main = col().min_w_0().when_else(l.stacked, |n| n.w_full().h(px(l.height)).flex_none(),
                |n| n.flex_1().h_full()).child(self.art_queue(l, window, cx).h(px(l.files)).flex_none())
                .child(self.art_split(l, cx)).child(self.art_inputs(cx));
            if l.stacked {
                let scroller = col().gap(px(l.gap)).pr(px(10.)).size_full().id("art-body").overflow_y_scroll().child(comparison).child(main);
                self.scroll_region(scroller, &t.body, 47, cx).h_full()
            } else { row().gap(px(l.gap)).size_full().child(comparison).child(main) }
        };
        let wrap = col().w_full().min_h_0().flex_1().px(px(if l.compact { 12. } else { 20. }))
            .pb(px(if l.compact { 10. } else { 12. })).gap(px(if l.compact { 8. } else { 12. }));
        let measured = t.panel_height.clone();
        let area = col().w_full().flex_1().min_h_0().overflow_hidden().child(content)
            .on_children_prepainted(move |children, w, _| {
                if !empty && !l.stacked && let Some(bounds) = children.first() {
                    let height = f32::from(bounds.size.height);
                    if height > 8. && (height - measured.replace(height)).abs() >= 0.5 { w.refresh(); }
                }
            });
        body.child(wrap.child(area).child(self.art_footer(l, cx)))
            .children(t.new.arrival.flying(t.new.content.as_ref()))
    }

    fn art_footer(&self, l: Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[SLOT];
        let t = &self.work.tools.covers;
        let mut footer = row().w_full().flex_none().rounded(px(13.)).border_1().border_color(rgb(c.line))
            .bg(c.surface(c.card)).shadow(c.card_shadow()).px(px(14.)).py(px(if l.compact { 7. } else { 10. })).gap(px(11.));
        if let Some(r) = &t.report {
            let (symbol, color) = if r.failed > 0 { ("Info", c.danger) }
                else if r.skipped > 0 { ("Square", c.gold) } else { ("CircleCheck", c.good) };
            let mut counts = vec![interface::translated!("저장 {}", number(r.saved))];
            if r.failed > 0 { counts.push(interface::translated!("실패 {}", number(r.failed))); }
            if r.skipped > 0 { counts.push(interface::translated!("중단 {}", number(r.skipped))); }
            let summary = row().gap(px(7.)).min_w_0().child(icon(symbol, 15., color))
                .child(line(counts.join(" · "), 11., 400., color));
            let view = center().gap(px(5.)).py(px(2.)).min_h(px(24.)).text_color(rgb(c.accent))
                .text_size(px(interface::size(11.))).line_height(px(interface::size(11.) * 1.25))
                .font_weight(FontWeight(400.)).child(icon("ClipboardList", 15., c.accent))
                .child(interface::tr("결과 보기"));
            let view = click(view, "cover-report", cx, |s, w, cx| s.pop(Menu::ArtDone, w, cx)).hover(|n| n.underline());
            let reset = center().rounded(px(8.)).min_h(px(interface::size(28.).max(28.))).px(px(9.)).py(px(4.))
                .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).gap(px(6.)).child(icon("RotateCcw", 15., c.ink))
                .child(label("새 작업", 12., 550., c.ink).text_size(px(13.333)).line_height(px(16.667)));
            return footer.gap(px(12.)).child(summary).child(view).child(grow())
                .child(button(reset, "cover-reset", c, cx, Self::reset_cover_job));
        }
        if q.checked > 0 {
            let count = q.checked.saturating_sub(t.missing);
            let ratio = count as f32 / q.checked as f32;
            let meter = interface::translated!("표지 지정 {} / {}", number(count), number(q.checked));
            let progress = div().h(px(6.)).w(px((l.width * 0.124).clamp(52., 173.).max(interface::size(100.)))).rounded_full().bg(rgb(c.line))
                .child(div().h_full().w(relative(ratio)).rounded_full().bg(rgb(c.accent)));
            if l.width > interface::size(555.) { footer = footer.child(progress); }
            let (text, color) = if t.missing == 0 { (interface::tr("저장 준비 완료").to_owned(), c.good) }
                else { (interface::translated!("표지 선택 필요 {}개", number(t.missing)), c.gold) };
            let status = line(text, 11., 620., color).bg(rgb(mix(c.card, color, 0.11))).rounded(px(6.)).px(px(8.)).py(px(4.));
            let hint = if t.by_group { "같은 폴더에서 체크한 파일에 적용" } else { "체크한 파일마다 지정한 표지 적용" };
            let status = status.id("art-readiness");
            let status = if t.policy().backup {
                style::title_hint(status, "백업은 원본 파일 옆 bak 폴더에 보관합니다.", c)
            } else { status };
            footer = footer.child(label(meter, 12., 570., c.ink)).child(status)
                .child(row().flex_1().gap(px(6.)).overflow_hidden()
                    .child(icon(if t.by_group { "Folder" } else { "File" }, 15., c.muted))
                    .child(line(hint, 12., 480., c.muted).flex_1()));
        } else { footer = footer.child(grow()); }
        let ready = q.checked > 0 && t.missing == 0 && !t.new.busy;
        let title = if q.checked > 1 { interface::translated!("{}개 파일에 표지 저장", number(q.checked)) }
            else { interface::tr("표지 저장").to_owned() };
        let save = center().flex_none().rounded(px(8.)).bg(rgb(c.accent)).px(px(16.)).gap(px(6.))
            .h(px(style::header_hit().max(36.))).child(icon("Save", 15., c.button)).child(label(title, 12., 600., c.button));
        if ready {
            footer.child(click(save, "cover-save", cx, Self::art_confirm)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.14))))
                .active(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.24)))))
        } else { footer.child(save.opacity(0.54)) }
    }

    pub(super) fn reset_cover_job(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.work.tools.covers.reset(w, cx);
        self.work.tools.height = 0.;
        let q = &mut self.work.queues[SLOT];
        q.active = (!q.files.is_empty()).then_some(0);
        q.scroll = UniformListScrollHandle::new();
        self.cover_tool_tick(w, cx);
        self.focus.focus(w, cx);
        cx.notify();
    }
}
