use super::*;

pub(super) fn text(value: impl interface::Caption, c: Colors) -> Div {
    label(value, 13., 400., c.muted).whitespace_normal().min_w_0().line_height(px(interface::size(20.8)))
}

pub(super) fn backup_warning(c: Colors) -> Div {
    text("백업을 남기지 않습니다. 저장 완료 후 원본 복원 기능은 제공하지 않습니다. 새 메타데이터와 작은 준비 파일을 저장할 여유 공간은 필요합니다.", c)
        .p(px(10.)).rounded(px(8.)).text_color(rgb(c.gold)).bg(rgb(mix(c.card, c.gold, 0.1)))
}

pub(super) fn heading_step() -> f32 {
    (interface::size(14.) * if interface::current() == 2 { 1.59 } else { 1.45 }).round()
}

pub(super) fn action(c: Colors, primary: bool) -> Div {
    let color = if primary { c.accent } else { c.line };
    center().min_w_0().h(px((interface::size(13.) * 1.45).round() + 16.)).gap(px(6.)).px(px(10.)).rounded(px(7.))
        .bg(rgb(if primary { c.accent } else { c.card })).border_1().border_color(rgb(color))
}

impl Desk {
    pub(super) fn tag_button(&self, node: Div, name: &'static str, index: Option<usize>, cx: &Context<Self>,
        handler: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Stateful<Div> {
        let c = self.c;
        let id: ElementId = index.map_or_else(|| name.into(), |i| (name, i).into());
        let key = shell::BarButton::ToolAction(name, index.unwrap_or(0));
        let over = self.bar_hover.amount(key);
        let t = &self.work.tools.tags;
        let bg = match name {
            "tag-preview" | "tag-scope-scan" => mix(c.accent, c.ink, 0.13 * over),
            "tag-scope-tab" if t.library == (index == Some(1)) => c.tint,
            "tag-scope-all" if t.rows().iter().all(|item| item.checked) => mix(c.soft, c.hover, over),
            _ => mix(c.card, c.hover, over),
        };
        self.bar_button(click(node.bg(rgb(bg)), id, cx, handler), key, cx)
    }

    pub(in crate::work::tools) fn tag_composing(&self, cx: &App) -> bool {
        let t = &self.work.tools.tags;
        t.values.iter().chain([&t.search, &t.query]).any(|f| f.read(cx).marked_range.is_some())
    }

    fn cbz_toolbar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let state = layout::FileActions {
            has_files: !t.rows().is_empty(), eligible: t.rows().len(), checked: t.checked(), busy: false,
        };
        self.file_toolbar(state, None, w, cx, |s, i, _, _| {
            let t = &mut s.work.tools.tags;
            match i {
                0 => t.select(None, false),
                _ if t.library => {
                    for item in &mut t.libraries { item.checked = false; }
                    t.invalidate();
                }
                1 => t.select(None, true),
                _ => t.update_targets(vec![], true),
            }
        })
    }

    pub(in crate::work::tools) fn tag_scroll(&self, index: usize) -> ScrollHandle {
        let t = &self.work.tools.tags;
        match index {
            33 => &t.targets,
            34 => &t.body,
            35 => &t.scope,
            80 => &t.samples,
            36..=37 => &t.existing[index - 36],
            _ => unreachable!(),
        }.clone()
    }

    pub(in crate::work::tools) fn reveal_tag_control(&self, target: Option<(ElementId, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
        let t = &self.work.tools.tags;
        let animate = crate::style::scroll::capture([&t.targets, &t.scope, &t.existing[0], &t.existing[1], &t.body]);
        let reveal = |inner: Option<&ScrollHandle>, outer: &ScrollHandle, mut bounds: Bounds<Pixels>| {
            if let Some(inner) = inner { bounds.origin.y += keyboard::reveal_navigation(inner, bounds); }
            keyboard::reveal_navigation(outer, bounds);
        };
        if let Some((id, bounds)) = target {
            let (name, index) = match &id {
                ElementId::NamedInteger(name, index) => (name.as_ref(), *index as usize),
                ElementId::Name(name) => (name.as_ref(), 0),
                _ => return,
            };
            match name {
                "tag-path" => {
                    let side = px(interface::size(15.).max(15.));
                    let check = Bounds::new(point(bounds.left(), bounds.center().y - side * 0.5), size(side, side));
                    reveal(Some(&t.targets), &t.scope, check);
                }
                "tag-remove" => reveal(Some(&t.targets), &t.scope, bounds),
                "tag-existing" => reveal(Some(&t.existing[index % 2]), &t.body, bounds),
                "tag-remove-value" => {
                    let viewport = t.body.bounds();
                    if bounds.bottom() <= viewport.top() || bounds.top() >= viewport.bottom() {
                        keyboard::reveal_navigation(&t.body, bounds);
                    } else {
                        let mut target = bounds;
                        let padding = t.filters.get().pinned_height(&t.body);
                        target.origin.y -= padding;
                        target.size.height += padding;
                        keyboard::reveal(&t.body, target);
                    }
                }
                "tag-apply" => {}
                _ if name.starts_with("tag-scope") => reveal(None, &t.scope, bounds),
                _ if name.starts_with("tag-") || name == "tool-choice" => reveal(None, &t.body, bounds),
                _ => {}
            }
        } else if t.targets_focus.is_focused(w) {
            reveal(None, &t.scope, t.targets.bounds());
        } else if t.samples_focus.is_focused(w) {
            reveal(None, &t.body, t.samples.bounds());
        } else if t.search.focus_handle(cx).is_focused(w) {
            if let Some(bounds) = t.search.read(cx).rendered_bounds() { reveal(None, &t.scope, bounds); }
        } else {
            for field in [&t.query, &t.values[0], &t.values[1]] {
                if field.focus_handle(cx).is_focused(w) && let Some(bounds) = field.read(cx).rendered_bounds() {
                    reveal(None, &t.body, bounds);
                }
            }
        }
        animate(w, cx);
    }

    fn tag_target(&self, i: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.tags;
        let file = &t.rows()[i];
        let path = file.path.display().to_string();
        let book = (!t.library).then(|| self.lib.lookup(&file.path)).flatten();
        let subtitle = match book.map(|id| self.lib.books[id].size) {
            Some(size) if size > 0 => format!("{} · {path}", dialogs::bytes(size)),
            _ => path.clone(),
        };
        let details = col().min_w_0().flex_1().gap(px(3.))
            .child(line(file.name.clone(), 13., interface::list_weight(640.), c.ink)).child(line(subtitle, 11., 400., c.muted));
        let art = if t.library {
            center().flex_none().child(icon("ToolFolder", interface::size(13.), c.muted))
        } else {
            let archive = file.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cbz"));
            self.tool_artwork(book, 29., 41., if archive { "FileArchive" } else { "Folder" }, 17.)
        };
        let toggle = row().group("checkbox-label").flex_1().min_w_0().gap(px(10.)).h_full()
            .child(style::native_checkbox(interface::size(15.).max(15.), file.checked, c))
            .child(art).child(details);
        let checked = file.checked;
        let height = ((interface::size(13.) * 1.45).round() + (interface::size(11.) * 1.45).round() + 3.)
            .max(if t.library { 32. } else { 41. });
        let last = t.visible.iter().skip(t.page * PAGE).take(PAGE).next_back() == Some(&i);
        let mut entry = row().id(("tag-entry", i)).h(px(height + if last { 16. } else { 17. })).flex_none().px(px(8.)).gap(px(6.))
            .when(!last, |n| n.border_b_1().border_color(rgb(if t.library { c.hover } else { c.line })))
            .when(checked, |n| n.bg(rgb(mix(c.card, c.tint, 0.55))))
            .hover(move |n| n.bg(rgb(if checked { c.tint } else { c.hover })))
            .child(style::title_hint(click(toggle, ("tag-path", i), cx,
                move |s, _, _| s.work.tools.tags.select(Some(i), false)), path, c));
        if !t.library {
            let key = shell::BarButton::ToolAction("tag-remove", i);
            let over = self.bar_hover.amount(key);
            let side = interface::size(12.);
            let height = if self.height <= 760. { (side + 10.).max(27.) } else { style::header_hit().max(side + 10.) };
            let remove = center().w(px(22.)).h(px(height)).rounded(px(7.))
                .bg(rgba((c.hover << 8) | (255. * over).round() as u32))
                .child(icon("ToolXmark", side, mix(c.muted, c.ink, over)));
            let remove = click(remove, ("tag-remove", i), cx,
                move |s, w, cx| {
                    let t = &mut s.work.tools.tags;
                    // Removing a path on a later page replaces every mounted row.
                    t.removed_slot = if t.page == 0 {
                        t.visible.iter().take(PAGE).position(|&id| id == i).unwrap_or_default()
                    } else { 0 };
                    t.select(Some(i), true);
                    t.removed_origin.focus(w, cx);
                });
            entry = entry.child(style::title_hint(self.bar_button(remove, key, cx), tag_label("목록에서 제외"), c));
        }
        div().flex_none().child(entry)
    }

    fn tag_page_height(&self, scope: bool) -> f32 {
        let small = scope && self.height <= 760.;
        let padding = if small { 10. } else if scope { 12. } else { 16. };
        let minimum = if small { 27. } else { style::header_hit() };
        ((interface::size(13.) * 1.45).round() + padding).max(minimum)
    }

    pub(super) fn tag_pages(&self, current: usize, pages: usize, scope: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut nav = row().w_full().justify_between().gap(px(6.)).flex_none().pt(px(8.));
        for (i, title) in ["이전", "다음"].into_iter().enumerate() {
            let page = if i == 0 { current.saturating_sub(1) } else { (current + 1).min(pages - 1) };
            if i == 1 { nav = nav.child(label(match interface::current() {
                1 => format!("Page {} / {}", current + 1, pages),
                2 => format!("{} / {}ページ", current + 1, pages),
                _ => format!("{} / {}쪽", current + 1, pages),
            }, 12., 400., c.muted)); }
            let child = action(c, false).h(px(self.tag_page_height(scope))).px(px(if scope { 8. } else { 10. }))
                .child(label(title, 13., interface::list_weight(630.), c.ink));
            let id = if scope { "tag-scope-page" } else { "tag-result-page" };
            nav = if page == current {
                nav.children(self.work.tools.tags.page_origin.before(usize::from(scope))).child(child.opacity(0.5))
            } else {
                nav.child(self.tag_button(child, id, Some(i), cx, move |s, w, cx| {
                    let t = &mut s.work.tools.tags;
                    if scope { t.page = page; t.targets.set_offset(Point::default()); }
                    else { t.result_page = page; t.body.set_offset(Point::default()); }
                    if page == 0 || page + 1 == pages { t.page_origin.leave_at(usize::from(scope), w, cx); }
                }))
            };
        }
        nav
    }

    pub(super) fn tag_search(&self, scope: bool, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let t = &self.work.tools.tags;
        let (id, field) = if scope { ("tag-target-query", &t.search) } else { ("tag-query", &t.query) };
        let c = self.c;
        let icon_size = interface::size(12.);
        let search = row().h(px(style::header_hit().max(33.))).px(px(9.)).gap(px((20. - icon_size).max(0.))).rounded(px(7.))
            .font(interface::ui_font(400.)).text_size(px(icon_size)).bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .when(field.focus_handle(cx).is_focused(w), |n| {
                n.shadow(vec![style::outline_ring(c.accent, 3.), style::outline_ring(c.card, 1.)])
            }).child(icon("ToolMagnifyingGlass", icon_size, c.muted)).child(self.inline_search(id, field, 10., w, cx));
        TextInput::label(field, search, cx)
    }

    fn tag_targets(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.tags;
        let mut items = col().id("tag-targets").size_full().overflow_y_scroll()
            .when(t.targets.max_offset().y > px(0.), |n| n.pr(px(10.)));
        // Tab continues at the checkbox that moved into the removed row's position.
        let rows = &t.visible[(t.page * PAGE).min(t.visible.len())..];
        let origin = t.removed_slot.min(rows.len().min(PAGE));
        for (slot, &i) in rows.iter().take(PAGE).enumerate() {
            items = items.child(self.tag_target(i, cx).when(slot == origin, |n| n.track_focus(&t.removed_origin)));
        }
        if origin == rows.len().min(PAGE) {
            items = items.child(div().h_0().track_focus(&t.removed_origin));
        }
        if t.visible.is_empty() {
            let hint = if !t.rows().is_empty() { "표시할 검사 대상이 없습니다." }
                else if t.library { "등록된 라이브러리가 없습니다. 폴더·파일 우클릭 메뉴에서도 검사 대상을 추가할 수 있습니다." }
                else { "폴더 또는 CBZ 파일을 추가하세요. 상단의 폴더 추가·파일 추가 버튼도 사용할 수 있습니다." };
            items = items.child(label(hint, 12., 400., c.muted).whitespace_normal().line_height(px(interface::size(19.2)))
                .text_center().w_full().px(px(10.)).py(px(19.)));
        }
        let count = interface::translated!("{} / {}개", number(t.visible.len()), number(t.rows().len()));
        let small = self.height <= 760.;
        let foot_height = if small { 27. } else { style::header_hit() };
        let mut foot = row().flex_none().min_h(px(foot_height)).mt(px(6.)).child(label(count, 12., 400., c.muted)).child(grow());
        if !t.library {
            let trash = center().w(px(16. + interface::size(11.))).h(px(foot_height))
                .rounded(px(7.)).child(icon("ContextTrash", interface::size(11.), c.ink));
            foot = if t.provided.is_empty() { foot.child(trash.opacity(0.43)) }
                else { foot.child(style::title_hint(self.tag_button(trash, "tag-scope-clear", None, cx,
                    |s, w, cx| {
                        let t = &mut s.work.tools.tags;
                        t.update_targets(vec![], true);
                        t.removed_origin.focus(w, cx);
                    }), "추가 목록 비우기", c)) };
        }
        // The legacy target list and its viewport have independent minima.
        // Its footer can extend underneath the following inspection controls.
        col().flex_1().min_h(px(100.)).mt(px(8.))
            .child(self.tag_search(true, w, cx).flex_none().mb(px(8.)))
            .child(col().flex_1().min_h(px(70.)).rounded(px(7.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                .track_focus(&t.targets_focus)
                .when(self.keys.focus_visible(&t.targets_focus, w), |n| n.shadow(style::choice_ring(c, false, true)))
                .overflow_hidden().child(self.scroll_region(items, &t.targets, 33, cx)))
            .child(foot).when(t.pages() > 1, |n| n.child(self.tag_pages(t.page, t.pages(), true, cx)))
    }

    fn tag_inspection_help(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let face = style::Lettering::workspace(12., 400., self.c.muted);
        let step = style::leading(face.size, 1.5);
        let indent = px(face.size * 1.06);
        let title = interface::tr("검사 안내 · 파일은 변경하지 않습니다");
        let lines = face.indented_lines(title, px(width), indent, None, w);
        let summary = col().relative().w_full().flex_none()
            .children(lines.into_iter().enumerate().map(|(i, line)|
                style::shaped_caption(line, step).when(i == 0, |n| n.ml(indent))))
            .child(style::summary_marker(t.details, step, self.c.muted));
        let mut details = col().flex_none().gap(px(8.)).child(click(summary, "tag-scope-help", cx, |s, _, _| {
            let t = &mut s.work.tools.tags;
            t.details = !t.details;
        }));
        if !t.details { return details; }
        let scan = if t.add { "검사 후 항목을 입력하고 변경 내용을 미리 확인합니다. ComicInfo.xml이 없는 CBZ에는 저장할 때 새로 생성합니다." }
            else { "목록 검사는 압축파일 목록과 ComicInfo.xml을 읽으며 파일을 수정하지 않습니다. 저장은 메타데이터 관리와 같은 방식으로 처리하고 변경한 장르·태그를 다시 확인합니다. bak·숨김 폴더와 심볼릭 링크는 제외합니다." };
        for help in ["라이브러리 등록 없이 추가한 폴더·CBZ 중 체크한 대상만 검사합니다. 폴더는 하위 CBZ를 포함하며 중복 파일은 한 번만 검사합니다.",
            scan, "일반 ZIP 구조의 CBZ를 지원합니다. ZIP64·암호화·분할 압축, 2 GiB 초과 파일 등은 수정하지 않습니다."] {
            let lines = face.normal_lines(interface::tr(help), px(width), None, w);
            details = details.child(style::shaped_paragraph(lines, width, style::leading(face.size, 1.6)));
        }
        details.pb(px(8.))
    }

    fn tag_scope(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let small = self.height <= 760.;
        let height = px(if small { 27. } else { style::header_hit() });
        let padding = px(if small { 4. } else { 7. });
        let caption = |title: &'static str, ink| label(title, 13., interface::list_weight(630.), ink)
            .min_w_0().whitespace_normal().text_center().line_height(px(interface::size(13.) * 1.45));
        let control = |primary| action(c, primary).h_auto().min_h(height).py(padding);
        let fold = center().size(px(28.)).rounded(px(7.))
            .child(icon(if t.folded { "ToolAngleDown" } else { "ToolAngleUp" }, interface::size(13.), c.muted));
        let top = row().flex_none().gap(px(8.)).child(icon("ToolFolderOpen", interface::size(12.), c.ink))
            .child(label(tag_label("검사 대상"), 12., interface::list_weight(700.), c.ink)).child(grow())
            .child(explain(self.tag_button(fold, "tag-scope-fold", None, cx, |s, _, _| {
                let t = &mut s.work.tools.tags;
                t.folded = !t.folded;
            }), if t.folded { "목록 펼치기" } else { "목록 접기" }, c));
        let mut tabs = row().items_stretch().flex_none().border_1().border_color(rgb(c.line)).rounded(px(5.)).overflow_hidden();
        let mut actions = row().items_stretch().flex_none().gap(px(6.));
        for (i, (tab, title, name)) in [("추가한 파일", "폴더 추가", "ToolFolderPlus"),
            ("검사할 라이브러리", "파일 추가", "ToolFileCirclePlus")].into_iter().enumerate() {
            let selected = t.library == (i == 1);
            let ink = if selected { c.accent } else { c.ink };
            let entry = center().gap(px(6.)).flex_1().min_w_0().min_h(height).px(px(5.)).py(padding)
                .when(selected, |n| n.bg(rgb(c.tint))).when(i == 1, |n| n.border_l_1().border_color(rgb(c.line)))
                .child(caption(tab, ink))
                .when(i == 0, |n| n.child(label(number(t.provided.len()), 13., 400., ink).flex_none().opacity(0.8)));
            tabs = tabs.child(self.tag_button(entry, "tag-scope-tab", Some(i), cx, move |s, w, cx| {
                let t = &mut s.work.tools.tags;
                t.use_libraries(i == 1);
                t.search.update(cx, |v, cx| v.set("", w, cx));
            }));
            let add = control(false).flex_1().child(icon(name, interface::size(13.), c.ink)).child(caption(title, c.ink));
            actions = actions.child(self.tag_button(add, "tag-scope-add", Some(i), cx, move |s, w, cx| s.choose_work_files(i == 0, w, cx)));
        }
        let checked = t.checked();
        let count = t.rows().len();
        let all = checked == count && count > 0;
        let ink = if all { c.accent } else { c.ink };
        let toggle = control(false).when(all, |n| n.bg(rgb(c.soft)))
            .child(icon(if all { "ToolSquareCheck" } else { "ToolSquare" }, interface::size(13.), ink)).child(caption("전체 선택/해제", ink))
            .child(grow()).child(label(format!("{}/{}", number(checked), number(count)), 12., 400., c.muted));
        let controls = col().flex_none().gap(px(10.)).child(top).child(tabs).child(actions);
        let controls = if count == 0 { controls.child(toggle.opacity(0.45)) }
            else { controls.child(self.tag_button(toggle, "tag-scope-all", None, cx, |s, _, _| s.work.tools.tags.select(None, false))) };
        let scan = control(true).flex_none().child(icon("ToolMagnifyingGlass", interface::size(13.), c.button))
            .child(caption("장르·태그 검사", c.button));
        let bottom = col().flex_none().block_mouse_except_scroll().pt(px(10.)).gap(px(if small { 5. } else { 8. }));
        let bottom = if checked == 0 {
            let bg = rgb(mix(c.card, c.accent, 0.5));
            bottom.child(scan.bg(bg).border_color(bg))
        }
            else { bottom.child(self.tag_button(scan, "tag-scope-scan", None, cx, Self::scan_cbz)) };
        let change = if t.add { Tool::RemoveTags } else { Tool::AddTags };
        let inset = if small { 10. } else { 15. };
        let gutter = if t.scope.max_offset().y > px(0.) { 10. } else { 0. };
        let width = self.tag_scope_width() - 2. * (inset + 1.) - gutter;
        let bottom = bottom.child(self.tag_button(control(false).child(icon("ToolClock", interface::size(13.), c.ink))
            .child(caption(tag_label("중단된 작업 확인"), c.ink)), "tag-scope-recover", None, cx, Self::cbz_pending))
            .child(self.tag_button(control(false).child(icon(if t.add { "Minus" } else { "Plus" }, interface::size(13.), c.accent))
                .child(caption(if t.add { "일괄 제거로 전환" } else { "일괄 추가로 전환" }, c.accent)),
                "tag-scope-switch", None, cx, move |s, w, cx| s.open_tool(change, vec![], w, cx)))
            .child(self.tag_inspection_help(width, w, cx));
        let pane = col().id("tag-scope").size_full().overflow_y_scroll().p(px(inset)).pr(px(inset + gutter))
            .child(controls).when(!t.folded, |n| n.child(self.tag_targets(w, cx))).child(bottom);
        layout::surface(c).flex_none().overflow_hidden().w(px(self.tag_scope_width())).h_full().child(self.scroll_region(pane, &t.scope, 35, cx))
    }

    fn tag_scope_width(&self) -> f32 {
        if self.width <= 800. { 250. } else { ((self.width - self.tag_gap() * 2.) * 0.26).clamp(284., 380.) }
    }

    pub(super) fn tag_panel_width(&self) -> f32 {
        let scrollbar = if self.work.tools.tags.body.max_offset().y > px(0.) { 10. } else { 0. };
        self.width - self.tag_gap() * 3. - self.tag_scope_width() - 4. - scrollbar
    }

    fn tag_gap(&self) -> f32 { (self.width * 0.015).clamp(12., 24.) }

    pub(in crate::work::tools) fn tag_workspace(&self, w: &Window, cx: &Context<Self>) -> Div {
        let gap = px(self.tag_gap());
        col().size_full().bg(self.c.surface(self.c.panel)).child(self.cbz_toolbar(w, cx))
            .child(row().flex_1().w_full().min_h_0().gap(gap).px(gap).pb(gap)
                .child(self.tag_scope(w, cx)).child(self.cbz_body(w, cx)))
    }
}
