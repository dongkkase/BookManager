use super::*;
use crate::interface;
use navigation::TABS;

mod results;
mod fields;
mod pictures;

fn control(c: Colors, id: &'static str, title: &'static str, glyph: &'static str, enabled: bool,
    cx: &Context<Desk>, run: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Div {
    let primary = id == "author-use";
    let search = matches!(id, "author-search" | "author-web");
    let color = if primary { c.button } else { c.ink };
    let height = (if search { 26. } else { 20. }) + interface::size(17.);
    let node = center().flex_none().h(px(height)).px(px(13.)).gap(px(7.)).rounded(px(7.))
        .border_1().border_color(rgb(if primary { c.accent } else { c.line }))
        .bg(rgb(if primary { c.accent } else { c.card }))
        .when(!glyph.is_empty(), |n| n.child(icon(glyph, 14., color)))
        .child(label(title, 12., 400., color));
    if !enabled {
        let dim = mix(c.panel, c.accent, 0.55);
        return if primary { node.bg(rgb(dim)).border_color(rgb(dim)) } else { node.opacity(0.55) };
    }
    let hover = if primary { mix(c.accent, 0, 0.15) } else { mix(c.card, c.accent, 0.09) };
    div().flex_none().child(click(node, id, cx, run).hover(move |n| n.bg(rgb(hover)).border_color(rgb(c.accent))))
}

fn empty(c: Colors, glyph: &'static str, title: &'static str) -> Div {
    center().flex_col().flex_1().w_full().min_h(px(100.)).gap(px(10.)).px(px(16.)).py(px(28.))
        .when(!glyph.is_empty(), |n| n.child(icon(glyph, 32., c.muted)))
        .child(label(title, 13., 400., c.muted).whitespace_normal().text_center()
            .max_w(px(interface::size(232.))).line_height(px(interface::size(22.1))))
}

fn link(c: Colors, id: &'static str, title: &'static str, url: String, cx: &Context<Desk>) -> Stateful<Div> {
    click(row().gap(px(5.)).child(label(title, 12., 400., c.accent))
        .child(icon("ToolArrowUpRightFromSquare", 11., c.accent)), id, cx, move |_, _, cx| cx.open_url(&url))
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

    fn tabs(&self, pad: f32, c: Colors, cx: &Context<Desk>) -> Div {
        let mut tabs = row().h_full().gap(px(6.)).px(px(pad)).py(px(4.));
        for (i, (tab, title, key)) in TABS.into_iter().enumerate() {
            let active = self.tab == tab;
            let color = if active { c.accent } else { c.muted };
            let cell = center().h_full().flex_none().gap(px(7.)).px(px(if pad < 20. { 10. } else { 16. }))
                .border_b_2().border_color(if active { rgb(c.accent) } else { rgba(0) })
                .child(icon(key, 14., color))
                .child(label(title, 12., if active { 600. } else { 400. }, color));
            if self.busy {
                tabs = tabs.child(cell.opacity(0.55));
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
            tabs = tabs.child(cell.hover(move |n| n.bg(rgb(mix(c.card, c.accent, 0.09))).border_color(rgb(c.accent))));
        }
        div().flex_none().w_full().h(px(29. + interface::size(17.))).border_b_1().border_color(rgb(c.line))
            .child(tabs.h(px(36. + interface::size(17.))).mt(px(-4.)).flex_none().id("author-tabs")
                .overflow_x_scroll().track_scroll(&self.tab_scroll))
    }
}

impl Desk {
    fn author_footer(&self, edit: &Editor, pad: f32, cx: &Context<Self>) -> Div {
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
            .when(photo && current, |n| n.child(control(c, "author-current", "현재 사진 편집", "ToolPen", !edit.busy,
                cx, |s, _, cx| s.edit_current_portrait(cx))))
            .child(grow())
            .child(control(c, "cancel-author", "닫기", "", !self.saving_catalog, cx, Self::close_author))
            .when(edit.tab == Tab::Find, |n| n.child(control(c, "author-edit-result", "이 프로필 편집", "ToolPen",
                enabled, cx, Self::edit_selected_profile)))
            .child(control(c, "author-use", if self.saving_catalog { "저장 중…" } else { caption }, "ToolCheck",
                enabled, cx, Self::author_save))
    }

    fn author_editor_card(&self, edit: &Editor, name: &str, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let small = self.width <= 720.;
        let pad = if small { 16. } else { 24. };
        let inset = if small { 20. } else { 48. };
        let width = (self.width - inset).min(1100.);
        let height = (self.height - inset).min(760.);
        let header = row().w_full().flex_none().gap(px(12.)).px(px(pad)).pt(px(if small { 16. } else { 20. }))
            .pb(px(if small { 16. } else { 18. })).child(label("프로필 수정", 18., 650., c.ink))
            .child(line(name.to_owned(), 13., 400., c.muted).flex_1().pt(px(4.)))
            .child(click(center().size(px(32.)).rounded(px(7.)).border_1().border_color(rgba(0))
                .child(icon("ToolXmark", 14., c.ink)), "close", cx, Self::close_author)
                .hover(move |n| n.bg(rgb(mix(c.card, c.accent, 0.09))).border_color(rgb(c.accent))));
        let mut card = col().relative().w(px(width)).h(px(height)).rounded(px(14.)).border_1().border_color(rgb(c.line))
            .bg(rgb(c.panel)).text_color(rgb(c.ink)).shadow(shadow(0x00000066, 24., 80.)).overflow_hidden()
            .child(arrival::measure(&edit.anchors.panel))
            .child(header).child(edit.tabs(pad, c, cx));
        if matches!(edit.tab, Tab::Find | Tab::Pictures) {
            card = card.child(self.author_search_bar(edit, pad, w, cx));
        }
        card = card.child(div().w_full().flex_none().px(px(pad)).pt(px(if small { 10. } else { 11. }))
            .pb(px(if small { 10. } else { 15. })).child(label(edit.hint(), 12., 400., c.muted)
                .whitespace_normal().line_height(px(interface::size(18.)))));
        if let Some(notice) = &edit.notice {
            card = card.child(div().mx(px(pad)).mb(px(12.)).px(px(12.)).py(px(10.)).rounded(px(7.))
                .bg(rgb(mix(c.card, c.accent, 0.08))).child(label(interface::tr(notice).to_owned(), 12., 400., c.ink)
                    .whitespace_normal().line_height(px(interface::size(18.)))));
        }
        let body = match edit.tab {
            Tab::Edit => self.author_form(edit, pad, w, cx),
            Tab::Find => self.author_results(edit, width - 2., cx),
            Tab::Pictures | Tab::Upload => self.author_pictures(edit, width - 2., cx),
        };
        card = card.child(body.flex_1().w_full().min_h_0().border_t_1().border_color(rgb(c.line)))
            .child(self.author_footer(edit, pad, cx));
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
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                    if active { s.close_author(w, cx); }
                    cx.stop_propagation();
                }))).child(card.occlude());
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
                    .child(control(c, "author-choice-cancel", "취소", "", true, cx, Self::cancel_author_choice))
                    .child(control(c, "author-keep-photo", "아니오", "", true, cx, |s, w, cx| s.resolve_candidate(true, w, cx)))
                    .child(control(c, "author-new-photo", "예", "", true, cx, |s, w, cx| s.resolve_candidate(false, w, cx))));
            layer = layer.child(center().absolute().inset_0().occlude().bg(rgba(0x00000055))
                .child(self.keys.wrap_dialog(ask)));
        }
        layer
    }
}

