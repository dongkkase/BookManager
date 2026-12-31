use super::*;
use crate::style::title_hint;

fn changed(old: &str, new: &str) -> std::ops::Range<usize> {
    let start: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let suffix: usize = old[start..].chars().rev().zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    start..new.len() - suffix
}

pub(super) fn heading_height() -> Pixels { px(style::header_hit().max(36.)) }

fn file_height() -> Pixels { px((style::header_hit() + 4.).max(39.)) }

fn cell(i: usize) -> Div {
    row().min_w_0().h_full().px(px(6.)).overflow_hidden()
        .when(i < 2, |n| n.flex_1())
        .when(i >= 2, |n| n.flex_none().justify_center())
        .when(i == 2, |n| n.w(relative(0.16)))
        .when(i == 3, |n| n.w(relative(0.13)))
        .when(i == 4, |n| n.w(px(60.)))
}

impl Desk {
    fn name_heading(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let group = &t.groups[i];
        let folded = t.folded.contains(&group.folder);
        let c = self.c;
        let path = group.folder.to_string_lossy().into_owned();
        let folder_key = shell::BarButton::ToolAction("opt-folder", i);
        let remove_key = shell::BarButton::ToolAction("opt-folder-drop", i);
        let entry = row().flex_1().min_w_0().h(px((interface::size(17.) + 6.).max(26.))).rounded(px(3.))
            .px(px(5.)).gap(px(6.)).child(icon(if folded { "ToolAngleRight" } else { "ToolAngleDown" }, 11. * interface::scale(), c.ink))
            .child(icon("ContextFolderOpen", 13. * interface::scale(), c.ink))
            .child(line(filename(&group.folder), 12., interface::list_weight(600.), c.ink).max_w(relative(0.48)))
            .child(line(path.clone(), 11., 530., c.muted).flex_1());
        let count = interface::translated!("{}/{}개 선택", number(group.checked), number(group.files.len()));
        let remove = center().w(px((interface::size(11.) + 10.).max(26.))).h(px(26.)).rounded(px(3.)).child(icon("ContextTrash", 11. * interface::scale(), c.danger));
        let entry = entry.bg(rgb(mix(c.panel, c.hover, self.bar_hover.amount(folder_key))));
        let remove = remove.bg(rgb(mix(c.panel, mix(c.card, c.danger, 0.11), self.bar_hover.amount(remove_key))));
        row().w_full().h(heading_height()).flex_none().bg(rgb(c.panel)).occlude()
            .border_b_1().border_color(rgb(c.line)).gap(px(7.)).px(px(8.))
            .child(title_hint(self.bar_button(click(entry, ("opt-folder", i), cx, move |s, _, cx| {
                s.commit_name_edit(cx);
                let t = &mut s.work.tools.optimizer;
                let path = t.groups[i].folder.clone();
                if !t.folded.remove(&path) { t.folded.insert(path); }
                t.layout();
            }), folder_key, cx), path.clone(), c))
            .child(label(count, 11., 530., c.muted))
            .child(title_hint(self.bar_button(click(remove, ("opt-folder-drop", i), cx, move |s, w, cx| {
                s.commit_name_edit(cx);
                s.work.tools.optimizer.exclude_row(Line::Folder(i), w, cx);
            }), remove_key, cx), interface::translated!("{} 그룹을 목록에서 제거", path), c))
    }

    fn new_name_cell(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let file = &t.list.rows[i];
        let c = self.c;
        let node = row().w_full().min_w_0().h(px(style::header_hit())).gap(px(6.)).px(px(9.))
            .rounded(px(7.)).border_1().bg(rgb(c.card)).border_color(rgb(c.line));
        if t.editing == Some(i) {
            let edit = node.relative().h(px(interface::size(28.).max(28.)))
                .text_size(px(interface::size(12.))).font_weight(FontWeight(530.)).child(t.edit.clone())
                .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    w.paint_quad(gpui::outline(bounds.inset(px(-4.)), rgb(c.accent), BorderStyle::default())
                        .border_widths(px(2.)).corner_radii(px(11.)));
                }).absolute().inset_0());
            return cell(1).child(edit);
        }
        let mut title = StyledText::new(file.next.clone());
        let change = changed(&file.name, &file.next);
        if !change.is_empty() {
            title = title.with_highlights([(change, HighlightStyle { color: Some(rgb(c.accent).into()), ..Default::default() })]);
        }
        let key = shell::BarButton::ToolAction("opt-name", i);
        let over = self.bar_hover.amount(key);
        let node = node.border_color(rgb(mix(c.line, c.accent, over)))
            .child(text_style(12., 530., c.ink).flex_1().min_w_0().truncate().child(title))
            .child(icon("ToolPen", 10. * interface::scale(), mix(c.muted, c.accent, over)));
        let edit = click(node, ("opt-name", i), cx, move |s, w, cx| s.rename_one(i, w, cx))
            .focus(move |n| n.border_color(rgb(c.accent)));
        // When the inline editor is removed, Tab starts at its replacement
        // and Shift+Tab still reaches the preceding checkbox.
        cell(1).when(t.active == Some(i), |n| n.track_focus(&t.edit_origin))
            .child(title_hint(self.bar_button(edit, key, cx), file.next.clone(), c))
    }

    fn name_entry(&self, i: usize, slot: usize, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let file = &t.list.rows[i];
        let c = self.c;
        let reason = if file.next != file.suggested { "직접 수정" } else {
            match file.reason { names::Reason::Both => "한글 분리·낱자", names::Reason::Jamo => "한글 낱자", names::Reason::Modern => "한글 분리" }
        };
        let ink = match file.state {
            State::Checking(_) | State::Unchanged => c.muted,
            State::Ready if file.valid() => if file.review { c.gold } else { c.good },
            _ => c.danger,
        };
        let hint = match file.state {
            State::Occupied => "같은 이름이 이미 있습니다.",
            State::Invalid => "파일명과 확장자를 확인하세요.",
            State::Stale => "원본이 변경되었습니다. 다시 검사하세요.",
            _ => name_label(file.status()),
        };
        let badge = line(name_label(file.status()), 12., interface::list_weight(610.), ink).px(px(7.)).py(px(4.)).rounded(px(6.))
            .bg(rgb(mix(c.card, ink, if c.dark { 0.22 } else { 0.1 })));
        let original = row().w_full().pl(px(15.)).gap(px(9.)).when(file.valid(), |n| n.group("checkbox-label"))
            .child(style::native_checkbox(interface::size(15.), file.checked, c).when(!file.valid(), |n| n.opacity(0.36)))
            .child(line(file.name.clone(), 12., 530., c.ink).flex_1());
        let first = if file.valid() {
            cell(0).child(title_hint(click(original, ("opt-check", i), cx, move |s, _, _| {
                let t = &mut s.work.tools.optimizer;
                t.active = Some(i);
                t.select(Some(Line::Item(i)));
            }), file.path.to_string_lossy().into_owned(), c))
        } else {
            cell(0).child(title_hint(original.id(("opt-invalid", i)), file.path.to_string_lossy().into_owned(), c))
        };
        let key = shell::BarButton::ToolAction("opt-drop", i);
        let over = self.bar_hover.amount(key);
        let remove = center().w(px(24.)).h(px(interface::size(24.).max(24.))).rounded(px(4.)).border_1()
            .bg(rgb(mix(c.card, c.danger, 0.11 * over)))
            .border_color(rgb(mix(c.edge, c.danger, over)))
            .child(icon("ContextTrash", 11. * interface::scale(), c.danger));
        let remove = click(remove, ("opt-drop", i), cx, move |s, w, cx| {
            s.commit_name_edit(cx);
            s.work.tools.optimizer.exclude_row(Line::Item(i), w, cx);
        });
        let row_key = shell::BarButton::ToolAction("opt-row", i);
        let entry = row().id(("opt-row", i)).w_full().h(file_height())
            .border_b_1().border_color(rgb(c.line)).bg(rgb(mix(c.card, c.hover, self.bar_hover.amount(row_key))))
            .child(first).child(self.new_name_cell(i, cx))
            .child(cell(2).child(title_hint(line(name_label(reason), 12., 530., c.ink).id(("opt-reason", i)), name_label(reason), c)))
            .child(cell(3).child(title_hint(badge.id(("opt-status", i)), hint, c)))
            .child(cell(4).child(title_hint(self.bar_button(remove, key, cx), "목록에서 제거", c)));
        div().w_full().flex_none().children(t.removed.before(slot)).child(self.bar_button(entry, row_key, cx))
    }

    pub(super) fn name_table(&self, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let c = self.c;
        let mut head = row().w_full().h(px(interface::row_height(34.))).flex_none().bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line));
        for (i, title) in ["이전 파일 이름", "새 파일 이름", "변경 사유", "상태", "제거"].iter().enumerate() {
            let name = label(*title, 11., interface::list_weight(600.), c.muted);
            let column = cell(i).px(px(8.)).when(i == 0, |n| n.pl(px(16.)))
                .when(i == 1, |n| n.justify_center());
            head = head.child(column.child(name.flex_none()));
        }
        // Keep each folder button in the normal Tab order. Slide the files
        // under it until the next folder pushes the heading out of view.
        let mut rows = col().id("name-list").size_full().overflow_y_scroll();
        let mut top = t.scroll.offset().y;
        let mut slot = 0;
        for group in t.visible().chunk_by(|_, next| matches!(next, Line::Item(_))) {
            let [Line::Folder(index), files @ ..] = group else { continue; };
            let height = file_height() * files.len() as f32;
            let shift = (-top).clamp(px(0.), height);
            let body = col().relative().w_full().flex_none().h(height).top(-shift)
                .children(files.iter().enumerate().filter_map(|(j, entry)| match *entry {
                    Line::Item(i) => Some(self.name_entry(i, slot + j + 1, cx)),
                    Line::Folder(_) => None,
                }));
            rows = rows.child(col().w_full().flex_none().h(heading_height() + height).pt(shift)
                .children(t.removed.before(slot)).child(self.name_heading(*index, cx))
                .child(div().w_full().min_h_0().flex_1().overflow_hidden().child(body)));
            slot += group.len();
            top += heading_height() + height;
        }
        let focus = t.table_focus.clone();
        let table = col().id("name-table").relative().min_h_0().flex_1().track_focus(&t.table_focus)
            .child(head).child(self.scroll_region(rows, &t.scroll, 32, cx))
            .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                if focus.is_focused(w) {
                    w.paint_quad(gpui::outline(bounds, rgb(0x2f93dc), BorderStyle::default()).border_widths(px(1.)));
                }
            }).absolute().inset_0());
        let mut body = col().flex_1().min_h_0().child(table).children(t.removed.before(slot));
        if t.pages() > 1 {
            let mut nav = center().h(px(style::header_hit() + 1.)).gap(px(14.)).flex_none()
                .bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line));
            for (i, title) in ["이전", "다음"].iter().enumerate() {
                if i == 1 { nav = nav.child(label(format!("{} / {}", t.page + 1, t.pages()), 11., 530., c.muted)); }
                let page = if i == 0 { t.page.saturating_sub(1) } else { (t.page + 1).min(t.pages() - 1) };
                let action = center().flex_none().h(px(style::header_hit())).px(px(10.)).rounded(px(7.))
                    .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).child(label(*title, 11., 530., c.ink));
                nav = if t.page == page { nav.child(action.opacity(0.5).track_focus(&t.page_origin)) }
                    else { nav.child(button(action, ("opt-page", i), c, cx, move |s, w, cx| {
                        s.commit_name_edit(cx);
                        let tool = &mut s.work.tools.optimizer;
                        tool.show(page);
                        if page == 0 || page + 1 == tool.pages() { tool.page_origin.focus(w, cx); }
                    })) };
            }
            body = body.child(nav);
        }
        body
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn highlights_only_the_changed_middle_on_character_boundaries() {
    for (old, new, part) in [
        ("첫 ㄱㅣ.txt", "첫 기.txt", "기"),
        ("보존.txt", "보존.txt", ""),
        ("앞뒤.txt", "앞가운데뒤.txt", "가운데"),
        ("가나.txt", "가.txt", ""),
        ("세 번째", "", ""),
    ] {
        assert_eq!(&new[changed(old, new)], part);
    }
}
