use super::*;
use panel::{action, text};

fn cloud_tag(name: &str, count: usize, selected: bool, c: Colors, w: &Window) -> Div {
    let ink = if selected { c.accent } else { c.ink };
    let background = if selected { c.tint } else { c.card };
    let face = style::Lettering::listing(13., 630., ink);
    let line = face.shape(name, w);
    let height = style::leading(interface::size(13.), 1.45);
    // Preserve natural width for flex wrapping without clipping unusually long tags.
    let caption = if line.width <= px(180.) {
        style::shaped_caption(line, height)
    } else {
        label(name.to_owned(), 13., face.weight, ink).min_w_0().whitespace_normal().line_height(px(height))
    };
    row().gap(px(6.)).px(px(10.)).min_h(px(33.)).py(px(6.)).max_w_full().flex_none()
        .rounded(px(8.)).bg(rgb(background)).border_1().border_color(rgb(if selected { c.accent } else { c.line }))
        .child(caption)
        .when(count > 0, |n| n.child(label(number(count), 12., 400., ink).px(px(5.)).py(px(1.)).flex_none()
            .rounded(px(3.)).bg(rgb(if selected { c.card } else { mix(c.card, 0x7f7f7f, 0.16) }))))
}

impl Desk {
    fn tag_toggle(&self, auto: bool, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let title = if auto { "권/화/전체 권수 자동 수정" } else { "원본 백업 보관" };
        let checked = if auto { t.auto } else { t.backup };
        let title = tag_label(title);
        let face = style::Lettering::workspace(13., 400., c.ink);
        let line = face.shape(title, w);
        let side = interface::size(15.).max(15.);
        let caption = if line.width + px(side + 8.) <= px(self.tag_copy_width()) {
            let height = style::shaped_height(&line, w);
            style::shaped_caption(line, height)
        } else {
            label(title, 13., 400., c.ink).whitespace_normal().min_w_0()
        };
        let node = row().group("checkbox-label").gap(px(8.)).min_h(px(side))
            .child(style::native_checkbox(side, checked, c)).child(caption);
        row().child(click(node, if auto { "tag-auto" } else { "tag-backup" }, cx, move |s, _, _| {
            let t = &mut s.work.tools.tags;
            if auto { t.auto = !t.auto; } else { t.backup = !t.backup; }
            t.plan = None;
        }))
    }

    fn tag_controls(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let selected = t.selected();
        let mut filters = row().w_full().flex_none().flex_wrap().gap(px(8.)).py(px(10.)).mt(px(12.)).mb(px(20.))
            .bg(rgb(c.card)).border_y_1().border_color(rgb(c.line));
        if !t.add {
            let search = self.tag_search(false, w, cx).min_w(px(120.)).flex_1().flex_basis(px(180.));
            let clear = action(c, false).child(label("선택 해제", 13., interface::list_weight(630.), c.ink));
            filters = filters.child(search)
                .child(self.tool_select(ToolChoice::TagField, t.filter, 1, true, cx)
                    .w(px(interface::size([70., 96., 93.][interface::current()]) + 29.)))
                .child(label(if interface::current() == 2 { format!("{}件選択", number(selected)) }
                    else { interface::translated!("{}개 선택", number(selected)) }, 12., 500., c.accent).flex_none());
            filters = if selected == 0 { filters.child(clear.opacity(0.5)) } else {
                filters.child(self.tag_button(clear, "tag-clear", None, cx, |s, _, _| {
                    let t = &mut s.work.tools.tags;
                    t.selection = Default::default();
                    t.plan = None;
                }))
            };
        }
        let title = style::Lettering::listing(13., 630., c.button).shape(interface::tr("변경 내용 미리보기"), w);
        let line = style::shaped_height(&title, w);
        let preview = action(c, true).flex_none().h(px(line + 16.)).child(icon("ToolEye", interface::size(13.), c.button))
            .child(style::shaped_caption(title, line));
        if !t.can_preview(cx) {
            let bg = rgb(mix(c.card, c.accent, 0.5));
            filters.child(preview.bg(bg).border_color(bg))
        } else {
            filters.child(self.tag_button(preview, "tag-preview", None, cx, Self::preview_cbz))
        }
    }

    fn tag_cloud(&self, field: usize, scan: &batch::Scan, search: &str, w: &Window, cx: &Context<Self>) -> (Div, usize) {
        let t = &self.work.tools.tags;
        let c = self.c;
        let mut tags = row().items_start().flex_wrap().gap(px(6.)).w_full().flex_none();
        let mut shown = 0;
        for (i, item) in scan.labels[field].iter().enumerate() {
            if !search.is_empty() && !item.text.to_lowercase().contains(search) { continue; }
            let name = item.text.clone();
            let selected = !t.add && t.selection[field].contains(&name);
            let node = cloud_tag(&name, item.count, selected, c, w);
            let id = if t.add { "tag-existing" } else { "tag-remove-value" };
            let hint = if t.add { interface::translated!("{}을(를) 모든 대상에 추가", name) }
                else { interface::translated!("파일 수: {}", number(item.count)) };
            let index = i * 2 + field;
            let pick = move |s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>| s.choose_label(field, &name, w, cx);
            let chip = if selected { click(node, (id, index), cx, pick) }
                else { self.tag_button(node, id, Some(index), cx, pick) };
            tags = tags.child(explain(chip, hint, c));
            shown += 1;
        }
        (tags, shown)
    }

    fn tag_remove_groups(&self, scan: &batch::Scan, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let search = t.query.read(cx).content.to_lowercase();
        let mut groups = col().gap(px(20.)).w_full().flex_none();
        let mut empty = true;
        for (i, title) in KEYS.iter().enumerate() {
            if t.filter != 0 && t.filter != i + 1 { continue; }
            let (cloud, count) = self.tag_cloud(i, scan, &search, w, cx);
            if count == 0 { continue; }
            empty = false;
            groups = groups.child(col().gap(px(12.)).pt(px(4.)).child(row().gap(px(8.))
                .child(label(tag_label(title), 13., interface::list_weight(670.), c.ink)).child(label(number(count), 12., 400., c.muted))).child(cloud));
        }
        groups.when(empty, |n| n.child(text(tag_label("표시할 항목이 없습니다."), c).mb(px(8.))))
    }

    fn tag_input(&self, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let side = interface::size(13.).max(16.);
        let width = if self.width <= 800. { self.tag_copy_width() } else { (self.tag_copy_width() - 16.) / 2. };
        let available = px((width - 22. - 16. - 6. - side).max(1.));
        let face = style::Lettering::listing(11., 700., c.ink);
        let mut tokens = row().flex_wrap().items_start().gap(px(6.)).w_full().flex_none();
        let mut next = i;
        for (j, name) in t.raw[i].split(", ").filter(|s| !s.is_empty()).enumerate() {
            let index = j * 2 + i;
            let close = center().size(px(side)).flex_none().rounded_full().child(icon("X", 12., c.ink));
            let remove = click(close, ("tag-token", index), cx, move |s, w, cx| {
                let focused = s.keys.page_focus(w) == Some(("tag-token", index).into());
                let t = &mut s.work.tools.tags;
                t.raw[i] = t.raw[i].split(", ").enumerate().filter_map(|(n, v)| (n != j).then_some(v)).collect::<Vec<_>>().join(", ");
                t.plan = None;
                if focused { t.token_gap.leave_at(index, w, cx); }
            }).on_mouse_down(MouseButton::Left, |_, w, cx| { w.prevent_default(); cx.stop_propagation(); });
            let key = shell::BarButton::ToolAction("tag-token", index);
            let remove = self.bar_button(remove.bg(rgb(mix(c.tint, c.hover, self.bar_hover.amount(key)))), key, cx);
            tokens = tokens.children(t.token_gap.before(index)).child(row().gap(px(6.)).flex_none().px(px(8.)).py(px(4.))
                .bg(rgb(c.tint)).rounded(px(5.))
                .child(style::shaped_caption(face.truncate(name, available, w), face.size * 1.1))
                .child(remove));
            next = index + 2;
        }
        let height = px(interface::size(28.).max(24.));
        tokens = tokens.children(t.token_gap.before(next)).child(row().flex_1().flex_basis(px(120.)).min_w(px(90.)).h(height)
            .text_size(px(interface::size(12.))).line_height(height).font(interface::ui_font(interface::list_weight(700.)))
            .child(t.values[i].clone())
            .rounded(px(5.)).when(t.values[i].focus_handle(cx).is_focused(w), |n| {
                n.shadow(vec![style::outline_ring(c.accent, 3.), style::outline_ring(c.panel, 1.)])
            }));
        let field = t.values[i].clone();
        // The input grows with its chips. Tab and the wheel scroll the whole editor.
        col().w_full().min_h(px(100.)).flex_none().p(px(10.)).cursor_text()
            .border_1().border_color(rgb(c.edge)).rounded(px(5.)).bg(rgb(c.panel)).child(tokens)
            .capture_action(cx.listener(move |s, _: &crate::input::Backspace, _, cx| {
                let t = &mut s.work.tools.tags;
                let draft = t.values[i].read(cx);
                if draft.content.is_empty() && draft.marked_range.is_none() {
                    t.pop_label(i);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| field.focus_handle(cx).focus(w, cx)))
    }

    fn tag_add_columns(&self, i: usize, scan: &batch::Scan, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.tags;
        let (chips, count) = self.tag_cloud(i, scan, "", w, cx);
        let measured = t.existing_height[i].clone();
        let list = col().size_full().p(px(8.)).child(chips)
            .on_children_prepainted(move |children, w, _| {
                if let Some(tags) = children.first() {
                    let height = (f32::from(tags.size.height) + 18.).clamp(82., 160.);
                    if (height - measured.replace(height)).abs() >= 0.5 { w.refresh(); }
                }
            })
            .id(("tag-present", i)).overflow_y_scroll()
            .when(count == 0, |n| n.child(label(tag_label("표시할 항목이 없습니다."), 12., 400., c.muted)));
        let existing = col().w_full().h(px(t.existing_height[i].get().max(82.))).rounded(px(5.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).child(self.scroll_region(list, &t.existing[i], 36 + i, cx));
        let narrow = self.width <= 800.;
        let column = |title, content| col().min_w_0().gap(px(10.)).when(!narrow, |n| n.flex_1()).when(narrow, |n| n.w_full())
            .child(label(title, 13., interface::list_weight(700.), c.ink).text_center()).child(content);
        let columns = if narrow { col() } else { row().items_start() };
        col().flex_none().gap(px(12.)).child(label(tag_label(KEYS[i]), 13., interface::list_weight(670.), c.ink))
            .child(columns.gap(px(16.)).child(column("현재 목록의 항목", existing)).child(column("일괄 추가할 항목", self.tag_input(i, w, cx))))
    }

    fn tag_copy_width(&self) -> f32 {
        let inset = (self.width * 0.016).clamp(12., 22.);
        (self.tag_panel_width() - 2. * (inset + 1.)).max(1.)
    }

    fn tag_copy(&self, message: impl interface::Caption, w: &Window) -> Div {
        self.tag_paragraph(message, self.tag_copy_width(), self.c.muted, w)
    }

    fn tag_paragraph(&self, message: impl interface::Caption, width: f32, color: u32, w: &Window) -> Div {
        let face = style::Lettering::workspace(13., 400., color);
        let lines = face.settings_lines(&message.caption(), px(width), px(0.), w);
        style::shaped_paragraph(lines, width, style::leading(face.size, 1.6))
    }

    fn tag_add_groups(&self, scan: &batch::Scan, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let numbering = col().gap(px(8.)).mb(px(8.)).child(label("권·화 정보", 13., interface::list_weight(670.), c.ink).mb(px(4.)))
            .child(self.tag_toggle(true, w, cx))
            .child(self.tag_copy("파일명에서 권·화를 읽고, 선택한 대상 중 같은 시리즈의 가장 큰 번호를 전체 권수로 사용합니다. 번호가 모호하거나 권·화가 섞인 그룹의 전체 권수는 유지합니다.", w))
            .when(t.auto, |n| n.child(col().p(px(10.)).rounded(px(8.)).bg(rgb(mix(c.card, c.gold, 0.1)))
                .child(self.tag_paragraph("선택한 파일 기준입니다. Kavita는 전체 권수가 있으면 출판 종료로 판단할 수 있으므로 미리보기에서 확인하세요.",
                    (self.tag_copy_width() - 20.).max(1.), c.gold, w))));
        let mut examples = col().gap(px(10.)).mb(px(8.)).child(label(tag_label("Kavita · Komga 예시"), 13., interface::list_weight(670.), c.ink).mb(px(2.)))
            .child(self.tag_copy("누르면 입력란에 추가됩니다. 두 서비스의 장르·태그에는 전용 예약값이 없으며, 아래는 검색·필터용 예시입니다.", w));
        for (i, values) in ["액션, 판타지, 로맨스, SF", "완결, 연재 중, 웹툰, 전권 보유"].iter().enumerate() {
            let mut sample = row().w_full().gap(px(6.)).flex_wrap().child(label(tag_label(KEYS[i]), 13., interface::list_weight(700.), c.ink).min_w(px(48.)));
            for (j, name) in interface::tr(values).split(", ").enumerate() {
                let label = name.to_owned();
                let tag = cloud_tag(&label, 0, false, c, w);
                sample = sample.child(explain(self.tag_button(tag, "tag-example", Some(2 * j + i), cx,
                    move |s, w, cx| s.choose_label(i, &label, w, cx)), interface::translated!("{} 추가", name), c));
            }
            examples = examples.child(sample);
        }
        examples = examples.child(self.tag_copy("Kavita: 태그 조건을 스마트 필터로 저장하면 OPDS에서도 볼 수 있습니다. 완결 태그 자체는 출판 상태를 변경하지 않습니다.", w).mb(px(-2.)))
            .child(self.tag_copy("Komga: 웹 검색에서 tag:완결처럼 조회합니다. OPDS용 컬렉션은 메타데이터 관리의 시리즈 그룹에서 지정합니다.", w));
        col().w_full().flex_none().gap(px(28.)).mt(px(28.)).child(numbering)
            .child(self.tag_add_columns(0, scan, w, cx)).child(self.tag_add_columns(1, scan, w, cx)).child(examples)
    }

    fn tag_selection(&self, scan: &batch::Scan, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let summary = if t.add {
            interface::translated!("검사 {}개 · 편집 가능 {}개 · 제외·오류 {}개", number(scan.found), number(scan.count()), number(scan.errors.len()))
        } else {
            interface::translated!("검사 {}개 · 메타데이터 {}개 · XML 없음 {}개 · 제외/오류 {}개", number(scan.found), number(scan.count()),
                number(scan.missing), number(scan.errors.len()))
        };
        let hint = if t.add { "기존 항목을 유지하며 추가합니다. 앞뒤 공백·유니코드 표기·영문 대소문자 차이는 중복으로 처리합니다." }
            else { "장르와 태그를 따로 선택합니다. 쉼표·줄바꿈으로 구분한 항목 전체가 일치할 때만 삭제하며 영문 대소문자를 구분합니다." };
        let mut intro = col().gap(px(8.)).child(label(if t.add { "일괄 추가 설정" } else { "삭제할 항목 선택" }, 14., interface::list_weight(670.), c.ink)
            .when(!t.add, |n| n.line_height(px(panel::heading_step()))).mb(px(2.)))
            .child(self.tag_copy(summary, w)).child(self.tag_copy(hint, w)).child(self.tag_toggle(false, w, cx).mt(px(4.)))
            .when(!t.backup, |intro| intro.child(panel::backup_warning(c)));
        if !scan.errors.is_empty() {
            let toggle = row().gap(px(5.)).child(icon(if t.errors_open { "ChevronDown" } else { "ChevronRight" }, 13., c.muted))
                .child(label("제외·오류 내역 (최대 100개)", 12., 500., c.muted));
            intro = intro.child(click(toggle, "tag-issues", cx, |s, _, _| {
                let t = &mut s.work.tools.tags;
                t.errors_open = !t.errors_open;
            }));
            if t.errors_open {
                for (i, (path, error)) in scan.errors.iter().take(100).enumerate() {
                    intro = intro.child(self.tag_path(style::Passage::TagIssue, i, format!("{} — {}", path.display(), error), false, w, cx));
                }
            }
        }
        let panel = layout::surface(c).p(px((self.width * 0.016).clamp(12., 22.))).flex_none().child(intro);
        if t.add { return panel.child(self.tag_add_groups(scan, w, cx)).child(self.tag_controls(w, cx)); }

        // Keep the filter row in tab order. Clip only the chips passing under it,
        // leaving room for their focus rings and for the preview below the group.
        let body = t.body.clone();
        let measure = t.filters.clone();
        let shift = measure.get().shift(&body);
        let clip = (shift - px(16.)).max(px(0.));
        let ring = px(4.);
        panel.child(self.tag_controls(w, cx).relative().top(shift).occlude())
            .child(col().flex_none().relative().top(clip).mx(-ring).px(ring).pb(ring).mb(-ring).overflow_y_hidden()
                .child(self.tag_remove_groups(scan, w, cx).relative().top(-clip)))
            .on_children_prepainted(move |children, w, _| {
                let [intro, filters, groups] = children.as_slice() else { return; };
                let geometry = FilterBar {
                    top: intro.bottom() + px(12.) - body.bounds().top() - body.offset().y,
                    height: filters.size.height,
                    travel: groups.size.height - ring,
                };
                measure.set(geometry);
                if (geometry.shift(&body) - shift).abs() >= px(1.) { w.refresh(); }
            })
    }

    pub(super) fn cbz_body(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.tags;
        let c = self.c;
        let status = self.active_tag_progress(cx);
        let saving = t.saving.upgrade();
        let preview = t.plan.as_deref().or(saving.as_deref());
        let mut list = col()
            .when(t.plan.is_some() && status.is_none() && t.reveal_preview.replace(false), |list| {
                // Wait for the preview and its footer to determine the new scroll range.
                let body = t.body.clone();
                let index = 1 + usize::from(t.pending_visible);
                list.on_children_prepainted(move |_, w, cx| {
                    crate::style::scroll::align_top(&body, index, w, cx);
                    w.refresh();
                })
            })
            .id("tag-data").size_full().pl(px(2.)).overflow_y_scroll()
            .pr(px(if t.body.max_offset().y > px(0.) { 12. } else { 2. }));
        if t.pending_visible { list = list.child(self.tag_recovery(w, cx).mb(px(7.))); }
        if let Some(status) = &status {
            let (panel, height) = self.tag_status(status, w);
            if saving.is_some() && let Some(anchor) = t.save_anchor {
                t.body.set_offset(point(px(0.), anchor - px(height + 14.)));
            }
            list = list.child(panel.mb(px(14.)));
        }
        if let Some(scan) = &t.scan {
            list = list.child(self.tag_selection(scan, w, cx));
        } else if let Some(summary) = &t.result {
            list = list.child(self.tag_result(summary, w, cx));
        } else if status.is_none() {
            let checked = t.checked() > 0;
            let title = if checked { "검사할 파일을 선택했습니다." } else { "폴더 및 파일을 이 화면으로 드래그 앤 드롭하세요" };
            let hint = if !checked { "폴더 또는 CBZ 파일을 추가하세요. 상단의 폴더 추가·파일 추가 버튼도 사용할 수 있습니다." }
                else if t.add { "왼쪽의 장르·태그 검사를 눌러 현재 항목을 불러오세요." }
                else { "왼쪽의 장르·태그 검사를 눌러 삭제할 항목을 확인하세요." };
            let size = (self.height * 0.12).clamp(82., 124.);
            list = list.child(layout::surface(c).min_h(px(240.)).flex_1().items_center().justify_center().gap(px(12.))
                .child(img(self.art.drop_illustration.clone()).size(px(size)))
                .child(label(title, 17., interface::list_weight(630.), c.ink).text_center().whitespace_normal())
                .child(text(hint, c).w_full().max_w(px(420.)).text_center()));
        }
        if let Some(plan) = preview { list = list.child(self.tag_preview(plan, w, cx).mt(px(14.))); }
        // Include the final panel's bottom margin in the scrollable bounds.
        if t.scan.is_some() || t.result.is_some() {
            list = list.child(div().h(px(14.)).flex_none());
        }
        let mut main = col().h_full().flex_1().child(self.scroll_region(list, &t.body, 34, cx));
        if let Some(plan) = preview {
            let title = match (t.add, plan.backup) {
                (true, true) => "백업 후 일괄 추가", (true, false) => "백업 없이 일괄 추가",
                (false, true) => "백업 후 일괄 제거", (false, false) => "백업 없이 일괄 제거",
            };
            let run = action(c, true).min_w(px(110.)).h(px(interface::size(34.) + 6.))
                .child(icon("ToolFloppyDisk", interface::size(13.), c.button))
                .child(label(title, 13., 900., c.button));
            let bottom = row().flex_none().justify_end().pt(px(8.)).px(px(4.)).border_t_1().border_color(rgb(c.line));
            main = main.child(if status.is_some() || plan.len() == 0 { bottom.child(run.opacity(0.45)) }
                else { bottom.child(click(run, "tag-apply", cx, Self::apply_cbz)) });
        }
        main
    }
}
