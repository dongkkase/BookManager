use super::*;
use super::panel::{action, hint};

impl Manager {
    fn sample(&self, height: f32, cx: &App) -> Stateful<Div> {
        let mut draft = self.parsed(cx).unwrap_or_else(|_| self.source.clone());
        draft.0["name"] = json!(interface::tr("문단 형식 미리보기"));
        let value = if draft.validate().is_ok() { &draft.0 } else { &Value::Null };
        let color = |key: &str| value[key].as_str().and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok());
        let units = |key: &str| value[key].as_f64().unwrap_or_default() as f32;
        let heading = value["base"].as_str().and_then(|s| s.strip_prefix("heading")).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0).min(6);
        let size = value["fontSize"].as_f64().map(|n| n as f32).unwrap_or([13., 26., 19.5, 15.2, 13., 10.8, 8.7][heading]);
        let indent = units("firstLineIndent") * size + units("indentLevel") * 2. * size;
        let weight = if value["bold"].as_bool().unwrap_or(heading > 0) { 700. } else { 400. };
        let align = match value["alignment"].as_str() {
            Some("center") => gpui::TextAlign::Center,
            Some("right") => gpui::TextAlign::Right,
            _ => gpui::TextAlign::Left,
        };
        let mut text = label("문단 형식 미리보기", size, weight, color("color").unwrap_or(0x282923))
            .line_height(px(interface::size(size) * value["lineHeight"].as_f64().unwrap_or(1.5) as f32))
            .whitespace_normal().text_align(align).mt(px(size * units("spaceBefore"))).mb(px(size * units("spaceAfter")))
            .ml(px(indent.max(-15.))).when(value["italic"] == true, |d| d.italic());
        if let Some(bg) = color("backgroundColor") { text = text.bg(rgb(bg)); }
        text = match value["font"].as_str() {
            Some("serif") => text.font_family(if cfg!(windows) { "Batang" } else { "AppleMyungjo" }),
            Some("monospace") => text.font_family(if cfg!(windows) { "Consolas" } else { "Menlo" }),
            _ => text,
        };
        div().w_full().flex_none().h(px((height * 0.12).clamp(64., 110.))).bg(rgb(0xfffdf8))
            .border_1().border_color(rgb(0xa8ada7)).rounded(px(6.)).py(px(10.)).px(px(16.))
            .id("preset-sample").overflow_y_scroll().child(text)
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn preset_footer(&self, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let m = &t.presets;
        let c = self.c;
        let pad = self.writer_insets().0;
        let template = m.body_mode();
        let ready = m.confirm.is_none();
        let mut footer = col().w_full().flex_none().gap(px(8.)).px(px(pad)).py(px(if pad == 22. { 14. } else { 10. }))
            .border_t_1().border_color(rgb(c.line));
        if !template { footer = footer.child(crate::style::scroll::Area(m.sample(self.height, cx).mb(px(2.)))); }
        let mut actions = row().w_full().gap(px(8.)).flex_wrap().flex_none();
        let save = if template { "템플릿 저장" } else { "프리셋 저장" };
        let delete = if template { "템플릿 삭제" } else { "프리셋 삭제" };
        if !m.locked() {
            let item = action(save, Some("ToolFloppyDisk"), c, true, false);
            actions = if m.can_save(cx) {
                let item = click(item, "preset-save", cx, |s, w, cx| s.write_preset(false, w, cx))
                    .hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.78));
                actions.child(explain(item, shortcuts::hint(shortcuts::Command::Save, save), c))
            } else { actions.child(item.opacity(0.42)) };
        }
        let copy = action("복제하여 편집", Some("ToolCopy"), c, false, false);
        actions = if ready {
            actions.child(button(copy, "preset-copy", c, cx, |s, w, cx| s.preset_request(Action::Duplicate, w, cx)))
        } else { actions.child(copy.opacity(0.42)) };
        let saved = matches!(m.pick, Choice::User(_));
        if !template || saved {
            let item = action(delete, Some("ToolTrash"), c, false, true);
            actions = if ready && saved {
                actions.child(button(item, "preset-delete", c, cx, |s, w, cx| s.preset_request(Action::Delete, w, cx)))
            } else { actions.child(item.opacity(0.42)) };
        }
        footer = footer.child(actions);
        if !m.error.is_empty() { footer = footer.child(hint(interface::tr(&m.error).to_owned(), c.danger)); }
        if !m.info.is_empty() { footer = footer.child(hint(interface::tr(&m.info).to_owned(), c.muted)); }
        let group = col().w_full().border_t_1().border_color(rgb(c.line)).pt(px(8.)).gap(px(9.));
        let mut bottom = row().w_full().gap(px(10.)).flex_none();
        if let Some(pending) = m.confirm {
            let question = match (template, pending) {
                (true, Action::Delete) => "이 템플릿을 삭제할까요? 이미 책에 삽입한 본문과 자료는 유지됩니다.",
                (true, _) => "저장하지 않은 템플릿 변경이 있습니다. 변경을 버리고 이동할까요?",
                (false, Action::Delete) => "이 문단 형식을 목록에서 삭제할까요? 본문에 적용된 서식은 유지됩니다.",
                _ => "저장하지 않은 프리셋 변경이 있습니다. 변경을 버리고 이동할까요?",
            };
            let title = if pending == Action::Delete { delete } else { "변경 버리기" };
            let cancel = keyboard::click_with_focus(action("취소", None, c, false, false), "preset-no".into(),
                (!template).then_some(&t.dialog_action), cx, Self::close_writer_prompt)
                .hover(move |n| n.bg(rgb(c.hover)));
            let yes = keyboard::click_with_focus(action(title, None, c, true, false), "preset-confirm".into(),
                template.then_some(&t.dialog_action), cx, move |s, w, cx| s.choose_preset(pending, w, cx))
                .hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.78));
            bottom = bottom.child(label(question, 12., 400., c.ink).flex_1().min_w_0().whitespace_normal());
            bottom = if template { bottom.child(yes).child(cancel) } else { bottom.child(cancel).child(yes) };
            return footer.child(group.child(bottom));
        }
        let enabled = m.locked() || saved && !m.dirty(cx);
        let insert = if template { ["본문에 삽입", "Insert into manuscript", "本文に挿入"][interface::current()] } else { "적용" };
        let item = action(insert, template.then_some("ToolObjectGroup"), c, true, false);
        let item = if enabled {
            div().child(click(item, "preset-apply", cx, Self::apply_preset).hover(|n| n.opacity(0.9)).active(|n| n.opacity(0.78)))
        } else { item.opacity(0.42) };
        if !template {
            let message = if enabled { "선택한 문단에 적용합니다. 글자별 강조와 링크는 유지됩니다." } else { "이름과 문단 설정을 저장한 뒤 적용하세요." };
            return footer.child(group.child(bottom.child(hint(message, c.muted)).child(grow()).child(item)));
        }
        let text = if t.body.read(cx).range().is_empty() { "본문의 커서 위치에 삽입합니다. 실행 취소로 되돌릴 수 있습니다." } else { "선택한 본문을 이 템플릿으로 바꿉니다. 실행 취소로 되돌릴 수 있습니다." };
        let summary = row().w_full().gap(px(6.)).child(label(if m.expanded { "▼" } else { "▶" }, 9., 400., c.ink))
            .child(label(text, 12., 400., c.ink).min_w_0().whitespace_normal());
        let mut group = group.child(click(summary, "preset-note", cx, |s, _, _| {
            let m = &mut s.studio_mut().presets;
            m.expanded = !m.expanded;
        }));
        if m.expanded { group = group.child(hint("본문 서식과 이미지·오디오·개별 지정 글꼴을 함께 저장합니다. 책의 기본 서식과 공통·페이지 CSS는 삽입 대상 책의 설정을 따릅니다.", c.muted)); }
        bottom = bottom.child(grow()).child(item);
        if !enabled { bottom = bottom.child(hint("저장한 뒤 삽입할 수 있습니다.", c.muted)); }
        footer.child(group.child(bottom))
    }
}
