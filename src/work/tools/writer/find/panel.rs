use super::*;
use crate::work::panel::archive_check;

impl Find {
    fn enabled(&self) -> bool { self.live().is_some_and(|hits| hits.total > 0) }

    fn status(&self, range: &Range<usize>) -> String {
        if !self.error.is_empty() { return self.error.clone(); }
        if self.pending {
            return interface::tr(if self.whole { "책 전체 검색 중…" } else { "현재 장 검색 중…" }).to_owned();
        }
        let Some(hits) = self.live() else {
            return interface::tr(if self.whole { "모든 장의 본문에서 찾습니다." } else { "현재 장에서 찾습니다." }).to_owned();
        };
        if hits.total == 0 { return editor_label("검색 결과가 없습니다.").to_owned(); }
        let current = hits.at(range).map_or(0, |n| hits.counts[..hits.index].iter().map(|v| v.count).sum::<usize>() + n + 1);
        if self.whole {
            let chapters = hits.counts.iter().filter(|v| v.count > 0).count();
            crate::interface::translated!("{} / {}개 · {}개 장", current, hits.total, chapters)
        } else if interface::current() == 1 {
            format!("{current} of {}", hits.total)
        } else {
            crate::interface::translated!("{} / {}개", current, hits.total)
        }
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn writer_search_tab(&self, mut next: usize, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        let f = &t.find;
        if f.term.read(cx).marked_range.is_some() || f.fill.read(cx).marked_range.is_some() { return; }
        loop {
            next = if reverse { next - 1 } else { next + 1 };
            if !matches!(next, 1 | 2 | 5 | 6) || f.enabled() { break; }
        }
        match next {
            0 => f.term.focus_handle(cx).focus(w, cx),
            4 => f.fill.focus_handle(cx).focus(w, cx),
            i => f.buttons[if i < 4 { i - 1 } else { i - 2 }].focus(w, cx),
        }
        let before = t.toolbar.rack.offset();
        if next >= 7 {
            t.toolbar.rack.set_offset(point(before.x, -t.toolbar.rack.max_offset().y));
        } else {
            let input = if next < 4 { &f.term } else { &f.fill };
            if let Some(rect) = input.read(cx).rendered_bounds() { keyboard::reveal(&t.toolbar.rack, rect.dilate(px(9.))); }
        }
        crate::style::scroll::reveal(&t.toolbar.rack, before, w, cx);
        cx.notify();
    }

    fn search_control(&self, i: usize, node: Div, cx: &Context<Self>) -> Div {
        let f = &self.studio().find;
        if matches!(i, 0 | 1 | 3 | 4) && !f.enabled() { return node.opacity(0.4); }
        let c = self.c;
        let key = crate::shell::BarButton::ToolAction("chapter-search", i);
        let hover = self.bar_hover.amount(key);
        let node = node.when(i <= 4, |n| n.bg(rgb(mix(c.panel, c.tint, hover))));
        let control = keyboard::click_with_focus(node, ("chapter-search", i).into(), Some(&f.buttons[i]), cx, move |d, w, cx| {
            // These buttons briefly become disabled during a search. Tab still starts
            // at the old button, while a second Enter must not repeat the action.
            if matches!(i, 0 | 1 | 3 | 4) {
                let f = &mut d.studio_mut().find;
                f.action_position = if i < 2 { i + 1 } else { i + 2 };
                f.action_origin.focus(w, cx);
            }
            match i {
                0 | 1 => d.writer_find_move(i == 1, w, cx),
                2 => d.writer_find_close(w, cx),
                3 | 4 => d.writer_replace(i == 4, w, cx),
                5 => d.pop(Menu::ToolChoice(ToolChoice::Writer(Choice::SearchScope)), w, cx),
                6 => d.studio_mut().find.case = !d.studio().find.case,
                7 => d.studio_mut().find.regex = !d.studio().find.regex,
                _ => {}
            }
        });
        let control = self.bar_button(control, key, cx);
        let control = if i == 5 {
            self.tool_select_input(control, Menu::ToolChoice(ToolChoice::Writer(Choice::SearchScope)), cx)
        } else { control };
        let title = match i {
            0 => Some(format!("{} · Shift+Enter", interface::tr("이전 찾기"))),
            1 => Some(format!("{} · Enter", interface::tr("다음 찾기"))),
            2 => Some(format!("{} · Esc", interface::tr("닫기"))),
            7 => Some([
                "패턴으로 본문을 찾습니다.\n‘제(\\d+)장’으로 제1장과 제12장을 찾을 수 있습니다.",
                "Search with a pattern.\n“Chapter (\\d+)” finds Chapter 1 and Chapter 12.",
                "パターンで本文を検索します。\n「第(\\d+)章」で第1章や第12章を検索できます。",
            ][interface::current()].to_owned()),
            _ => None,
        };
        div().flex_none().child(match title {
            Some(title) if i == 7 => explain(control, title, c),
            Some(title) => style::title_hint(control, title, c),
            None => control,
        })
    }

    pub(in crate::work::tools::writer) fn writer_find_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let f = &t.find;
        let c = self.c;
        let height = px(interface::size(28.).max(32.));
        let caption = |name: &'static str, size: f32, ink| {
            let line = Lettering::workspace(size, 400., ink).shape(editor_label(name), w);
            let height = style::shaped_height(&line, w);
            shaped_caption(line, height)
        };
        let field = |i: usize, name, input: &Entity<TextInput>| {
            let focus = f.active == Some(i);
            let text = row().relative().flex_1().min_w_0().h(height).rounded(px(5.)).px(px(9.))
                .text_size(px(interface::size(11.))).bg(rgb(c.soft)).border_1()
                .border_color(rgb(if i == 0 && !f.error.is_empty() { c.danger } else { c.line }))
                .when(focus, |n| n.child(style::visible_ring(c.accent, 9., 4.)));
            let text = TextInput::padded(input, text).id(("writer-search-field", i));
            let text = if i == 4 && f.regex {
                explain(text, [
                    "괄호로 찾은 부분은 $1, $2로 다시 씁니다.\n$&는 일치한 전체, \\n은 줄바꿈입니다.",
                    "Reuse captures with $1, $2.\n$& inserts the whole match and \\n adds a line break.",
                    "括弧で囲んだ部分を $1、$2 で再利用します。\n$& は一致全体、\\n は改行です。",
                ][interface::current()], c)
            } else { text };
            let field = row().gap(px(8.)).flex_1().min_w(px(160.)).child(caption(name, 11., c.muted)).child(text);
            TextInput::label(input, field, cx)
        };
        let action = |i, name| {
            let node = center().h(px(((interface::size(12.) * 1.44).round() + 10.).max(32.))).px(px(7.)).border_1().border_color(rgb(c.line)).rounded(px(7.))
                .child(caption(name, 12., c.ink));
            self.search_control(i, node, cx)
        };
        let narrow = self.width <= 980.;
        let group = || row().gap(px(4.)).flex_wrap().when(narrow, |n| n.w_full()).when(!narrow, |n| n.flex_1().min_w_0());
        let find = group().child(field(0, "찾을 내용", &f.term)).child(action(0, "이전 찾기"))
            .child(action(1, "다음 찾기")).child(action(2, "닫기"));
        let replace = group().child(field(4, "바꿀 내용", &f.fill)).child(action(3, "바꾸기"))
            .child(action(4, if f.whole { "책 전체 모두 바꾸기" } else { "현재 장 모두 바꾸기" }));
        let options = row().w_full().flex_wrap().gap(px(12.));
        let popup = Menu::ToolChoice(ToolChoice::Writer(Choice::SearchScope));
        let face = Lettering::workspace(11., 400., c.ink);
        let width = ["현재 장", "책 전체"].map(|label| face.shape(interface::tr(label), w).width)
            .into_iter().fold(px(0.), Pixels::max);
        let select = row().flex_none().w((width + px(40.)).ceil().max(px(96.))).h(px(interface::row_height(34.)))
            .pl(px(12.)).pr(px(2.)).rounded(px(5.)).bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
            .when(self.menu == popup, |n| n.shadow(style::choice_ring(c, false, true)))
            .child(caption(if f.whole { "책 전체" } else { "현재 장" }, 11., c.ink))
            .child(grow()).child(icon("ChevronDown", 13., c.ink));
        let scope = row().gap(px(6.)).child(caption("검색 범위", 11., c.muted)).child(self.search_control(5, select, cx));
        let scope = self.tool_control_label(scope, ("chapter-search", 5usize), cx);
        let flag = |i, on: bool, name| {
            let check = row().gap(px(6.)).rounded(px(4.)).child(archive_check(usize::from(on), 1, c))
                .child(caption(name, 11., c.muted));
            let control = self.search_control(i, check, cx);
            keyboard::checked(on);
            control
        };
        let error = !f.error.is_empty();
        let status = label(f.status(&t.body.read(cx).range()), 11., 400., if error { c.danger } else { c.muted })
            .whitespace_normal().max_w_full();
        let options = options.child(scope).child(flag(6, f.case, "대소문자 구분")).child(flag(7, f.regex, "정규식"))
            .child(status).when(!f.notice.is_empty(), |n| n.child(label(f.notice.clone(), 11., 400., c.muted).ml_auto().whitespace_normal()));
        col().w_full().flex_none().py(px(9.)).px(px(16.)).gap(px(8.)).bg(rgb(c.panel))
            .border_t_1().border_b_1().border_color(rgb(c.line))
            .child(row().w_full().gap(px(8.)).when(narrow, |n| n.flex_col()).child(find).child(replace))
            .child(options)
            .child(div().absolute().size_0().track_focus(&f.action_origin))
    }

    pub(in crate::work::tools::writer) fn writer_find_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &event.keystroke;
        let key = k.key.as_str();
        let cmd = k.modifiers.platform || k.modifiers.control;
        let shift = k.modifiers.shift;
        let f = &self.studio().find;
        if f.open && (f.term.read(cx).marked_range.is_some() || f.fill.read(cx).marked_range.is_some()) { return true; }
        if key == "escape" && f.open && (f.active.is_some() || self.studio().toolbar.active(w).is_some()) {
            self.writer_find_close(w, cx);
        }
        else if key == "f3" && f.open { self.writer_find_move(!shift, w, cx); }
        else if cmd && !shift && !k.modifiers.alt && matches!(key, "f" | "h") { self.writer_find_open(key == "h", w, cx); }
        else if f.open && f.active.is_some() {
            match key {
                "enter" if f.active == Some(0) => self.writer_find_move(!shift, w, cx),
                "enter" if f.active == Some(4) => self.writer_replace(false, w, cx),
                "up" | "down" if f.active == Some(7) => {
                    self.open_toolbar_menu(("chapter-search", 5usize), Menu::ToolChoice(ToolChoice::Writer(Choice::SearchScope)),
                        &self.writer_toolbar_scroll(), w, cx);
                }
                "s" if cmd => self.writer_save(shift, w, cx),
                _ => return true,
            }
        } else { return false; }
        cx.stop_propagation();
        true
    }
}
