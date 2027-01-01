use super::*;

pub(super) struct Results {
    pub(super) visible: bool,
    pub(super) blocked: bool,
    pub(super) current: usize,
    pub(super) focus: FocusHandle,
    scroll: UniformListScrollHandle,
    panel: ScrollHandle,
}

impl Results {
    pub(super) fn new(cx: &Context<Desk>) -> Self {
        Self {
            visible: false, blocked: false, current: 0, focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(), panel: ScrollHandle::new(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.visible = false;
        self.blocked = false;
        self.current = 0;
        self.scroll = UniformListScrollHandle::new();
        self.panel.set_offset(Point::default());
    }

    fn row_height() -> f32 { interface::size(34.).max(42.) }

    fn move_to(&mut self, index: usize, w: &Window, cx: &mut App) {
        self.current = index;
        crate::style::scroll::reveal_row(&self.scroll, index, px(Self::row_height()), w, cx);
    }
}

impl Press {
    pub(in crate::work::tools::writer) fn invalidate_checks(&mut self, session: Option<&Session>) {
        if self.checked.is_none() || session.is_some_and(|s| self.current(s)) { return; }
        self.checked = None;
        self.export_from_header = false;
        self.report = Report::default();
        self.exported = None;
        self.results.clear();
    }

    pub(in crate::work::tools::writer) fn check_scroll(&self) -> ScrollHandle {
        self.results.panel.clone()
    }

    pub(in crate::work::tools::writer) fn issue_scroll(&self) -> ScrollHandle {
        self.results.scroll.0.borrow().base_handle.clone()
    }

    pub(in crate::work::tools::writer) fn blocked(&self) -> bool { self.results.blocked }

    pub(in crate::work::tools::writer) fn dismiss_blocked(&mut self) {
        self.results.blocked = false;
    }
}

fn issue_index(current: usize, count: usize, key: &str, reverse: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let next = match key {
        "home" => 0,
        "end" => last,
        "up" => current.saturating_sub(1),
        "down" => current.saturating_add(1).min(last),
        "tab" if reverse => current.checked_sub(1)?,
        "tab" if current < last => current + 1,
        _ => return None,
    };
    Some(next.min(last))
}

impl Desk {
    pub(super) fn show_writer_checks(&mut self, owner: (String, u64), report: Report, exporting: bool, cx: &mut Context<Self>) -> bool {
        let t = self.studio_mut();
        let Some(s) = &t.session else { return false; };
        if s.work.id != owner.0 || s.project().revision != owner.1 { return false; }
        t.press.checked = Some(owner);
        t.press.results.clear();
        t.press.results.visible = true;
        t.press.results.blocked = exporting && report.errors > 0;
        t.press.report = report;
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn writer_issue_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let t = self.studio();
        let results = &t.press.results;
        let mods = e.keystroke.modifiers;
        if !results.visible || !results.focus.is_focused(w) || mods.control || mods.platform || mods.alt || e.prefer_character_input {
            return false;
        }
        let key = e.keystroke.key.as_str();
        let i = results.current;
        if let Some(next) = issue_index(i, t.press.report.issues.len(), key, mods.shift) {
            self.studio_mut().press.results.move_to(next, w, cx);
        } else if matches!(key, "enter" | "space") {
            if !e.is_held { self.visit_issue(i, w, cx); }
        } else {
            return false;
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::work::tools::writer) fn writer_checks(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Div {
        let p = &self.studio().press;
        if !p.results.visible || !p.current(s) {
            // A closed list is skipped but keeps the next Tab at the end of the editor.
            return div().absolute().size_0().track_focus(&p.results.focus.clone().tab_stop(false));
        }
        let c = self.c;
        let check = &p.report;
        let project = s.project();
        let info = format!("EPUB 3 · {} {} · {} {}", interface::tr("책 구성"), project.chapters.len(),
            editor_label("자료"), project.assets.len());
        let count = check.issues.len();
        let hint = "기본 구조·참조 검사입니다. EPUBCheck는 실행하지 않았습니다.";
        let caption = |text: &str, weight, ink| {
            let face = Lettering::workspace(12., weight, ink);
            shaped_caption(face.shape(text, w), (face.size * 1.4).round())
        };
        let bold = interface::list_weight(700.);
        let status = if count == 0 {
            caption(interface::tr("기본 검사를 통과했습니다."), 550., c.good)
        } else {
            caption(&format!("{} {} · {} {}", interface::tr("오류"), check.errors,
                editor_label("확인"), check.warnings), bold, c.ink)
        };
        let title = style::title_hint(caption(editor_label("검사"), bold, c.ink).id("writer-checks-heading"), hint, c);
        let close_h = editor_icon_height();
        let mut heading = row().w_full().min_h(px(close_h.max(30.))).gap(px(12.)).flex_none()
            .child(title).child(caption(&info, 400., c.muted)).child(status);
        if self.width > 920. {
            let detail = Lettering::workspace(10., 400., c.muted);
            heading = heading.child(detail.ellipsis(interface::tr(hint).to_owned(), (detail.size * 1.4).round()).min_w_0().flex_1());
        }
        let key = crate::shell::BarButton::ToolAction("writer-checks-close", 0);
        let close = center().w(px(29.)).h(px(close_h)).flex_none().rounded(px(5.))
            .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))))
            .child(icon("ToolXmark", 14. * interface::scale(), c.ink));
        let close = click(close, "writer-checks-close", cx, |d, w, cx| {
            let results = &mut d.studio_mut().press.results;
            results.clear();
            results.focus.focus(w, cx);
            cx.notify();
        });
        let close = self.bar_button(close, key, cx);
        let mut panel = col().w_full().flex_none().px(px(18.)).py(px(6.)).bg(rgb(c.card))
            .border_t_1().border_color(rgb(c.line)).child(heading.when(self.width <= 920., |n| n.child(grow())).child(close));
        if count == 0 { return panel; }
        let height = Results::row_height();
        let limit = (self.height * 0.21 - 49.).clamp(height, height.max(106.));
        let area = (height * count as f32).min(limit);
        let list = uniform_list("writer-issues", count, cx.processor(move |d, range: Range<usize>, w, cx| {
            let t = d.studio();
            let Some(session) = &t.session else { return vec![]; };
            let focus = &t.press.results.focus;
            range.filter_map(|i| t.press.report.issues.get(i).map(|item| {
                let title = item.spot.chapter().and_then(|k| session.project().chapters.get(k))
                    .map_or_else(|| editor_label("책 정보"), |ch| if ch.title.is_empty() { interface::tr("장") } else { &ch.title });
                let message = interface::tr(match item.code {
                    "CSS_INVALID" => "CSS 문법을 확인하세요. 오류가 있는 CSS는 적용되지 않습니다.",
                    "CSS_RESOURCE" => "외부 자원, @import, 지원하지 않는 규칙은 사용할 수 없습니다.",
                    _ => &item.message,
                });
                let focused = t.press.results.current == i && d.keys.focus_visible(focus, w);
                let tone = if item.error { c.danger } else { c.gold };
                let severity = if item.error { interface::tr("오류") } else { editor_label("확인") };
                let face = Lettering::workspace(11., 400., c.ink);
                let text_h = (face.size * 1.35).round();
                let entry = row().w_full().h(px(height)).pr(px(10.)).child(row().size_full().px(px(10.))
                    .border_1().border_color(rgb(c.line)).gap(px(18.)).rounded(px(4.))
                    .when(focused, |n| n.border_2().border_color(rgb(c.accent)).px(px(9.)))
                    .child(shaped_caption(Lettering { ink: tone, ..face }.shape(severity, w), text_h))
                    .child(Lettering { weight: bold, ..face }.ellipsis(title.to_owned(), text_h).w(relative(0.19)).min_w_0())
                    .child(face.ellipsis(message.to_owned(), text_h).flex_1().min_w_0())
                    .child(icon("ToolChevronRight", 10. * interface::scale(), c.ink))
                    .id(("writer-check-row", i)).cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |d, _, w, cx| {
                        let r = &mut d.studio_mut().press.results;
                        r.current = i;
                        r.focus.focus(w, cx);
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |d, _, w, cx| d.visit_issue(i, w, cx))));
                style::title_hint(entry.id(("writer-issue", i)), format!("{title} · {message}"), c)
            })).collect::<Vec<_>>()
        })).size_full().smooth_scroll(&p.results.scroll);
        let scroll = p.issue_scroll();
        let list = div().relative().h(px(area)).w_full().flex_none().track_focus(&p.results.focus.clone().tab_stop(true))
            .child(list).child(self.scroll_thumb(&scroll, area, 85, cx));
        panel = panel.child(list);
        let max_height = (self.height * 0.21).min(155.);
        if 13. + close_h.max(30.) + area <= max_height { return panel; }
        let outer = p.check_scroll();
        div().w_full().h(px(max_height)).relative().flex_none().bg(rgb(c.card))
            .child(div().size_full().id("checks-viewport").overflow_y_scroll().smooth_scroll(&outer)
                .child(panel.pr(px(28.))))
            .child(self.scroll_thumb(&outer, max_height, 93, cx))
    }

    pub(in crate::work::tools::writer) fn export_result(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let p = &self.studio().press;
        let file = p.exported.as_ref().filter(|_| p.current(s))?;
        let c = self.c;
        let face = Lettering::workspace(12., 400., c.ink);
        let open = center().flex_none().px(px(11.)).h(px(interface::row_height(32.))).rounded(px(6.))
            .border_1().border_color(rgb(c.line))
            .child(shaped_caption(face.shape(interface::tr("뷰어로 열기"), w), (face.size * 1.4).round()));
        let close = center().w(px(29.)).h(px(editor_icon_height())).flex_none().rounded(px(5.))
            .child(icon("ToolXmark", 14. * interface::scale(), c.ink));
        let open = click(open, "writer-export-open", cx, |d, w, cx| {
            let t = d.studio();
            if let Some(path) = t.press.exported.clone() && t.session.as_ref().is_some_and(|s| t.press.current(s)) {
                d.open_internal_file(path, w, cx);
            }
        });
        let close = click(close, "writer-export-close", cx, |d, w, cx| {
            let p = &mut d.studio_mut().press;
            p.exported = None;
            p.export_origin.focus(w, cx);
            cx.notify();
        });
        Some(row().w_full().flex_none().gap(px(15.)).bg(rgb(c.tint)).px(px(18.)).py(px(if self.height <= 790. { 4. } else { 8. }))
            .child(Lettering::workspace(11., 400., c.ink)
                .ellipsis(file.to_string_lossy().into_owned(), (interface::size(11.) * 1.4).round()).min_w_0().flex_1())
            .child(open).child(style::title_hint(close, "닫기", c)))
    }
}

#[cfg(test)]
mod tests {
    use super::issue_index;

    #[test]
    fn inspection_rows_release_tab_at_the_ends_and_keep_arrows_in_the_list() {
        assert_eq!(issue_index(0, 0, "end", false), None);
        assert_eq!(issue_index(0, 2, "tab", true), None);
        assert_eq!(issue_index(0, 2, "tab", false), Some(1));
        assert_eq!(issue_index(1, 2, "tab", false), None);
        assert_eq!(issue_index(1, 2, "tab", true), Some(0));
        assert_eq!(issue_index(0, 2, "up", false), Some(0));
        assert_eq!(issue_index(1, 2, "down", false), Some(1));
        assert_eq!(issue_index(0, 1800, "end", false), Some(1799));
        assert_eq!(issue_index(1799, 1800, "home", false), Some(0));
    }
}
