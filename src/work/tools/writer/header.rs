use super::*;
use shortcuts::{Command, hint};
use crate::shell::BarButton;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum View { Edit, Source, Preview }

impl Editor {
    pub(super) fn mode(&self) -> View {
        if self.device.open { View::Preview }
        else if self.press.source.is_some() { View::Source }
        else { View::Edit }
    }
}

impl Desk {
    pub(super) fn writer_mode(&mut self, next: View, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.studio().mode();
        if self.studio().body.read(cx).composing() || current == next { return; }
        match (next, current) {
            (View::Preview, _) | (View::Edit, View::Preview) => self.writer_device(w, cx),
            _ => self.writer_source(w, cx),
        }
    }

    pub(super) fn writer_top(&self, s: &Session, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let title = s.project().meta("title");
        let author = s.project().meta("author");
        let (state, color) = if !t.error.is_empty() { ("자동 복구 실패", c.danger) }
            else if s.work.pending() || t.writing { ("저장되지 않은 변경", c.gold) }
            else if s.work.dirty() { ("복구 기록 저장됨", c.accent) }
            else { ("프로젝트 저장됨", c.good) };
        let mut note = format!("{} · EPUB 3", interface::tr(state));
        if !author.is_empty() { note.push_str(" · "); note.push_str(author); }
        let short = self.height <= 790.;
        let compact = self.width < 980.;
        let small = self.width < 900.;
        let tight = self.width < interface::size(726.);
        let pad = if compact { 10. } else { 18. };
        let header = row().w_full().flex_none().min_h(px(if short { 53. } else { 65. }))
            .py(px(if short { 6. } else { 12. }))
            .px(px(pad)).gap(px(if small { 6. } else { 12. })).bg(rgb(c.card)).border_b_1().border_color(rgb(c.line));
        let home = BarButton::ToolAction("write-home", 0);
        let back = center().w(px(29.)).h(px(editor_icon_height())).rounded(px(5.))
            .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(home))))
            .child(icon("ToolChevronLeft", 14. * interface::scale(), c.ink));
        let back = self.bar_button(click(back, "write-home", cx, Self::tool_back), home, cx);
        let title_face = Lettering::listing(18., 700., c.ink);
        let status_face = Lettering::workspace(10., 400., c.muted);
        let identity = row().flex_1().min_w_0().gap(px(11.))
            .when(!small, |n| n.child(center().flex_none().w(px(35.)).h(px(39.)).rounded(px(5.))
                .bg(rgb(c.tint)).child(icon("ToolBookOpen", 18. * interface::scale(), c.accent))))
            .child(col().min_w_0().flex_1().gap(px(5.))
                .child(title_face.ellipsis(if title.is_empty() { interface::tr("새 책") } else { title }.to_owned(),
                    (title_face.size * 1.44).round()).w_full())
                .child(row().w_full().gap(px(5.)).child(div().flex_none().size(px(5.)).rounded_full().bg(rgb(color)))
                    .child(status_face.ellipsis(note, (status_face.size * 1.5).round()).flex_1())));
        let mut actions = row().flex_none().gap(px(if compact { 4. } else { 7. }));
        for (i, (title, glyph, command)) in [
            ("단축키·명령", Some("ToolKeyboard"), Some(Command::Shortcuts)),
            ("작업 목록", None, None),
            ("저장", Some("ToolFloppyDisk"), Some(Command::Save)),
            ("다른 이름으로 저장", Some("ToolCopy"), Some(Command::SaveAs)),
            ("검사", Some("ToolCircleCheck"), Some(Command::Inspect)),
            ("EPUB 내보내기", Some("ToolDownload"), Some(Command::Export)),
        ].into_iter().enumerate() {
            let title = editor_label(title);
            let primary = i == 5;
            let only_icon = i == 3 || (tight && matches!(i, 0 | 2 | 4));
            let ink = if primary { c.button } else { c.ink };
            let key = BarButton::ToolAction("writer-head", i);
            let hover = self.bar_hover.amount(key);
            let fill = if primary { mix(c.accent, c.ink, hover * 0.14) } else { mix(c.card, c.tint, hover) };
            let node = center().gap(px(7.)).rounded(px(if i == 3 { 5. } else { 6. })).h(px(interface::row_height(32.)))
                .when(only_icon, |n| n.w(px(29.)).h(px(editor_icon_height())))
                .when(!only_icon, |n| n.px(px(if compact { 9. } else { 11. })))
                .when(i != 3, |n| n.border_1().border_color(rgb(if primary { c.accent } else { c.line })))
                .bg(rgb(fill)).children(glyph.map(|name| {
                    let size = if i == 0 { 14. } else { 14. * interface::scale() };
                    center().size(px(if i == 0 { 16. } else { size })).flex_none().child(icon(name, size, ink))
                }))
                .when(!only_icon, |n| {
                    let face = Lettering::workspace(12., if primary { 650. } else { 400. }, ink);
                    n.child(shaped_caption(face.shape(title, w), (face.size * 1.4).round()))
                });
            let item = click(node, ("writer-head", i), cx, move |d, w, cx| match i {
                0 => d.writer_prompt(Dialog::Shortcuts, w, cx),
                1 => d.writer_leave(Exit::Home, w, cx),
                2 | 3 => d.writer_save(i == 3, w, cx),
                _ => d.check_publication(primary, w, cx),
            });
            let item = self.bar_button(item, key, cx);
            let tooltip = command.and_then(|cmd| if i == 3 { Some(hint(cmd, title)) } else { shortcuts::shortcut(cmd) });
            actions = actions.child(if let Some(text) = tooltip { style::title_hint(item, text, c) } else { item });
        }
        header.child(style::title_hint(back, "도구 목록", c))
            .child(identity).child(actions)
    }

    pub(super) fn writer_modes(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let mode = t.mode();
        let small = self.width <= 1190.;
        let dense = self.width < interface::size(790.);
        let compact = self.height <= 790.;
        let focus_height = ((interface::size(11.) * 1.45).round() + 14.).max(32.);
        let height = if mode == View::Edit { focus_height.max(interface::size(28.)) } else { focus_height };
        let mut bar = row().w_full().flex_none().bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .px(px(if dense { 5. } else { 10. })).h(px(height + if compact { 9. } else { 11. }))
            .gap(px(if dense { 3. } else { 7. }));
        let toggle = |right: bool| {
            let (title, glyph, on) = if right { ("속성 패널 접기·펼치기", "ToolSliders", t.right.is_some()) }
                else { ("구성 패널 접기·펼치기", "ToolList", t.left.is_some()) };
            let selected = on && !t.focus;
            let key = BarButton::ToolAction("writer-toggle", usize::from(right));
            let node = center().w(px(29.)).h(px(editor_icon_height())).rounded(px(5.)).flex_none()
                .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))))
                .when(selected, |n| n.bg(rgb(c.tint)).border_1().border_color(rgb(c.accent)))
                .child(icon(glyph, 14. * interface::scale(), if selected { c.accent } else { c.ink }));
            style::title_hint(self.bar_button(click(node, ("writer-toggle", usize::from(right)), cx, move |s, w, cx| {
                s.toggle_writer_panel(right, w, cx);
            }), key, cx), title, c)
        };
        bar = bar.child(toggle(false));
        let mut modes = row().flex_1().min_w_0();
        for (i, (name, glyph, view, pane)) in [
            ("본문", Some("ToolPenToSquare"), Some(View::Edit), None),
            ("소스", Some("ToolFileCode"), Some(View::Source), None),
            ("자료", None, None, Some(Panel::Assets)),
            ("책 정보", None, None, Some(Panel::Book)),
            ("스타일", None, None, Some(Panel::Styles)),
            ("미리보기", Some("ToolEye"), Some(View::Preview), None),
            ("북매니저 뷰어", Some("ToolBookOpen"), None, None),
        ].into_iter().enumerate() {
            let name = if view == Some(View::Edit) { ["본문", "Manuscript", "本文"][interface::current()] } else { editor_label(name) };
            let selected = Some(mode) == view;
            let linked = !t.focus && pane.is_some() && (pane == t.left || pane == t.right);
            let key = BarButton::ToolAction("writer-mode", i);
            let (ink, bg) = self.bar_colors(key, false);
            let ink = if selected || linked { c.accent } else { ink };
            let weight = if linked || selected { interface::list_weight(650.) } else { 400. };
            let face = Lettering::workspace(11., weight, ink);
            let node = center().flex_none().gap(px(6.)).h(px(interface::row_height(28.))).rounded(px(4.)).bg(bg)
                .px(px(if dense { 5. } else if small { 6. } else { 10. }))
                .when(matches!(i, 0 | 1 | 4 | 5), |n| n.mr(px(3.)))
                .when(selected, |n| n.bg(rgb(c.tint)))
                .children(glyph.map(|name| center().size(px(16.)).flex_none().child(icon(name, 14., ink))))
                .when(!dense || glyph.is_none(), |n| n.child(shaped_caption(face.shape(name, w), (face.size * 1.45).round())
                    .when(linked, |n| n.border_b_1().border_color(rgb(c.accent)))));
            let control = self.bar_button(click(node, ("writer-mode", i), cx, move |s, w, cx| {
                if let Some(view) = view { s.writer_mode(view, w, cx); }
                else if let Some(panel) = pane { s.show_writer_panel(panel, w, cx); }
                else { s.proof_reader(w, cx); }
            }), key, cx);
            modes = modes.child(if i == 6 {
                style::title_hint(control, hint(Command::PreviewViewer, "현재 편집 내용을 북매니저 뷰어에서 미리봅니다. 다시 누르면 최신 내용으로 열립니다."), c)
            } else { control });
        }
        let key = BarButton::ToolAction("write-focus", 0);
        let face = Lettering::workspace(11., 400., c.ink);
        let title = interface::tr(if t.focus { "집중 모드 종료" } else { "집중 모드" });
        let focus = center().h(px(focus_height)).gap(px(7.)).rounded(px(6.)).px(px(11.)).flex_none()
            .border_1().border_color(rgb(if t.focus { c.accent } else { c.line }))
            .bg(rgb(if t.focus { c.tint } else { mix(c.card, c.tint, self.bar_hover.amount(key)) }))
            .child(center().size(px(16.)).flex_none().child(icon(if t.focus { "ToolCompress" } else { "ToolExpand" }, 14., c.ink)))
            .when(!dense, |n| n.child(shaped_caption(face.shape(title, w), (face.size * 1.45).round())));
        let focus = click(focus, "write-focus", cx, |s, _, cx| {
            s.studio_mut().focus = !s.studio().focus;
            cx.notify();
        });
        bar.child(modes).when(mode == View::Edit, |n| n.child(self.chapter_zoom_bar(w, cx)))
            .child(style::title_hint(self.bar_button(focus, key, cx), hint(Command::FocusMode, "양쪽 패널을 접고 본문에 집중합니다. 다시 누르면 이전 배치를 복원합니다."), c))
            .child(toggle(true))
    }
}
