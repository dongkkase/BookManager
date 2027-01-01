use super::*;
use crate::writer::{elements::Change, illustration};

fn note(text: &'static str, c: Colors) -> Div {
    label(text, 11., 470., c.muted).w_full().whitespace_normal().line_height(px(interface::size(18.7)))
}

fn property_line(name: &'static str, child: impl IntoElement, c: Colors) -> Div {
    col().w_full().flex_none().gap(px(7.)).child(label(name, 11., 400., c.muted).line_height(px(inspector_step()))).child(child)
}

impl Desk {
    fn element_button(&self, title: &'static str, id: &'static str, danger: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> impl IntoElement {
        let c = self.c;
        let key = crate::shell::BarButton::ToolAction(id, 0);
        let node = center().h(px(action_height())).px(px(11.)).rounded(px(7.))
            .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))))
            .border_1().border_color(rgb(c.line)).child(label(editor_label(title), 12., 400., if danger { c.danger } else { c.ink }));
        self.bar_button(click(node, id, cx, action), key, cx)
    }

    fn element_toggle(&self, title: &'static str, id: &'static str, on: bool, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> impl IntoElement {
        let c = self.c;
        let node = row().group("checkbox-label").gap(px(7.)).w_full().rounded(px(4.)).child(style::native_checkbox(interface::size(15.).max(15.), on, c))
            .child(label(title, 11., 400., c.ink).line_height(px(inspector_step())).flex_1().whitespace_normal());
        let control = click(node, id, cx, action);
        keyboard::checked(on);
        control
    }

    fn image_properties(&self, panel: Div, node: &Node, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.studio().illustration;
        let decorative = node.attrs["decorative"] == true;
        let menu = Menu::ToolChoice(ToolChoice::Writer(Choice::ImageUnit));
        let unit = row().w(px(65.)).h(px(interface::size(28.).max(34.))).pl(px(13.)).pr(px(3.)).rounded(px(5.))
            .bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
            .when(self.menu == menu, |n| n.shadow(crate::style::choice_ring(c, false, true)))
            .child(label(if node.attr("widthUnit") == "px" { "px" } else { "%" }, 11., 460., c.ink))
            .child(grow()).child(icon("ToolAngleDown", 12., c.ink));
        let width = &f.fields[2];
        let spin = self.number_stepper(width, inspector_step(), width.focus_handle(cx).is_focused(w), cx,
            |s, up, w, cx| s.step_image_width(up, w, cx));
        let unit = click(unit, "image-unit", cx, move |s, w, cx| s.pop(menu, w, cx));
        let size = row().w_full().gap(px(8.))
            .child(detail_input(width, false, c, w, cx).group("number-input").w(px(85.)).child(spin))
            .child(self.tool_select_input(unit, menu, cx));
        let alt = if decorative {
            div().w_full().h(px(property_height(5))).border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).rounded(px(6.)).opacity(0.55)
        } else { detail_input(&f.fields[1], true, c, w, cx) };
        let alt = property_line("대체 텍스트", alt, c);
        let caption = property_line("이미지 설명", detail_input(&f.fields[3], false, c, w, cx), c);
        panel.child(col().w_full().gap(px(8.)).flex_none().child(self.detail_slider(5, cx)).child(size))
            .child(if decorative { alt.id("disabled-image-alt") } else { TextInput::label(&f.fields[1], alt, cx) })
            .child(self.element_toggle("장식 이미지", "image-decor", decorative, cx,
                move |s, w, cx| s.image_setting(illustration::Change::Decorative(!decorative), w, cx)))
            .child(TextInput::label(&f.fields[3], caption, cx))
            .when(!f.error.is_empty(), |n| n.child(muted(interface::tr(&f.error).to_owned(), c)))
    }

    fn audio_properties(&self, panel: Div, audio: &Node, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let title = &self.studio().inspector.details.fields[AUDIO];
        let controls = audio.attrs["controls"] != false;
        let repeat = audio.attrs["loop"] == true;
        let description = property_line("오디오 설명", detail_input(title, false, c, w, cx), c);
        panel.child(TextInput::label(title, description, cx))
            .child(self.book_dropdown(Choice::AudioKind, "element-kind", "오디오 용도", cx))
            .child(self.element_toggle("미리보기·뷰어에서 플레이어 표시", "element-controls", controls, cx,
                move |d, _, cx| d.patch_detail("controls", json!(!controls), cx)))
            .child(self.element_toggle("반복 재생", "element-loop", repeat, cx,
                move |d, _, cx| d.patch_detail("loop", json!(!repeat), cx)))
            .child(self.detail_slider(6, cx))
            .child(note("편집 중에는 플레이어가 항상 표시됩니다. 미리보기와 북매니저 뷰어는 삽입 위치에 도달하면 자동으로 재생하며, 뷰어에서는 자동 재생 설정을 따릅니다. 다른 EPUB 뷰어의 지원은 다를 수 있습니다.", c))
    }

    fn cell_properties(&self, panel: Div, cell: &Node, w: &Window, cx: &Context<Self>) -> Div {
        let details = &self.studio().inspector.details;
        let c = self.c;
        let text = cell.attr("backgroundColor").trim_start_matches('#');
        let sample = u32::from_str_radix(text, 16).unwrap_or(0xffffff);
        let swatch = center().w(px(38.)).h(px(32.)).p(px(5.)).rounded(px(6.)).flex_none()
            .bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
            .child(div().size_full().border_1().border_color(rgb(c.edge)).bg(rgb(sample)));
        let picker = button(swatch, "element-ink", c, cx, move |d, w, cx| {
            let stamp = d.studio().inspector.details.stamp;
            if d.pick_color(sample, move |s| s.in_studio() && s.menu == Menu::None && s.studio().right == Some(Panel::Properties)
                && s.studio().inspector.details.stamp == stamp,
                |s, rgb, w, cx| s.apply_cell_color(format!("#{rgb:06x}"), w, cx), w, cx) { return; }
            d.pop(Menu::ToolChoice(ToolChoice::Writer(Choice::Ink(None))), w, cx);
        });
        let input = detail_input(self.cell_color_field(), false, c, w, cx).min_w_0().flex_1()
            .when(details.invalid, |v| v.border_color(rgb(c.danger)));
        panel.child(note("셀을 드래그하거나 범위 선택 후 병합하세요. 열 경계는 드래그로 조절할 수 있습니다.", c))
            .child(property_line("셀 배경색", row().w_full().gap(px(7.)).child(picker).child(input), c))
            .child(row().child(self.element_button("셀 배경색 지우기", "element-clear", false, cx, |d, w, cx| {
                d.patch_detail("backgroundColor", Value::Null, cx);
                d.cell_color_field().update(cx, |f, cx| f.set("#ffffff", w, cx));
            })))
            .child(self.book_dropdown(Choice::CellAlign, "element-align", "셀 세로 정렬", cx))
            .child(self.detail_slider(7, cx))
    }

    pub(in crate::work::tools::writer) fn selection_details(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let t = self.studio();
        if t.mode() != header::View::Edit { return None; }
        let details = &t.inspector.details;
        let target = &details.selected;
        if !target.matches(s, &t.body.read(cx).range()) { return None; }
        let name = match target.item {
            Some(Element::Image) => "이미지", Some(Element::Audio) => "오디오",
            Some(Element::Range(_)) => "오디오 연결 범위", Some(Element::Video) => "미디어 삽입",
            Some(Element::Footnote(_)) => "각주", None if target.cell.is_some() => "표",
            None => return None,
        };
        let mut panel = col().w_full().flex_none().gap(px(13.))
            .child(row().w_full().mb(px(2.)).h(px(inspector_step())).child(label("선택한 요소", 11., 600., c.ink))
                .child(grow()).child(label(name, 10., 400., c.muted)));
        let node = &s.flow.row(target.range.start).node;
        let text = |v: &str| line(v.to_owned(), 12., 470., c.ink).w_full().whitespace_normal().line_height(px(interface::size(19.)));
        let remove = || self.element_button("삭제", "element-remove", true, cx, |d, w, cx| d.element_action(Change::Remove, w, cx));
        panel = match &target.item {
            Some(Element::Image) => self.image_properties(panel, node, w, cx).child(row().child(remove())),
            Some(Element::Audio) => self.audio_properties(panel, node, w, cx).child(row().mt(px(-13.)).child(remove())),
            Some(Element::Video) => {
                let title = node.attr("title");
                panel.child(text(if title.is_empty() { node.attr("url") } else { title }))
                    .child(note("편집기에서 재생할 수 있습니다. EPUB·미리보기에는 제목과 원본 링크가 표시되며, 영상은 인터넷에 연결해 브라우저에서 봅니다.", c))
                    .child(row().mt(px(-13.)).flex_wrap().child(self.element_button("미디어 수정", "element-video", false, cx,
                        |d, w, cx| d.author_video(w, cx))).child(remove()))
            }
            Some(Element::Range(title)) => panel.child(text(if title.is_empty() { interface::tr("오디오 연결 범위") } else { title }))
                .child(note("연결한 텍스트가 화면에 보이면 재생하고 범위를 벗어나면 멈춥니다. 범위 안에서 계속 재생하려면 반복 재생을 켜세요. 편집 화면의 강조와 음표 표시는 미리보기·뷰어에 나타나지 않습니다. 뷰어에서는 자동 재생 설정을 따릅니다.", c))
                .child(row().mt(px(-13.)).flex_wrap().child(self.element_button("연결 오디오 설정", "element-range", false, cx,
                    |d, w, cx| d.attach_writer_audio(false, w, cx)))
                    .child(self.element_button("오디오 연결 해제", "element-unlink", true, cx, Self::unlink_selection))),
            Some(Element::Footnote(body)) => panel.child(note("본문 위치에 번호가 붙고 장 끝에 각주가 모입니다. 번호를 선택하면 수정할 수 있습니다.", c)).child(text(body).mt(px(-13.)))
                .child(row().mt(px(-13.)).flex_wrap().child(self.element_button("각주 내용", "element-note", false, cx, Self::author_note))
                    .child(self.element_button("삭제", "element-note-remove", true, cx, |d, w, cx| d.save_note(true, w, cx)))),
            None => panel,
        };
        if let Some(cell) = target.cell(s) { panel = self.cell_properties(panel, cell, w, cx); }
        if !details.error.is_empty() { panel = panel.child(muted(interface::tr(&details.error).to_owned(), c)); }
        Some(panel)
    }
}
