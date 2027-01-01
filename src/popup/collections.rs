use super::*;
use interface::size;
use crate::shell::BarButton;

pub(super) fn delete_label(imported: bool) -> &'static str {
    if imported { "가져온 상태로 복원" } else { ["삭제", "Delete", "削除"][interface::current()] }
}

fn line_height() -> f32 { leading(size(12.), 1.5) }
fn action_height() -> f32 { (line_height() + 12.).max(28.) }

fn action(c: Colors, danger: bool, over: f32) -> Div {
    let highlight = if danger { mix(c.card, c.danger, 0.11) } else { c.hover };
    center().flex_none().h(px(action_height())).px(px(10.)).rounded(px(4.)).border_1()
        .border_color(rgb(mix(c.line, c.edge, over))).bg(rgb(mix(c.soft, highlight, over)))
}

fn paragraph(value: &str, width: f32, color: u32, ratio: f32, w: &Window) -> Div {
    let face = Lettering::listing(12., 400., color);
    shaped_paragraph(face.normal_lines(value, px(width), None, w), width, leading(face.size, ratio))
}

impl Desk {
    fn collection_action(&self, id: &'static str, title: &'static str, w: &Window) -> (Div, BarButton) {
        let key = BarButton::Context(self.menu, id, 0);
        let amount = self.bar_hover.amount(key);
        let danger = id == "confirm-delete-list";
        let color = if danger { mix(self.c.danger, self.c.ink, amount) } else { self.c.ink };
        let caption = Lettering::listing(12., 400., color).shape(interface::tr(title), w);
        (action(self.c, danger, amount).child(shaped_caption(caption, line_height())), key)
    }

    fn collection_scroll(&self, body: Stateful<Div>, scroll: &ScrollHandle, index: usize, cx: &Context<Self>) -> Div {
        let metrics = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let measured = metrics(scroll);
        let check = scroll.clone();
        let entity = cx.entity_id();
        // Keep the prompt and name field in view. Only the list shrinks
        // until its viewport is down to one usable row.
        col().relative().w_full()
            .when(index == 12, |n| n.min_h(px(action_height() + 26.)))
            .when(index == 77, |n| n.flex_none())
            .on_children_prepainted(move |_, w, _| {
                if measured != metrics(&check) { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .child(body.smooth_scroll(scroll).overflow_y_scroll().on_scroll(cx.listener(|_, _, _, cx| cx.notify())))
            .child(self.scroll_thumb(scroll, measured.0.into(), index, cx))
    }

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

    fn collection_rows(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = self.menu == Menu::PickCollection;
        if self.lib.collections.is_empty() {
            let empty = interface::tr("등록된 컬렉션이 없습니다. 새 컬렉션을 만들어 보세요.");
            return paragraph(empty, width, c.muted, 1.6, w).mb(px(16.));
        }
        let scrolling = self.lib.collections.len() as f32 * (action_height() + 26.) > 300.
            || self.keys.inner.max_offset().y > px(0.);
        let gutter = if scrolling { 10. } else { 0. };
        let mut list = col().w_full().gap(px(4.)).pb(px(4.)).pr(px(gutter)).max_h(px(300.)).id("collection-rows");
        let glyph = 14. * interface::scale();
        let label_width = width - gutter - 22. - 12. - 2. * (22. + glyph);
        let mut small = Lettering::listing(10., 400., c.muted);
        small.size = size(12.) * 5. / 6.;
        small.spacing = -0.018 * size(13.) / small.size;
        for (i, entry) in self.lib.collections.iter().enumerate() {
            let selected = self.picker.selected == Some(i);
            let imported = entry.imported() && self.lib.shared.is_none();
            let mut node = row().w_full().flex_none().gap(px(6.)).p(px(10.)).rounded(px(4.))
                .bg(rgb(if selected { c.tint } else { c.panel })).border_1()
                .border_color(rgb(if selected { c.accent } else { c.line }));
            let total = number(entry.files.len() + entry.folders.len());
            let count = if interface::current() == 2 { format!("{total}件") } else { interface::translated!("{}개", total) };
            let count = small.shape(&count, w);
            // Flex items reserve a whole layout unit for the count before the name wraps.
            let count_width = (f32::from(count.width) * 64.).ceil() / 64.;
            let room = label_width - count_width - glyph - 20. - if adding { 23. } else { 0. };
            let name = row().flex_1().min_w_0().gap(px(10.))
                .when(adding, |n| n.child(center().size(px(13.)).flex_none().rounded_full().border_1()
                    .bg(rgb(if c.dark && !selected { 0x3b3b3b } else { c.card }))
                    .border_color(rgb(if selected { c.accent } else { mix(c.ink, c.card, 0.46) }))
                    .when(selected, |n| n.child(dot(8., c.accent)))))
                .child(icon("ToolLayerGroup", glyph, c.ink))
                .child(div().flex_1().min_w_0().child(paragraph(&entry.name, room.max(1.), c.ink, 1.5, w)))
                .child(shaped_caption(count, leading(small.size, 1.5)));
            node = if !adding {
                node.child(name)
            } else if self.picker.selected.is_none_or(|id| id == i) {
                // Each unselected radio follows the previous row's action
                // buttons. Once checked, only that radio remains in Tab order.
                node.child(click(name, ("pick-list", i), cx, move |s, w, cx| s.select_collection(i, w, cx)))
            } else {
                node.child(name.id(("pick-list", i)).cursor_pointer()
                    .on_click(cx.listener(move |s, _, w, cx| s.select_collection(i, w, cx))))
            };
            let rename = BarButton::Context(self.menu, "rename-list", i);
            let edit = action(c, false, self.bar_hover.amount(rename)).child(icon("ToolPen", glyph, c.ink));
            let edit = click(edit, ("rename-list", i), cx, move |s, w, cx| s.edit_collection(Some(i), w, cx));
            node = node.child(self.bar_button(edit, rename, cx));
            let trash = BarButton::Context(self.menu, "delete-list", i);
            let amount = self.bar_hover.amount(trash);
            let glyph_name = if imported { "RotateCcw" } else { "ToolTrash" };
            let remove = action(c, true, amount).child(icon(glyph_name, glyph, mix(c.danger, c.ink, amount)));
            node = if imported && entry.original.is_none() {
                node.child(remove.opacity(0.45))
            } else {
                let delete = click(remove, ("delete-list", i), cx, move |s, w, cx| s.prompt_collection_delete(i, w, cx));
                node.child(self.bar_button(delete, trash, cx))
            };
            list = list.child(node);
        }
        self.collection_scroll(list, &self.keys.inner, 12, cx).mb(px(16.))
    }

    fn dismiss_collection_action(&mut self, id: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((focus, _)) = self.keys.option_target(id) {
            focus.focus(w, cx);
            self.picker.dismissed = Some((id, focus));
        }
    }

    fn collection_form(&self, width: f32, height: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let editing = self.picker.editing.is_some();
        let mut body = col().w_full().flex_none().max_h(px(height)).p(px(16.)).gap(px(10.));
        if self.menu == Menu::PickCollection {
            let count = interface::translated!("선택한 파일·폴더 {}개", number(self.picker.entries.len()));
            let summary = format!("{} · {}", count, interface::tr("선택한 파일과 폴더를 각각 항목으로 등록합니다."));
            body = body.child(paragraph(&summary, width, c.muted, 1.6, w).mb(px(12.)));
        }
        body = body.child(self.collection_rows(width, w, cx));
        if let Some(i) = self.picker.deleting && let Some(entry) = self.lib.collections.get(i) {
            let imported = entry.imported() && self.lib.shared.is_none();
            let message = if imported {
                interface::tr("이 컬렉션에서 변경한 이름과 구성만 지우고 최근에 가져온 상태로 복원합니다.").to_owned()
            } else {
                interface::translated!("“{}” 컬렉션을 삭제할까요? 원본 파일과 폴더는 삭제되지 않습니다.", entry.name)
            };
            let title = delete_label(imported);
            let (remove, trash) = self.collection_action("confirm-delete-list", title, w);
            let delete = click(remove, "confirm-delete-list", cx, move |s, w, cx| s.clear_collection(i, w, cx));
            let (node, dismiss) = self.collection_action("cancel-delete-list", "취소", w);
            let cancel = click(node, "cancel-delete-list", cx, |s, w, cx| {
                s.picker.deleting = None;
                s.dismiss_collection_action("cancel-delete-list", w, cx);
            });
            body = body.child(col().w_full().p(px(12.)).mb(px(14.)).rounded(px(4.)).flex_none()
                .border_1().border_color(rgb(c.edge)).bg(rgb(mix(c.card, c.danger, 0.11)))
                .child(paragraph(&message, width - 26., c.danger, 1.5, w))
                .child(row().gap(px(8.)).child(self.bar_button(delete, trash, cx)).child(self.bar_button(cancel, dismiss, cx))));
        }
        let title = if editing { "이름 변경" } else { "컬렉션 등록" };
        let (submit, save) = self.collection_action("list-save", if editing { "저장" } else { "컬렉션 등록" }, w);
        let focused = self.editor.focus_handle(cx).is_focused(w);
        let input_height = (leading(size(12.), 1.3) + 12.).max(32.);
        let field = row().flex_1().min_w_0().h(px(input_height)).px(px(10.)).text_size(px(size(12.))).font(interface::ui_font(400.))
            .rounded(px(4.)).border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .when(focused, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(8.))
                .border_2().border_color(rgb(c.accent))));
        let mut form = row().w_full().gap(px(8.)).child(TextInput::padded(&self.editor, field));
        form = if self.editor.read(cx).content.trim().is_empty() {
            form.child(submit.opacity(0.45))
        } else { form.child(self.bar_button(click(submit, "list-save", cx, Self::save_collection_name), save, cx)) };
        if editing {
            let (node, key) = self.collection_action("list-cancel", "취소", w);
            let cancel = click(node, "list-cancel", cx, |s, w, cx| {
                s.edit_collection(None, w, cx);
                s.dismiss_collection_action("list-cancel", w, cx);
            });
            form = form.child(self.bar_button(cancel, key, cx));
        }
        let caption = label(title, 12., 400., c.ink).line_height(px(line_height())).id("list-label")
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                // The enclosing dialog would otherwise take focus on the same press.
                w.prevent_default();
                s.editor.focus_handle(cx).focus(w, cx);
            }));
        // Keep the removed button's position for one Tab or Shift+Tab, as
        // the browser does when a focused element leaves the document.
        let gap = |id: &str| self.picker.dismissed.as_ref()
            .filter(|(name, focus)| *name == id && focus.is_focused(w))
            .map(|(_, focus)| div().absolute().size(px(0.)).track_focus(focus));
        body.children(gap("cancel-delete-list"))
            .child(col().w_full().flex_none().gap(px(8.)).child(caption).child(form))
            .children(gap("list-cancel"))
            .when_some(self.form_error.as_ref(), |n, text| n.child(label(interface::tr(text).to_owned(), 12., 400., c.danger).whitespace_normal()))
            .when_some(self.picker.notice.as_ref(), |n, text| n.child(label(text.clone(), 12., 400., c.ink).whitespace_normal()))
    }

    pub(super) fn collection_window(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let adding = self.menu == Menu::PickCollection;
        let width = (self.width - 40.).min(590.);
        let face = Lettering::listing(14., 600., c.ink);
        let height = leading(face.size, 1.5).max(28.) + 29.;
        let key = BarButton::Context(self.menu, "collection-close", 0);
        let over = self.bar_hover.amount(key);
        let close = center().size(px(28.)).rounded(px(4.)).bg(rgb(mix(c.card, c.hover, over)))
            .child(label("×", 18., 400., mix(c.muted, c.ink, over)).line_height(px(size(18.))));
        let title = interface::tr(if adding { "컬렉션에 추가" } else { "컬렉션 관리" });
        let heading = row().w_full().flex_none().h(px(height)).px(px(20.)).border_b_1().border_color(rgb(c.line))
            .child(shaped_caption(face.shape(title, w), leading(face.size, 1.5))).child(grow())
            .child(self.bar_button(click(close, "close", cx, Self::close_collections), key, cx));
        let gutter = if self.keys.scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let room = (self.height - height - 63. - 42.).max(60.);
        let form = self.collection_form(width - 34. - gutter, room, w, cx);
        let body = col().w_full().pr(px(gutter)).max_h(px(room)).id("collections-form").child(form);
        let mut footer = row().w_full().flex_none().rounded_b(px(13.)).min_h(px(63.)).px(px(20.)).py(px(14.))
            .gap(px(8.)).border_t_1().border_color(rgb(c.line)).bg(rgb(c.panel)).child(grow())
            .child(self.folder_action(("close-list", "닫기"), FolderAction::Normal, !self.saving_catalog, w, cx, Self::close_collections));
        if adding {
            let title = if self.saving_catalog { "책 목록을 불러오는 중..." } else { "추가" };
            footer = footer.child(self.folder_action(("add-members", title), FolderAction::Primary,
                !self.saving_catalog && self.picker.selected.is_some(), w, cx, Self::add_members));
        }
        col().relative().w(px(width)).bg(rgb(c.card)).rounded(px(14.)).occlude().overflow_hidden()
            .border_1().border_color(rgb(c.line)).shadow(c.floating_shadow()).child(heading)
            .child(self.collection_scroll(body, &self.keys.scroll, 77, cx))
            .child(footer)
            .when(self.keys.dialog_focus_visible(w), |n| n.child(style::native_ring(c, 14., 0.)))
            .when(self.saving_catalog, |n| n.child(div().absolute().inset_0().occlude().bg(rgba((c.card << 8) | 88))))
    }
}
