use super::*;

const JOIN: u8 = 0;
const INDENT: u8 = 1;
const PRESET: u8 = 2;

fn control(c: Colors) -> Div {
    row().flex_none().min_h(px(interface::row_height(30.))).px(px(7.)).gap(px(6.))
        .rounded(c.round(6.).min(px(10.))).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
}

impl Desk {
    pub(crate) fn txt_input_composing(&self, cx: &App) -> bool {
        let t = self.txt();
        t.name.read(cx).marked_range.is_some()
            || t.searches.iter().any(|s| s.term.read(cx).marked_range.is_some() || s.fill.read(cx).marked_range.is_some())
            || t.session.as_ref().is_some_and(|s| s.docs[1].read(cx).composing())
    }

    pub(crate) fn reveal_txt_control(&self, name: &str, mut bounds: Bounds<Pixels>) {
        if matches!(name, "txt-home" | "txt-open-more" | "txt-again" | "txt-backup" | "txt-save") { return; }
        let settings = matches!(name, "txt-option" | "txt-choice" | "txt-presets" | "txt-preset" | "txt-summary");
        if name.starts_with("txt-review") {
            bounds.origin.y += keyboard::reveal(self.cleaner_scroll(27), bounds);
        }
        bounds.origin.y += keyboard::reveal(self.cleaner_scroll(if settings { 25 } else { 26 }), bounds);
        if self.width <= 910. { keyboard::reveal(self.cleaner_scroll(24), bounds); }
    }

    pub(crate) fn reveal_txt_input(&self, w: &Window, cx: &App) {
        let t = self.txt();
        for (name, field) in [("txt-preset", &t.name), ("txt-find", &t.searches[0].term),
            ("txt-find", &t.searches[1].term), ("txt-find", &t.searches[1].fill)] {
            if field.focus_handle(cx).is_focused(w) && let Some(bounds) = field.read(cx).rendered_bounds() {
                self.reveal_txt_control(name, bounds);
                return;
            }
        }
    }

    pub(crate) fn txt_option_count(&self, kind: u8) -> usize {
        match kind { JOIN => 2, INDENT => 8, _ => self.txt().prefs.presets.len() }
    }

    pub(in crate::work::tools) fn txt_option_label(&self, kind: u8, i: usize) -> String {
        match kind {
            JOIN => interface::tr(if i == 0 { "단어 사이 띄우기" } else { "끊긴 낱말 붙이기" }).to_owned(),
            INDENT => interface::translated!("공백 {}칸", i + 1),
            _ => self.txt().prefs.presets.get(i).map(|p| p.name.clone()).unwrap_or_default(),
        }
    }

    pub(in crate::work::tools) fn txt_selected_option(&self, kind: u8) -> Option<usize> {
        let o = self.txt().prefs.options;
        match kind {
            JOIN => Some(usize::from(o.line_join_mode == txt::Join::Word)),
            INDENT => Some(o.paragraph_indent_size.saturating_sub(1) as usize),
            _ => self.txt().preset,
        }
    }

    pub(in crate::work::tools) fn select_txt_option(&mut self, kind: u8, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let mut o = self.txt().prefs.options;
        match kind {
            JOIN => o.line_join_mode = if i == 0 { txt::Join::Space } else { txt::Join::Word },
            INDENT => o.paragraph_indent_size = (i + 1) as u8,
            _ => {
                self.txt_mut().preset = Some(i);
                self.txt_mut().preset_status.clear();
                return;
            }
        }
        self.txt_options(o, w, cx);
    }

    fn txt_select(&self, kind: u8, enabled: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let title = self.txt_selected_option(kind).map(|i| self.txt_option_label(kind, i))
            .unwrap_or_else(|| interface::tr("저장된 설정 선택").to_owned());
        let active = self.menu == Menu::ToolChoice(ToolChoice::Text(kind));
        let entry = control(c).w_full().min_h(px(interface::row_height(if kind == PRESET { 30. } else { 33. })))
            .when(active, |n| n.border_color(rgb(c.accent)))
            .child(line(title, 12., 400., c.ink).flex_1()).child(icon("ChevronDown", 14., c.ink));
        let frame = col().w_full().flex_none().when(kind != PRESET, |n| n.pl(px(22.)));
        if !enabled { return frame.child(entry.opacity(0.5)); }
        frame.child(click(entry, ("txt-choice", kind as usize), cx, move |s, w, cx| s.pop(Menu::ToolChoice(ToolChoice::Text(kind)), w, cx))
            .hover(move |n| n.border_color(rgb(c.accent))))
    }

    fn txt_presets(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.txt();
        let summary = row().w_full().gap(px(6.)).child(icon(if t.presets { "ChevronDown" } else { "ChevronRight" }, 12., c.accent))
            .child(label("설정 묶음", 13., 650., c.ink));
        let mut panel = col().w_full().flex_none().p(px(13.)).px(px(16.)).gap(px(8.))
            .rounded(c.round(8.).min(px(14.))).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .child(click(summary, "txt-presets", cx, |s, _, _| s.txt_mut().presets = !s.txt().presets));
        if !t.presets { return panel; }
        let current = t.preset.filter(|&i| i < t.prefs.presets.len());
        panel = panel.child(self.txt_select(PRESET, !t.prefs.presets.is_empty(), cx));
        let mut actions = row().w_full().gap(px(6.)).flex_wrap();
        for (i, title) in ["불러오기", "삭제", "기본값", "현재 설정 저장"].into_iter().enumerate() {
            let disabled = (i < 2 && current.is_none()) || (i == 3 && t.name.read(cx).content.trim().is_empty());
            let entry = control(c).child(label(title, 12., 400., c.ink));
            let entry = if disabled { entry.opacity(0.5).into_any_element() } else {
                button(entry, ("txt-preset", i), c, cx, move |s, w, cx| match i {
                    0 => if let Some(preset) = current.and_then(|i| s.txt().prefs.presets.get(i)) {
                        s.txt_options(preset.options, w, cx);
                    },
                    1 => if let Some(i) = current && i < s.txt().prefs.presets.len() {
                        s.txt_mut().prefs.presets.remove(i);
                        s.txt_mut().preset = None;
                        s.txt_mut().preset_status = interface::tr("설정 묶음을 삭제했습니다.").to_owned();
                        s.store_txt_prefs(cx);
                    },
                    2 => s.txt_options(Default::default(), w, cx),
                    _ => s.txt_save_preset(w, cx),
                }).into_any_element()
            };
            if i == 3 {
                panel = panel.child(actions).child(control(c).w_full().max_w(px(interface::size(238.))).child(t.name.clone())).child(row().child(entry));
                break;
            }
            actions = actions.child(entry);
        }
        if !t.preset_status.is_empty() { panel = panel.child(hint(t.preset_status.clone(), c)); }
        panel
    }

    pub(super) fn txt_rules(&self, session: &Session, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.txt();
        let o = t.prefs.options;
        let mut rules = col().w_full().flex_none().p(px(16.)).gap(px(13.))
            .rounded(c.round(8.).min(px(14.))).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .child(label("자동 정리", 13., 650., c.ink).pb(px(12.)).border_b_1().border_color(rgb(c.line)));
        for (i, (name, on)) in [
            ("행 앞 공백·탭 제거", o.trim_leading_whitespace), ("연속 공백 정리", o.collapse_repeated_spaces),
            ("문장 중간 개행 연결", o.join_broken_lines), ("빈 줄 삭제", o.remove_blank_lines),
            ("문단 첫 줄 들여쓰기", o.indent_paragraphs), ("따옴표 제외", o.indent_exclude_quotes),
        ].into_iter().enumerate() {
            let enabled = i != 5 || o.indent_paragraphs;
            let node = row().w_full().gap(px(9.)).child(check(usize::from(on), 1, c))
                .child(label(name, 12., 400., c.ink).whitespace_normal().flex_1());
            if enabled {
                rules = rules.child(click(node, ("txt-option", i), cx, move |s, w, cx| {
                    let mut options = o;
                    let field = match i {
                        0 => &mut options.trim_leading_whitespace, 1 => &mut options.collapse_repeated_spaces,
                        2 => &mut options.join_broken_lines, 3 => &mut options.remove_blank_lines,
                        4 => &mut options.indent_paragraphs, _ => &mut options.indent_exclude_quotes,
                    };
                    *field = !*field;
                    s.txt_options(options, w, cx);
                }));
            } else {
                rules = rules.child(node.opacity(0.5));
            }
            if i == 2 { rules = rules.child(self.txt_select(JOIN, on, cx)); }
            if i == 4 { rules = rules.child(self.txt_select(INDENT, on, cx).my(px(-3.))); }
        }
        let quotes = control(c).w_full().min_h(px(27.)).justify_center()
            .child(label(self.txt_quote_caption(session), 12., 400., c.muted));
        let rules = rules.child(click(quotes, "txt-summary", cx, |s, _, _| s.txt_review_tab(true))
            .hover(move |n| n.bg(rgb(c.tint))))
            .child(row().child(label("맞춤법 교정 · 준비 중", 11., 400., c.muted).rounded_full()
                .px(px(8.)).py(px(3.)).border_1().border_color(rgb(c.line))));
        let message = if t.backup {
            interface::translated!("결과를 직접 편집할 수 있습니다. 저장하면 원본을 {}에 보관합니다.", filename(&session.file.path.with_extension("bak.txt")))
        } else {
            interface::tr("백업이 꺼져 있습니다. 저장하면 원본을 바로 덮어씁니다.").to_owned()
        };
        let notice = label(message, 12., 400., if t.backup { c.accent } else { c.gold }).flex_none().w_full().p(px(14.))
            .line_height(px(interface::size(12.) * 1.65)).whitespace_normal().rounded(c.round(8.).min(px(14.)))
            .bg(rgb(if t.backup { c.tint } else { mix(c.card, c.gold, 0.1) }));
        let presets = self.txt_presets(cx);
        if self.width <= 910. {
            let items = if self.width / interface::scale() < 540. {
                col().gap(px(12.)).child(rules).child(presets).child(notice)
            } else {
                row().items_stretch().gap(px(12.)).child(rules.flex_1().min_w_0())
                    .child(col().flex_1().w_full().gap(px(12.)).child(presets).child(grow()).child(notice).child(grow()))
            };
            return items.flex_none().w_full();
        }
        let scroll = self.cleaner_scroll(25);
        let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let list = col().id("txt-options").size_full().overflow_y_scroll().gap(px(14.))
            .pr(px(gutter)).child(rules).child(presets).child(notice);
        col().h_full().w(px((self.width * 0.19).clamp(215., 320.))).flex_none()
            .child(self.scroll_region(list, scroll, 25, cx))
    }
}
