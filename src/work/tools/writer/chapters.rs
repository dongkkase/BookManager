use super::*;
use crate::shell::BarButton;

#[derive(Clone,Copy)]
pub(super) enum Change {
    Add,
    Copy,
    Remove,
    Move(usize,usize),
    Merge(usize, usize),
    Split,
    Toc,
}

fn chapter_boundary(from: usize, count: usize, y: f32, step: f32) -> Option<usize> {
    if from >= count || !y.is_finite() || step <= 0. { return None; }
    // Each row includes the 4px space below its button.
    let boundary = (((y + 2.) / step).round() as usize).min(count);
    (boundary != from && boundary != from + 1).then_some(boundary)
}

fn chapter_scroll(y: f32, height: f32) -> f32 {
    if height <= 0. || !(0.0..=height).contains(&y) { return 0.; }
    let edge = (height / 3.).min(40.);
    if y < edge { -14. * (1. - y / edge) }
    else if y > height - edge { 14. * (1. - (height - y) / edge) }
    else { 0. }
}

impl Desk {
    pub(super) fn writer_chapter(&mut self,change:Change,w:&mut Window,cx:&mut Context<Self>) {
        self.commit_source(w, cx);
        let t=self.studio_mut();
        let action = match change {
            Change::Remove => {
                t.toolbar.take();
                Some(3)
            }
            Change::Copy | Change::Move(..) => t.chapter_actions.iter().position(|h| h.is_focused(w)),
            _ => None,
        };
        let Some(s)=&mut t.session else {return;};
        let range=t.body.read(cx).range();
        let title=t.input.read(cx).content.to_string();
        let headings = t.merge.headings;
        let content = matches!(change, Change::Merge(..) | Change::Split);
        let result=s.structure(range.clone(),content,move|p,i,flow|match change {
            Change::Add => p.add_chapter(p.chapters.len(), &format!("{} {}", interface::tr("장"), p.chapters.len() + 1)),
            Change::Copy=>p.duplicate_chapter(i),
            Change::Remove=>p.remove_chapter(i),
            Change::Move(from,to)=>{
                let id=p.chapters[i].id.clone();
                p.relocate(from,to)?;
                p.chapter(&id).context("이동한 장을 확인하세요.")
            }
            Change::Merge(first, last) => p.merge_chapters(first, last, &title, headings),
            Change::Split=>{
                ensure!(range.is_empty(),"나눌 위치에 커서를 놓으세요.");
                p.split_chapter(i,&flow.position(range.start))
            }
            Change::Toc=>{
                let ch=Arc::make_mut(&mut p.chapters[i]);
                ch.in_toc = !ch.in_toc;
                Ok(i)
            }
        });
        match result {
            Err(e) if matches!(change, Change::Merge(..)) => {
                t.merge.error = e.to_string();
                cx.notify();
                return;
            }
            Err(e)=>{self.message(e.to_string(),cx);return;}
            Ok(())=>t.changed(),
        }
        match change {
            Change::Merge(..) => t.status = "장을 합쳤습니다. 책 구성 되돌리기로 취소할 수 있습니다.".into(),
            Change::Split => t.status = "커서 뒤의 본문을 새 장으로 옮겼습니다. 책 구성 되돌리기로 취소할 수 있습니다.".into(),
            _ => {}
        }
        if matches!(change,Change::Add|Change::Copy|Change::Split|Change::Merge(..)) {
            t.filter.update(cx,|f,cx|f.set("",w,cx));
        }
        if self.width<980. {self.studio_mut().left=None;}
        self.dismiss_tool_menu(w,cx);
        self.writer_sync(w,cx);
        let t=self.studio();
        if let Some(index) = action && t.left == Some(Panel::Chapters) && !t.focus {
            t.chapter_actions[index].focus(w, cx);
        } else if t.mode() != header::View::Edit {
            self.restore_writer_focus(w, cx);
        } else if matches!(change,Change::Add) {
            t.paper_title.update(cx, |f, cx| f.highlight_all(w, cx));
            t.paper_title.focus_handle(cx).focus(w, cx);
        } else {t.body.focus_handle(cx).focus(w,cx);}
        cx.notify();
    }

    fn chapter_drop_point(&self, from: usize, point: Point<Pixels>, cx: &App) -> (Option<usize>, f32) {
        if self.work.tools.current != Tool::Writer || self.menu != Menu::None || self.work_busy() {
            return (None, 0.);
        }
        let t = self.studio();
        if t.left != Some(Panel::Chapters) || t.focus || !t.filter.read(cx).content.trim().is_empty() {
            return (None, 0.);
        }
        let scroll = self.writer_panel_scroll(54);
        let rect = scroll.bounds();
        if !rect.contains(&point) { return (None, 0.); }
        let y = f32::from(point.y - rect.top());
        let height = f32::from(rect.size.height);
        let offset = f32::from(-scroll.offset().y);
        let boundary = chapter_boundary(from, t.visible.len(), y + offset, chapter_height());
        (boundary, chapter_scroll(y, height))
    }

    pub(crate) fn drag_chapter(&mut self, point: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Drag::Chapter { from, start, active, scroll, .. }) = self.drag else { return; };
        if !active && (point.y - start.y).abs().max((point.x - start.x).abs()) < px(4.) { return; }
        let (boundary, amount) = self.chapter_drop_point(from, point, cx);
        self.drag = Some(Drag::Chapter { from, start, active: true, boundary, scroll });
        if scroll.is_some() || amount == 0. { return; }
        self.scroll_chapters(Instant::now(), point, w, cx);
    }

    fn scroll_chapters(&mut self, previous: Instant, point: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Drag::Chapter { from, start, active: true, .. }) = self.drag else { return; };
        let (_, amount) = self.chapter_drop_point(from, point, cx);
        let handle = self.writer_panel_scroll(54);
        let old = handle.offset();
        let elapsed = previous.elapsed().as_secs_f32().clamp(0.001, 0.032);
        let y = (old.y - px(amount * elapsed / 0.016)).clamp(-handle.max_offset().y, px(0.));
        let again = y != old.y && amount != 0.;
        if again { handle.set_offset(gpui::point(old.x, y)); }
        let (boundary, _) = self.chapter_drop_point(from, point, cx);
        let scroll = again.then(Instant::now);
        self.drag = Some(Drag::Chapter { from, start, active: true, boundary, scroll });
        cx.notify();
        if let Some(at) = scroll {
            cx.on_next_frame(w, move |d, w, cx| {
                if matches!(d.drag, Some(Drag::Chapter { scroll: Some(t), .. }) if t == at) {
                    d.scroll_chapters(at, w.mouse_position(), w, cx);
                }
            });
        }
    }

    pub(crate) fn drop_chapter(&mut self, from: usize, point: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(boundary), _) = self.chapter_drop_point(from, point, cx) else { return; };
        let to = boundary - usize::from(from < boundary);
        self.writer_chapter(Change::Move(from, to), w, cx);
    }

    // Chromium reserves the search cancel control even while the query is empty.
    // It belongs to the input and does not take a separate Tab stop.
    pub(super) fn writer_search_box(&self, field: &Entity<TextInput>, size: f32, height: f32,
        w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let focused = field.focus_handle(cx).is_focused(w);
        let filled = !field.read(cx).content.is_empty();
        let size = interface::size(size);
        let reserve = size + 2.;
        let input = field.clone();
        let cancel = center().size(px(reserve)).flex_none().id(("writer-search-clear", input.entity_id()))
            .when(filled, |n| n.child(label("×", 12., 780., if c.dark { c.ink } else { 0x36558a })
                .text_size(px(size)).line_height(px(reserve))))
            .cursor_default().on_mouse_down(MouseButton::Left, cx.listener(move |_, _, w, cx| {
                cx.stop_propagation();
                if filled { input.update(cx, |f, cx| f.set("", w, cx)); }
                input.focus_handle(cx).focus(w, cx);
            }));
        row().relative().min_w_0().h(px(height)).border_1().border_color(rgb(c.line)).rounded(px(5.))
            .bg(rgb(c.soft)).px(px(9.)).text_size(px(size))
            .child(TextInput::padded(field, row().min_w_0().flex_1().h_full())).child(cancel)
            .when(focused, |n| n.child(style::visible_ring(c.accent, 9., 4.)))
    }

    pub(super) fn chapter_panel(&self, s: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let count = s.project().chapters.len();
        let i = s.i;
        let height = interface::size(28.).max(32.);
        let icon_button = |glyph, color| center().w(px(29.)).h(px(editor_icon_height())).rounded(px(5.))
            .flex_none().child(icon(glyph, 14. * interface::scale(), color));
        let add_key = BarButton::ToolAction("write-add", 0);
        let add = icon_button("ToolPlus", c.ink).bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(add_key))));
        let add = self.bar_button(click(add, "write-add", cx, |d, w, cx| d.writer_chapter(Change::Add, w, cx)), add_key, cx);
        let heading = row().w_full().gap(px(16.)).px(px(5.)).flex_none().child(label("책 구성", 11., interface::list_weight(600.), c.ink))
            .child(label(number(count), 10., 400., c.muted)).child(grow()).child(style::title_hint(add, "장 추가", c));
        let scroll = self.writer_panel_scroll(53);
        let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let action_width = width - gutter - 2. * (13. + 12.) - 16. - 7.;
        let face = Lettering::workspace(11., 400., c.ink);
        let mut actions = col().w_full().gap(px(6.)).flex_none().px(px(5.));
        for (j, (title, glyph, enabled, cmd)) in [
            ("TXT 파일 불러오기", "ToolFileImport", true, shortcuts::Command::ImportText),
            ("커서 위치에서 장 나누기", "ToolScissors", t.mode() == header::View::Edit, shortcuts::Command::SplitChapter),
            ("장 합치기", "ToolLayerGroup", count > 1, shortcuts::Command::MergeChapters),
        ].into_iter().enumerate() {
            let lines = face.wrap_lines(interface::tr(title), px(action_width), None, w);
            let key = BarButton::ToolAction("write-chapter-action", j);
            let node = row().w_full().min_h(px(32.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))))
                .px(px(11.)).py(px(6.)).gap(px(7.)).child(center().size(px(16.)).flex_none().child(icon(glyph, 14., c.ink)))
                .child(col().items_center().children(lines.into_iter()
                    .map(|line| {
                        let height = style::shaped_height(&line, w);
                        shaped_caption(line, height)
                    })));
            actions = if enabled {
                let button = click(node, ("write-chapter-action", j), cx, move |d, w, cx| match j {
                    0 => d.begin_writer_text(None, w, cx),
                    1 => d.writer_chapter(Change::Split, w, cx),
                    _ => d.writer_prompt(Dialog::Merge, w, cx),
                });
                actions.child(style::title_hint(self.bar_button(button, key, cx), shortcuts::shortcut(cmd).unwrap_or_else(|| editor_label(title).to_owned()), c))
            } else { actions.child(node.opacity(0.36)) };
        }
        let search = row().w_full().flex_none().gap(px(6.)).px(px(5.)).mt(px(4.))
            .child(self.writer_search_box(&t.filter, 11., height, w, cx).flex_1())
            .child(label(format!("{} / {}", number(t.visible.len()), number(count)), 10., 400., c.muted));
        #[cfg(feature = "visual-checks")]
        t.panels.selection_moving.set(false);
        let mut chapters = col().w_full().flex_1().min_h(px(82.)).relative();
        if t.visible.is_empty() {
            chapters = chapters.child(label("일치하는 장이 없습니다. 검색어를 변경하거나 지워주세요.", 11., 430., c.muted)
                .whitespace_normal().px(px(6.)).py(px(10.)));
        } else {
            // One tab stop represents the virtual list, including rows outside the viewport.
            let measured = self.writer_panel_scroll(54);
            let scrolling = measured.max_offset().y > px(0.);
            let list = uniform_list("write-chapters", t.visible.len(), cx.processor(move |s, range: Range<usize>, w, cx| {
                let t = s.studio();
                let cursor = s.keys.focus_visible(&t.chapter_focus, w).then(|| t.chapter_cursor.get());
                range.filter_map(|n| t.visible.get(n).map(|&i| {
                    div().w_full().h(px(chapter_height())).when(!scrolling, |n| n.pr(px(10.)))
                        .children(s.chapter_item(n, i, cursor == Some(n), w, cx))
                })).collect::<Vec<_>>()
            })).size_full().smooth_scroll(&t.scroll);
            // Use the final grid cell bounds even when the surrounding sidebar
            // grows to fit wrapped actions and needs its own scrollbar.
            chapters = chapters.track_focus(&t.chapter_focus).child(div().absolute().inset_0().when(scrolling, |n| n.pr(px(10.))).child(list)).child(self.scroll_thumb(&measured, f32::from(measured.bounds().size.height), 54, cx));
        }
        let mut shift = center().w_full().gap(px(10.)).flex_none();
        let mut history = center().w_full().gap(px(10.)).flex_none();
        for (j, (title, glyph, enabled)) in [
            ("장 복제", "ToolCopy", true),
            ("위로 이동", "ToolAngleUp", i > 0),
            ("아래로 이동", "ToolAngleDown", i + 1 < count),
            ("삭제", "ToolTrash", count > 1),
            ("책 구성 되돌리기", "ToolRotateLeft", s.history.available(&Scope::Structure, false)),
            ("책 구성 다시 실행", "ToolRotateRight", s.history.available(&Scope::Structure, true)),
        ].into_iter().enumerate() {
            let item = icon_button(glyph, c.ink);
            // Keep the tab position when an action disables itself, as after the last undo.
            let focus = t.chapter_actions[j].clone().tab_stop(enabled);
            let item = if !enabled {
                div().child(item.id(("write-structure", j)).track_focus(&focus).opacity(0.38))
            } else {
                let key = BarButton::ToolAction("write-structure", j);
                let item = item.bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))));
                let control = keyboard::click_with_focus(item, ("write-structure", j).into(), Some(&focus), cx, move |s, w, cx| match j {
                    0 => s.writer_chapter(Change::Copy, w, cx),
                    1 => s.writer_chapter(Change::Move(i, i.saturating_sub(1)), w, cx),
                    2 => s.writer_chapter(Change::Move(i, i + 1), w, cx),
                    3 => s.writer_prompt(Dialog::Delete, w, cx),
                    _ => s.writer_history(j == 5, true, w, cx),
                });
                div().child(style::title_hint(self.bar_button(control, key, cx), editor_label(title), c))
            };
            if j <= 3 { shift = shift.child(item); } else { history = history.child(item); }
        }
        let content = col().w_full().min_h(relative(1.)).flex_none().px(px(8.)).py(px(16.)).gap(px(12.))
            .child(heading.mb(px(-2.))).child(actions).child(search).child(chapters).child(shift).child(history);
        let body = div().id("write-structure-contents").size_full().overflow_y_scroll()
            .pr(px(gutter)).child(content);
        self.scroll_region(body, &scroll, 53, cx)
    }

    pub(super) fn activate_chapter_row(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&i) = self.studio().visible.get(row) else { return; };
        if self.studio().device.open { self.device_choose(i, None, w, cx); }
        else { self.writer_choose(i, w, cx); }
        if self.width < 980. {
            self.studio_mut().left = None;
        } else {
            // Tab continues from the clicked button, including in a filtered list.
            let t = self.studio();
            t.chapter_cursor.set(row);
            t.chapter_focus.focus(w, cx);
        }
    }

    fn chapter_item(&self, row_index: usize, i: usize, focused: bool, w: &mut Window, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let t = self.studio();
        let c = self.c;
        let s = t.session.as_ref()?;
        let chapter = &s.project().chapters[i];
        let active = i == s.i;
        let filtered = !t.filter.read(cx).content.trim().is_empty();
        let (moving, before, after) = match self.drag {
            Some(Drag::Chapter { from, active: true, boundary, .. }) => (
                from == i, boundary == Some(i),
                boundary == Some(i + 1) && i + 1 == t.visible.len(),
            ),
            _ => (false, false, false),
        };
        let key = BarButton::ToolAction("writer-chapter", i);
        let selected = t.panels.selection(chapter, active, w, cx);
        let tint = selected.max(self.bar_hover.amount(key));
        let color = mix(c.muted, c.accent, selected);
        let grip = 10. * interface::scale();
        let handle = center().w(px(grip)).h_full().flex_none().child(icon("ToolGripVertical", grip, color));
        let details = col().flex_1().min_w_0().gap(px(6.))
            .child(line(chapter.name().to_owned(), 12., 400., color))
            .child(line(format!("{} {}", number(t.panels.count(chapter)), interface::tr("자")), 9., 400., c.muted).opacity(0.6));
        let item = row().relative().w_full().h(px(chapter_height() - 4.)).gap(px(10.)).rounded(px(6.)).px(px(8.))
            .bg(rgb(mix(c.card, c.tint, tint)))
            .border_1().border_color(rgba((c.edge << 8) | (255. * selected).round() as u32))
            .when(focused, |n| n.child(style::visible_ring(c.accent, 10., 5.)))
            .when(moving, |n| n.opacity(0.45))
            .when(before || after, |n| n.child(div().absolute().left(px(3.)).right(px(3.)).h(px(3.))
                .rounded_full().bg(rgb(c.accent)).when(before, |line| line.top_0()).when(after, |line| line.bottom_0())))
            .child(label(format!("{:02}", i + 1), 10., 400., color).opacity(0.65)).child(details).child(handle);
        let item = click(item, ("chapter", i), cx, move |d, w, cx| {
            if matches!(d.drag, Some(Drag::Chapter { active: true, .. })) { return; }
            d.activate_chapter_row(row_index, w, cx);
        }).when(!filtered, |n| n.cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(move |d, e: &MouseDownEvent, _, _| {
                d.drag = Some(Drag::Chapter { from: i, start: e.position, active: false, boundary: None, scroll: None });
            })));
        let item = self.bar_button(item, key, cx);
        Some(style::title_hint(item, chapter.name().to_owned(), c))
    }

    pub(super) fn chapter_details(&self, s: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let ch = s.current();
        let scrolling = self.writer_panel_scroll(55).max_offset().y > px(0.);
        let mut panel = col().w_full().px(px(13.)).py(px(16.)).gap(px(13.))
            .when(scrolling, |v| v.pr(px(23.)));
        if let Some(section) = self.selection_details(s, w, cx) { panel = panel.child(section); }
        else if t.mode() == header::View::Edit {
            let go = center().px(px(11.)).h(px(inspector::action_height())).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .child(label("글자 서식으로 이동", 12., 400., c.ink));
            let inner = width - 26. - 26. - if scrolling { 10. } else { 0. };
            let face = Lettering::workspace(12., 400., c.ink);
            let text = interface::tr("글자·문단 서식은 상단 툴바에서 편집합니다. 이미지·오디오·표를 선택하면 이곳에 상세 설정이 표시됩니다.");
            let guide = col().w_full().p(px(12.)).gap(px(10.)).items_start().bg(rgb(c.tint)).rounded(px(6.))
                .border_1().border_color(rgb(c.line))
                .child(shaped_paragraph(face.normal_lines(text, px(inner), None, w), inner, leading(face.size, 1.7)))
                .child(click(go, "write-to-format", cx, |d, w, cx| {
                    if d.studio().compact { d.studio_mut().right = None; }
                    d.focus_tool_without_scrolling(("write-picker", 0usize).into(), w, cx);
                    let toolbar = &d.studio().toolbar;
                    if let Some(index) = toolbar.active(w) { toolbar.focus(index, w, cx); }
                }));
            panel = panel.child(guide);
        } else {
            panel = panel.child(col().w_full().p(px(12.)).bg(rgb(c.tint)).rounded(px(6.))
                .border_1().border_color(rgb(c.line))
                .child(label("편집 화면에서 요소를 선택하면 상세 설정이 표시됩니다.", 12., 400., c.ink)
                    .w_full().whitespace_normal().line_height(px(interface::size(12.) * 1.7))));
        }
        let step = px(inspector::inspector_step());
        let field = |name: &'static str, text: &Entity<TextInput>| col().w_full().gap(px(7.)).flex_none()
            .child(label(name, 11., 400., c.muted).line_height(step))
            .child(inspector::detail_input(text, false, c, w, cx));
        let toc = row().group("checkbox-label").gap(px(7.)).w_full().rounded(px(4.)).child(style::native_checkbox(interface::size(15.).max(15.), ch.in_toc, c))
            .child(label("목차에 포함", 11., 400., c.ink).line_height(step));
        let toc = click(toc, "write-toc", cx, |s, w, cx| s.writer_chapter(Change::Toc, w, cx));
        keyboard::checked(ch.in_toc);
        panel = panel.child(hairline(c.line).mt(px(9.)).mb(px(5.)))
            .child(label("현재 장 설정", 11., interface::list_weight(600.), c.ink).line_height(step).mb(px(2.)))
            .child(field(editor_label("장 제목"), &t.title))
            .child(toc);
        if ch.in_toc {
            panel = panel.child(field("목차 표시 이름", &t.toc));
        } else {
            let title = if ch.toc_title.is_empty() { &ch.title } else { &ch.toc_title };
            panel = panel.child(col().w_full().gap(px(7.)).flex_none().child(label("목차 표시 이름", 11., 400., c.muted).line_height(step))
                .child(row().w_full().px(px(9.)).h(px(interface::size(28.).max(32.))).bg(rgb(c.soft)).border_1()
                    .border_color(rgb(c.line)).rounded(px(5.)).opacity(0.6).child(line(title.clone(), 11., 400., c.muted))));
        }
        panel.child(self.inspector_action("현재 장 CSS", "write-local", cx, |d, w, cx| d.source_tab(Some(true), w, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::{chapter_boundary, chapter_scroll};

    #[test]
    fn drop_uses_the_button_midpoint_and_skips_both_sides_of_the_source() {
        let locate = |y| chapter_boundary(1, 4, y, 62.);
        assert_eq!(locate(28.), Some(0));
        assert_eq!(locate(29.), None);
        assert_eq!(locate(91.), None);
        assert_eq!(locate(152.), None);
        assert_eq!(locate(153.), Some(3));
        assert_eq!(locate(258.), Some(4));
        assert_eq!(locate(f32::NAN), None);
        assert_eq!(chapter_boundary(2, 2, 0., 62.), None);
    }

    #[test]
    fn chapter_scroll_tapers_at_the_edges_and_stops_outside_the_list() {
        assert_eq!(chapter_scroll(0., 90.), -14.);
        assert_eq!(chapter_scroll(15., 90.), -7.);
        assert_eq!(chapter_scroll(40., 90.), 0.);
        assert_eq!(chapter_scroll(400., 400.), 14.);
        assert_eq!(chapter_scroll(380., 400.), 7.);
        assert_eq!(chapter_scroll(401., 400.), 0.);
        assert_eq!(chapter_scroll(-2., 400.), 0.);
    }
}
