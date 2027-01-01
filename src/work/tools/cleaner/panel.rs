use super::*;

fn error_message(text: &str, c: Colors, w: &Window) -> Div {
    let message = interface::tr(text);
    let font = style::Lettering::workspace(12., 400., c.danger);
    let height = style::shaped_height(&font.shape(message, w), w);
    label(message.to_owned(), 12., 400., c.danger).line_height(px(height)).whitespace_normal()
        .flex_none().px(px(11.)).py(px(8.)).rounded(px(4.)).border_1()
        .border_color(rgba(0xde4d438c)).bg(rgba(0xb42e2729))
}

impl Desk {
    fn txt_home(&self, w: &Window, cx: &Context<Self>) -> Div {
        use crate::shell::BarButton;
        use crate::style::Lettering;

        let c = self.c;
        let header = self.welcome_header(Self::choose_txt, w, cx);
        let narrow = self.width <= 760.;
        let eyebrow = Lettering { size: interface::size(10.), spacing: 2.8 / interface::size(10.), weight: 600., ink: c.accent };
        let size = (self.width * 0.03).clamp(24., 38.);
        let title = Lettering { size, spacing: -1.5 / size, weight: 500., ink: c.ink };
        let title = title.shape(interface::tr("정리할 TXT 파일을 선택하세요"), w);
        let height = style::shaped_height(&title, w);
        let intro = col().w_full().mb(px(30.))
            .child(canvas(|_, _, _| (), move |r, _, w, cx| {
                let line = eyebrow.shape("BOOKMANAGER / TEXT CLEANER", w);
                let _ = line.paint(r.origin, r.size.height, TextAlign::Left, None, w, cx);
            }).w_full().h(px(interface::size(19.))))
            .child(style::shaped_caption(title, height).mt(px(16.)).mb(px(12.)))
            .child(label("한 번에 한 파일을 열어 자동 정리 결과를 비교하고 직접 수정할 수 있습니다.", 13., 400., c.muted)
                .line_height(px(interface::size(13.) * 1.8)).whitespace_normal());
        let amount = self.bar_hover.amount(BarButton::CleanText);
        let open = row().w_full().gap(px(if narrow { 14. } else { 22. })).p(px(if narrow { 16. } else { 20. }))
            .border_1().border_color(rgb(mix(c.line, c.accent, amount))).rounded(px(10.))
            .bg(rgb(mix(c.card, c.tint, amount)))
            .child(center().w(px(if narrow { 54. } else { 76. })).h(px(if narrow { 64. } else { 84. }))
                .flex_none().rounded(px(6.)).bg(rgb(c.tint)).child(icon("ContextFileLines", 32. * interface::scale(), c.accent)))
            .child(col().flex_1().gap(px(8.))
                .child(label("TXT 파일 열기", 15., interface::list_weight(600.), c.ink).line_height(px(interface::size(15.) * 1.25)))
                .child(label("TXT 파일을 이 화면에 끌어다 놓아도 됩니다. 최대 128MB", 11., 400., c.muted)
                    .line_height(px(interface::size(11.) * 1.6)).whitespace_normal()))
            .child(icon("ContextChevronRight", 16. * interface::scale(), c.ink));
        let open = self.bar_button(click(open, "txt-open", cx, Self::choose_txt), BarButton::CleanText, cx);
        let recent = &self.txt().prefs.recent;
        let mut list = col().w_full().mt(px(32.)).child(label("최근 작업", 13., interface::list_weight(700.), c.ink).mb(px(10.)));
        if recent.is_empty() {
            list = list.child(welcome::recent_empty("최근 작업한 파일이 없습니다.", c));
        }
        let scale = interface::scale();
        let small = (interface::size(10.) * 1.5).round();
        let meta = Lettering::workspace(10., 400., c.muted);
        let name = Lettering::workspace(12., 700., c.ink);
        let remove = Lettering::workspace(11., 400., c.danger).shape(interface::tr("목록에서 제거"), w);
        let remove_height = style::shaped_height(&remove, w);
        let highlight = |key| rgba((c.tint << 8) | (255. * self.bar_hover.amount(key)).round() as u32);
        let gap = &self.txt().recent_gap;
        for (i, item) in recent.iter().enumerate() {
            let path = item.file_path.clone();
            let title = filename(&path);
            let location = path.display().to_string();
            let date = chrono::DateTime::from_timestamp_millis(item.updated_at)
                .map(|d| interface::system_time(d.with_timezone(&chrono::Local))).unwrap_or_default();
            let location_width = meta.shape(&location, w).width;
            let info = col().gap(px(4.)).flex_1().min_w_0()
                .child(style::title_hint(name.ellipsis(title.clone(), (name.size * 1.44).round()).w_full()
                    .id(("txt-recent-title", i)), title, c))
                .child(row().w_full().flex_wrap().gap_x(px(12.)).gap_y(px(4.))
                    .child(style::title_hint(meta.ellipsis(location.clone(), small).w(location_width)
                        .max_w_full().id(("txt-recent-path", i)), location, c))
                    .child(style::shaped_caption(meta.shape(&date, w), small)));
            let open_key = BarButton::ToolAction("txt-recent", i);
            let forget_key = BarButton::ToolAction("txt-forget", i);
            let entry = row().flex_1().min_w_0().gap(px(15.)).rounded(px(5.)).p(px(12.))
                .bg(highlight(open_key))
                .child(icon("ContextFileLines", 14. * scale, c.ink)).child(info).child(icon("ContextChevronRight", 12. * scale, c.ink));
            let forget = center().gap(px(7.)).min_h(px(32.)).px(px(11.)).py(px(6.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .bg(highlight(forget_key))
                .child(icon("ContextTrash", 12. * scale, c.danger)).child(style::shaped_caption(remove.clone(), remove_height));
            let entry = click(entry, ("txt-recent", i), cx, move |s, w, cx| s.request_txt(Request::Open(path.clone(), Some(i)), w, cx))
                .when_some(self.txt().failed_recent.as_ref().filter(|(index, focus)| *index == i && focus.is_focused(w)),
                    |entry, (_, focus)| entry.track_focus(focus));
            let forget = click(forget, ("txt-forget", i), cx, move |s, w, cx| {
                if i >= s.txt().prefs.recent.len() { return; }
                s.txt_mut().prefs.recent.remove(i);
                s.store_txt_prefs(cx);
                s.txt_mut().recent_gap.leave_at(i, w, cx);
            });
            list = list.children(gap.before(i)).child(row().w_full().gap(px(12.)).py(px(4.)).pr(px(8.)).border_b_1().border_color(rgb(c.line))
                .child(self.bar_button(entry, open_key, cx))
                .child(self.bar_button(forget, forget_key, cx)));
        }
        list = list.children(gap.before(recent.len()));
        let hint = label("최근 열거나 저장한 TXT 파일 20개를 표시합니다. 다시 열면 디스크에 저장된 파일을 불러옵니다.", 11., 400., c.muted)
            .mt(px(12.)).whitespace_normal().line_height(px(interface::size(11.) * 1.7));
        let error = &self.txt().error;
        let page = col().child(intro).child(open).when(!error.is_empty(), |page| {
            page.child(error_message(error, c, w).w_full().mt(px(18.)))
        });
        self.welcome_page(header, page.child(list).child(hint), cx)
    }

    fn txt_toolbar_button(&self, node: Div, name: &'static str, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Stateful<Div> {
        let c = self.c;
        let key = shell::BarButton::ToolButton(name, 0);
        let over = self.bar_hover.amount(key);
        let bg = if name == "txt-save" { mix(c.accent, c.ink, 0.12 * over) } else { mix(c.card, c.tint, over) };
        self.bar_button(click(node.bg(rgb(bg)), name, cx, action), key, cx)
    }

    fn txt_toolbar(&self, session: &Session, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.txt();
        let dirty = t.dirty(cx);
        let caption = |text: &str, weight, ink| {
            let line = style::Lettering::workspace(12., weight, ink).shape(text, w);
            let height = style::shaped_height(&line, w);
            style::shaped_caption(line, height)
        };
        let control = |title: &'static str, symbol, color| {
            let size = if symbol == "ToolChevronLeft" { 12. } else { 13. };
            let weight = if symbol == "ToolFloppyDisk" { 650. } else { 400. };
            center().flex_none().min_h(px(32.)).px(px(11.)).py(px(6.)).gap(px(7.)).rounded(px(6.))
                .border_1().border_color(rgb(c.line)).child(icon(symbol, size * interface::scale(), color))
                .child(caption(interface::tr(title), weight, color))
        };
        let details = format!("{} · {} · {}", session.file.encoding, library::bytes(session.file.stamp.size), interface::tr("UTF-8 BOM으로 저장"));
        let detail_font = style::Lettering::workspace(11., 400., c.muted);
        let detail_height = style::shaped_height(&detail_font.shape(&details, w), w);
        let leading = style::leading(interface::size(16.), 1.3);
        let name = col().flex_1().gap(px(2.)).min_w_0()
            .child(row().w_full().gap(px(7. + interface::size(16.) * 0.24)).h(px(leading)).overflow_hidden()
                .child(label("텍본 정리기", 16., interface::list_weight(700.), c.ink).line_height(px(leading)).flex_none())
                .child(style::Lettering::workspace(13., 500., c.muted).ellipsis(filename(&session.file.path), leading).flex_1()))
            .child(detail_font.ellipsis(details, detail_height).w_full());
        let name = style::title_hint(name.id("txt-current-file"), session.file.path.display().to_string(), c);
        let start = self.txt_toolbar_button(control("도구 목록", "ToolChevronLeft", c.ink), "txt-home", cx,
            |s, w, cx| s.request_txt(Request::Home, w, cx));
        let backup = ["원본 백업", "Back up original", "元ファイルをバックアップ"][interface::current()];
        let mut actions = row().flex_none().gap(px(7.)).flex_wrap()
            .child(self.txt_toolbar_button(control("다른 파일", "ContextFolderOpen", c.ink), "txt-open-more", cx, Self::choose_txt))
            .child(self.txt_toolbar_button(control("다시 분석", "ToolRotateLeft", c.ink), "txt-again", cx,
                |s, w, cx| s.request_txt(Request::Reanalyze(s.txt().prefs.options, PresetAction::Keep), w, cx)))
            .child(click(row().group("checkbox-label").gap(px(6.)).child(style::native_checkbox(interface::size(15.), t.backup, c))
                .child(caption(backup, 400., c.ink)), "txt-backup", cx, |s, _, _| s.txt_mut().backup = !s.txt().backup));
        let save = control("저장", "ToolFloppyDisk", c.button).bg(rgb(c.accent)).border_color(rgb(c.accent));
        actions = if dirty {
            actions.child(self.txt_toolbar_button(save, "txt-save", cx, |s, w, cx| s.save_txt(true, w, cx))
                .when(t.after_save.is_focused(w), |button| button.track_focus(&t.after_save)))
        } else { actions.child(save.opacity(0.38).track_focus(&t.after_save)) };
        let wrap = self.width <= 760.;
        row().w_full().flex_none().flex_wrap().min_h(px(58.)).px(px(18.)).py(px(9.)).gap(px(14.))
            .bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .child(start).child(name).child(actions.when(wrap, |n| n.w_full().justify_end()))
    }

    pub(super) fn txt_search_bar(&self, i: usize, big: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.txt();
        let f = &t.searches[i];
        let replace = i == 1 && if big { t.dialog_replace } else { t.replace };
        let has_term = !f.term.read(cx).content.is_empty();
        let active = f.total > 0 && !f.busy() && f.error.is_empty();
        let height = if big { 38. } else { 28. };
        let field = |j| {
            let focused = t.search_focus == Some((i, j));
            let outline = if j == 0 && !f.error.is_empty() { c.danger } else { c.accent };
            row().relative().w_full().h(px(height)).flex_none().rounded(px(if big { 7. } else { 4. }))
                .border_1().bg(rgb(c.card)).border_color(rgb(if t.search_button == Some((i, j)) || focused && !big { outline } else { c.edge }))
                .when(focused && big, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(11.))
                    .border_2().border_color(rgb(outline))))
        };
        let cell = || center().flex_none().min_w(px(26.))
            .when(big, |n| n.h(px(28.)).rounded(px(5.)))
            .when(!big, |n| n.h_full().border_l_1().border_color(rgb(c.line)));
        let toggle = |short: &'static str, on: bool| {
            let label = div().font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })
                .text_size(px(interface::size(11.))).whitespace_nowrap().child(short)
                .when(short == "ab", |n| n.underline());
            cell().relative().text_color(rgb(if on { c.accent } else { c.muted }))
                .when(on, |n| n.bg(rgb(c.tint)).child(div().absolute().inset_0().border_1()
                    .border_color(rgb(c.accent)).when(big, |v| v.rounded(px(5.)))))
                .child(label)
        };
        let mut top = field(0).when(!f.error.is_empty(), |n| n.border_color(rgb(c.danger)));
        if i == 1 {
            let expansion = icon(if replace { "ChevronDown" } else { "ChevronRight" }, 12. * interface::scale(), c.muted);
            let arrow = center().w(px(if big { 21. } else { 24. })).flex_none().child(expansion)
                .when(big, |n| n.h(px(28.)).ml(px(3.)).rounded(px(5.))).when(!big, |n| n.h_full());
            top = top.child(style::title_hint(click(arrow, "txt-expand", cx, move |s, _, _| {
                if big { s.txt_mut().dialog_replace = !s.txt().dialog_replace; }
                else { s.txt_mut().replace = !s.txt().replace; }
            }).hover(move |n| n.bg(rgb(c.hover))), "바꾸기 펼치기/접기", c));
        } else { top = top.child(center().w(px(24.)).child(icon("Search", 11. * interface::scale(), c.muted))); }
        top = top.child(TextInput::padded(&f.term, row().flex_1().min_w_0().h_full().px(px(7.)).overflow_hidden()
            .text_size(px(interface::size(if big { 13. } else { 11. })))));
        for (j, (short, on, title)) in [("Aa", f.options.case_sensitive, r"대소문자를 구분해 찾습니다.\n‘Book’을 검색하면 ‘book’은 제외합니다."),
            ("ab", f.options.whole_word, r"단어 전체가 일치할 때만 찾습니다.\n‘책’을 검색하면 ‘책장’은 제외합니다."),
            (".*", f.options.regex, r"정규식으로 패턴을 찾습니다.\n‘제[0-9]+장’은 ‘제1장’, ‘제12장’과 일치합니다.")].into_iter().enumerate() {
            let item = toggle(short, on);
            top = top.child(explain(click(item, ("txt-query", i * 3 + j), cx, move |s, _, _| s.txt_mut().searches[i].toggle(j))
                .hover(move |n| n.bg(rgb(c.hover))), interface::tr(title).replace("\\n", "\n"), c));
        }
        top = top.child(line(if has_term { f.count() } else { String::new() }, 11., 400., c.muted)
            .text_center().min_w(px(if big || self.width >= 1100. { 46. } else { 24. })).max_w(px(if big { 135. } else { 78. })));
        let clear = center().w(px(26.)).flex_none()
            .when_else(big, |n| n.h(px(28.)).rounded(px(5.)), |n| n.h_full())
            .when(has_term && !big, |n| n.border_l_1().border_color(rgb(c.line)));
        if has_term {
            top = top.child(style::title_hint(click(clear.child(icon("X", 10. * interface::scale(), c.muted)), ("txt-clear", i), cx, move |s, w, cx| {
                s.clear_txt_query(i, w, cx);
            }).hover(move |n| n.bg(rgb(c.hover))), "검색어 지우기", c));
        } else { top = top.child(clear); }
        for (j, symbol) in ["ChevronUp", "ChevronDown"].into_iter().enumerate() {
            let node = cell().when(big && j == 1, |n| n.min_w(px(23.)).mr(px(3.)))
                .child(icon(symbol, 10. * interface::scale(), if active { c.muted } else { c.disabled }));
            top = if active {
                top.child(style::title_hint(click(node, ("txt-scan", i * 2 + j), cx, move |s, w, cx| s.txt_find_move(i, j == 1, w, cx))
                    .hover(move |n| n.bg(rgb(c.hover))), if j == 0 { "이전 검색 결과" } else { "다음 검색 결과" }, c))
            } else { top.child(node) };
        }
        let mut body = col().w_full().gap(px(if big { 8. } else { 4. })).flex_none();
        if big {
            let title = row().w_full().child(label("찾을 내용", 13., interface::list_weight(600.), c.muted)).child(grow())
                .when(!f.error.is_empty(), |n| n.child(line(f.error.clone(), 11., 500., c.danger)));
            body = body.child(TextInput::label(&f.term, title, cx));
        }
        body = body.child(top);
        if replace {
            if big {
                body = body.child(TextInput::label(&f.fill,
                    label("바꿀 내용", 13., interface::list_weight(600.), c.muted).w_full().mt(px(9.)), cx));
            }
            let ab = toggle("AB", f.options.preserve_case).w(px(if big { 33. } else { 28. }))
                .when(big, |n| n.mr(px(3.)));
            let input = TextInput::padded(&f.fill, row().flex_1().min_w_0().h_full().px(px(if big { 11. } else { 7. }))
                .text_size(px(interface::size(if big { 13. } else { 11. }))).overflow_hidden());
            let hint = if f.options.regex { r"정규식 치환: $1, $2, $<이름>, $& · 줄바꿈: \n · 탭: \t" } else { "바꿀 문자열" };
            let input = style::title_hint(input.id(("txt-replacement", i)), hint, c);
            let mut lower = field(1).child(input)
                .child(explain(click(ab, "txt-ab", cx, |s, _, _| s.txt_mut().searches[1].toggle(3))
                    .hover(move |n| n.bg(rgb(c.hover))), interface::tr(
                        r"찾은 단어의 대소문자 형식을 유지합니다.\n‘BOOK’을 ‘page’로 바꾸면 ‘PAGE’가 됩니다.").replace("\\n", "\n"), c));
            if !big {
                for (all, title) in [(false, "바꾸기"), (true, "모두 바꾸기")] {
                    let node = cell().px(px(8.)).child(label(title, 11., 400., if active { c.muted } else { c.disabled }));
                    lower = if active {
                        lower.child(click(node, if all { "txt-all" } else { "txt-replace" }, cx,
                            move |s, w, cx| s.replace_txt(all, w, cx)).hover(move |n| n.bg(rgb(c.hover))))
                    } else { lower.child(node) };
                }
            }
            body = body.child(lower);
        }
        if f.total > f.hits.len() {
            body = body.child(label(interface::translated!("앞의 {}개 항목까지 이동할 수 있습니다. 모두 바꾸기는 전체에 적용됩니다.",
                number(f.hits.len())), 11., 400., c.muted).whitespace_normal().w_full().flex_none());
        }
        if !big && !f.error.is_empty() { body = body.child(line(f.error.clone(), 11., 500., c.danger).w_full()); }
        body
    }

    fn txt_page(&self, i: usize, session: &Session, cx: &Context<Self>) -> Div {
        let c = self.c;
        let result = i == 1;
        let doc = &session.docs[i];
        let caption = if result { "직접 수정 가능" } else { "읽기 전용" };
        let mut heading = row().w_full().gap(px(8.)).min_h(px(25.)).flex_wrap()
            .child(label(if result { "정리 결과" } else { "원본" }, 13., interface::list_weight(700.), c.ink))
            .child(label(caption, 11., 400., c.muted));
        if result {
            if session.manual {
                heading = heading.child(label("직접 수정됨", 11., 460., c.gold));
            }
            let find = center().min_h(px(interface::size(24.))).px(px(6.)).rounded(px(4.)).gap(px(5.))
                .child(icon("Search", 11. * interface::scale(), c.accent)).child(label("찾기 및 바꾸기", 12., 400., c.accent));
            heading = heading.child(grow()).child(click(find, "txt-find", cx, Self::txt_find_dialog)
                .hover(move |n| n.bg(rgb(c.tint))));
        }
        let mut tools = col().w_full().min_h(px(116.)).flex_none().gap(px(6.)).py(px(10.))
            .px(px(if self.width <= 1100. { 7. } else { 12. })).child(heading);
        if !result || self.menu != Menu::TxtFind { tools = tools.child(self.txt_search_bar(i, false, cx)); }
        let paper = div().min_h_0().w_full().flex_1().overflow_hidden().text_color(rgb(c.ink))
            .bg(rgb(if result { c.card } else { c.panel })).child(doc.clone());
        let footer = row().w_full().flex_none().min_h(px(29.)).justify_end().px(px(10.)).py(px(3.)).bg(rgb(c.panel))
            .border_t_1().border_color(rgb(c.line))
            .child(label(interface::translated!("라인 수: {}", number(doc.read(cx).text().len_lines())), 11., 400., c.muted));
        col().flex_1().h_full().rounded(c.round(8.).min(px(14.))).border_1().bg(rgb(c.card))
            .border_color(rgb(if self.txt().focused == Some(i) { c.accent } else { c.line }))
            .overflow_hidden().child(tools).child(hairline(c.line)).child(paper).child(footer)
    }

    fn txt_insert_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let font = style::Lettering::workspace(12., 400., c.ink);
        let leading = (font.size * 1.44).round();
        let mut bar = row().flex_none().gap(px(6.)).flex_wrap().w_full()
            .child(style::shaped_caption(font.shape(interface::tr("결과에 삽입"), w), leading));
        let chip = |text: &str, key| {
            let ink = mix(c.ink, c.accent, self.bar_hover.amount(key));
            let edge = mix(c.line, c.accent, self.bar_hover.amount(key));
            let text = style::Lettering { ink, ..font }.shape(text, w);
            center().flex_none().px(px(9.)).py(px(5.)).rounded(c.round(4.).min(px(10.)))
                .border_1().border_color(rgb(edge)).bg(rgb(c.card)).child(style::shaped_caption(text, leading))
        };
        for (i, name) in ["특수문자", "이모지"].into_iter().enumerate() {
            let key = shell::BarButton::ToolAction("txt-pick", i);
            let node = click(chip(interface::tr(name), key), ("txt-pick", i), cx,
                move |s, w, cx| s.show_symbols(i == 1, w, cx));
            bar = bar.child(self.bar_button(node, key, cx));
        }
        for j in crate::manuscript::CLEANER_QUOTES {
            let pair = QUOTES[j];
            let title = interface::translated!("{} 따옴표로 감싸기", format!("{}{}", pair.0, pair.1));
            let key = shell::BarButton::ToolAction("txt-quote", j);
            let node = click(chip(&format!("{}…{}", pair.0, pair.1), key), ("txt-quote", j), cx,
                move |s, w, cx| s.txt_insert("", Some(pair), w, cx));
            bar = bar.child(style::title_hint(self.bar_button(node, key, cx), title, c));
        }
        let newline = ["줄바꿈", "Line break", "改行"][interface::current()];
        let key = shell::BarButton::ToolAction("txt-newline", 0);
        let node = click(chip(newline, key), "txt-newline", cx, |s, w, cx| s.txt_insert("\n", None, w, cx));
        bar.child(self.bar_button(node, key, cx))
    }

    pub(in crate::work::tools) fn cleaner_workspace(&self, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.txt();
        let Some(session) = &t.session else { return self.txt_home(w, cx); };
        let compact = self.width <= 1100.;
        let stacked = self.width <= 910.;
        let header = self.txt_toolbar(session, w, cx);
        let settings = self.txt_rules(session, w, cx);
        let scroll = self.cleaner_scroll(26);
        let pages = row().flex_1().min_h(px(294.)).w_full().gap(px(if compact { 9. } else { 14. })).items_stretch()
            .child(self.txt_page(0, session, cx)).child(self.txt_page(1, session, cx));
        let list = col().id("txt-main").size_full().overflow_y_scroll().gap(px(12.))
            .when(scroll.max_offset().y > px(0.), |n| n.pr(px(10.)))
            .child(self.txt_insert_bar(w, cx)).child(pages).child(self.txt_review(session, w, cx));
        let main = self.scroll_region(list, scroll, 26, cx);
        let mut view = col().size_full().bg(rgb(self.c.bg)).child(header);
        let alert = |text| error_message(text, self.c, w).mx(px(18.)).mt(px(8.));
        if t.settings_error {
            view = view.child(alert("설정을 저장하지 못했습니다. 현재 작업에는 적용되지만 다음 실행 시 유지되지 않을 수 있습니다."));
        }
        if !t.error.is_empty() { view = view.child(alert(&t.error)); }
        if stacked {
            let scroll = self.cleaner_scroll(24);
            let layout = col().id("txt-stacked").size_full().overflow_y_scroll().p(px(12.)).gap(px(10.))
                .when(scroll.max_offset().y > px(0.), |n| n.pr(px(22.)))
                .child(main.flex_none().h(px((self.height * 0.68).min(600.)))).child(settings);
            view.child(self.scroll_region(layout, scroll, 24, cx))
        } else {
            view.child(row().items_stretch().w_full().flex_1().min_h_0().gap(px(if compact { 10. } else { 18. }))
                .px(px(if compact { 12. } else { 20. })).py(px(if compact { 12. } else { 16. }))
                .child(settings).child(main))
        }
    }
}
