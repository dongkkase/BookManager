use super::*;
use crate::style::{mix,outline_ring};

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
        let mut grid = col().px(px(layout.padding)).py(px(12.)).gap(px(8.)).opacity(0.12);
        for &key in Media::Comic.sections()[0].1 {
            let cell = || div().h(px(layout.field())).flex_1().border_1().border_color(rgb(c.line)).rounded(c.round(8.));
            grid = grid.child(row().w_full().flex_none().gap(px(6.))
                .child(line(Media::Comic.label(key), 12., 550., c.muted).w(px(layout.label)).text_right())
                .child(cell()).child(center().gap(px(14.)).w(px(54.)).child(icon("ArrowLeft", 14., c.accent))
                    .child(icon("ArrowRight", 14., c.accent))).child(cell()));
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
        if let Some((start, from, index)) = state.travel {
            let Some(top) = section_top(index) else { state.travel = None; return; };
            let target = (top - 8.).clamp(0., f32::from(handle.max_offset().y).max(0.));
            let reduced = cx.global::<settings::Motion>().reduced(cx);
            let t = if reduced { 1. } else { (start.elapsed().as_secs_f32() / 0.24).min(1.) };
            let y = from + (target - from) * (1. - (1. - t).powi(3));
            handle.set_offset(point(px(0.), px(-y)));
            if t >= 1. { state.travel = None; } else { cx.on_next_frame(w, |_, _, cx| cx.notify()); }
        }
        let count = self.work.queues[2].active.and_then(|i| self.work.queues[2].files.get(i))
            .map_or(0, |file| file.media().sections().len());
        if count != 0 {
            let threshold = -f32::from(handle.offset().y) + 90.;
            state.section = (0..count).rev().find(|&i| section_top(i).is_some_and(|y| y <= threshold)).unwrap_or(0);
        }
    }

    pub(crate) fn resize_metadata_field(&mut self, key: Key, bulk: bool, height: f32, cx: &mut Context<Self>) {
        if self.work.tab != Tab::Metadata || self.menu != Menu::None { return; }
        let state = &mut self.work.metadata;
        state.travel = None;
        state.field_heights.insert((key, bulk), height.max(28.));
        cx.notify();
    }

    fn metadata_input(&self, file: &Source, key: Key, id: usize, bulk: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = layout::Layout::new(self);
        let state = &self.work.metadata;
        let value = get(file.values(bulk), key);
        let active = state.editing.as_ref().filter(|e| e.bulk == bulk && e.key == key);
        let lines = input_lines(key);
        let height = if lines > 1 { state.multiline_height(key, bulk) } else { layout.field() };
        let select = lookup::options(file.media(), key);
        let open = select && self.menu == Menu::MetaPick && state.picking == Some((key,bulk));
        let numeric = rules::numeric(file.media(), key);
        let left = if numeric {
            let width = layout.input_width();
            (width - 62. - 8. * interface::size(13.) * 0.56).clamp(10., 62.)
        } else { 10. };
        let mut field = row().relative().w_full().min_w_0().pl(px(left)).pr(px(3.)).h(px(height))
            .rounded(c.round(7.)).border_1().bg(rgb(if bulk { mix(c.card, c.accent, 0.035) } else { c.card }))
            .border_color(rgb(if active.is_some() || open { c.accent } else { c.line }))
            .when(active.is_some() || open, |n|n.shadow(vec![outline_ring(c.tint,2.)]));
        let input = div().flex_1().min_w_0().overflow_hidden().pr(px(if numeric { 3. } else { 6. }))
            .font(interface::ui_font(400.)).text_size(px(interface::size(13.)));
        if open && lookup::searchable(key) {
            field = field.child(input.child(state.filter.clone()));
        } else if active.is_some() {
            field = field.child(input.child(state.field.clone()));
        } else {
            let caption = if select { lookup::option_label(key, value) } else { value };
            let text = if lines == 1 { line(caption.to_owned(), 13., 450., c.ink).when(numeric, |n| n.text_center()) }
                else { label(value.to_owned(), 13., 400., c.ink).whitespace_normal().line_height(px(text_step())) };
            let text = input.h(px(if lines > 1 { height - 12. } else { interface::size(19.) })).child(text);
            field = field.child(text);
        }
        if numeric {
            for (j, up) in [false, true].into_iter().enumerate() {
                let node = center().h(px(height - 6.)).w(px(28.)).flex_none().rounded(px(6.))
                    .child(icon(if up { "Plus" } else { "Minus" }, 15., c.muted));
                if rules::step(file.media(), key, value, up).is_none() {
                    field = field.child(node.opacity(0.48));
                } else {
                    field = field.child(button(node, ("meta-number", id * 2 + j), c, cx,
                        move |s,w,cx| s.metadata_step(key, bulk, up, w, cx)));
                }
            }
        } else if select {
            let searchable = lookup::searchable(key);
            let arrow = center().w(px(if searchable { 23. } else { 13. })).h(px(height - 6.)).flex_none()
                .child(icon("ChevronDown", 13., if searchable { c.muted } else { c.ink }));
            field = field.child(arrow);
            if open {
                let bounds = state.picks.anchor.clone();
                let id = cx.entity_id();
                field = field.child(canvas(move |r,w,_| {
                    if bounds.replace(Some(r)) != Some(r) { w.on_next_frame(move |_,cx| cx.notify(id)); }
                },|_,_,_,_|{}).absolute().inset_0().size_full());
                if searchable { return field; }
            }
            return div().w_full().child(click(field, ("meta-pick",id), cx, move |s,w,cx| {
                if open { s.dismiss_metadata_picker(false,w,cx); }
                else { s.metadata_picker(key,bulk,w,cx); }
            }).when(searchable, |n| n.cursor_text()));
        }
        let field = if active.is_some() { field } else {
            div().w_full().child(click(field, ("meta-edit", id), cx, move |s,w,cx| {
                s.edit_metadata(key,bulk,lines,w,cx);
                if !w.last_input_was_keyboard() {
                    s.work.metadata.field.update(cx,|input,cx|input.activate_at(w.mouse_position(),w,cx));
                }
            }).cursor_text())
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
            let node = center().size(px(26.)).rounded(px(6.)).bg(rgb(mix(c.panel,c.hover,self.bar_hover.amount(hover))))
                .child(icon(if to_bulk { "ArrowRight" } else { "ArrowLeft" }, 15., c.accent));
            let node = click(node, ("meta-copy", index * 2 + j), cx, move |s,w,cx| s.metadata_copy(key, to_bulk, w, cx));
            controls = controls.child(title_hint(self.bar_button(node,hover,cx), text, c));
        }
        controls
    }

    fn metadata_field(&self, file: &Source, key: Key, i: usize, cx: &Context<Self>) -> Div {
        if keywords::is_tag(key) { return self.keyword_fields(file, key, i, cx); }
        let c = self.c;
        let name = file.media().label(key);
        let layout = layout::Layout::new(self);
        let title = label(name, 12., 550., c.muted).whitespace_normal().line_height(px(interface::size(12.) * 1.42))
            .text_right().w(px(layout.label)).flex_none().when(long(key), |n| n.pt(px(7.)));
        let column = |bulk| {
            let id = i * 2 + usize::from(bulk);
            col().flex_1().min_w_0().when(long(key), |n| n.self_center()).child(self.metadata_input(file, key, id, bulk, cx))
        };
        row().w_full().flex_none().gap(px(6.)).when(long(key), |n| n.items_start().pb(px(3.)))
            .child(title).child(column(false))
            .child(self.metadata_copy_buttons(key, i, name, cx).when(long(key), |n| n.self_center()))
            .child(column(true))
    }

    pub(super) fn metadata_fields(&self, file: &Source, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = layout::Layout::new(self);
        let mut scroll = col().id("metadata-fields").overflow_y_scroll().size_full()
            .pl(px(layout.padding)).pr(px(layout.padding + 10.)).pt(px(12.)).pb(px(20.))
            .on_scroll(cx.listener(|s,_,_,_| s.work.metadata.travel = None));
        for (j, &(name, keys)) in file.media().sections().iter().enumerate() {
            let mut group = col().w_full().flex_none().gap(px(8.));
            if j != 0 {
                group = group.mt(px(16.)).border_t_1().border_color(rgb(c.line)).pt(px(15.))
                    .child(label(name, 13., interface::list_weight(680.), c.ink).mb(px(4.)));
            }
            if j == 0 && matches!(file.media(), Media::Book | Media::Text | Media::Audio) {
                if file.media() == Media::Text {
                    let note = "메타데이터는 앱 DB에, 표지는 TXT 전용 폴더에 저장됩니다. 내용이 같은 파일은 이름이나 경로가 바뀌어도 다시 추가하거나 스캔하면 연결됩니다.";
                    group = group.child(label(note, 11., 470., c.muted).whitespace_normal().line_height(px(interface::size(16.))));
                }
                group = group.child(self.artwork_row(file, cx));
            }
            for (i, &key) in keys.iter().enumerate() {
                if key == "tags" && lookup::pairs(file, key) { continue; }
                group = group.child(self.metadata_field(file, key, j * 100 + i, cx));
            }
            scroll = scroll.child(group);
        }
        self.scroll_region(scroll, &self.work.metadata.scroll, 16, cx)
    }
}
