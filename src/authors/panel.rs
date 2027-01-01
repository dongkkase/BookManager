use super::*;
use crate::interface;
use crate::shell::BarButton;
use navigation::TABS;

mod results;
mod fields;
mod pictures;

fn glyph_size(points: f32) -> f32 {
    points * interface::scale()
}

fn button_line() -> f32 {
    leading(interface::size(12.), 1.42).round()
}

fn field_label(index: usize) -> &'static str {
    match (interface::current(), index) {
        (1, 4) => "About",
        (2, 1) => "生年月日",
        _ => interface::tr(editor::INPUTS[index]),
    }
}

fn control(desk: &Desk, w: &Window, id: &'static str, (title, glyph): (&'static str, &'static str), enabled: bool,
    cx: &Context<Desk>, run: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Div {
    let c = desk.c;
    let key = BarButton::Context(desk.menu, id, 0);
    let primary = id == "author-use";
    let search = matches!(id, "author-search" | "author-web");
    // CSS applies opacity to the whole button. Blend each layer against
    // the dialog once so the fill cannot brighten the border or the glyph.
    let tone = |color| if enabled { color } else { mix(c.panel, color, 0.6) };
    let color = tone(if primary { 0xffffff } else if id == "author-pick" { c.muted } else { c.ink });
    let face = Lettering::workspace(12., 400., color);
    let caption = face.shape(interface::tr(title), w);
    let line = shaped_height(&caption, w);
    let height = if search { 26. + button_line() } else { 20. + line };
    let stretch = id == "author-edit-photo";
    let node = center().flex_none().when(stretch, |n| n.w_full()).h(px(height)).px(px(13.)).gap(px(7.)).rounded(px(7.))
        .border_1().border_color(rgb(tone(if primary { c.accent } else { c.line })))
        .bg(rgb(tone(if primary { c.accent } else { c.card })))
        .when(!glyph.is_empty(), |n| n.child(icon(glyph, glyph_size(14.), color)))
        .child(shaped_caption(caption, line));
    if !enabled { return node; }
    let hover = if primary { mix(c.accent, 0, 0.15) } else { mix(c.card, c.accent, 0.09) };
    let amount = desk.bar_hover.amount(key);
    let node = node.bg(rgb(mix(if primary { c.accent } else { c.card }, hover, amount)))
        .when(!primary, |n| n.border_color(rgb(mix(c.line, c.accent, amount))));
    div().flex_none().when(stretch, |n| n.w_full()).child(desk.bar_button(click(node, id, cx, run), key, cx))
}

fn empty(c: Colors, glyph: &'static str, title: &'static str, width: f32, w: &Window) -> Div {
    let face = Lettering::workspace(13., 400., c.muted);
    // Only the nested preview paragraph has a 34ch limit. The result hint
    // is the paragraph itself and can use the entire inner width.
    let width = if glyph.is_empty() { width } else {
        let unit = f32::from(face.shape("0", w).width) - face.spacing * face.size;
        width.min(34. * unit)
    };
    let lines = face.normal_lines(interface::tr(title), px(width.max(1.)), None, w);
    center().flex_col().flex_1().w_full().min_h(px(100.)).gap(px(10.)).px(px(16.)).py(px(28.))
        .when(!glyph.is_empty(), |n| n.child(icon(glyph, glyph_size(32.), c.muted)))
        .child(col().flex_none().items_center()
            .children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, 1.7)))))
}

fn link(c: Colors, id: &'static str, title: &'static str, url: String, cx: &Context<Desk>) -> Stateful<Div> {
    click(row().gap(px(5.)).child(label(title, 12., 400., c.accent))
        .child(icon("ToolArrowUpRightFromSquare", glyph_size(10.), c.accent)), id, cx, move |_, _, cx| cx.open_url(&url))
        .hover(|n| n.underline())
}

impl Editor {
    fn hint(&self) -> &'static str {
        match self.tab {
            Tab::Edit => "이름, 출생·사망 정보, 대표작과 소개를 수정하세요.",
            Tab::Find if self.source == "google" => "구글 검색 결과의 제목·요약을 확인하고 사용할 프로필을 선택하세요.",
            Tab::Find => "이름과 대표작을 확인한 뒤 사용할 프로필을 선택하세요.",
            Tab::Pictures if self.google() => "사진을 왼쪽으로 끌어 놓거나 우클릭해 ‘프로필 사진으로 선택’을 누르세요.",
            Tab::Pictures if self.source == "all" => "Google 이미지는 검색 소스에서 Google을 선택해 따로 검색하세요.",
            Tab::Pictures => "검색 결과에서 사진을 선택하면 왼쪽에서 확인하고 편집할 수 있습니다.",
            Tab::Upload => "편집을 적용한 뒤 이 사진 사용을 눌러 저장하세요.",
        }
    }

    fn can_save(&self, cx: &App) -> bool {
        !self.busy && match self.tab {
            Tab::Edit => !self.inputs[0].read(cx).content.trim().is_empty(),
            Tab::Find => self.selection(cx).is_some(),
            Tab::Upload | Tab::Pictures => self.photo_edit.is_some(),
        }
    }

    fn tabs(&self, pad: f32, desk: &Desk, w: &Window, cx: &Context<Desk>) -> Div {
        let c = desk.c;
        let mut tabs = row().h_full().gap(px(6.)).px(px(pad)).py(px(4.));
        for (i, (tab, title, key)) in TABS.into_iter().enumerate() {
            let active = self.tab == tab;
            let hover = BarButton::Context(desk.menu, "author-tab", i);
            let amount = if self.busy { 0. } else { desk.bar_hover.amount(hover) };
            let color = if active { c.accent } else { c.muted };
            let face = Lettering::workspace(12., if active { 600. } else { 400. }, color);
            let cell = center().h_full().flex_none().gap(px(7.)).px(px(if pad < 20. { 10. } else { 16. }))
                .bg(rgb(mix(c.panel, mix(c.card, c.accent, 0.09), amount)))
                .border_b_2().border_color(rgb(if active { c.accent } else { mix(c.panel, c.accent, amount) }))
                .child(icon(key, glyph_size(14.), color))
                .child(shaped_caption(face.shape(interface::tr(title), w), button_line()));
            if self.busy {
                tabs = tabs.child(cell.opacity(0.6));
                continue;
            }
            let cell = if active {
                click(cell, "author-tab", cx, move |s, w, cx| s.author_tab(tab, w, cx))
            } else {
                cell.id(("author-tab-other", i)).cursor_pointer().on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    s.author_tab(tab, w, cx);
                }))
            };
            tabs = tabs.child(desk.bar_button(cell, hover, cx));
        }
        div().flex_none().w_full().h(px(29. + button_line())).border_b_1().border_color(rgb(c.line))
            .child(tabs.h(px(36. + button_line())).mt(px(-4.)).flex_none().id("author-tabs")
                .overflow_x_scroll().smooth_scroll(&self.tab_scroll))
    }
}

impl Desk {
    fn author_footer(&self, edit: &Editor, pad: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let photo = matches!(edit.tab, Tab::Upload | Tab::Pictures);
        let current = !edit.original.photo.is_empty() || !edit.original.photo_url.is_empty();
        let enabled = edit.can_save(cx) && !self.lib.profiles.error && !self.saving_catalog;
        let caption = match edit.tab {
            Tab::Edit => "변경사항 저장",
            Tab::Find => "이 프로필 선택",
            _ => "이 사진 사용",
        };
        row().w_full().flex_none().px(px(pad)).py(px(if pad < 20. { 12. } else { 16. }))
            .border_t_1().border_color(rgb(c.line)).gap(px(8.))
            .when(photo && current, |n| n.child(control(self, w, "author-current", ("현재 사진 편집", "ToolPen"), !edit.busy,
                cx, |s, _, cx| s.edit_current_portrait(cx))))
            .child(grow())
            .child(control(self, w, "cancel-author", ("닫기", ""), !self.saving_catalog, cx, Self::close_author))
            .when(edit.tab == Tab::Find, |n| n.child(control(self, w, "author-edit-result", ("이 프로필 편집", "ToolPen"),
                enabled, cx, Self::edit_selected_profile)))
            .child(control(self, w, "author-use", (if self.saving_catalog { "저장 중…" } else { caption }, "ToolCheck"),
                enabled, cx, Self::author_save))
    }

    fn author_editor_card(&self, edit: &Editor, name: &str, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let small = self.width <= 720.;
        let pad = if small { 16. } else { 24. };
        let inset = if small { 20. } else { 48. };
        let width = (self.width - inset).min(1100.);
        let height = (self.height - inset).min(760.);
        let close_key = BarButton::Context(self.menu, "close", 0);
        let hover = self.bar_hover.amount(close_key);
        let close = center().size(px(18. + glyph_size(14.))).rounded(px(7.)).border_1()
            .bg(rgb(mix(c.panel, mix(c.card, c.accent, 0.09), hover)))
            .border_color(rgb(mix(c.panel, c.accent, hover)))
            .child(icon("ToolXmark", glyph_size(14.), c.ink));
        let title = Lettering::workspace(18., 650., c.ink);
        let header = row().w_full().flex_none().gap(px(12.)).px(px(pad)).pt(px(if small { 16. } else { 20. }))
            .pb(px(if small { 16. } else { 18. }))
            .child(shaped_caption(title.shape(interface::tr("프로필 수정"), w), leading(title.size, 1.42)))
            .child(line(name.to_owned(), 13., 400., c.muted).flex_1().pt(px(4.)))
            .child(self.bar_button(click(close, "close", cx, Self::close_author), close_key, cx));
        let mut card = col().relative().w(px(width)).h(px(height)).rounded(px(14.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).text_color(rgb(c.ink)).shadow(shadow(0x00000066, 24., 40.)).overflow_hidden()
            .child(arrival::measure(&edit.anchors.panel))
            .child(header).child(edit.tabs(pad, self, w, cx));
        if matches!(edit.tab, Tab::Find | Tab::Pictures) {
            card = card.child(self.author_search_bar(edit, pad, w, cx));
        }
        card = card.child(div().w_full().flex_none().px(px(pad)).pt(px(if small { 10. } else { 11. }))
            .pb(px(if small { 10. } else { 15. })).child(label(edit.hint(), 12., 400., c.muted)
                .whitespace_normal().line_height(px(interface::size(12.) * 1.5))));
        if let Some(notice) = &edit.notice {
            card = card.child(div().mx(px(pad)).mb(px(12.)).px(px(12.)).py(px(10.)).rounded(px(7.))
                .bg(rgb(mix(c.card, c.accent, 0.08))).child(label(interface::tr(notice).to_owned(), 12., 400., c.ink)
                    .whitespace_normal().line_height(px(interface::size(12.) * 1.5))));
        }
        let body = match edit.tab {
            Tab::Edit => self.author_form(edit, pad, w, cx),
            Tab::Find => self.author_results(edit, width - 2., w, cx),
            Tab::Pictures | Tab::Upload => self.author_pictures(edit, width - 2., w, cx),
        };
        card = card.child(body.flex_1().w_full().min_h_0().border_t_1().border_color(rgb(c.line)))
            .child(self.author_footer(edit, pad, w, cx));
        if let Some(photo) = &edit.photo_edit {
            card = card.children(edit.arrival.flying_picture(&photo.image, photo.asset.dimensions()));
        }
        if let Some(slot) = edit.source_picker { card = card.child(self.author_sources(edit, slot, pad, height, cx)); }
        card
    }

    pub(crate) fn author_dialog(&self, id: usize, w: &Window, cx: &Context<Self>) -> Div {
        let Some(edit) = &self.portraits.editor else { return div(); };
        let Some((name, _)) = self.lib.authors.get(id) else { return div(); };
        let active = matches!(self.menu, Menu::AuthorEdit(_)) && edit.pending_profile.is_none();
        let surface = || self.author_editor_card(edit, name, w, cx);
        let card = if active { self.keys.wrap_dialog(surface()) } else { crate::keyboard::passive(surface) };
        let mut layer = center().absolute().left_0().top_0().size_full()
            .child(div().absolute().inset_0().occlude().bg(rgba(0x00000099))
                .on_mouse_move(cx.listener(Self::drag_in_panel))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    if active { s.close_author(w, cx); }
                    cx.stop_propagation();
                }))).child(card.occlude().on_mouse_move(cx.listener(Self::drag_in_panel)));
        if let Some(next) = &edit.pending_profile {
            let c = self.c;
            let message = if next.photo_url.is_empty() && next.photo.is_empty() {
                "선택한 프로필에는 사진이 없습니다. 기존 사진을 지우고 이니셜로 표시할까요?\n\n예: 사진 없이 새 프로필을 저장합니다.\n아니오: 기존 사진을 유지하고 프로필 정보만 변경합니다."
            } else {
                "프로필 정보와 함께 사진도 변경할까요?\n\n예: 선택한 프로필의 사진으로 변경합니다.\n아니오: 기존 사진을 유지하고 프로필 정보만 변경합니다."
            };
            let ask = col().gap(px(20.)).w(px(430.)).p(px(24.)).rounded(px(16.)).bg(rgb(c.card))
                .border_1().border_color(rgb(c.line)).shadow(c.floating_shadow())
                .child(label("프로필 사진 변경", 16., 650., c.ink))
                .child(label(message, 13., 450., c.ink).whitespace_normal())
                .child(row().w_full().gap(px(8.)).child(grow())
                    .child(control(self, w, "author-choice-cancel", ("취소", ""), true, cx, Self::cancel_author_choice))
                    .child(control(self, w, "author-keep-photo", ("아니오", ""), true, cx, |s, w, cx| s.resolve_candidate(true, w, cx)))
                    .child(control(self, w, "author-new-photo", ("예", ""), true, cx, |s, w, cx| s.resolve_candidate(false, w, cx))));
            layer = layer.child(center().absolute().inset_0().occlude().bg(rgba(0x00000055))
                .child(self.keys.wrap_dialog(ask)));
        }
        layer
    }
}

