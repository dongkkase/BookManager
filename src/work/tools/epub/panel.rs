use super::*;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub width: f32,
    pub inset: f32,
    pub short: bool,
    pub gap: f32,
    pub queue: f32,
    pub left: f32,
    pub right: f32,
    pub stacked: bool,
    pub tabs: bool,
}

impl Layout {
    pub(super) fn new(s: &Desk) -> Self {
        let short = s.height <= 760.;
        let width = s.width - if s.tool_compact() { 24. } else { 40. };
        let inset = (s.width * 0.012).clamp(12., 20.);
        let gap = if short { 8. } else { 12. };
        let bulk = s.work.tools.epub.count() > 4;
        let queue = if s.width <= 880. { 260. } else { (width * 0.24).clamp(295., 368.) };
        let editor = if bulk { width - queue - gap } else { width };
        let vertical = editor < 970_f32.max(67. * interface::size(12.));
        let left = if vertical { editor } else { (editor * 0.27).clamp(306., 410.) };
        let right = if vertical { editor } else { editor - left - gap };
        Self { width, short, inset, gap, queue, left, right, stacked: vertical && !bulk, tabs: vertical && bulk }
    }

    pub fn header(&self) -> f32 { control_height() + if self.short { 13. } else { 17. } }
}

impl Desk {
    pub(in crate::work::tools) fn epub_scroll(&self, index: usize) -> ScrollHandle {
        let t = &self.work.tools.epub;
        match index {
            40 => t.body.clone(),
            41 => t.settings.clone(),
            42 => t.summary.clone(),
            43 => t.resource_pane.clone(),
            44 => t.assets.clone(),
            81 => t.queue_panel.clone(),
            82 => t.table.clone(),
            83 => t.compare_table.clone(),
            _ => t.scroll.0.borrow().base_handle.clone(),
        }
    }

    pub(in crate::work::tools) fn reveal_epub_control(&self, target: Option<(ElementId, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
        let t = &self.work.tools.epub;
        let animate = crate::style::scroll::capture([&t.assets, &t.table, &t.settings, &t.summary, &t.resource_pane,
            &t.body, &t.queue_panel, &t.compare_table]);
        let reveal = |section, mut bounds: Bounds<Pixels>| {
            if section == 44 {
                bounds.origin.x += keyboard::reveal_column(&t.table, bounds);
                let mut viewport = t.table.bounds();
                viewport.origin.y += px(36.);
                viewport.size.height -= px(36.);
                bounds.origin.y += keyboard::reveal_navigation_in(&t.assets, bounds, viewport, px(0.));
            }
            let scope = match section {
                41 => Some(&t.settings), 42 => Some(&t.summary), 43 | 44 => Some(&t.resource_pane), _ => None,
            };
            if let Some(inner) = scope { bounds.origin.y += keyboard::reveal_navigation(inner, bounds); }
            keyboard::reveal_navigation(&t.body, bounds);
        };
        if let Some((id, bounds)) = target {
            let name = match &id {
                ElementId::NamedInteger(name, 2 | 3) if name == "tool-choice" => "epub-res-filter",
                ElementId::NamedInteger(name, 4 | 5) if name == "tool-choice" => "epub-books-filter",
                ElementId::NamedInteger(name, _) | ElementId::Name(name) => name.as_ref(),
                _ => return,
            };
            if name == "epub-set-option" {
                let side = px(interface::size(15.));
                let origin = point(bounds.left(), bounds.center().y - side * 0.5);
                reveal(41, Bounds::new(origin, size(side, side)));
            }
            else if name.starts_with("epub-set-") { reveal(41, bounds); }
            else if name.starts_with("epub-info-") { reveal(42, bounds); }
            else if name.starts_with("epub-item-") { reveal(44, bounds); }
            else if name.starts_with("epub-res-") { reveal(43, bounds); }
            else if name.starts_with("epub-tab") || name == "compact-copy" { reveal(40, bounds); }
            else if t.count() <= 4 && matches!(name, "compact-backup" | "compact-all") { t.body.set_offset(Point::default()); }
            else if t.count() > 4 && matches!(name, "compact-backup" | "compact-all" | "epub-help" | "epub-books-filter" |
                "compact-compare" | "epub-just" | "epub-all-books" | "epub-reset-query" | "epub-reveal-book") {
                keyboard::reveal(&t.queue_panel, bounds);
            }
        } else if t.queue_focus.is_focused(w) && t.count() <= 4 {
            t.body.set_offset(Point::default());
        } else if t.queue_focus.is_focused(w) {
            keyboard::reveal(&t.queue_panel, t.scroll.0.borrow().base_handle.bounds());
            if t.compare && let Some((_, remove)) = t.queue_button {
                let x = if remove { -t.compare_table.max_offset().x } else { px(0.) };
                t.compare_table.set_offset(point(x, px(0.)));
            }
        } else if t.filters.books.focus_handle(cx).is_focused(w) {
            if let Some(bounds) = t.filters.books.read(cx).rendered_bounds() {
                keyboard::reveal(&t.queue_panel, bounds);
            }
        } else if t.table_focus.is_focused(w) {
            reveal(43, t.table.bounds());
        } else if t.quality.is_focused(w) {
            if let Some(b) = t.quality_bounds.get() { reveal(41, b); }
        } else {
            let fields = [(&t.dimension, 41), (&t.filters.assets, 43)].into_iter()
                .chain(t.overrides.values().flatten().map(|field| (field, 44)));
            for (field, section) in fields {
                if field.focus_handle(cx).is_focused(w) && let Some(b) = field.read(cx).rendered_bounds() {
                    reveal(section, b);
                    break;
                }
            }
        }
        animate(w, cx);
    }

    fn epub_tabs(&self, data: &Analysis, cx: &Context<Self>) -> Div {
        let c = self.c;
        let show = self.work.tools.epub.show_resources;
        let mut tabs = row().flex_none().mt(px(10.)).gap(px(4.)).px(px(10.)).py(px(7.)).rounded_t(px(13.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card));
        for (i, name) in ["SlidersHorizontal", "List"].iter().enumerate() {
            let active = show == (i == 1);
            let ink = if active { c.accent } else { c.ink };
            let title = if i == 0 { interface::tr("최적화 설정").to_string() }
                else { format!("{} · {}", interface::tr("내부 자료"), number(data.resources.len())) };
            let tab = control(c).border_0().when(active, |n| n.bg(rgb(c.tint))).child(icon(name, 14., ink))
                .child(line(title, 12., interface::list_weight(620.), ink));
            tabs = tabs.child(button(tab, ("epub-tab", i), c, cx, move |s, _, _| s.work.tools.epub.show_resources = i == 1));
        }
        tabs.child(grow()).when(!show, |n| n.child(self.epub_reset(cx)))
    }

    fn epub_selection(&self, l: Layout, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let Some(item) = t.selected() else { return div(); };
        let Some(data) = &item.data else {
            return layout::surface(c).flex_1().min_h(px(210.)).gap(px(10.)).justify_center().items_center().p(px(20.))
                .child(icon("AlertTriangle", 28., c.gold)).child(line(item.name.clone(), 15., interface::list_weight(670.), c.ink))
                .child(label(item.error.clone(), 13., 440., c.muted).whitespace_normal())
                .child(self.epub_recheck(cx));
        };
        let gap = px(l.gap);
        if l.stacked {
            return col().flex_none().w_full().gap(gap)
                .child(self.epub_summary(l, item, data, cx))
                .child(self.epub_settings(l, item, data, cx))
                .child(self.epub_resources(l, item, data, w, cx));
        }
        if l.tabs {
            let mut area = col().w_full().flex_1().min_h(px(420_f32.max(28. * interface::size(12.))));
            area = area.child(self.epub_summary(l, item, data, cx)).child(self.epub_tabs(data, cx));
            return if t.show_resources { area.child(self.epub_resources(l, item, data, w, cx)) }
                else { area.child(self.epub_settings(l, item, data, cx)) };
        }
        row().items_start().w_full().flex_1().min_h(px(346_f32.max(25. * interface::size(12.)))).gap(gap)
            .child(self.epub_settings(l, item, data, cx).w(px(l.left)).h_full().flex_none())
            .child(col().h_full().flex_1().min_w_0().gap(gap)
                .child(self.epub_summary(l, item, data, cx))
                .child(self.epub_resources(l, item, data, w, cx)))
    }

    fn epub_footer(&self, l: Layout, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.epub;
        let c = self.c;
        let (size, saved, ready) = t.estimates;
        let mut foot = row().w_full().flex_none().gap(px(14.)).px(px(14.)).py(px(if l.short { 7. } else { 10. }))
            .min_h(px(if l.short { 52. } else { 58. }))
            .border_1().border_color(rgb(c.line)).rounded(px(13.)).bg(c.surface(c.card)).shadow(c.card_shadow());
        let mut totals = row().gap_x(px(10.)).gap_y(px(6.)).flex_wrap().min_w_0();
        if ready > 0 {
            totals = totals.child(label(interface::translated!("체크한 {}개 예상", number(ready)), 12., 490., c.muted))
                .child(row().gap(px(5.)).flex_none().child(line(bytes(size), 12., interface::list_weight(620.), c.ink)).child(icon("ArrowRight", 14., c.muted))
                    .child(line(bytes(size.saturating_sub(saved)), 12., interface::list_weight(620.), c.ink)))
                .child(label(format!("{} {}", interface::tr("예상 절감량"), bytes(saved)), 11., interface::list_weight(610.), c.accent)
                    .line_height(px(interface::size(11.) * 1.5)).px(px(7.)).py(px(3.)).rounded(px(6.)).bg(rgb(c.tint)));
        } else if t.checked == 0 {
            totals = totals.child(line("실행할 EPUB 파일을 체크하세요.", 12., 550., c.muted));
        }
        if t.checked > ready {
            totals = totals.child(line(interface::translated!("{}개 검사 필요", number(t.checked - ready)), 12., interface::list_weight(600.), c.gold));
        }
        let (hint, glyph, ink) = if t.backup { ("용량이 줄면 원본을 bak 폴더에 백업한 뒤 저장합니다.", "ShieldCheck", c.good) }
            else { ("용량이 줄면 백업 없이 원본 파일에 저장합니다.", "AlertTriangle", c.gold) };
        let text = row().gap(px(6.)).min_w_0().child(icon(glyph, 14., ink))
            .child(label(hint, 11., 420., if t.backup { c.muted } else { ink })
                .min_w_0().whitespace_normal().line_height(px(interface::size(11.) * 1.5)));
        foot = foot.child(row().flex_1().min_w_0().flex_wrap().gap_x(px(12.)).gap_y(px(4.))
            .child(totals).child(text));
        if !t.logs.is_empty() {
            let report = row().gap(px(5.)).min_h(px(24.)).child(icon("ClipboardList", 15., c.accent))
                .child(line("작업 결과 보기", 12., interface::list_weight(610.), c.accent));
            foot = foot.child(button(report, "compact-report", c, cx, |s, w, cx| s.pop(Menu::EpubLog, w, cx)));
        }
        let title = if ready == 0 { epub_label("최적화 실행").into() } else { format!("{} ({ready})", epub_label("최적화 실행")) };
        let run = center().flex_none().gap(px(6.)).px(px(16.)).h(px(style::header_hit().max(36.)))
            .rounded(px(8.)).bg(rgb(c.accent)).child(icon("Play", 16., c.button)).child(label(title, 12., interface::list_weight(630.), c.button));
        let foot = if ready == 0 { foot.child(run.opacity(0.45)) }
            else { foot.child(self.epub_button(run, "compact-save", None, false, cx, Self::save_epubs)) };
        foot.child(div().absolute().size_0().track_focus(&t.after_result))
    }

    pub(in crate::work::tools) fn epub_workspace(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let state = layout::FileActions { has_files: t.count() > 0, eligible: t.count(), checked: t.checked, busy: false };
        let bar = self.file_toolbar(state, None, w, cx, |s, i, w, cx| {
            let t = &mut s.work.tools.epub;
            match i {
                0 => t.check_all(false, false, cx),
                1 => t.exclude(None, w, cx),
                _ => t.clear_books(w, cx),
            }
        });
        // Switching from the table to cards, or to an empty list, replaces
        // the whole queue. Keyboard navigation resumes just after the toolbar.
        let full = col().size_full().min_h_0().bg(c.surface(c.panel)).child(bar)
            .when(t.removed_row.is_none(), |n| n.child(div().absolute().size_0().track_focus(&t.removed_origin)));
        if t.books.is_empty() {
            let empty = self.tool_empty("EPUB 용량 최적화", "EPUB 파일이나 폴더를 끌어오거나 상단 도구 모음에서 추가하세요.",
                "", true, false, cx);
            return full.child(col().flex_1().min_h_0().px(px(if self.tool_compact() { 12. } else { 20. })).pb(px(12.))
                .child(layout::surface(c).flex_1().min_h_0().overflow_hidden().child(empty)));
        }
        let l = Layout::new(self);
        let cards = t.count() <= 4;
        let mut body = row().flex_1().w_full().min_h_0().overflow_hidden().gap(px(l.gap));
        if !cards { body = body.child(self.epub_books(l, w, cx)); }
        if !t.compare {
            let mut content = col().id("epub-main").size_full().overflow_y_scroll().gap(px(l.gap));
            if cards { content = content.child(self.epub_books(l, w, cx)); }
            content = content.child(self.epub_selection(l, w, cx));
            body = body.child(self.scroll_region(content, &t.body, 40, cx).h_full().overflow_hidden());
        }
        full.child(col().flex_1().min_h_0().w_full().gap(px(l.gap))
            .px(px((self.width - l.width) * 0.5)).pb(px(if l.short { 8. } else { 12. }))
            .child(body).child(self.epub_footer(l, cx)))
    }
}
