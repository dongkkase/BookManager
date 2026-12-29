use super::*;
use crate::work::panel::archive_check;

fn changed(old: &str, new: &str) -> std::ops::Range<usize> {
    let start: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let suffix: usize = old[start..].chars().rev().zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    start..new.len() - suffix
}

fn cell(i: usize) -> Div {
    row().min_w_0().h_full().px(px(6.)).overflow_hidden()
        .when(i < 2, |n| n.flex_1())
        .when(i >= 2, |n| n.flex_none().justify_center())
        .when(i == 2, |n| n.w(relative(0.16)))
        .when(i == 3, |n| n.w(relative(0.13)))
        .when(i == 4, |n| n.w(px(interface::size(51.).max(60.))))
}

impl Desk {
    fn name_heading(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let group = &t.groups[i];
        let folded = t.folded.contains(&group.folder);
        let c = self.c;
        let path = group.folder.to_string_lossy().into_owned();
        let entry = row().flex_1().min_w_0().h(px(interface::row_height(26.))).rounded(px(3.))
            .px(px(5.)).gap(px(6.)).child(icon(if folded { "ToolAngleRight" } else { "ToolAngleDown" }, 11. * interface::scale(), c.ink))
            .child(icon("ContextFolderOpen", 13. * interface::scale(), c.ink))
            .child(line(filename(&group.folder), 12., interface::list_weight(600.), c.ink).max_w(relative(0.48)))
            .child(line(path.clone(), 11., 530., c.muted).flex_1());
        let count = interface::translated!("{}/{}개 선택", number(group.checked), number(group.files.len()));
        let remove = center().size(px(26.)).rounded(px(3.)).child(icon("ContextTrash", 11. * interface::scale(), c.danger));
        row().w_full().h(px(style::header_hit().max(36.))).flex_none().bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line)).gap(px(7.)).px(px(8.))
            .child(explain(button(entry, ("opt-folder", i), c, cx, move |s, _, cx| {
                s.commit_name_edit(cx);
                let t = &mut s.work.tools.optimizer;
                let path = t.groups[i].folder.clone();
                if !t.folded.remove(&path) { t.folded.insert(path); }
                t.layout();
            }), path.clone(), c))
            .child(label(count, 11., 530., c.muted))
            .child(explain(button(remove, ("opt-folder-drop", i), c, cx, move |s, _, cx| {
                s.commit_name_edit(cx);
                s.work.tools.optimizer.exclude(Some(Line::Folder(i)));
            }), interface::translated!("{} 그룹을 목록에서 제거", path), c))
    }

    fn new_name_cell(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let file = &t.list.rows[i];
        let c = self.c;
        let node = row().w_full().min_w_0().h(px(style::header_hit())).gap(px(6.)).px(px(9.))
            .rounded(px(7.)).border_1().bg(rgb(c.card)).border_color(rgb(c.line));
        if t.editing == Some(i) {
            let edit = node.relative().h(px(style::header_hit())).border_color(rgb(c.accent))
                .text_size(px(interface::size(12.))).font_weight(FontWeight(530.)).child(t.edit.clone())
                .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    w.paint_quad(gpui::outline(bounds.inset(px(-2.)), rgb(c.accent), BorderStyle::default())
                        .border_widths(px(2.)).corner_radii(px(8.)));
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
        cell(1).child(explain(self.bar_button(edit, key, cx), file.next.clone(), c))
    }

    fn name_entry(&self, i: usize, cx: &Context<Self>) -> Div {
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
        let original = row().w_full().pl(px(15.)).gap(px(9.))
            .child(archive_check(usize::from(file.checked), 1, c).when(!file.valid(), |n| n.opacity(0.36)))
            .child(line(file.name.clone(), 12., 530., c.ink).flex_1());
        let first = if file.valid() {
            cell(0).child(explain(click(original, ("opt-check", i), cx, move |s, _, _| {
                let t = &mut s.work.tools.optimizer;
                t.active = Some(i);
                t.select(Some(Line::Item(i)));
            }), file.path.to_string_lossy().into_owned(), c))
        } else {
            cell(0).child(explain(original.id(("opt-invalid", i)), file.path.to_string_lossy().into_owned(), c))
        };
        let remove = center().size(px(interface::size(24.))).rounded(px(4.)).border_1().border_color(rgb(c.edge))
            .child(icon("ContextTrash", 11. * interface::scale(), c.danger));
        div().w_full().flex_none().child(row().id(("opt-row", i)).w_full().h(px((style::header_hit() + 4.).max(39.)))
            .border_b_1().border_color(rgb(c.line)).hover(move |n| n.bg(rgb(c.hover)))
            .child(first).child(self.new_name_cell(i, cx))
            .child(cell(2).child(explain(line(name_label(reason), 12., 530., c.ink).id(("opt-reason", i)), name_label(reason), c)))
            .child(cell(3).child(explain(badge.id(("opt-status", i)), hint, c)))
            .child(cell(4).child(explain(button(remove, ("opt-drop", i), c, cx, move |s, _, cx| {
                s.commit_name_edit(cx);
                s.work.tools.optimizer.exclude(Some(Line::Item(i)));
            }).hover(move |n| n.bg(rgb(mix(c.card, c.danger, 0.1))).border_color(rgb(c.danger))), "목록에서 제거", c))))
    }

    pub(super) fn name_table(&self, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.optimizer;
        let c = self.c;
        let mut head = row().w_full().h(px(interface::row_height(34.))).flex_none().bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.line));
        for (i, title) in ["이전 파일 이름", "새 파일 이름", "변경 사유", "상태", "제거"].iter().enumerate() {
            head = head.child(cell(i).px(px(if i == 4 { 2. } else { 8. })).when(i == 0, |n| n.pl(px(16.))).when(i == 1, |n| n.justify_center()).child(line(*title, 11., interface::list_weight(600.), c.muted)));
        }
        let rows = col().id("name-list").size_full().overflow_y_scroll().children(t.visible().iter().map(|entry| match *entry {
            Line::Folder(i) => self.name_heading(i, cx),
            Line::Item(i) => self.name_entry(i, cx),
        }));
        let table = col().id("name-table").min_h_0().flex_1().track_focus(&t.table_focus)
            .focus(move |n| n.border_color(rgb(c.accent)).border_2())
            .child(head).child(self.scroll_region(rows, &t.scroll, 32, cx));
        let mut body = col().flex_1().min_h_0().child(table);
        if t.pages() > 1 {
            let mut nav = center().h(px(style::header_hit())).gap(px(14.)).flex_none()
                .bg(rgb(c.panel)).border_t_1().border_color(rgb(c.line));
            for (i, title) in ["이전", "다음"].iter().enumerate() {
                if i == 1 { nav = nav.child(label(format!("{} / {}", t.page + 1, t.pages()), 11., 530., c.muted)); }
                let page = if i == 0 { t.page.saturating_sub(1) } else { (t.page + 1).min(t.pages() - 1) };
                let action = label(*title, 11., 600., c.accent).px(px(6.)).py(px(3.)).rounded(px(5.));
                nav = if t.page == page { nav.child(action.opacity(0.5)) }
                    else { nav.child(button(action, ("opt-page", i), c, cx, move |s, _, cx| {
                        s.commit_name_edit(cx);
                        s.work.tools.optimizer.show(page);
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
