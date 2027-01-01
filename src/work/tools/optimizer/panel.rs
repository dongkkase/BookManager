use super::*;
use crate::style::title_hint;
use layout::{FileActions, surface};

pub(super) const STACK_AT: f32 = 950.;
const TITLE: &str = "파일명 변경 미리보기";
const NOTE: &str = "파일명만 변경합니다. 폴더명과 압축 파일 내부는 그대로 유지합니다.";
const SCOPES: [Scope; 3] = [Scope::All, Scope::Books, Scope::Custom];

fn heading(title: &'static str, c: Colors) -> Div {
    row().min_h(px(46.)).w_full().flex_none().px(px(16.)).py(px(10.)).gap(px(6.))
        .border_b_1().border_color(rgb(c.line)).child(line(title, 14., interface::list_weight(670.), c.ink))
}

fn badge(title: impl interface::Caption, ink: u32, bg: u32) -> Div {
    line(title, 12., interface::list_weight(610.), ink).px(px(7.)).py(px(4.)).rounded(px(6.)).bg(rgb(bg))
}

fn button_box(c: Colors) -> Div {
    row().flex_none().h(px(style::header_hit())).gap(px(6.)).px(px(13.))
        .rounded(px(7.)).bg(rgb(c.card)).border_1().border_color(rgb(c.edge))
}

impl Desk {
    pub(in crate::work::tools) fn name_scope(&self) -> usize {
        SCOPES.iter().position(|s| *s == self.work.tools.optimizer.rules.scope).unwrap_or_default()
    }

    pub(in crate::work::tools) fn set_name_scope(&mut self, i: usize) {
        self.work.tools.optimizer.change_rules(|r| r.scope = SCOPES[i]);
    }

    pub(in crate::work::tools) fn name_scroll(&self, index: usize) -> ScrollHandle {
        let t = &self.work.tools.optimizer;
        if index == 31 { t.options.clone() } else { t.scroll.clone() }
    }

    pub(in crate::work::tools) fn name_composing(&self, cx: &App) -> bool {
        let t = &self.work.tools.optimizer;
        t.edit.read(cx).marked_range.is_some() || t.custom.read(cx).marked_range.is_some()
    }

    pub(in crate::work::tools) fn reveal_name_control(&self, target: Option<(ElementId, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
        let t = &self.work.tools.optimizer;
        let animate = crate::style::scroll::capture([&t.scroll, &t.options]);
        let stacked = self.width <= STACK_AT;
        let reveal = |mut bounds: Bounds<Pixels>, inset: Pixels| {
            let mut viewport = t.scroll.bounds();
            viewport.origin.y += inset;
            viewport.size.height -= inset;
            bounds.origin.y += keyboard::reveal_navigation_in(&t.scroll, bounds, viewport, px(0.));
            if stacked { keyboard::reveal(&t.options, bounds); }
        };
        if let Some((id, bounds)) = target {
            let name = match &id {
                ElementId::NamedInteger(name, _) | ElementId::Name(name) => name.as_ref(),
                _ => return,
            };
            match name {
                "opt-check" | "opt-name" | "opt-drop" => reveal(bounds, table::heading_height()),
                "opt-folder" | "opt-folder-drop" => reveal(bounds, px(0.)),
                "name-options" | "tool-choice" => { keyboard::reveal(&t.options, bounds); }
                "opt-check-all" | "name-errors" | "name-rescan" | "opt-page" if stacked => {
                    keyboard::reveal(&t.options, bounds);
                }
                _ => {}
            }
        } else if t.table_focus.is_focused(w) && stacked {
            keyboard::reveal(&t.options, t.scroll.bounds());
        } else if t.custom.focus_handle(cx).is_focused(w) && let Some(bounds) = t.custom.read(cx).rendered_bounds() {
            keyboard::reveal(&t.options, bounds);
        } else if t.edit.focus_handle(cx).is_focused(w) && let Some(bounds) = t.edit.read(cx).rendered_bounds() {
            reveal(bounds, table::heading_height());
        }
        animate(w, cx);
    }

    fn name_rule(&self, i: usize, available: f32, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let r = &t.rules;
        let c = self.c;
        let (text, value, hint) = [
            ("하위 폴더 포함", r.recursive, ""),
            ("숨김 항목 포함", r.hidden, "이름이 점(.)으로 시작하는 파일과 폴더를 포함합니다."),
            ("백업 포함", r.backup, "bak 폴더와 .bak 백업 파일을 포함합니다."),
            ("분리된 한글 합치기", r.modern, "초성·중성·종성으로 분리된 한글을 한 글자로 합칩니다."),
            ("한글 낱자 조합", r.compat, "ㄴㅏ ㅎㅗㄴㅈㅏ → 나 혼자"),
        ][i];
        let enabled = !t.checking && (i != 3 || r.compat) && (i != 4 || r.modern);
        let node = row().gap(px(6.)).py(px(2.)).when(enabled, |n| n.group("checkbox-label"))
            .child(style::native_checkbox(interface::size(15.), value, c).when(!enabled, |n| n.opacity(0.36)));
        let node = if self.width <= STACK_AT {
            node.child(label(name_label(text), 12., 400., c.ink).whitespace_normal().min_w_0())
        } else {
            let font = style::Lettering::workspace(13., 400., c.ink);
            let width = available - 6. - interface::size(15.);
            let lines = font.normal_lines(name_label(text), px(width), None, w);
            node.w_full().child(style::shaped_paragraph(lines, width, (font.size * 1.44).round()))
        };
        if !enabled {
            return div().max_w_full().flex_none().child(title_hint(node.id(("name-disabled", i)), hint, c));
        }
        div().max_w_full().flex_none().child(title_hint(click(node, ("name-options", i), cx, move |s, _, _| {
            s.work.tools.optimizer.change_rules(|r| match i {
                0 => r.recursive = !r.recursive,
                1 => r.hidden = !r.hidden,
                2 => r.backup = !r.backup,
                3 => r.modern = !r.modern,
                _ => r.compat = !r.compat,
            });
        }), hint, c))
    }

    fn optimizer_options(&self, compact: bool, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let c = self.c;
        let inset = if self.tool_compact() { 12. } else { 20. };
        let width = ((self.width - 2. * inset) * 0.23).clamp(240., 348.);
        let gutter = if t.options.max_offset().y > px(0.) { 10. } else { 0. };
        let mut sections = if compact { row().items_stretch().gap(px(10.)).flex_none() } else { col().gap(px(14.)) };
        for (title, range) in [("검사 범위", 0..3), ("교정 규칙", 3..5)] {
            let first = range.start == 0;
            let mut body = if compact {
                row().flex_wrap().gap_x(px(14.)).gap_y(px(6.)).p(px(10.)).child(label(title, 14., 700., c.ink))
            } else { col().px(px(16.)).pt(px(14.)).pb(px(16.)).gap(px(12.)) };
            if first {
                body = body.child(self.tool_select(ToolChoice::NameScope, self.name_scope(), 0, !t.checking, cx)
                    .when(compact, |n| n.w(relative(0.48)).flex_grow(1.)).when(!compact, |n| n.w_full()));
                if t.rules.scope == Scope::Custom {
                    let invalid = t.rules.validate().is_err();
                    let focused = t.custom.focus_handle(cx).is_focused(w);
                    body = body.child(row().relative().h(px(interface::size(28.).max(28.))).w_full().bg(rgb(c.panel))
                        .border_1().border_color(rgb(if invalid { c.danger } else { c.line }))
                        .rounded(px(7.)).px(px(7.)).text_size(px(interface::size(12.))).font_weight(FontWeight(800.))
                        .child(t.custom.clone()).when(focused, |n| n.child(style::visible_ring(c.accent, 11., 4.))));
                }
            }
            for i in range { body = body.child(self.name_rule(i, width - gutter - 34., w, cx)); }
            if !first {
                body = body.child(label("ㄴㅏ ㅎㅗㄴㅈㅏ → 나 혼자", 11., 400., c.muted).when(compact, |n| n.w_full()));
            }
            sections = sections.child(surface(c).when(compact, |n| n.flex_1().min_w_0())
                .when(!compact, |n| n.flex_none().child(heading(title, c))).child(body));
        }
        let note = row().items_start().gap(px(10.)).rounded(px(10.)).bg(rgb(c.tint)).flex_none()
            .when(compact, |n| n.px(px(10.)).py(px(5.))).when(!compact, |n| n.p(px(14.)))
            .child(icon("Info", 16., c.accent))
            .child(label(NOTE, if compact { 12. } else { 13. }, 400., c.accent).min_w_0().flex_1()
                .line_height(px(interface::size(20.))).whitespace_normal());
        if compact { return col().w_full().flex_none().gap(px(10.)).child(sections).child(note); }
        let pane = div().id("name-options-pane").size_full().overflow_y_scroll().pr(px(gutter)).child(sections.child(note));
        self.scroll_region(pane, &t.options, 31, cx).flex_none().h_full()
            .w(px(width))
    }

    fn optimizer_overview(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.optimizer;
        let stale = t.modified();
        let all = !stale && t.ready > 0 && t.checked == t.ready;
        let ink = if all { c.accent } else { c.ink };
        let toggle = button_box(c).when(all, |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent)))
            .child(icon("ToolSquareCheck", 12. * interface::scale(), ink)).child(label("전체 선택/해제", 11., interface::list_weight(700.), ink));
        let mut bar = row().w_full().flex_none().gap(px(6.)).border_b_1().border_color(rgb(c.line))
            .px(px(if self.tool_compact() { 6. } else { 12. })).py(px(if self.tool_compact() { 6. } else { 9. }));
        bar = if stale || t.checking || t.ready == 0 { bar.child(toggle.opacity(0.4)) }
            else { bar.child(button(toggle, "opt-check-all", c, cx, |s, _, _| s.work.tools.optimizer.select(None))) };
        let roots = if t.paths.len() == 1 { t.paths[0].to_string_lossy().into_owned() }
            else { interface::translated!("검사 경로 {}개", number(t.paths.len())) };
        bar = bar.child(line(roots, 12., 400., c.muted).flex_1());
        if !t.list.errors.is_empty() {
            let errors = interface::translated!("검사 오류 {}개", number(t.list.errors.len()));
            bar = bar.child(button(label(errors, 12., 600., c.danger).p(px(4.)).rounded(px(5.)),
                "name-errors", c, cx, |s, w, cx| s.pop(Menu::OptimizeLog(true), w, cx)));
        }
        let rescan = button_box(c).child(icon("ToolRotateRight", 14. * interface::scale(), c.ink)).child(label("다시 검사", 11., interface::list_weight(700.), c.ink));
        if t.checking || t.rules.validate().is_err() { return bar.child(rescan.opacity(0.45)); }
        bar.child(button(rescan, "name-rescan", c, cx, |s, w, cx| s.start_name_scan(vec![], false, w, cx)))
    }

    fn optimizer_rows(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.optimizer;
        let stale = t.modified();
        let valid = t.rules.validate().is_ok();
        let mut title = heading(TITLE, c);
        if !t.list.rows.is_empty() && !stale {
            title = title.child(grow()).child(badge(interface::tr("{}개 파일 체크").replace("{}", &number(t.checked)), c.accent, c.tint));
        }
        let mut pane = surface(c).flex_1().min_w_0().min_h_0().overflow_hidden().child(title);
        if !t.paths.is_empty() { pane = pane.child(self.optimizer_overview(cx)); }
        if t.paths.is_empty() && valid {
            return pane.child(self.tool_empty(TITLE, "폴더 및 파일을 이 화면으로 드래그 앤 드롭하세요", NOTE, true, true, cx));
        }
        if !valid || stale || t.list.rows.is_empty() {
            let name = if stale { "RefreshCw" } else if !valid { "AlertCircle" } else { "Check" };
            let message = if !valid { "확장자를 입력하세요. 예) txt, zip, cbz" }
                else if stale { "변경한 설정으로 다시 검사하세요." }
                else { "변경할 파일명이 없습니다." };
            pane = pane.children(t.removed.before(0)).child(col().flex_1().min_h_0().items_center().justify_center().child(icon(name, 28., c.muted))
                .child(label(name_label(message), 14., interface::list_weight(900.), c.muted).line_height(px(interface::size(14.) * 1.5)).whitespace_normal()));
        } else {
            pane = pane.child(self.name_table(cx));
        }
        if !stale && !t.paths.is_empty() {
            let total = interface::translated!("검사 {}개  ·  변경 후보 {}개  ·  이름 중복 {}개",
                number(t.list.scanned), number(t.list.rows.len()), number(t.conflicts));
            pane = pane.child(center().h(px(interface::row_height(27.))).flex_none().border_t_1().border_color(rgb(c.line))
                .bg(rgb(c.panel)).child(line(total, 11., 530., c.muted)));
        }
        pane
    }

    pub(in crate::work::tools) fn optimizer_workspace(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.optimizer;
        let narrow = self.width <= STACK_AT;
        let compact = self.tool_compact();
        let stale = t.modified();
        let state = FileActions {
            has_files: !t.paths.is_empty(), eligible: if stale { 0 } else { t.ready },
            checked: if stale { 0 } else { t.checked }, busy: t.checking,
        };
        let undo = t.undo.as_ref().map(|_| {
            let entry = button_box(c).child(icon("ToolRotateLeft", 12., c.ink))
                .when(!narrow, |n| n.child(label("최근 이름 변경 취소", 12., 600., c.ink)));
            if t.checking { return entry.opacity(0.45); }
            div().child(title_hint(button(entry, "opt-undo", c, cx, |s, w, cx| s.run_optimizer(true, w, cx)), "최근 이름 변경 취소", c))
        });
        let bar = self.file_toolbar(state, undo, w, cx, |s, i, _, cx| {
            s.commit_name_edit(cx);
            let t = &mut s.work.tools.optimizer;
            if t.checking || (i < 2 && t.modified()) { return; }
            match i {
                0 => t.select(None),
                1 => t.exclude(None),
                _ => t.clear_preview(),
            }
        });
        let gap = px((self.width * 0.015).clamp(12., 24.));
        let options = self.optimizer_options(narrow, w, cx);
        let preview = self.optimizer_rows(cx);
        let body = if narrow {
            let list = col().id("name-options-pane").size_full().gap(gap).overflow_y_scroll()
                .when(t.options.max_offset().y > px(0.), |n| n.pr(px(10.)))
                .child(options).child(preview.min_h(px(interface::row_height(320.))));
            self.scroll_region(list, &t.options, 31, cx)
        } else {
            row().items_stretch().w_full().min_h_0().flex_1().gap(gap).child(options).child(preview)
        };
        let hint = if !t.list.rows.is_empty() && !stale { "새 파일명을 눌러 수정할 수 있습니다. 확인 필요 항목은 검토 후 직접 선택하세요." }
            else if t.paths.is_empty() { "폴더나 파일을 끌어오거나 상단 도구 모음에서 추가하세요." } else { NOTE };
        let status = label(hint, 11., 400., c.muted).whitespace_normal().min_w_0().flex_1();
        let mut foot = surface(c).flex_row().items_center().gap(px(14.)).px(px(14.)).py(px(if compact { 7. } else { 10. }))
            .flex_none().child(status);
        if t.report.is_some() {
            foot = foot.child(button(label(name_label("최근 결과"), 12., 600., c.accent).p(px(5.)).rounded(px(5.)),
                "opt-report", c, cx, |s, w, cx| s.pop(Menu::OptimizeLog(false), w, cx)));
        }
        let mut text = name_label("최적화 실행").to_owned();
        if state.checked > 0 { text.push_str(&format!(" ({})", number(state.checked))); }
        let save = center().rounded(px(8.)).h(px(interface::row_height(36.))).flex_none().px(px(16.))
            .bg(rgb(c.accent)).child(label(text, 12., interface::list_weight(630.), c.button));
        foot = if state.checked == 0 || t.checking { foot.child(save.opacity(0.5)) }
            else { foot.child(click(save, "opt-save", cx, |s, w, cx| s.run_optimizer(false, w, cx))
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.13)))).active(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.22))))) };
        col().size_full().min_h_0().bg(c.surface(c.panel)).child(bar)
            .child(col().flex_1().min_h_0().gap(px(if compact { 8. } else { 12. })).px(px(if compact { 12. } else { 20. }))
                .pb(px(if compact { 10. } else { 12. })).child(body).child(foot))
    }
}
