use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ToolChoice {
    Text(u8),
    NameScope,
    TagField,
    Epub(usize),
    Cover(usize),
    Writer(writer::Choice),
}

#[derive(Clone, Copy)]
pub(super) struct FileActions {
    pub has_files: bool,
    pub eligible: usize,
    pub checked: usize,
    pub busy: bool,
}

pub(super) fn surface(c: Colors) -> Div {
    col().bg(c.surface(c.card)).rounded(px(13.)).border_1().border_color(rgb(c.line)).shadow(c.card_shadow())
}

impl Desk {
    pub(crate) fn queue_tool_open(&self) -> bool {
        self.work.tab == Tab::Tools && matches!(self.work.tools.current, Tool::Names | Tool::Epub | Tool::AddTags | Tool::RemoveTags | Tool::Cover)
    }

    pub(crate) fn tool_scroll(&self, index: usize) -> ScrollHandle {
        match index {
            33..=39 => self.tag_scroll(index),
            40..=45 => self.epub_scroll(index),
            46 => self.optimization_results_scroll(),
            47..=51 => self.art_scroll(index),
            52 => self.image_scroll(),
            53..=55 => self.writer_panel_scroll(index),
            56 => self.keys.scroll.clone(),
            57 => self.keys.inner.clone(),
            58..=64 => self.service_scroll(index),
            65..=66 => self.portrait_scroll(index),
            _ => self.name_scroll(index),
        }
    }

    pub(crate) fn tool_can_tab(&self, cx: &App) -> bool {
        match self.work.tools.current {
            Tool::Names => !self.name_composing(cx),
            Tool::Epub => !self.epub_composing(cx),
            Tool::RemoveTags | Tool::AddTags => !self.tag_composing(cx),
            Tool::Cover => !self.cover_composing(cx),
            _ => true,
        }
    }

    pub(crate) fn reveal_tool_control(&self, target: Option<(ElementId, Bounds<Pixels>)>, w: &Window, cx: &App) {
        match self.work.tools.current {
            Tool::Epub => self.reveal_epub_control(target, w, cx),
            Tool::Cover => self.reveal_art_control(target, w, cx),
            Tool::Names => self.reveal_name_control(target, w, cx),
            Tool::AddTags | Tool::RemoveTags => self.reveal_tag_control(target, w, cx),
            _ => {}
        }
    }

    pub(crate) fn tool_option_count(&self, kind: ToolChoice) -> usize {
        match kind {
            ToolChoice::Writer(pick) => self.writer_options(pick),
            ToolChoice::Epub(slot) => epub::CHOICES[slot].len(),
            ToolChoice::Cover(3) => self.art_providers().len(),
            ToolChoice::Cover(slot) => if slot == 2 { 3 } else { 2 },
            ToolChoice::Text(slot) => self.txt_option_count(slot),
            ToolChoice::NameScope | ToolChoice::TagField => 3,
        }
    }

    pub(super) fn tool_option(&self, kind: ToolChoice, i: usize) -> String {
        match kind {
            ToolChoice::Writer(pick) => self.writer_label(pick, i),
            ToolChoice::Cover(3) => self.art_providers().get(i).map_or("통합검색", |p| p.name()).to_owned(),
            ToolChoice::Cover(slot) => interface::tr(match slot {
                0 => ["그룹 일괄 적용", "파일별 설정"][i],
                1 => ["기존 표지 교체", "첫 페이지에 표지 추가"][i],
                _ => ["Google", "Bing", "네이버"][i],
            }).to_owned(),
            ToolChoice::Epub(slot) => interface::tr(epub::CHOICES[slot][i]).to_owned(),
            ToolChoice::Text(slot) => self.txt_option_label(slot, i),
            ToolChoice::TagField => interface::tr(["장르와 태그", "장르", "태그"][i]).to_owned(),
            ToolChoice::NameScope => interface::tr(["모든 파일", "북매니저 지원 파일", "확장자 직접 지정"][i]).to_owned(),
        }
    }

    pub(crate) fn tool_dropdown_width(&self, kind: ToolChoice, width: f32) -> f32 {
        match kind {
            ToolChoice::Writer(choice) => choice.width(width),
            _ => width,
        }
    }

    pub(crate) fn tool_choices(&self, kind: ToolChoice, cx: &Context<Self>) -> Div {
        let c = self.c;
        if let ToolChoice::Writer(pick) = kind && let Some(items) = self.writer_custom_menu(pick, cx) {
            return items;
        }
        let current = match kind {
            ToolChoice::Writer(pick) => self.writer_selected(pick, cx),
            ToolChoice::Text(slot) => self.txt_selected_option(slot),
            ToolChoice::NameScope => Some(self.name_scope()),
            ToolChoice::Epub(slot) => Some(self.work.tools.epub.choice(slot)),
            ToolChoice::TagField => Some(self.work.tools.tags.filter),
            ToolChoice::Cover(slot) => Some(self.cover_choice(slot)),
        };
        let mut items = col().w_full();
        for i in 0..self.tool_option_count(kind) {
            let selected = current == Some(i);
            let entry = row().w_full().flex_none().h(px(interface::row_height(30.))).px(px(7.)).gap(px(6.)).rounded(px(5.))
                .when(selected, |n| n.bg(rgb(c.tint)))
                .child(line(self.tool_option(kind, i), 12., 500., if selected { c.accent } else { c.ink }).flex_1())
                .when(selected, |n| n.child(icon("Check", 14., c.accent)));
            if kind == ToolChoice::Cover(3) && !self.art_provider_enabled(i) {
                items = items.child(entry.opacity(0.48));
                continue;
            }
            items = items.child(button(entry, ("tool-select", i), c, cx, move |s, w, cx| {
                s.menu = Menu::None;
                s.restore_control(true, w, cx);
                match kind {
                    ToolChoice::Writer(pick) => s.writer_apply(pick, i, w, cx),
                    ToolChoice::Text(slot) => s.select_txt_option(slot, i, w, cx),
                    ToolChoice::NameScope => s.set_name_scope(i),
                    ToolChoice::Epub(slot) => s.work.tools.epub.set_choice(slot, i, cx),
                    ToolChoice::TagField => s.work.tools.tags.filter = i,
                    ToolChoice::Cover(slot) => s.choose_cover_option(slot, i, w, cx),
                }
            }));
            keyboard::checked(selected);
        }
        items
    }

    pub(super) fn tool_select(&self, kind: ToolChoice, index: usize, id: usize, enabled: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let active = self.menu == Menu::ToolChoice(kind);
        let cover = matches!(kind, ToolChoice::Cover(_));
        let entry = row().w_full().px(px(7.)).gap(px(5.)).rounded(px(7.)).border_1()
            .when(cover, |n| n.pr(px(3.)).gap(px(2.))).bg(rgb(if cover { c.card } else { c.panel }))
            .min_h(px(interface::row_height(30.))).border_color(rgb(if active { c.accent } else { c.line }))
            .child(line(self.tool_option(kind, index), 12., if cover { 510. } else { 600. }, c.ink).flex_1()).child(icon("ChevronDown", 14., c.ink));
        if !enabled { return entry.opacity(0.5); }
        div().min_w_0().flex_none().child(click(entry, ("tool-choice", id), cx,
            move |s, w, cx| s.pop(Menu::ToolChoice(kind), w, cx))
            .hover(move |n| n.border_color(rgb(c.accent))))
    }

    pub(super) fn tool_compact(&self) -> bool {
        self.width <= 1150. || self.height <= 760.
    }

    pub(super) fn file_toolbar(&self, state: FileActions, extra: Option<Div>, cx: &Context<Self>,
        handle: impl Fn(&mut Desk, usize, &mut Window, &mut Context<Desk>) + Copy + 'static) -> Div {
        let c = self.c;
        let compact = self.tool_compact();
        let tool = self.work.tools.current;
        let mut bar = row().w_full().flex_none().flex_wrap().py(px(if compact { 8. } else { 14. }))
            .px(px((self.width * 0.015).clamp(12., 24.))).gap(px(if compact { 5. } else { 7. }));
        let back = center().w(px(37.)).h(px(30.)).rounded(px(7.)).child(icon("ArrowLeft", 17., c.muted));
        bar = bar.child(row().gap(px(10.)).min_w_0()
            .child(explain(button(back, "tool-list", c, cx, Self::tool_back), "도구 목록", c))
            .when(self.width > 920., |n| n.child(icon(tool.icon(), 20., c.accent)))
            .child(line(tool.title(), if compact { 14. } else { 17. }, 680., c.ink)))
            .children(extra).child(grow());
        if state.busy {
            for (name, title) in [("FolderPlus", "폴더 추가"), ("FilePlus2", "파일 추가")] {
                bar = bar.child(self.work_button(name, title, false, false).opacity(0.4));
            }
        } else {
            bar = bar.child(self.add_work_buttons(false, cx));
        }
        let all = state.eligible > 0 && state.checked == state.eligible;
        let check = if all { "SquareCheck" } else if state.checked > 0 { "SquareMinus" } else { "Square" };
        for (i, (name, title, enabled)) in [
            (check, if all { "전체 해제" } else { "전체 체크" }, state.eligible > 0),
            ("Trash2", "체크 삭제", state.checked > 0),
            ("X", "전체 비우기", state.has_files),
        ].into_iter().enumerate() {
            let child = self.work_button(name, title, false, false);
            if state.busy || !enabled { bar = bar.child(child.opacity(0.4)); continue; }
            let hint = if i == 1 { "체크한 파일을 목록에서 제거합니다" } else { title };
            bar = bar.child(explain(button(child, ("work-btn", i), c, cx, move |s, w, cx| handle(s, i, w, cx))
                .when(i > 0, |b| b.hover(move |v| v.bg(rgb(mix(c.card, c.danger, 0.1))))), hint, c));
        }
        bar
    }

    pub(super) fn tool_empty(&self, title: &'static str, prompt: &'static str, note: &'static str,
        actions: bool, top: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let size = (self.height * 0.11).clamp(78., 105.);
        let mut content = col().items_center().flex_none().p(px(14.))
            .child(img(self.art.drop_illustration.clone()).size(px(size)).mb(px(12.)))
            .child(label(title, 16., 690., c.ink).whitespace_normal().text_center())
            .child(label(prompt, 13., 520., c.muted).whitespace_normal().text_center().mt(px(6.)));
        if actions && self.work.tools.current == Tool::Epub {
            let add = |name, title, primary| self.work_button(name, title, primary, true).h(px(interface::row_height(30.)));
            content = content.child(row().gap(px(8.)).mt(px(14.))
                .child(click(add("FilePlus2", "파일 추가", true), "compact-add", cx, |s, w, cx| s.choose_work_files(false, w, cx))
                    .hover(move |v| v.bg(rgb(mix(c.accent, c.ink, 0.13)))))
                .child(button(add("FolderPlus", "폴더 추가", false), "compact-folder", c, cx, |s, w, cx| s.choose_work_files(true, w, cx))));
        } else if actions { content = content.child(self.add_work_buttons(true, cx).mt(px(14.))); }
        if !note.is_empty() { content = content.child(label(note, 11., 520., c.muted).mt(px(12.)).whitespace_normal().text_center()); }
        center().min_h_0().w_full().flex_1().when(top, |n| n.items_start())
            .child(div().id("file-tool-empty").max_h_full().overflow_y_scroll().child(content))
    }
}
