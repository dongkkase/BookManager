use super::*;
use crate::{shell::Strip, style::mix};

pub(super) const PATTERNS: [&str; 5] = [
    "기본 숫자 패딩 (000, 001...)", "영문 도서 스타일 (Cover, Page_001...)", "압축파일명 동기화 (파일명_000...)",
    "압축파일명 + 도서 (파일명_Cover...) - 추천", "사용자 정의 (직접입력_000...)",
];

#[derive(Clone)]
struct DragPage {
    file: usize,
    row: usize,
    offset: usize,
    member: usize,
    revision: u64,
    owner: WeakEntity<Desk>,
}

impl DragPage {
    fn current(&self, desk: &Desk) -> bool {
        let q = &desk.work.queues[1];
        desk.work.tab == Tab::Renamer && q.active == Some(self.file) && q.revision == self.revision
            && q.files.get(self.file).and_then(|f| f.pages.rows.get(self.row)).is_some_and(|page| page.member == self.member)
    }

    fn scroll_step(scroll: &ScrollHandle, pointer: Point<Pixels>, elapsed: f32) -> Option<Point<Pixels>> {
        let area = scroll.bounds();
        if !area.contains(&pointer) { return None; }
        let edge = (f32::from(area.size.height) / 5.).min(24.);
        if edge <= 0. { return None; }
        let speed = |distance: Pixels| (1. - f32::from(distance) / edge).max(0.);
        let direction = speed(pointer.y - area.top()) - speed(area.bottom() - pointer.y);
        let old = scroll.offset();
        let y = (old.y + px(direction * 780. * elapsed)).clamp(-scroll.max_offset().y, px(0.));
        (y != old.y).then_some(point(old.x, y))
    }
}

impl Render for DragPage {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else { return div(); };
        let desk = owner.read(cx);
        if !self.current(desk) { return div(); }
        let scroll = desk.archive_scroll(21);
        let width = scroll.bounds().size.width;
        let row = desk.page_drag_preview(self, w).w(width).opacity(0.65);
        // Keep scrolling while the pointer stays at the edge, even without mouse moves.
        // The callback belongs to the drag view so releasing the button ends it.
        if Self::scroll_step(&scroll, w.mouse_position(), 0.016).is_some() {
            let previous = Instant::now();
            cx.on_next_frame(w, move |drag, w, cx| {
                let elapsed = previous.elapsed().as_secs_f32().clamp(0.001, 0.032);
                if cx.has_active_drag() && drag.current(owner.read(cx))
                    && let Some(offset) = Self::scroll_step(&scroll, w.mouse_position(), elapsed)
                {
                    scroll.set_offset(offset);
                    cx.notify();
                    App::notify(cx, owner.entity_id());
                }
            });
        }
        row
    }
}

fn cell(width: f32) -> Div {
    center().h_full().w(relative(width)).min_w_0().overflow_hidden().px(px(8.))
}

fn badge(text: String, warning: bool, c: Colors) -> Div {
    let ink = if warning { c.gold } else { c.accent };
    let fill = if warning { mix(c.card, c.gold, 0.12) } else { c.tint };
    center().flex_none().px(px(6.)).h(px(interface::size(18.))).bg(rgb(fill)).rounded(px(5.))
        .child(label(text, 11., interface::list_weight(650.), ink))
}

fn format_badge(text: String, webp: bool, c: Colors, w: &Window) -> Div {
    let ink = if webp { c.accent } else { c.gold };
    let fill = if webp { c.tint } else { mix(c.card, c.gold, 0.1) };
    let weight = if cfg!(target_os = "macos") && interface::uses_bundled_face() { 600. } else { 900. };
    let face = Lettering::workspace(10., weight, ink);
    center().flex_none().min_w(px(34.)).h(px(16.))
        .px(px(6.)).border_1().border_color(rgb(c.edge)).rounded(px(3.)).bg(rgb(fill))
        .child(shaped_caption(face.shape(&text, w), face.size))
}

fn heading(c: Colors) -> Div {
    row().w_full().flex_none().px(px(14.)).gap(px(9.)).min_h(px(47.))
        .border_b_1().border_color(rgb(c.line))
}

pub(super) fn header_height() -> f32 {
    (interface::size(28.) + 4.).max(34.)
}

fn header(c: Colors, w: &Window) -> Div {
    // GPUI aligns each line to device pixels. Keep the CSS height of a wrapped two-line header.
    let line = px(interface::size(12.) * 1.18);
    let padding = px(4.) + (w.pixel_snap(line * 2.) * 0.5 - w.pixel_snap(line));
    row().w_full().min_h(px(header_height())).py(padding).flex_none()
        .bg(rgb(c.soft)).border_b_1().border_color(rgb(c.line))
}

fn heading_cell(width: f32) -> Div {
    center().w(relative(width)).min_w_0().px(px(4.))
}

fn delete_label() -> &'static str {
    if interface::current() == 1 { "Delete" } else { "삭제" }
}

pub(super) fn row_height(compact: bool) -> f32 {
    if compact { (interface::size(28.) + 4.).max(32.) } else { (interface::size(28.) + 8.).max(40.) }
}

fn page_field(compact: bool, deleted: bool, invalid: bool, editing: bool, c: Colors) -> Div {
    let height = if compact { interface::size(24.).max(26.) } else { interface::size(28.).max(29.) };
    row().w_full().h(px(height)).px(px(9.)).pb(px(2.)).rounded(px(7.)).border_1()
        .when(!deleted, |n| n.bg(rgb(c.bg)))
        .border_color(rgb(if invalid { c.danger } else if editing { c.accent } else { c.line }))
}

fn original_name(text: String, size: f32, ink: u32, deleted: bool, w: &Window) -> Div {
    let face = Lettering::workspace(size, 510., ink);
    face.breadcrumb(text, w).relative().when(deleted, |n| {
        n.child(div().absolute().left_0().w_full().top(relative(0.5))
            .h(px((face.size / 16.).max(1.))).bg(rgb(ink)))
    })
}

// A text box clips the value at the padding edge, including partial glyphs.
// Only the static original filename in the preceding cell uses an ellipsis.
fn inactive_name(name: &str, size: f32, ink: u32, w: &Window) -> Div {
    let face = Lettering::workspace(size, 510., ink);
    div().w_full().min_w_0().overflow_hidden()
        .child(shaped_caption(Lettering::localize_field(face.shape(name, w)), leading(face.size, 1.32)))
}

fn page_moves(i: usize, last: usize) -> [(&'static str, usize); 4] {
    [("ArrowUpToLine", 0), ("ChevronUp", i.saturating_sub(1)), ("ChevronDown", (i + 1).min(last)), ("ArrowDownToLine", last)]
}

fn page_move_icon(symbol: &'static str, t: f32, c: Colors) -> Div {
    center().size(px(interface::size(24.).max(27.))).rounded(px(6.))
        .bg(rgba((c.hover << 8) | (255. * t).round() as u32))
        .child(icon(symbol, 15., mix(c.muted, c.accent, t)))
}

fn check(on: bool, c: Colors) -> Div {
    center().flex_none().group("checkbox-label").child(style::native_checkbox(interface::size(15.), on, c))
}

fn inline_check(width: f32) -> Div {
    // The standalone checkboxes sit on the text baseline. The checkbox
    // inside the filename flex row remains vertically centered.
    cell(width).pb(px(interface::size(12.) * 0.23))
}

fn record(selected: bool, compact: bool, hover: f32, c: Colors) -> Div {
    row().relative().h(px(row_height(compact))).w_full().border_b_1().border_color(rgb(c.line))
        .bg(if selected { rgb(c.tint) } else { c.surface(mix(c.card, c.hover, hover)) })
        .when(selected, |n| n.child(div().absolute().top_0().left_0().w(px(3.)).h_full().bg(rgb(c.accent))))
}

pub(super) fn flag(text:&str,on:bool,c:Colors)->Div {
    row().group("checkbox-label").min_h(px(interface::size(28.).max(30.))).gap(px(8.)).rounded(c.round(6.)).flex_none()
        .child(style::native_checkbox(interface::size(15.), on, c))
        .child(label(interface::tr(text).to_owned(), 12., 600., c.ink).whitespace_normal())
}

fn shell(c: Colors) -> Div {
    col().w_full().overflow_hidden().rounded(c.card_radius()).border_1()
        .border_color(rgb(c.line)).bg(c.surface(c.card))
}

impl Desk {
    fn preview_column(&self) -> Div {
        let q = &self.work.queues[1];
        let file = q.active.and_then(|n| q.files.get(n));
        let c = self.c;
        let compact = self.width <= 1200. || self.height <= 810.;
        let mut left = shell(c).h_full().flex_none().w(relative(0.21)).min_w(px(190.)).max_w(px(340.)).p(px(12.));
        for (i, (symbol, text)) in [("BookOpen", "표지 미리보기"), ("ImageOutline", "내부 파일 미리보기")].into_iter().enumerate() {
            let preview = self.archive_preview(i);
            let mut caption = center().w_full().gap(px(6.)).mt(px(8.)).flex_none();
            let size = if compact { 11. } else { 12. };
            let mut target = String::new();
            if let Some(f) = file {
                if i == 0 {
                    target = f.path.to_string_lossy().into_owned();
                    caption = caption.child(line(filename(&f.path), size, 500., c.muted));
                } else if let Some(p) = f.pages.rows.get(f.pages.active) {
                    target = f.members[p.member].name.clone();
                    caption = caption.child(line(pages::base(&target).to_owned(), size, 500., c.muted))
                        .child(label(format!("· {} / {}", f.pages.active + 1, f.pages.rows.len()), size, 500., c.muted).flex_none());
                }
            }
            if i > 0 {
                left = left.child(div().h(px(1.)).flex_none().mx(px(-12.)).mt(px(10.)).mb(px(9.)).bg(rgb(c.line)));
            }
            let mut frame = center().flex_1().min_h_0().max_h(px(300.)).w_full().overflow_hidden().bg(rgb(c.soft))
                .rounded(px(9.)).p(px(if compact { 5. } else { 12. }));
            if let Some(picture) = preview.picture() {
                frame = frame.child(picture);
            } else {
                frame = frame.child(div().relative().h_full().aspect_ratio(0.75).max_w_full()
                    .rounded(px(6.)).bg(shelves::placeholder::surface(c))
                    .when_some(self.placeholders.picture(false), |n, picture| {
                        n.child(img(picture).absolute().size_full().object_fit(ObjectFit::Contain))
                    }));
            }
            let title = center().flex_none().w_full().gap(px(6.)).mt(px(2.)).mb(px(9.))
                .child(icon(symbol, 15., c.accent)).child(line(text, 13., interface::list_weight(640.), c.ink));
            #[cfg(feature = "visual-checks")]
            let frame = {
                let size = self.work.previews[i].rendered_size.clone();
                frame.on_children_prepainted(move |children, _, _| {
                    if let Some(child) = children.first() {
                        size.set([child.size.width, child.size.height].map(f32::from));
                    }
                })
            };
            left = left.child(title).child(frame)
                .child(title_hint(caption.id(("preview-caption", i)), target, c));
        }
        left
    }

    fn rename_options(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let editor = &self.work.rename;
        let opts = &editor.opts;
        let compact = self.width <= 1200. || self.height <= 810.;
        let selected = self.menu == Menu::ArchivePattern;
        let mut bar = row().w_full().flex_wrap().py(px(if compact { 7. } else { 11. }))
            .px(px(15.)).gap(px(if compact { 6. } else { 10. })).flex_none().bg(c.surface(c.card))
            .border_1().border_color(rgb(c.line)).rounded(c.card_radius())
            .child(label("파일명 패턴", 13., interface::list_weight(620.), c.ink).flex_none()
                .id("rename-pattern-label").when(!opts.keep, |n| n.on_click(cx.listener(|s, _, w, cx| {
                    s.click_pattern_label(w, cx);
                }))));
        let field = || outline(c).h(px(interface::size(28.).max(32.))).justify_start();
        let pattern_width = if compact { (self.width * 0.26).min(280.) } else { interface::size(299.).min(self.width * 0.32).max(224.) };
        let key = shell::BarButton::Archive("rename-pattern", 0);
        let hover = if selected { 1. } else if opts.keep { 0. } else { self.bar_hover.amount(key) };
        let pattern_face = Lettering::listing(if compact { 12. } else { 12.5 }, 600., mix(c.ink, c.accent, hover));
        let pattern_title = pattern_face.truncate(interface::tr(PATTERNS[opts.pattern]), px(pattern_width.max(170.) - 43.), w);
        let pattern = field().w(px(pattern_width.max(170.))).px(px(11.)).gap(px(5.))
            .h(px(interface::size(28.).max(34.)))
            .bg(rgb(mix(c.card, c.tint, hover))).border_color(rgb(mix(c.line, c.accent, hover)))
            .child(shaped_caption(pattern_title, pattern_face.size).flex_1())
            .child(icon("ChevronDown", 14., mix(c.muted, c.accent, hover)));
        if opts.keep { bar = bar.child(pattern.opacity(0.5)); }
        else {
            let pattern = click(pattern, "rename-pattern", cx, |s, w, cx| s.pop(Menu::ArchivePattern, w, cx));
            bar = bar.child(self.bar_button(pattern, key, cx));
        }
        let ring = |radius| div().absolute().inset(px(-3.)).rounded(px(radius)).border_2().border_color(rgb(c.accent));
        let mut custom = field().min_w(px(94.)).w(px(if compact { 120. } else { 212. })).px(px(9.)).pb(px(2.));
        if !opts.keep && opts.pattern == 4 && matches!(editor.editing, Some(Edit::Custom)) {
            let input = custom.relative().child(ring(11.))
                .font(interface::ui_font(500.)).text_size(px(interface::size(13.)));
            bar = bar.child(TextInput::padded(&editor.input, input));
        } else {
            custom = custom.child(if opts.custom.is_empty() { line("사용자 정의", 13., 500., c.muted) }
                else { line(opts.custom.clone(), 13., 500., c.ink) });
            if opts.keep || opts.pattern != 4 { bar = bar.child(custom.opacity(0.5)); }
            else {
                bar = bar.child(click(custom, "archive-custom", cx, |s, w, cx| {
                    s.focus_custom_pattern(w, cx);
                    s.place_renamer_caret(w, cx);
                }).cursor_text());
            }
        }
        let focus_steps = keyboard::was_focused(("rename-step", 0usize), w)
            || keyboard::was_focused(("rename-step", 1usize), w) || matches!(editor.editing, Some(Edit::Start));
        let step = |name: &'static str, up: bool| {
            let key = shell::BarButton::Archive("rename-step", usize::from(up));
            let t = self.bar_hover.amount(key);
            let node = center().w(px(interface::size(26.).max(27.))).h(px(interface::size(24.).max(27.)))
                .flex_none().rounded(px(6.))
                .bg(rgba((c.tint << 8) | (255. * t).round() as u32)).child(icon(name, 15., mix(c.muted, c.accent, t)));
            if opts.keep || (if up { opts.start >= 999999 } else { opts.start == 0 }) {
                // When a step reaches its limit it disappears from the tab
                // order. Keep its position for the very next Tab or Shift+Tab.
                let mut step = div().child(node.opacity(0.45));
                if !opts.keep && let Some(position) = &self.keys.rename_step_return && position.is_focused(w) {
                    step = step.track_focus(position);
                }
                return step;
            }
            let step = click(node, ("rename-step", usize::from(up)), cx, move |s, _, _| {
                s.work.rename.start_display.clear();
                let n = &mut s.work.rename.opts.start;
                *n = if up { (*n + 1).min(999999) } else { n.saturating_sub(1) };
                s.work.queues[1].regenerate_page_names();
                s.work.rename.editing = None;
            });
            div().child(self.bar_button(step, key, cx))
        };
        let mut control = field().relative().when(focus_steps, |n| n.child(ring(10.))).gap(px(0.)).px(px(1.)).child(step("Minus", false));
        let digit_width = f32::from(Lettering::workspace(13., 500., c.ink).shape("0", w).width);
        let cell = center().h_full().w(px((digit_width * 6. + 8.).max(51.))).px(px(2.)).pb(px(2.));
        if !opts.keep && matches!(editor.editing, Some(Edit::Start)) {
            let input = cell.relative().child(ring(9.)).font(interface::ui_font(interface::list_weight(620.)))
                .text_size(px(interface::size(13.)));
            control = control.child(TextInput::padded(&editor.input, input));
        } else {
            let cell = cell.child(label(editor.start_text(), 13., interface::list_weight(620.), c.ink));
            control = if opts.keep { control.child(cell) } else {
                control.child(click(cell, "archive-start", cx, |s, w, cx| {
                    s.start_edit(Edit::Start, &s.work.rename.start_text(), w, cx);
                    s.place_renamer_caret(w, cx);
                }).cursor_text())
            };
        }
        let keep = row().group("checkbox-label").gap(px(6.)).flex_none().ml(px(12.))
            .child(style::native_checkbox(interface::size(15.), opts.keep, c))
            .child(label("내부 파일명 유지", 13., 500., c.ink));
        bar.child(row().flex_none().ml_auto().gap(px(8.))
            .child(label("시작 번호", 13., interface::list_weight(620.), c.ink)
                .id("archive-start-label").when(!opts.keep, |n| n.on_click(cx.listener(|s, _, w, cx| {
                    s.click_start_label(w, cx);
                }))))
            .child(control.child(step("Plus", true)).when(opts.keep, |n| n.opacity(0.5))))
            .child(click(keep, "rename-keep", cx, |s, w, cx| {
                s.work.rename.opts.keep = !s.work.rename.opts.keep;
                s.work.queues[1].regenerate_page_names();
                s.work.rename.editing = None;
                if !s.work.rename.opts.keep && s.work.rename.opts.pattern == 4 {
                    s.focus_custom_pattern(w, cx);
                } else {
                    s.focus_archive_control("rename-keep", w, cx);
                }
            }))
    }

    pub(crate) fn renamer_strip(&self, inner: bool) -> ScrollHandle {
        self.work.rename.horizontal[usize::from(inner)].clone()
    }

    fn table_view(&self, inner: bool, head: Div, rows: impl IntoElement, cx: &Context<Self>) -> Div {
        let strip = if inner { Strip::ArchivePages } else { Strip::ArchiveFiles };
        let index = if inner { 21 } else { 20 };
        let scroll = self.archive_scroll(index);
        let geometry = |s: &ScrollHandle| (s.bounds().size.height, s.max_offset().y, s.offset().y);
        let (height, extent, offset) = geometry(&scroll);
        let check = scroll.clone();
        let entity = cx.entity_id();
        let width = interface::size(if self.width <= 1200. || self.height <= 810. { 483. } else { 525. }).max(714.);
        let table = col().w_full().min_w(px(width)).h_full().flex_none()
            .child(head).child(div().w_full().flex_1().min_h_0().child(rows));
        let content = col().size_full().id(("renamer-table", index)).child(table);
        let mut frame = col().relative().flex_1().min_h_0().overflow_hidden()
            .on_children_prepainted(move |_, w, _| {
                if geometry(&check) != (height, extent, offset) { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        if extent > px(0.) {
            // The sticky header belongs to the table scrollbar's viewport.
            let h = f32::from(self.renamer_strip(inner).bounds().size.height.max(height));
            frame = frame.pr(px(10.)).child(self.scroll_thumb(&scroll, h, index, cx));
        }
        let editor = &self.work.rename;
        frame.track_focus(&editor.tables[usize::from(inner)])
            .child(self.horizontal_strip(strip, content, cx).flex_1().min_h_0().overflow_hidden())
            .when(editor.show_focus && editor.inside == inner && editor.field.is_none(), |n| {
                let header = (scroll.bounds().top() - self.renamer_strip(inner).bounds().top()).max(px(0.));
                let radius = (self.c.card_radius() - px(1.)).max(px(0.));
                let accent = rgb(self.c.accent);
                // The sticky header covers the outline except in the scrollbar gutter.
                n.child(div().absolute().inset_0().top(header).border_l_2().border_b_2().border_r_2()
                    .rounded_b(radius).border_color(accent))
                    .when(extent > px(0.), |n| n.child(div().absolute().top_0().right_0().w(px(10.)).h(header)
                        .border_t_2().border_r_2().border_color(accent)))
            })
    }

    fn archive_row(&self, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let q = &self.work.queues[1];
        let f = &q.files[i];
        let selected = q.active == Some(i);
        let c = self.c;
        let opts = &self.work.rename.opts;
        let pages = &f.pages;
        let compact = self.width <= 1200. || self.height <= 810.;
        let size = if compact { 11.5 } else { 12.5 };
        let ink = if selected { c.accent } else { c.ink };
        let focus = |node, field| self.work.rename.focused_cell(node, field, i, c);
        let checkbox = click(focus(check(f.checked, c), Field::Check), ("archive-check", i), cx, move |s, w, cx| {
            s.select_renamer_field(false, i, Field::Check, w, cx);
            s.activate_renamer_field(w, cx);
        }).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let title = Lettering::workspace(size, 510., ink).breadcrumb(filename(&f.path), w).id(("archive-filename", i));
        let title = if self.menu == Menu::None { title_hint(title, filename(&f.path), c) } else { title };
        let mut name = cell(0.32).justify_start().gap(px(if compact { 5. } else { 8. }))
            .child(checkbox).child(icon("FileArchive", 15., if selected { c.accent } else { c.muted }))
            .child(title);
        let format = opts.target(&f.path) != f.path;
        if format || opts.webp {
            let mut badges = row().gap(px(4.)).ml_auto().flex_none();
            let mut hint = Vec::new();
            if format {
                let target = opts.format.to_ascii_uppercase();
                let text = format!("{} → {target}", intake::ext(&f.path).to_ascii_uppercase());
                badges = badges.child(format_badge(text, false, c, w));
                hint.push(target);
            }
            if opts.webp {
                hint.push("WEBP".to_owned());
                badges = badges.child(format_badge("WEBP".to_owned(), true, c, w));
            }
            name = name.child(title_hint(badges.id(("archive-formats", i)), hint.join("+"), c));
        }
        let option = |strip: bool, on: bool| {
            let width = if strip { 0.09 } else { 0.14 };
            let field = if strip { Field::Strip } else { Field::Optimize };
            let input = click(focus(check(on, c), field), ("archive-option", i*2 + usize::from(strip)), cx,
                move |s, w, cx| {
                    s.select_renamer_field(false, i, field, w, cx);
                    s.activate_renamer_field(w, cx);
                }).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            inline_check(width).child(input)
        };
        let delete = shell::BarButton::Archive("archive-remove", i);
        let amount = self.bar_hover.amount(delete);
        let remove = center().size(px(interface::size(24.).max(27.))).rounded(px(4.))
            .bg(rgba((c.danger << 8) | (26. * amount).round() as u32))
            .child(icon("Trash2", 15., c.danger));
        let remove = click(focus(remove, Field::Remove), ("archive-remove", i), cx, move |s, w, cx| s.remove_source(i, w, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let gaps = cell(0.14).id(("archive-missing", i)).when(!pages.gaps.is_empty(), |n| {
            let color = if selected { c.accent } else { c.gold };
            let face = Lettering::workspace(size, 510., color);
            // Shape only a cell's worth of digits during scrolling. The title
            // belongs to the whole cell and keeps the original, uncut list.
            let limit = (self.width.max(714.) * 0.14).ceil() as usize;
            let text = pages.gaps[..pages.gaps.floor_char_boundary(limit)].to_owned();
            let width = face.shape(&text, w).width;
            let warning = n.gap(face.shape(" ", w).width)
                .child(center().flex_none().pt(px(face.size * 0.18)).child(icon("AlertTriangle", 15., color)))
                .child(face.ellipsis(text, face.size * 1.35).w(width));
            title_hint(warning, pages.gaps.clone(), c)
        });
        let hover = shell::BarButton::Archive("file-row", i);
        let content = record(selected, compact, self.bar_hover.amount(hover), c).child(name).child(gaps)
            .child(cell(0.1).child(line(number(pages.count()), size, 510., ink)))
            .child(cell(0.12).child(line(format!("{:.1} MB", f.stamp.size as f64 / 1048576.), size, 510., ink)))
            .child(option(false, pages.optimize)).child(option(true, pages.strip))
            .child(cell(0.09).child(title_hint(self.bar_button(remove, delete, cx), "삭제", c)));
        div().child(self.bar_button(content.id(("archive-row", i)), hover, cx)
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.focus_source(i, w, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.open_archive_source(i, w, cx);
            })))
    }

    fn archive_table(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[1];
        let all = q.checked == q.files.len();
        let compact = self.width <= 1200. || self.height <= 810.;
        let height = interface::size(28.).max(if compact { 30. } else { 34. });
        let batch = |strip: bool| {
            let on = q.files.iter().all(|f| if strip { f.pages.strip } else { f.pages.optimize });
            let name = if strip { interface::tr("EXIF 제거 일괄").to_owned() }
                else { format!("{} ({}%)", interface::tr("이미지 압축 일괄"), self.work.rename.opts.quality) };
            let key = shell::BarButton::Archive("archive-batch", usize::from(strip));
            let amount = if on { 1. } else { self.bar_hover.amount(key) };
            let ink = mix(c.ink, c.accent, amount);
            let control = outline(c).gap(px(6.)).h(px(height)).px(px(11.))
                .bg(rgb(mix(c.card, c.tint, amount)))
                .child(icon(if on { "SquareCheck" } else { "Square" }, 15., ink))
                .child(line(name, 12.5, interface::list_weight(600.), ink));
            let action = click(control, ("archive-batch", usize::from(strip)), cx, move |s, _, _| {
                for f in &mut s.work.queues[1].files {
                    if strip { f.pages.strip = !on; } else { f.pages.optimize = !on; }
                }
                let opts = &mut s.work.rename.opts;
                if strip { opts.strip = !on; } else { opts.optimize = !on; }
            }).active(move |n| n.border_color(rgb(c.accent)));
            title_hint(self.bar_button(action, key, cx), if strip { "이미지의 메타데이터(촬영 정보, 프로파일 등) 및 시스템 더미 파일을 제거합니다." }
                else { "설정한 화질로 이미지를 압축하고 용량이 줄어든 경우에만 적용합니다." }, c)
        };
        let count = if all && interface::current() == 1 {
            if q.checked == 1 { "1 file".into() } else { interface::translated!("{}개 파일", number(q.checked)) }
        } else if all { interface::translated!("{}개", number(q.checked)) }
            else { interface::translated!("{}개 선택", number(q.checked)) };
        let title = heading(c).py(px(if self.archive_compact() { 8. } else { 11. })).flex_wrap()
            .child(row().gap(px(9.)).child(line("대상 압축파일", 13., interface::list_weight(680.), c.ink)).child(badge(count, false, c)))
            .child(row().ml_auto().min_w_0().gap(px(8.)).flex_wrap().child(batch(false)).child(batch(true)));
        let name = if interface::current() == 1 { "Name" } else { "파일명" };
        let mut head = header(c, w).child(heading_cell(0.32).pl(px(8.)).justify_start().child(click(row().group("checkbox-label").gap(px(8.)).w_full()
            .child(style::group_checkbox(interface::size(15.), q.checked, q.files.len(), c))
            .child(line(name, 12., interface::list_weight(620.), c.muted)),
            "archive-all", cx, move |s, _, _| s.work.queues[1].check_all(!all))));
        for (name, width) in [("누락페이지", 0.14), ("페이지수", 0.1), ("용량", 0.12), ("이미지 압축", 0.14),
            ("EXIF 제거", 0.09), ("삭제", 0.09)] {
            head = head.child(heading_cell(width).child(label(name, 12., interface::list_weight(620.), c.muted)
                .min_w_0().whitespace_normal().text_center().line_height(px(interface::size(12.) * 1.18))));
        }
        let rows = uniform_list("renamer-files", q.files.len(), cx.processor(|s, r: std::ops::Range<usize>, w, cx| {
            r.map(|i| s.archive_row(i, w, cx)).collect::<Vec<_>>()
        })).smooth_scroll(&q.scroll).size_full();
        shell(c).flex_1().child(title).child(self.table_view(false, head, rows, cx))
    }

    fn page_drag_preview(&self, drag: &DragPage, w: &Window) -> Div {
        let f = &self.work.queues[1].files[drag.file];
        let member = &f.members[drag.member];
        let deleted = f.pages.rows[drag.row].deleted;
        let compact = self.width <= 1200. || self.height <= 810.;
        let size = if compact { 11.5 } else { 12.5 };
        let c = self.c;
        let editor = &self.work.rename;
        let invalid = editor.conflicts.rows.contains(&drag.row);
        let name = if deleted { delete_label().to_owned() }
            else { f.pages.proposed(drag.row, drag.offset, &f.path, &f.members, &editor.opts) };
        let field = page_field(compact, deleted, invalid, false, c)
            .child(if deleted { line(name, size, 510., c.muted).line_through() }
                else { inactive_name(&name, size, c.ink, w) });
        let moves = page_moves(drag.row, f.pages.rows.len() - 1).into_iter().map(|(symbol, to)|
            page_move_icon(symbol, 0., c).when(to == drag.row, |n| n.opacity(0.35)));
        record(true, compact, 0., c)
            .child(inline_check(0.09).child(check(deleted, c)))
            .child(cell(0.31).justify_start().gap(px(7.)).child(icon("GripVerticalOutline", 14., c.accent))
                .child(original_name(pages::base(&member.name).to_owned(), size, if deleted { c.danger } else { c.accent }, deleted, w)))
            .child(cell(0.31).child(field))
            .child(cell(0.13).px(px(4.)).child(line(format!("{:.1} KB", member.size as f64 / 1024.), 12., 510., c.accent)))
            .child(cell(0.16).gap(px(1.)).children(moves))
    }

    fn page_row(&self, file: usize, i: usize, offset: usize, w: &Window, cx: &Context<Self>) -> Div {
        let f = &self.work.queues[1].files[file];
        let pages = &f.pages;
        let item = &pages.rows[i];
        let member = &f.members[item.member];
        let c = self.c;
        let editor = &self.work.rename;
        let selected = pages.active == i;
        let compact = self.width <= 1200. || self.height <= 810.;
        let size = if compact { 11.5 } else { 12.5 };
        let invalid = editor.conflicts.rows.contains(&i);
        let editing = matches!(&editor.editing, Some(Edit::Page { file: a, row: b, path })
            if *a == file && *b == i && *path == f.path);
        let proposed = pages.proposed(i, offset, &f.path, &f.members, &editor.opts);
        let field = page_field(compact, item.deleted, invalid, editing, c);
        let name = if item.deleted {
            cell(0.31).child(field.cursor(CursorStyle::OperationNotAllowed)
                .child(line(delete_label(), size, 510., c.muted).line_through()))
        } else if editing {
            let input = field.font(interface::ui_font(510.)).text_size(px(interface::size(size)));
            // A second click or a text selection belongs to the editor, not
            // to the row's focus and reorder handlers.
            cell(0.31).child(TextInput::padded(&editor.input, input))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        } else {
            let hint = if invalid { interface::tr("변경 후 내부 경로가 중복됩니다").to_owned() } else { proposed.clone() };
            let input = click(field.child(inactive_name(&proposed, size, c.ink, w)), ("page-edit", i), cx,
                move |s, w, cx| {
                    s.edit_page(i, w, cx);
                    s.place_renamer_caret(w, cx);
                }).cursor_text()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            cell(0.31).child(title_hint(input, hint, c))
        };
        let last = pages.rows.len()-1;
        let mut moves = cell(0.16).gap(px(1.));
        for (k, (symbol, to)) in page_moves(i, last).into_iter().enumerate() {
            let key = shell::BarButton::Archive("page-move", i * 4 + k);
            let t = if i == to { 0. } else { self.bar_hover.amount(key) };
            let node = page_move_icon(symbol, t, c);
            if i == to {
                moves = moves.child(node.opacity(0.35).cursor(CursorStyle::Arrow));
            } else {
                let node = editor.focused_cell(node, navigation::MOVES[k], i, c);
                let action = click(node, ("page-move", i*4+k), cx, move |s, w, cx| s.move_page(i, to, w, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
                moves = moves.child(self.bar_button(action, key, cx));
            }
        }
        let old = pages::base(&member.name).to_owned();
        let drag = DragPage {
            file, row: i, offset, member: item.member, revision: self.work.queues[1].revision,
            owner: cx.weak_entity(),
        };
        let ink = if selected { c.accent } else { c.ink };
        let mark = editor.focused_cell(check(item.deleted, c), Field::Delete, i, c);
        let mark = click(mark, ("ren-delete", i), cx, move |s, w, cx| {
            s.toggle_page_checkbox(i, w, cx);
        }).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let hover = shell::BarButton::Archive("page-row", i);
        let t = self.bar_hover.amount(hover);
        let original = cell(0.31).justify_start().gap(px(7.)).id(("page-grip", i)).cursor_grab()
            .child(title_hint(center().flex_none().id(("page-grip-handle", i))
                .child(icon("GripVerticalOutline", 14., if selected { c.accent } else { mix(c.card, c.muted, 0.65 + t * 0.35) })),
                "행을 끌어 순서 변경", c))
            .child(original_name(old, size, if item.deleted { c.danger } else { ink }, item.deleted, w));
        let content = record(selected, compact, if item.deleted { 0. } else { t }, c).child(inline_check(0.09).child(mark))
            .child(title_hint(original, member.name.clone(), c)).child(name)
            .child(cell(0.13).px(px(4.)).child(line(format!("{:.1} KB", member.size as f64 / 1024.), 12., 510.,
                if item.deleted && !selected { c.muted } else { ink })))
            .child(moves);
        let entity = cx.entity();
        div().child(self.bar_button(content.id(("rename-page", i)).cursor_grab(), hover, cx)
            .on_click(cx.listener(move |s, _, w, cx| s.focus_page(i, w, cx)))
            .on_drag(drag, move |info, _, w, cx| {
                entity.update(cx, |s, cx| s.focus_page(i, w, cx));
                cx.new(|cx| {
                    cx.on_next_frame(w, |_, w, cx| { cx.set_active_drag_cursor_style(CursorStyle::ClosedHand, w); });
                    info.clone()
                })
            })
            .drag_over::<DragPage>(move |n, drag, _, _| {
                if drag.row == i || drag.file != file { return n; }
                if drag.row < i { n.border_b(px(3.)).border_color(rgb(c.accent)) }
                else { n.border_t(px(3.)).border_color(rgb(c.accent)) }
            })
            .on_drop(cx.listener(move |s, drag: &DragPage, w, cx| {
                cx.stop_propagation();
                if drag.file == file && drag.current(s) { s.move_page(drag.row, i, w, cx); }
            })))
    }

    fn page_table(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[1];
        let Some(file) = q.active else { return shell(c).flex_1(); };
        let f = &q.files[file];
        let pages = &f.pages;
        let conflicts = self.work.rename.conflicts.rows.len();
        let mut title = heading(c)
            .child(line("내부 파일 리스트", 13., interface::list_weight(680.), c.ink).flex_none())
            .child(badge(interface::page_count(pages.count()), false, c));
        if pages.deleted != 0 {
            title = title.child(badge(interface::translated!("삭제 예정 {}개", number(pages.deleted)), true, c));
        }
        if conflicts != 0 {
            let warning = badge(interface::translated!("경로 중복 {}", number(conflicts)), true, c);
            title = title.child(title_hint(warning.id("page-conflicts"), "변경 후 내부 경로가 중복됩니다", c));
        }
        title = title.child(title_hint(line(filename(&f.path), 12., 500., c.muted).id("page-active-name"),
            f.path.to_string_lossy().into_owned(), c)).child(grow())
            .child(row().gap(px(5.)).child(icon("GripVerticalOutline", 14., c.muted))
                .child(line("행을 끌어 순서 변경", if self.archive_compact() { 11. } else { 12. }, 510., c.muted)));
        let mut head = header(c, w);
        for (text, width, left) in [(delete_label(), 0.09, false), ("이전 파일 이름", 0.31, true),
            ("새 파일 이름", 0.31, true), ("용량", 0.13, false), ("순서 변경", 0.16, false)] {
            head = head.child(heading_cell(width).when(width == 0.09, |n| n.pl(px(8.)))
                .when(left, |n| n.justify_start())
                .child(label(text, 12., interface::list_weight(620.), c.muted).min_w_0().whitespace_normal()
                    .line_height(px(interface::size(12.) * 1.18)).when(!left, |n| n.text_center())));
        }
        let rows = uniform_list(("rename-pages", file), pages.rows.len(), cx.processor(move |s, r: std::ops::Range<usize>, w, cx| {
            let Some(f) = s.work.queues[1].files.get(file) else { return vec![]; };
            let mut offset = f.pages.offset(r.start);
            r.map(|i| {
                let node = s.page_row(file, i, offset, w, cx);
                offset += usize::from(!f.pages.rows[i].deleted);
                node
            }).collect::<Vec<_>>()
        })).size_full().smooth_scroll(&q.detail);
        shell(c).flex_1().child(title).child(self.table_view(true, head, rows, cx))
    }

    pub(crate) fn rename_screen(&mut self, body: Div, w: &Window, cx: &Context<Self>) -> (Div, Div) {
        let c = self.c;
        let options = self.rename_options(w, cx);
        let q = &self.work.queues[1];
        let main = if q.files.is_empty() {
            col().flex_1().flex_basis(px(0.)).min_h(px(136.)).w_full().rounded(c.card_radius()).border_1().border_color(rgb(c.line))
                .bg(c.surface(c.card)).child(self.archive_empty(w, cx))
        } else {
            if let Some(file) = q.active.and_then(|i| q.files.get(i)) {
                let editor = &mut self.work.rename;
                editor.conflicts.update(file, q.revision, &editor.opts);
            }
            let tight = self.width < interface::size(if interface::current() == 0 { 672. } else { 783. });
            let min_height = 2. * (header_height() + row_height(true) + 61.) + 14.
                + if tight { 2. * (interface::size(28.).max(30.) + 13.) } else { 0. };
            let tables = col().flex_1().h_full().gap(px(12.)).child(self.archive_table(w, cx)).child(self.page_table(w, cx));
            let split = row().absolute().inset_0().gap(px(if self.width <= 1200. || self.height <= 810. { 9. } else { 12. }))
                .child(self.preview_column()).child(tables);
            // Intrinsic image dimensions must not push the run bar below a tall window.
            div().relative().w_full().flex_grow(1.).min_h(px(min_height)).child(split)
        };
        let body = body.child(options).child(main.mt(px(if self.width <= 1200. || self.height <= 810. { 9. } else { 12. })));
        (body, self.archive_run_bar(q.checked > 0, w, cx, Self::confirm_renamer))
    }
}
