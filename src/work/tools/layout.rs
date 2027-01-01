use super::*;
use crate::work::panel::QueuePlacement;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ToolChoice {
    Text(u8),
    NameScope,
    TagField,
    Epub(usize),
    Cover(usize),
    Writer(writer::Choice),
}

impl Menu {
    pub(crate) fn tool_select(self) -> bool {
        matches!(self, Menu::ToolChoice(kind) if kind.is_select())
    }
}

impl ToolChoice {
    fn is_select(self) -> bool {
        match self {
            Self::Writer(pick) => pick.select(),
            _ => true,
        }
    }

    pub(crate) fn row_height(self) -> f32 {
        if self.is_select() { style::header_hit().max(35.) }
        else { interface::row_height(30.) }
    }

    pub(crate) fn writer_calendar(self) -> bool {
        matches!(self, Self::Writer(writer::Choice::Date))
    }

    pub(crate) fn writer_format(self) -> bool {
        matches!(self, Self::Writer(writer::Choice::Paragraph | writer::Choice::Style | writer::Choice::Marker))
    }
}

// A removed row leaves the browser's sequential navigation position
// between the surviving siblings, even when their numeric IDs shift.
#[derive(Default)]
pub(super) struct RowGap(Option<(usize, FocusHandle)>);

impl RowGap {
    pub(super) fn leave_at(&mut self, index: usize, w: &mut Window, cx: &mut Context<Desk>) {
        let position = cx.focus_handle().tab_stop(false);
        position.focus(w, cx);
        self.0 = Some((index, position));
    }

    pub(super) fn before(&self, index: usize) -> Option<Div> {
        self.0.as_ref().filter(|(i, _)| *i == index)
            .map(|(_, position)| div().absolute().size_0().track_focus(position))
    }
}

#[derive(Clone, Copy)]
pub(super) struct FileActions {
    pub has_files: bool,
    pub eligible: usize,
    pub checked: usize,
    pub busy: bool,
}

pub(super) fn scroll_key(scroll: &ScrollHandle, key: &str) -> bool {
    let top = -scroll.offset().y;
    let page = scroll.bounds().size.height;
    let end = scroll.max_offset().y;
    let next = match key {
        "up" => top - px(36.),
        "down" => top + px(36.),
        "pageup" => top - page,
        "pagedown" => top + page,
        "home" => px(0.),
        "end" => end,
        _ => return false,
    };
    scroll.set_offset(point(scroll.offset().x, -next.clamp(px(0.), end)));
    true
}

pub(super) fn surface(c: Colors) -> Div {
    col().bg(c.surface(c.card)).rounded(px(13.)).border_1().border_color(rgb(c.line)).shadow(c.card_shadow())
}

impl Desk {
    // Match ToolArtwork. A file row only reuses a picture already held by the shelf.
    pub(super) fn tool_artwork(&self, book: Option<usize>, width: f32, height: f32, fallback: &'static str, size: f32) -> Div {
        let c = self.c;
        let frame = center().w(px(width)).h(px(height)).flex_none().rounded(px(4.)).overflow_hidden()
            .bg(rgb(c.panel)).border_1().border_color(rgb(c.line));
        if let Some(picture) = book.and_then(|id| self.picture_for(id)) {
            frame.child(img(picture).size_full().object_fit(ObjectFit::Cover))
        } else {
            frame.child(icon(fallback, size, c.muted))
        }
    }

    pub(crate) fn queue_tool_open(&self) -> bool {
        self.work.tab == Tab::Tools && matches!(self.work.tools.current, Tool::Names | Tool::Epub | Tool::AddTags | Tool::RemoveTags | Tool::Cover)
    }

    pub(crate) fn tool_scroll(&self, index: usize) -> ScrollHandle {
        match index {
            33..=37 | 80 => self.tag_scroll(index),
            40..=45 | 81..=83 => self.epub_scroll(index),
            46 => self.optimization_results_scroll(),
            47..=51 | 84 | 88 | 91 => self.art_scroll(index),
            52 => self.image_scroll(),
            53..=55 | 85..=86 | 92..=93 => self.writer_panel_scroll(index),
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

    pub(crate) fn reveal_tool_control(&self, target: Option<(ElementId, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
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

    pub(crate) fn tool_option(&self, kind: ToolChoice, i: usize) -> String {
        match kind {
            ToolChoice::Writer(pick) => self.writer_label(pick, i),
            ToolChoice::Cover(3) => interface::tr(self.art_providers().get(i).map_or("통합검색", |p| p.display_name())).to_owned(),
            ToolChoice::Cover(slot) => interface::tr(match slot {
                0 => ["그룹 일괄 적용", "파일별 설정"][i],
                1 => ["기존 표지 교체", "첫 페이지에 표지 추가"][i],
                _ => ["Google", "Bing", "네이버"][i],
            }).to_owned(),
            ToolChoice::Epub(slot) => epub::choice(slot, i).to_owned(),
            ToolChoice::Text(slot) => self.txt_option_label(slot, i),
            ToolChoice::TagField => tags::tag_label(["장르와 태그", "장르", "태그"][i]).to_owned(),
            ToolChoice::NameScope => [
                ["모든 파일", "All files", "すべてのファイル"],
                ["북매니저 지원 파일", "BookManager formats", "対応ファイル"],
                ["확장자 직접 지정", "Custom extensions", "拡張子を指定"],
            ][i][interface::current()].to_owned(),
        }
    }

    pub(crate) fn tool_dropdown_width(&self, kind: ToolChoice, width: f32, w: &Window) -> f32 {
        if let ToolChoice::Writer(choice) = kind && !choice.select() {
            return choice.width(width);
        }
        (0..self.tool_option_count(kind)).map(|i| {
            style::plain_width(w, &self.tool_option(kind, i), 13., 450.) + 56.
        }).fold(width.max(146.), f32::max)
    }

    fn tool_selected(&self, kind: ToolChoice, cx: &App) -> Option<usize> {
        match kind {
            ToolChoice::Writer(pick) => self.writer_selected(pick, cx),
            ToolChoice::Text(slot) => self.txt_selected_option(slot),
            ToolChoice::NameScope => Some(self.name_scope()),
            ToolChoice::Epub(slot) => Some(self.work.tools.epub.choice(slot)),
            ToolChoice::TagField => Some(self.work.tools.tags.filter),
            ToolChoice::Cover(slot) => Some(self.cover_choice(slot)),
        }
    }

    pub(super) fn tool_select_input(&self, field: Stateful<Div>, menu: Menu, cx: &Context<Self>) -> Stateful<Div> {
        let Menu::ToolChoice(kind) = menu else { return field; };
        field.on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
            if s.menu != Menu::None || s.work_busy() || s.exit.active() { return; }
            let Some(prefix) = s.keys.select_search.typed(e, w, cx) else { return; };
            if let Some(i) = prefix.find(s.tool_option_count(kind), s.tool_selected(kind, cx), |i| s.tool_option(kind, i)) {
                s.choose_tool_option(kind, i, w, cx);
                cx.notify();
            }
            w.prevent_default();
            cx.stop_propagation();
        }))
    }

    fn choose_tool_option(&mut self, kind: ToolChoice, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.tool_selected(kind, cx) == Some(i) { return; }
        match kind {
            ToolChoice::Writer(pick) => self.writer_apply(pick, i, w, cx),
            ToolChoice::Text(slot) => self.select_txt_option(slot, i, w, cx),
            ToolChoice::NameScope => self.set_name_scope(i),
            ToolChoice::Epub(slot) => self.work.tools.epub.set_choice(slot, i, cx),
            ToolChoice::TagField => self.work.tools.tags.filter = i,
            ToolChoice::Cover(slot) => self.choose_cover_option(slot, i, w, cx),
        }
    }

    pub(crate) fn tool_choices(&self, kind: ToolChoice, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        if let ToolChoice::Writer(pick) = kind && let Some(items) = self.writer_custom_menu(pick, w, cx) {
            return items;
        }
        let current = self.tool_selected(kind, cx);
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let count = self.tool_option_count(kind);
        let mut highlights = self.keys.select_highlights.borrow_mut();
        highlights.resize_with(count, style::SelectionHighlight::default);
        let mut items = col().w_full();
        for (i, cursor) in highlights.iter_mut().enumerate() {
            let selected = current == Some(i);
            let id = ("tool-select", i);
            let hover = crate::shell::BarButton::Context(Menu::ToolChoice(kind), "tool-select", i);
            if !keyboard::is_passive() { cursor.update(keyboard::was_focused(id, w), reduced, w); }
            let (ink, background) = cursor.option_colors(c, self.bar_hover.amount(hover));
            let entry = row().w_full().flex_none().h(px(kind.row_height())).px(px(10.)).gap(px(10.)).rounded(px(6.))
                .text_color(rgb(ink)).bg(rgb(background))
                .child(center().w(px(14.)).flex_none().when(selected, |n| n.child(icon("Check", 14., c.accent))))
                .child(div().flex_1().min_w_0().truncate().font(interface::ui_font(450.))
                    .text_size(px(interface::size(13.))).line_height(px(interface::size(13.) * 1.4))
                    .child(self.tool_option(kind, i)));
            let item = click(entry, id, cx, move |s, w, cx| {
                s.menu = Menu::None;
                s.restore_control(true, w, cx);
                s.choose_tool_option(kind, i, w, cx);
            });
            items = items.child(self.bar_button(item, hover, cx));
            keyboard::checked(selected);
        }
        items
    }

    pub(super) fn tool_select(&self, kind: ToolChoice, index: usize, id: usize, enabled: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let active = self.menu == Menu::ToolChoice(kind);
        let cover = matches!(kind, ToolChoice::Cover(_));
        let source = matches!(kind, ToolChoice::Cover(2 | 3));
        let tags = kind == ToolChoice::TagField;
        let epub = matches!(kind, ToolChoice::Epub(_));
        let value = self.tool_option(kind, index);
        let caption = if cover || epub {
            label(value, 12., if source { 460. } else { 400. }, c.ink).min_w_0().overflow_hidden().whitespace_nowrap()
        } else {
            line(value, 12., if tags { 400. } else { interface::list_weight(600.) }, c.ink)
        };
        let entry = row().w_full().px(px(7.)).gap(px(5.)).rounded(px(7.)).border_1()
            .when(cover, |n| n.pl(px(if source { 10. } else { 9. })).pr(px(3.)).gap(px(2.)).rounded(px(8.)))
            .bg(rgb(if cover || tags || epub { c.card } else { c.panel }))
            .when(epub, |n| n.pl(px(9.)).pr(px(2.)).gap(px(2.)).rounded(px(8.)))
            .when(tags, |n| n.pl(px(12.)).pr(px(2.)).gap(px(1.)).rounded(px(8.)))
            .min_h(px(if tags { (style::header_hit() + 2.).max(35.) } else if epub { epub::control_height() }
                else if source { interface::size(34.).max(34.) } else { style::header_hit() })).border_color(rgb(if active { c.accent } else { c.line }))
            .child(caption.flex_1()).child(icon("ChevronDown", 14., c.ink));
        if !enabled { return entry.opacity(0.5); }
        let menu = Menu::ToolChoice(kind);
        let field = click(entry, ("tool-choice", id), cx, move |s, w, cx| s.pop(menu, w, cx))
            .hover(move |n| n.border_color(rgb(c.accent)));
        div().min_w_0().flex_none().child(self.tool_select_input(field, menu, cx))
    }

    pub(super) fn tool_compact(&self) -> bool {
        self.width <= 1150. || self.height <= 760.
    }

    pub(super) fn file_toolbar(&self, state: FileActions, extra: Option<Div>, w: &Window, cx: &Context<Self>,
        handle: impl Fn(&mut Desk, usize, &mut Window, &mut Context<Desk>) + Copy + 'static) -> Div {
        let c = self.c;
        let compact = self.tool_compact();
        let tool = self.work.tools.current;
        let mut bar = row().w_full().flex_none().flex_wrap().py(px(if compact { 8. } else { 14. }))
            .px(px((self.width * 0.015).clamp(12., 24.))).gap(px(if compact { 5. } else { 7. }));
        let narrow = self.width <= 1160.;
        let back_key = shell::BarButton::Queue(8);
        let over = self.bar_hover.amount(back_key);
        let back = center().size(px(interface::row_height(28.)))
            .when(!tool.cbz(), |n| n.w(px(37.)).h(px(interface::row_height(30.))))
            .flex_none().rounded(px(7.))
            .bg(rgb(mix(c.panel, c.hover, over))).child(icon("ArrowLeft", 17., mix(c.muted, c.accent, over)));
        let back = self.bar_button(click(back, "tool-list", cx, Self::tool_back), back_key, cx);
        bar = bar.child(row().gap(px(if narrow { 4. } else { 10. })).min_w_0()
            .child(explain(back, if tool.cbz() { "파일 도구" } else { "도구 목록" }, c))
            .child(row().gap(px(8.)).min_w_0()
                .when(self.width > 880., |n| n.child(icon(tool.icon(), 20., c.accent)))
                .child(line(match tool {
                    Tool::Epub => epub::epub_label(tool.title()),
                    _ if tool.cbz() => tags::tag_label(tool.title()),
                    _ => tool.title(),
                }, if narrow { 14. } else { 18. }, interface::list_weight(700.), c.ink))))
            .children(extra).child(grow());
        if state.busy {
            for (name, title) in [("FolderPlus", "폴더 추가"), ("FilePlus2", "파일 추가")] {
                bar = bar.child(self.queue_button(name, title, false, QueuePlacement::Toolbar(w), None).opacity(0.4));
            }
        } else {
            bar = bar.child(self.add_work_buttons(QueuePlacement::Toolbar(w), cx));
        }
        let all = state.has_files && state.checked == state.eligible;
        let check = if all { "SquareCheck" } else if state.checked > 0 { "SquareMinus" } else { "Square" };
        for (i, (name, title, enabled)) in [
            (check, if all { "전체 해제" } else { "전체 체크" }, state.has_files),
            ("Trash2", "체크 삭제", state.checked > 0),
            ("X", "전체 비우기", state.has_files),
        ].into_iter().enumerate() {
            let enabled = !state.busy && enabled;
            let child = self.queue_button(name, title, false, QueuePlacement::Toolbar(w), enabled.then_some(i + 2));
            // A command can disable itself. Keep its position for the next
            // Tab without registering a disabled command or a new tab stop.
            let focus = self.work.tools.file_actions[i].clone().tab_stop(enabled);
            if !enabled {
                bar = bar.child(child.opacity(0.4).when(focus.is_focused(w) && !keyboard::is_passive(), |n| {
                    n.child(div().absolute().size_0().track_focus(&focus))
                }));
                continue;
            }
            let action = keyboard::click_with_focus(child, ("work-btn", i).into(), Some(&focus), cx,
                move |s, w, cx| handle(s, i, w, cx));
            bar = bar.child(self.queue_action(action, i, cx));
        }
        // The shared file toolbar precedes the content that replaces the catalog.
        self.drop_boundary(bar.child(div().absolute().size_0().track_focus(&self.work.from_catalog)))
    }

    pub(super) fn tool_empty(&self, title: &'static str, prompt: &'static str, note: &'static str,
        actions: bool, top: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let size = (self.height * 0.11).clamp(78., 105.);
        let mut content = col().items_center().flex_none().p(px(14.))
            .child(img(self.art.drop_illustration.clone()).size(px(size)).mb(px(12.)))
            .child(label(title, 16., interface::list_weight(690.), c.ink).whitespace_normal().text_center())
            .child(label(prompt, 13., 520., c.muted).whitespace_normal().text_center().mt(px(6.)));
        if actions && self.work.tools.current == Tool::Epub {
            let add = |name, title, primary| self.queue_button(name, title, primary, QueuePlacement::ToolEmpty, None).h(px(interface::row_height(30.)));
            content = content.child(row().gap(px(8.)).mt(px(14.))
                .child(click(add("FilePlus2", "파일 추가", true), "compact-add", cx, |s, w, cx| s.choose_work_files(false, w, cx))
                    .hover(move |v| v.bg(rgb(mix(c.accent, c.ink, 0.13)))))
                .child(button(add("FolderPlus", "폴더 추가", false), "compact-folder", c, cx, |s, w, cx| s.choose_work_files(true, w, cx))));
        } else if actions { content = content.child(self.add_work_buttons(QueuePlacement::ToolEmpty, cx).mt(px(14.))); }
        if !note.is_empty() { content = content.child(label(note, 11., 520., c.muted).mt(px(12.)).whitespace_normal().text_center()); }
        center().min_h_0().w_full().flex_1().when(top, |n| n.items_start())
            .child(crate::style::scroll::Area(div().id("file-tool-empty").max_h_full().overflow_y_scroll().child(content)))
    }
}
