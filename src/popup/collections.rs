use super::*;
use interface::{row_height, size};

fn action(c: Colors) -> Div {
    center().h(px(row_height(30.))).px(px(10.)).rounded(px(4.)).border_1()
        .border_color(rgb(c.line)).bg(rgb(mix(c.card, c.line, 0.25)))
}

fn action_hover(node: Stateful<Div>, danger: bool, c: Colors) -> Stateful<Div> {
    let over = if danger { mix(c.card, c.danger, 0.11) } else { c.hover };
    node.hover(move |n| n.border_color(rgb(c.edge)).bg(rgb(over)))
        .active(move |n| n.bg(rgb(mix(over, c.ink, 0.05))))
}

impl Desk {
    pub(crate) fn select_collection(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::PickCollection || self.saving_catalog || i >= self.lib.collections.len() { return; }
        self.picker.selected = Some(i);
        cx.on_next_frame(w, move |s, w, cx| {
            if s.menu == Menu::PickCollection && s.picker.selected == Some(i) {
                s.focus_popup_option(("pick-list", i), w, cx);
            }
        });
        cx.notify();
    }

    fn collection_rows(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = self.menu == Menu::PickCollection;
        if self.lib.collections.is_empty() {
            return div().w_full().flex_none().mb(px(16.))
                .child(label("등록된 컬렉션이 없습니다. 새 컬렉션을 만들어 보세요.", 12., 400., c.muted)
                    .line_height(px(size(12.) * 1.6)).whitespace_normal());
        }
        let mut list = col().w_full().gap(px(4.)).pb(px(4.)).max_h(px(300.)).id("collection-rows")
            .track_scroll(&self.keys.inner).overflow_y_scroll();
        let scrolling = self.lib.collections.len() as f32 * (row_height(30.) + 26.) > 300.
            || self.keys.inner.max_offset().y > px(0.);
        for (i, entry) in self.lib.collections.iter().enumerate() {
            let selected = self.picker.selected == Some(i);
            let imported = entry.imported() && self.lib.shared.is_none();
            let mut node = row().w_full().flex_none().gap(px(6.)).p(px(10.)).rounded(px(4.))
                .bg(rgb(if selected { c.tint } else { c.panel })).border_1()
                .border_color(rgb(if selected { c.accent } else { c.line }));
            let name = row().flex_1().min_w_0().gap(px(10.))
                .when(adding, |n| n.child(center().size(px(13.)).flex_none().rounded_full().border_1()
                    .bg(rgb(c.card)).border_color(rgb(if selected { c.accent } else { mix(c.ink, c.card, 0.46) }))
                    .when(selected, |n| n.child(dot(8., c.accent)))))
                .child(icon("ToolLayerGroup", 14., c.ink))
                .child(label(entry.name.clone(), 12., 400., c.ink).flex_1().min_w_0().whitespace_normal()
                    .line_height(px(size(18.))))
                .child(label(interface::translated!("{}개", number(entry.files.len() + entry.folders.len())), 10., 400., c.muted));
            node = if !adding {
                node.child(name)
            } else if self.picker.selected.unwrap_or_default() == i {
                node.child(click(name, ("pick-list", i), cx, move |s, w, cx| s.select_collection(i, w, cx)))
            } else {
                node.child(name.id(("pick-list", i)).cursor_pointer()
                    .on_click(cx.listener(move |s, _, w, cx| s.select_collection(i, w, cx))))
            };
            let edit = click(action(c).child(icon("ToolPen", 14., c.ink)), ("rename-list", i), cx,
                move |s, w, cx| s.edit_collection(Some(i), w, cx));
            node = node.child(action_hover(edit, false, c));
            let remove = action(c).child(icon(if imported { "RotateCcw" } else { "ToolTrash" }, 14., c.danger));
            node = if imported && entry.original.is_none() {
                node.child(remove.opacity(0.5))
            } else {
                let delete = click(remove, ("delete-list", i), cx, move |s, w, cx| s.prompt_collection_delete(i, w, cx));
                node.child(action_hover(delete, true, c))
            };
            list = list.child(node);
        }
        div().relative().w_full().flex_none().mb(px(16.))
            .child(list.when(scrolling, |n| n.pr(px(10.))))
            .when(scrolling, |n| n.child(self.scroll_thumb(&self.keys.inner, 300., 12, cx)))
    }

    fn collection_form(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let editing = self.picker.editing.is_some();
        let mut body = col().w_full().flex_none().p(px(16.)).gap(px(10.));
        if self.menu == Menu::PickCollection {
            let count = interface::translated!("선택한 파일·폴더 {}개", number(self.picker.entries.len()));
            body = body.child(label(format!("{} · {}", count, interface::tr("선택한 파일과 폴더를 각각 항목으로 등록합니다.")), 12., 400., c.muted)
                .line_height(px(size(12.) * 1.6)).whitespace_normal().mb(px(12.)));
        }
        body = body.child(self.collection_rows(cx));
        let secondary = |text: &'static str| action(c).child(label(text, 12., 400., c.ink));
        if let Some(i) = self.picker.deleting && let Some(entry) = self.lib.collections.get(i) {
            let imported = entry.imported() && self.lib.shared.is_none();
            let message = if imported {
                interface::tr("이 컬렉션에서 변경한 이름과 구성만 지우고 최근에 가져온 상태로 복원합니다.").to_owned()
            } else {
                interface::translated!("“{}” 컬렉션을 삭제할까요? 원본 파일과 폴더는 삭제되지 않습니다.", entry.name)
            };
            let title = if imported { "가져온 상태로 복원" } else { "삭제" };
            let delete = click(action(c).child(label(title, 12., 400., c.danger)),
                "confirm-delete-list", cx, move |s, w, cx| s.clear_collection(i, w, cx));
            let cancel = click(secondary("취소"), "cancel-delete-list", cx, |s, w, cx| {
                if let Some(i) = s.picker.deleting.take() { s.focus_popup_option(("delete-list", i), w, cx); }
            });
            body = body.child(col().w_full().p(px(12.)).mb(px(14.)).rounded(px(4.))
                .border_1().border_color(rgb(c.edge)).bg(rgb(mix(c.card, c.danger, 0.11)))
                .child(label(message, 12., 400., c.danger).line_height(px(size(18.))).whitespace_normal())
                .child(row().gap(px(8.)).child(action_hover(delete, true, c)).child(action_hover(cancel, false, c))));
        }
        let title = if editing { "이름 변경" } else { "컬렉션 등록" };
        let submit = secondary(if editing { "저장" } else { "컬렉션 등록" });
        let focused = self.editor.focus_handle(cx).is_focused(w);
        let field = row().flex_1().min_w_0().h_full().px(px(10.)).text_size(px(size(12.))).font(interface::ui_font(400.))
            .rounded(px(4.)).border_1().border_color(rgb(if focused { c.accent } else { c.line })).bg(rgb(c.panel))
            .when(focused, |n| n.shadow(vec![BoxShadow {
                color: rgb(c.tint).into(), inset: false, offset: Point::default(),
                blur_radius: px(0.), spread_radius: px(2.),
            }]))
            .child(self.editor.clone());
        let mut form = row().w_full().h(px(row_height(32.))).gap(px(8.)).child(field);
        form = if self.editor.read(cx).content.trim().is_empty() {
            form.child(submit.opacity(0.5))
        } else { form.child(action_hover(click(submit, "list-save", cx, Self::save_collection_name), false, c)) };
        if editing {
            form = form.child(action_hover(click(secondary("취소"), "list-cancel", cx, |s, w, cx| {
                if let Some(i) = s.picker.editing { s.focus_popup_option(("rename-list", i), w, cx); }
                s.edit_collection(None, w, cx);
            }), false, c));
        }
        let caption = label(title, 12., 400., c.ink).line_height(px(size(18.))).id("list-caption")
            .on_click(cx.listener(|s, _, w, cx| s.editor.focus_handle(cx).focus(w, cx)));
        body.child(col().w_full().gap(px(8.)).child(caption).child(form))
            .when_some(self.form_error.as_ref(), |n, text| n.child(label(interface::tr(text).to_owned(), 12., 400., c.danger).whitespace_normal()))
            .when_some(self.picker.notice.as_ref(), |n, text| n.child(label(text.clone(), 12., 400., c.ink).whitespace_normal()))
    }

    pub(super) fn collection_window(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = self.menu == Menu::PickCollection;
        let close = center().size(px(28.)).rounded(px(4.)).child(label("×", 18., 400., c.muted));
        let heading = row().w_full().flex_none().h(px(row_height(57.))).px(px(20.)).border_b_1().border_color(rgb(c.line))
            .child(line(if adding { "컬렉션에 추가" } else { "컬렉션 관리" }, 14., 600., c.ink)).child(grow())
            .child(button(close, "close", c, cx, Self::close_collections));
        let form = self.collection_form(w, cx);
        let control = || center().min_w(px(80.)).h(px(row_height(33.))).px(px(12.)).rounded(px(6.));
        let close = control().border_1().border_color(rgb(c.line)).bg(rgb(mix(c.card, c.line, 0.25)))
            .child(label("닫기", 12., 600., c.ink));
        let mut footer = row().w_full().flex_none().rounded_b(px(13.)).h(px(row_height(63.))).px(px(20.)).gap(px(8.)).border_t_1()
            .border_color(rgb(c.line)).bg(rgb(c.panel)).child(grow())
            .child(action_hover(click(close, "close-list", cx, Self::close_collections), false, c));
        if adding {
            let add = control().bg(rgb(c.accent)).child(label("추가", 12., 600., c.button));
            footer = if self.picker.selected.is_none() {
                footer.child(add.opacity(0.5))
            } else { footer.child(click(add, "add-members", cx, Self::add_members)
                .hover(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.1)))).active(|n| n.opacity(0.8))) };
        }
        col().relative().w(px(590f32.min(self.width - 36.))).bg(rgb(c.card)).rounded(px(14.)).occlude().overflow_hidden()
            .border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).child(heading)
            .child(col().w_full().max_h(px((self.height - row_height(57.) - row_height(63.) - 38.).max(60.))).id("collections-form")
                .track_scroll(&self.keys.scroll).overflow_y_scroll().child(form))
            .child(footer)
            .when(self.saving_catalog, |n| n.child(div().absolute().inset_0().occlude().bg(rgba((c.card << 8) | 88))))
    }
}
