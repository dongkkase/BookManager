use super::*;
use crate::style::mix;

// The editor spells out field names that the file list abbreviates.
pub(super) fn editor_label(media: Media, key: Key) -> Key {
    match (interface::current(), media, key) {
        (0, Media::Comic, "alternate_count") => "대체 시리즈\n전체 권수",
        (0, Media::Comic, "rating") => "커뮤니티 평점\n(0-10)",
        _ => field_name(media, key),
    }
}

pub(super) fn field_name(media: Media, key: Key) -> Key {
    match (interface::current(), media, key) {
        (1, Media::Comic, "volume") => "Volume",
        (1, Media::Comic, "number") => "Chapter",
        (1, Media::Comic, "cover_artist") => "Cover Artist",
        (1, Media::Comic, "story_arc") => "Story arc",
        (1, Media::Comic, "age_rating") => "Age Rating",
        (2, Media::Comic, "volume") => "巻数",
        (2, Media::Comic, "number") => "話数",
        (2, Media::Comic, "inker") => "インク",
        (2, Media::Comic, "colorist") => "カラー",
        (2, Media::Comic, "letterer") => "文字入れ",
        (2, Media::Comic, "cover_artist") => "表紙",
        (2, Media::Comic, "editor") => "編集",
        (2, Media::Comic, "age_rating") => "年齢制限",
        (2, Media::Comic | Media::Book | Media::Text | Media::Pdf, "writer") => "ストーリー",
        _ => interface::tr(media.label(key)),
    }
}

// The same tab can occupy different slots for a PDF, comic and book.
// The first field identifies it, except for the two variants of Other.
pub(super) fn section_id(keys: &[Key]) -> Key {
    match keys[0] {
        "age_rating" => "language",
        key => key,
    }
}

pub(super) fn long(k:Key)->bool {matches!(k,"summary"|"notes"|"review"|"scan_info"|"rights"|"web")}

pub(super) fn input_lines(key:Key) -> usize {
    if long(key) { 3 } else { 1 }
}

impl Editor {
    pub(super) fn multiline_height(&self, key: Key, bulk: bool) -> f32 {
        if key == "summary" { return self.summary[usize::from(bulk)].height; }
        self.field_heights.get(&(key, bulk)).copied().unwrap_or(86.).max(interface::size(28.).max(28.))
    }
}

fn text_step() -> f32 { interface::size(13.) * 1.45 }

// The summary expands independently in both columns. Measure it only when
// the draft, the font or the available column width changes.
#[derive(Default)]
pub(super) struct SummaryHeight {
    text: String,
    width: f32,
    step: f32,
    pub height: f32,
}

impl SummaryHeight {
    pub(super) fn measure(&mut self, value:&str, width:f32, cx:&App) {
        let step = text_step();
        if self.width == width && self.step == step && self.text == value { return; }
        self.text.clear();
        self.text.push_str(value);
        self.width = width;
        self.step = step;
        let available = px((width - 25.).max(1.));
        let mut wrapper = cx.text_system().line_wrapper(interface::ui_font(400.), px(interface::size(13.)));
        let lines:usize = value.split('\n').map(|line| {
            1 + wrapper.wrap_line(&[gpui::LineFragment::text(line)],available,gpui::IndentAdjustment::NoIndent).count()
        }).sum();
        self.height = (lines as f32 * step + 12.).round().max(80.);
    }
}

impl Desk {
    pub(super) fn metadata_no_file(&self, layout: layout::Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        // Match the 87% selection overlay without registering hidden controls.
        let mut grid = col().px(px(layout.padding)).py(px(12.)).gap(px(8.)).opacity(0.13);
        for &key in Media::Comic.sections()[0].1 {
            let cell = |bulk| {
                let mut field = row().h(px(layout.field())).flex_1().border_1().border_color(rgb(c.line))
                    .rounded(c.round(8.)).bg(rgb(if bulk { c.panel } else { c.card })).child(grow());
                if rules::numeric(Media::Comic, key) {
                    field = field.pr(px(2.));
                    for glyph in ["Minus", "Plus"] {
                        field = field.child(center().w(px(28.)).child(icon(glyph, 15., c.muted)));
                    }
                } else if lookup::options(Media::Comic, key) {
                    field = field.pr(px(9.)).child(icon("ChevronDown", 13., c.muted));
                }
                field
            };
            let mut copy = center().flex_none().gap(px(2.)).opacity(0.48);
            for glyph in ["ArrowLeft", "ArrowRight"] {
                copy = copy.child(center().w(px(26.)).h(px(interface::size(24.).max(26.))).rounded(px(6.)).bg(rgb(c.panel))
                    .child(icon(glyph, 14., c.accent)));
            }
            grid = grid.child(row().w_full().flex_none().gap(px(6.))
                .child(label(editor_label(Media::Comic, key), 12., 550., c.muted).whitespace_normal()
                    .line_height(px(interface::size(12.) * 1.42)).w(px(layout.label)).flex_none().text_right())
                .child(cell(false)).child(copy).child(cell(true)));
        }
        let note = "왼쪽 리스트에서 작업할 책을 선택해주세요.";
        let select = click(center().absolute().inset_0().child(label(note, 13., interface::list_weight(670.), c.ink)), "meta-select-prompt", cx,
            move |s,w,cx| {
                if s.automated {
                    s.message(note, cx);
                } else {
                    drop(w.prompt(PromptLevel::Info, interface::tr("안내"), Some(interface::tr(note)), &[interface::tr("확인")], cx));
                }
            });
        div().relative().min_h_0().flex_1().w_full().overflow_hidden().child(grid).child(select)
    }

    pub(crate) fn metadata_scroll(&mut self) -> ScrollHandle {
        self.work.metadata.travel = None;
        self.work.metadata.scroll.clone()
    }

    pub(super) fn update_metadata_scroll(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.metadata;
        if self.work.tab != Tab::Metadata { state.travel = None; return; }
        let handle = &state.scroll;
        if handle.bounds().size.height <= px(0.) { state.travel = None; return; }
        let section_top = |i| handle.bounds_for_item(i).map(|bounds| f32::from(bounds.top() - handle.bounds().top()));
        // Chromium anchors visible rows as the newly mounted Summary shrinks
        // from the default textarea height or grows to fit its contents.
        if std::mem::take(&mut state.align_summary) && state.travel.is_none()
            && let Some(next) = section_top(1) {
            let height = state.summary[0].height.max(state.summary[1].height);
            let delta = height - 86.;
            let top = -f32::from(handle.offset().y);
            if top >= next - 16. - delta {
                let target = (top + delta).clamp(0., f32::from(handle.max_offset().y).max(0.));
                handle.set_offset(point(px(0.), px(-target)));
            }
        }
        if let Some((start, from, index)) = state.travel {
            let Some(top) = section_top(index) else { state.travel = None; return; };
            let target = (top - 8.).clamp(0., f32::from(handle.max_offset().y).max(0.));
            let reduced = cx.global::<settings::Motion>().reduced(cx);
            let t = if reduced { 1. } else { (start.elapsed().as_secs_f32() / 0.24).min(1.) };
            let y = from + (target - from) * (1. - (1. - t).powi(3));
            handle.set_offset(point(px(0.), px(-y)));
            if t >= 1. { state.travel = None; } else { cx.on_next_frame(w, |_, _, cx| cx.notify()); }
        }
        // The section button changes on a scroll event. If swapping formats
        // leaves scrollTop unchanged, the selected tab keeps its identity.
        let queue = &self.work.queues[2];
        if state.section_offset != handle.offset().y
            && let Some(file) = queue.active.and_then(|i| queue.files.get(i)) {
            state.section_offset = handle.offset().y;
            let sections = file.media().sections();
            let threshold = -f32::from(state.section_offset) + 90.;
            let index = (0..sections.len()).rev().find(|&i| section_top(i).is_some_and(|y| y <= threshold)).unwrap_or(0);
            state.section = section_id(sections[index].1);
        }
    }

    pub(crate) fn resize_metadata_field(&mut self, key: Key, bulk: bool, height: f32, cx: &mut Context<Self>) {
        if self.work.tab != Tab::Metadata || self.menu != Menu::None { return; }
        let state = &mut self.work.metadata;
        state.travel = None;
        state.field_heights.insert((key, bulk), height.max(28.));
        cx.notify();
    }

    fn metadata_input(&self, file: &Source, key: Key, id: usize, bulk: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = layout::Layout::new(self);
        let state = &self.work.metadata;
        let value = get(file.values(bulk), key);
        let active = state.editing.as_ref().filter(|e| e.bulk == bulk && e.key == key);
        let lines = input_lines(key);
        let height = if lines > 1 { state.multiline_height(key, bulk) } else { layout.field() };
        let select = lookup::options(file.media(), key);
        let open = select && state.picking == Some((key,bulk))
            && (self.menu == Menu::MetaPick || state.picks.collapsed.is_some());
        let fixed = select && !lookup::searchable(key);
        let focused = active.is_some() || open || fixed && keyboard::was_focused(("meta-pick", id), w);
        let numeric = rules::numeric(file.media(), key);
        let left = if numeric {
            let width = layout.input_width();
            (width - 62. - 8. * interface::size(13.) * 0.56).clamp(10., 62.)
        } else if fixed { 14. } else { 10. };
        let mut field = row().relative().w_full().min_w_0().pl(px(left)).pr(px(if fixed { 1. } else { 3. })).h(px(height))
            .rounded(c.round(7.)).border_1().bg(rgb(if bulk { mix(c.card, c.accent, 0.035) } else { c.card }))
            .border_color(rgb(if focused { c.accent } else { c.line }))
            .when(focused, |n| n.child(div().absolute().inset(px(-5.))
                .rounded(c.round(7.) + px(4.)).border_2().border_color(rgb(c.tint))));
        let input = div().flex_1().min_w_0().overflow_hidden().pr(px(if numeric { 3. } else { 6. }))
            .font(interface::ui_font(400.)).text_size(px(interface::size(13.)));
        if open && lookup::searchable(key) {
            field = field.child(TextInput::padded(&state.filter, input.flex().items_center().h_full()));
        } else if active.is_some() {
            field = if lines == 1 {
                field.child(TextInput::padded(&state.field, input.flex().items_center().h_full()))
            } else {
                field.child(input.child(state.field.clone()))
            };
        } else {
            let caption = if select { lookup::option_label(key, value) } else { value };
            let text = if lines == 1 { line(caption.to_owned(), 13., 450., c.ink).when(numeric, |n| n.text_center()) }
                else { label(value.to_owned(), 13., 400., c.ink).whitespace_normal().line_height(px(text_step())) };
            let text = input.h(px(if lines > 1 { height - 12. } else { interface::size(19.) })).child(text);
            field = field.child(text);
        }
        if numeric {
            for (j, up) in [false, true].into_iter().enumerate() {
                let index = id * 2 + j;
                let hover = shell::BarButton::Metadata("step", index);
                let enabled = rules::step(file.media(), key, value, up).is_some();
                let amount = if enabled { self.bar_hover.amount(hover) } else { 0. };
                let node = center().h(px((height - 6.).max(interface::size(24.)))).w(px(28.)).flex_none().rounded(px(6.))
                    .bg(rgba((c.hover << 8) | (255. * amount).round() as u32))
                    .child(icon(if up { "Plus" } else { "Minus" }, 15., mix(c.muted, c.accent, amount)));
                let node = node.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
                if enabled {
                    let step = click(node, ("meta-number", index), cx, move |s,w,cx| {
                        s.metadata_step(key, bulk, up, w, cx);
                    });
                    field = field.child(self.bar_button(step, hover, cx));
                } else {
                    field = field.child(node.opacity(0.48).cursor(CursorStyle::Arrow));
                }
            }
        } else if select {
            if fixed {
                let trigger = dropdown::Trigger::Field { id, key, bulk };
                return div().w_full().child(trigger.control(field.child(dropdown::arrow(c.ink)), cx));
            }
            let arrow = center().w(px(23.)).h(px(height - 6.)).flex_none().child(icon("ChevronDown", 13., c.muted));
            field = field.child(arrow);
            if open {
                let bounds = state.picks.anchor.clone();
                let scroll = state.scroll.clone();
                let id = cx.entity_id();
                field = field.child(canvas(move |mut r,w,_| {
                    // Store the field in form coordinates. The popup renders
                    // before this frame's layout has measured the field.
                    r.origin -= scroll.offset();
                    if bounds.replace(Some(r)) != Some(r) { w.on_next_frame(move |_,cx| cx.notify(id)); }
                },|_,_,_,_|{}).absolute().inset_0().size_full());
                return field;
            }
            return div().w_full().child(keyboard::inline_input(field, ("meta-pick", id), &state.filter, cx, move |s,w,cx| {
                s.metadata_picker(key,bulk,w,cx);
            }));
        }
        let field = if active.is_some() { field } else {
            div().w_full().child(keyboard::inline_input(field, ("meta-edit", id), &state.field, cx, move |s,w,cx| {
                s.edit_metadata(key,bulk,lines,w,cx);
            }))
        };
        if lines == 1 || key == "summary" { return field; }
        let grip = crate::controls::textarea_grip(c, move |y| Drag::MetadataField(key, bulk, y, height), cx);
        div().relative().w_full().child(field).child(grip)
    }

    pub(super) fn metadata_copy_buttons(&self, key: Key, index: usize, title: Key, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut controls = row().gap(px(2.)).flex_none().w(px(54.));
        for (j, to_bulk) in [false, true].into_iter().enumerate() {
            let action = if to_bulk { "원본 값을 일괄 편집으로 복사" } else { "일괄 편집 값을 원본으로 복사" };
            let text = format!("{}: {}", interface::tr(title), interface::tr(action));
            let hover = shell::BarButton::Metadata("copy", index * 2 + j);
            let node = center().w(px(26.)).h(px(interface::size(24.).max(26.))).rounded(px(6.)).bg(rgb(mix(c.panel,c.hover,self.bar_hover.amount(hover))))
                .child(icon(if to_bulk { "ArrowRight" } else { "ArrowLeft" }, 14., c.accent));
            let node = click(node, ("meta-copy", index * 2 + j), cx, move |s,w,cx| s.metadata_copy(key, to_bulk, w, cx));
            controls = controls.child(title_hint(self.bar_button(node,hover,cx), text, c));
        }
        controls
    }

    fn metadata_field(&self, file: &Source, key: Key, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let name = editor_label(file.media(), key);
        let layout = layout::Layout::new(self);
        let title = label(name, 12., 550., c.muted).whitespace_normal().line_height(px(interface::size(12.) * 1.42))
            .text_right().w(px(layout.label)).flex_none().when(long(key), |n| n.pt(px(7.)));
        let column = |bulk| {
            let id = i * 2 + usize::from(bulk);
            // An inline textarea leaves space below its baseline. The copy
            // buttons are centered on the full grid row, including this space.
            col().flex_1().min_w_0().when(long(key), |n| n.self_center().pb(px((interface::size(12.) * 0.25).round())))
                .child(self.metadata_input(file, key, id, bulk, w, cx))
        };
        row().w_full().flex_none().gap(px(6.)).when(long(key), |n| n.items_start())
            .child(title).child(column(false))
            .child(self.metadata_copy_buttons(key, i, field_name(file.media(), key), cx).when(long(key), |n| n.self_center()))
            .child(column(true))
    }

    pub(super) fn metadata_fields(&self, file: &Source, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = layout::Layout::new(self);
        let mut after_tags = false;
        let mut scroll = col().id("metadata-fields").overflow_y_scroll().size_full()
            .pl(px(layout.padding)).pr(px(layout.padding + 10.)).pt(px(12.)).pb(px(20.))
            .on_scroll(cx.listener(|s,_,_,_| s.work.metadata.travel = None));
        for (j, &(name, keys)) in file.media().sections().iter().enumerate() {
            let mut group = col().w_full().flex_none().gap(px(8.));
            if j != 0 {
                // The last tag editor's 20px margin collapses with the
                // following heading's 16px margin.
                group = group.mt(px(if after_tags { 8. } else { 16. })).border_t_1().border_color(rgb(c.line)).pt(px(15.))
                    .child(label(name, 13., interface::list_weight(680.), c.ink).mb(px(4.)));
            }
            if j == 0 && matches!(file.media(), Media::Book | Media::Text | Media::Audio) {
                if file.media() == Media::Text {
                    let note = "메타데이터는 앱 DB에, 표지는 TXT 전용 폴더에 저장됩니다. 내용이 같은 파일은 이름이나 경로가 바뀌어도 다시 추가하거나 스캔하면 연결됩니다.";
                    group = group.child(label(note, 11., 470., c.muted).whitespace_normal().line_height(px(interface::size(16.))));
                }
                group = group.child(self.artwork_row(file, w, cx));
            }
            for (i, &key) in keys.iter().enumerate() {
                if key == "tags" && lookup::pairs(file, key) { continue; }
                after_tags = keywords::is_tag(key);
                let index = j * 100 + i;
                group = group.child(if after_tags {
                    self.keyword_fields(file, key, index, w, cx)
                } else {
                    self.metadata_field(file, key, index, w, cx)
                });
            }
            scroll = scroll.child(group);
        }
        self.scroll_region(scroll, &self.work.metadata.scroll, 16, cx)
    }
}
