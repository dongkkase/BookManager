use super::*;
use crate::{shell::Strip, style::mix, work::panel::archive_check};

pub(super) const PATTERNS: [&str; 5] = [
    "기본 숫자 패딩 (000, 001...)", "영문 도서 스타일 (Cover, Page_001...)", "압축파일명 동기화 (파일명_000...)",
    "압축파일명 + 도서 (파일명_Cover...) - 추천", "사용자 정의 (직접입력_000...)",
];

#[derive(Clone)]
struct DragPage {
    file:usize,
    row:usize,
    text:String,
    c:Colors,
}

impl Render for DragPage {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        outline(self.c).shadow_sm().max_w(px(300.)).child(icon("GripVertical",15.,self.c.muted))
            .child(line(self.text.clone(),12.,660.,self.c.ink))
    }
}

fn cell(width: f32) -> Div {
    center().h_full().w(relative(width)).min_w_0().overflow_hidden().px(px(8.))
}

fn badge(text: String, warning: bool, c: Colors) -> Div {
    let ink = if warning { c.gold } else { c.accent };
    let fill = if warning { mix(c.card, c.gold, 0.12) } else { c.tint };
    center().flex_none().px(px(6.)).h(px(interface::size(18.))).bg(rgb(fill)).rounded(px(5.))
        .child(label(text, 11., 650., ink))
}

fn heading(c: Colors) -> Div {
    row().w_full().flex_none().px(px(14.)).gap(px(9.)).min_h(px(47.))
        .border_b_1().border_color(rgb(c.line)).bg(c.surface(c.card))
}

fn header(c: Colors) -> Div {
    row().w_full().h(px((interface::size(28.) + 4.).max(34.))).flex_none()
        .bg(rgb(c.soft)).border_b_1().border_color(rgb(c.line))
}

fn record(selected: bool, compact: bool, c: Colors) -> Div {
    let height = if compact { (interface::size(28.) + 4.).max(32.) } else { (interface::size(28.) + 8.).max(40.) };
    row().relative().h(px(height)).w_full().border_b_1().border_color(rgb(c.line))
        .bg(if selected { rgb(c.tint) } else { c.surface(c.card) })
        .when(selected, |n| n.child(div().absolute().top_0().left_0().w(px(3.)).h_full().bg(rgb(c.accent))))
        .when(!selected, |n| n.hover(move |v| v.bg(rgb(c.hover))))
}

pub(super) fn flag(text:&str,on:bool,c:Colors)->Div {
    row().h(px(28.)).gap(px(3.)).px(px(4.)).rounded(px(6.)).flex_none()
        .when(on,|v|v.bg(rgb(c.tint)))
        .child(archive_check(usize::from(on),1,c)).child(label(crate::interface::tr(text).to_owned(),12.,600.,if on {c.accent} else {c.ink}))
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
        let mut left = shell(c).h_full().flex_none().w(relative(0.21)).min_w(px(190.)).max_w(px(340.));
        for (i, (symbol, text)) in [("BookOpen", "표지 미리보기"), ("ImageOutline", "내부 파일 미리보기")].into_iter().enumerate() {
            let preview = &self.work.previews[i];
            let mut caption = center().w_full().gap(px(5.)).mt(px(8.)).flex_none();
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
            if i > 0 { left = left.child(div().w_full().h(px(1.)).flex_none().bg(rgb(c.line))); }
            let mut frame = center().flex_1().min_h_0().w_full().overflow_hidden().bg(rgb(c.soft))
                .rounded(px(9.)).p(px(if compact { 5. } else { 12. }));
            if let Some(picture) = &preview.image {
                frame = frame.child(img(picture.clone()).object_fit(ObjectFit::Contain).size_full());
            } else {
                let hint = if preview.loading { "불러오는 중" } else if file.is_some() { "미리보기 없음" } else { "선택한 항목 없음" };
                frame = frame.child(col().justify_center().items_center().gap(px(7.))
                    .child(icon(symbol, 36., c.muted)).child(label(hint, 12., 550., c.muted)));
            }
            let title = center().flex_none().w_full().gap(px(6.)).mb(px(8.))
                .child(icon(symbol, 15., c.accent)).child(line(text, 13., 640., c.ink));
            left = left.child(col().flex_1().w_full().p(px(12.)).child(title).child(frame)
                .child(explain(caption.id(("preview-caption", i)), target, c)));
        }
        left
    }

    fn rename_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let editor = &self.work.rename;
        let opts = &editor.opts;
        let compact = self.width <= 1200. || self.height <= 810.;
        let selected = self.menu == Menu::ArchivePattern;
        let mut bar = row().w_full().flex_wrap().py(px(if compact { 7. } else { 11. }))
            .px(px(15.)).gap(px(if compact { 6. } else { 10. })).flex_none().bg(c.surface(c.card))
            .border_1().border_color(rgb(c.line)).rounded(c.card_radius())
            .child(label("파일명 패턴", 13., 620., c.ink).flex_none());
        let field = || outline(c).h(px(interface::size(28.).max(32.))).justify_start();
        let pattern_width = if compact { (self.width * 0.26).min(280.) } else { interface::size(299.).min(self.width * 0.32).max(224.) };
        let pattern = field().w(px(pattern_width.max(170.))).px(px(11.)).gap(px(5.))
            .h(px(interface::size(28.).max(34.)))
            .when(selected, |v| v.bg(rgb(c.tint)).border_color(rgb(c.accent)))
            .child(line(PATTERNS[opts.pattern], if compact { 12. } else { 12.5 }, 600., if selected { c.accent } else { c.ink }).flex_1())
            .child(icon("ChevronDown", 14., if selected { c.accent } else { c.muted }));
        if opts.keep { bar = bar.child(pattern.opacity(0.5)); }
        else {
            bar = bar.child(click(pattern, "rename-pattern", cx, |s, w, cx| s.pop(Menu::ArchivePattern, w, cx))
                .hover(move |n| n.bg(rgb(c.tint)).border_color(rgb(c.accent))));
        }
        let mut custom = field().min_w(px(94.)).w(px(if compact { 120. } else { 212. })).px(px(9.)).pb(px(2.));
        if !opts.keep && opts.pattern == 4 && matches!(editor.editing, Some(Edit::Custom(_))) {
            bar = bar.child(custom.child(editor.input.clone()));
        } else {
            custom = custom.child(if opts.custom.is_empty() { line("사용자 정의", 13., 500., c.muted) }
                else { line(opts.custom.clone(), 13., 500., c.ink) });
            if opts.keep || opts.pattern != 4 { bar = bar.child(custom.opacity(0.5)); }
            else {
                bar = bar.child(button(custom, "archive-custom", c, cx, |s, w, cx| {
                    let value = s.work.rename.opts.custom.clone();
                    s.start_edit(Edit::Custom(value.clone()), &value, w, cx);
                }));
            }
        }
        let step = |name: &'static str, up: bool| {
            let node = center().size(px(27.)).flex_none().rounded(c.round(6.)).child(icon(name, 15., c.muted));
            if opts.keep || (if up { opts.start >= 999999 } else { opts.start == 0 }) {
                return div().child(node.opacity(0.45));
            }
            div().child(explain(button(node, ("rename-step", usize::from(up)), c, cx, move |s, w, cx| {
                let n = &mut s.work.rename.opts.start;
                *n = if up { (*n + 1).min(999999) } else { n.saturating_sub(1) };
                s.work.rename.editing = None;
                s.focus.focus(w, cx);
            }), if up { "시작 번호 증가" } else { "시작 번호 감소" }, c))
        };
        let mut control = field().gap(px(0.)).px(px(1.)).child(step("Minus", false));
        let cell = center().h_full().w(px(interface::size(51.).max(51.))).px(px(2.));
        if !opts.keep && matches!(editor.editing, Some(Edit::Start(_))) {
            control = control.child(cell.child(editor.input.clone()));
        } else {
            let cell = cell.child(label(opts.start.to_string(), 12.5, 570., c.ink));
            control = if opts.keep { control.child(cell) } else {
                control.child(button(cell, "archive-start", c, cx, |s, w, cx| {
                    let n = s.work.rename.opts.start;
                    s.start_edit(Edit::Start(n), &n.to_string(), w, cx);
                }))
            };
        }
        let keep = row().gap(px(6.)).flex_none().ml(px(12.))
            .child(archive_check(usize::from(opts.keep), 1, c))
            .child(label("내부 파일명 유지", 13., 500., c.ink));
        bar.child(grow()).child(row().flex_none().gap(px(8.))
            .child(label("시작 번호", 13., 620., c.ink))
            .child(control.child(step("Plus", true)).when(opts.keep, |n| n.opacity(0.5))))
            .child(click(keep, "rename-keep", cx, |s, w, cx| {
                s.work.rename.opts.keep = !s.work.rename.opts.keep;
                s.work.rename.editing = None;
                s.focus.focus(w, cx);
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
        let width = interface::size(546.).max(714.);
        let table = col().w_full().min_w(px(width)).h_full().flex_none()
            .child(head).child(div().w_full().flex_1().min_h_0().child(rows));
        let content = col().size_full().id(("renamer-table", index)).child(table);
        let mut frame = col().relative().flex_1().min_h_0().overflow_hidden()
            .on_children_prepainted(move |_, w, _| {
                if geometry(&check) != (height, extent, offset) { w.on_next_frame(move |_, cx| cx.notify(entity)); }
            })
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        if extent > px(0.) {
            let h = f32::from(height);
            frame = frame.pr(px(10.)).child(div().absolute().right_0()
                .top(px((interface::size(28.) + 4.).max(34.))).h(height).w(px(10.))
                .child(self.scroll_thumb(&scroll, h, index, cx)));
        }
        let editor = &self.work.rename;
        frame.track_focus(&editor.tables[usize::from(inner)])
            .child(self.horizontal_strip(strip, content, cx).flex_1().min_h_0().overflow_hidden())
            .when(editor.show_focus && editor.inside == inner && editor.field.is_none(), |n| n.child(
                div().absolute().inset_0().border_2().border_color(rgb(self.c.accent))))
    }

    fn archive_row(&self, i: usize, cx: &Context<Self>) -> Div {
        let q = &self.work.queues[1];
        let f = &q.files[i];
        let selected = q.active == Some(i);
        let c = self.c;
        let opts = &self.work.rename.opts;
        let pages = &f.pages;
        let compact = self.width <= 1200. || self.height <= 810.;
        let size = if compact { 11.5 } else { 12.5 };
        let ink = if selected { c.accent } else { c.ink };
        let focus = |node, field| self.work.rename.focused_cell(node, field, selected, c);
        let checkbox = click(focus(archive_check(usize::from(f.checked), 1, c), Field::Check), ("archive-check", i), cx, move |s, w, cx| {
            s.focus_source(i, w, cx);
            s.work.queues[1].toggle(i);
        }).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let title = line(filename(&f.path), size, 510., ink).id(("archive-filename", i));
        let title = if self.menu == Menu::None { explain(title, filename(&f.path), c) } else { title };
        let mut name = cell(0.32).justify_start().gap(px(if compact { 5. } else { 8. }))
            .child(checkbox).child(icon("FileArchive", 15., if selected { c.accent } else { c.muted }))
            .child(title);
        let format = (opts.target(&f.path) != f.path).then(|| {
            format!("{} → {}", intake::ext(&f.path).to_ascii_uppercase(), opts.format.to_ascii_uppercase())
        });
        if format.is_some() || opts.webp { name = name.child(grow()); }
        for text in [format, opts.webp.then(|| "WEBP".to_owned())].into_iter().flatten() {
            name = name.child(badge(text, false, c));
        }
        let option = |strip: bool, on: bool| {
            let width = if strip { 0.09 } else { 0.14 };
            let field = if strip { Field::Strip } else { Field::Optimize };
            let input = click(focus(archive_check(usize::from(on), 1, c), field), ("archive-option", i*2 + usize::from(strip)), cx,
                move |s, w, cx| {
                    s.focus_source(i, w, cx);
                    let v = &mut s.work.queues[1].files[i].pages;
                    if strip { v.strip = !v.strip; } else { v.optimize = !v.optimize; }
                }).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            cell(width).child(input)
        };
        let remove = center().size(px(interface::size(24.).max(27.))).rounded(px(4.)).child(icon("Trash2", 15., c.danger));
        let remove = click(focus(remove, Field::Remove), ("archive-remove", i), cx, move |s, w, cx| s.remove_source(i, w, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .hover(move |n| n.bg(rgb(mix(c.card, c.danger, 0.12))));
        let gaps = cell(0.14).when(!pages.gaps.is_empty(), |n| n.child(explain(
            line(pages.gaps.clone(), size, 510., c.gold).id(("archive-missing", i)), pages.gaps.clone(), c)));
        let content = record(selected, compact, c).child(name).child(gaps)
            .child(cell(0.1).child(line(number(pages.rows.len()), size, 510., ink)))
            .child(cell(0.12).child(line(format!("{:.1} MB", f.stamp.size as f64 / 1048576.), size, 510., ink)))
            .child(option(false, pages.optimize)).child(option(true, pages.strip))
            .child(cell(0.09).child(explain(remove, "삭제", c)));
        div().child(content.id(("archive-row", i)).cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.focus_source(i, w, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.focus_source(i, w, cx);
                s.pop(Menu::ArchiveSource, w, cx);
            })))
    }

    fn archive_table(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[1];
        let all = q.checked == q.files.len();
        let compact = self.width <= 1200. || self.height <= 810.;
        let height = interface::size(28.).max(if compact { 30. } else { 34. });
        let batch = |strip: bool| {
            let on = q.files.iter().all(|f| if strip { f.pages.strip } else { f.pages.optimize });
            let name = if strip { interface::tr("EXIF 제거 일괄").to_owned() }
                else { format!("{} ({}%)", interface::tr("이미지 압축 일괄"), self.work.rename.opts.quality) };
            let ink = if on { c.accent } else { c.ink };
            let control = outline(c).gap(px(6.)).h(px(height)).px(px(11.))
                .when(on, |n| n.bg(rgb(c.tint)))
                .child(icon(if on { "SquareCheck" } else { "Square" }, 15., ink))
                .child(line(name, 12.5, 600., ink));
            let action = click(control, ("archive-batch", usize::from(strip)), cx, move |s, _, _| {
                for f in &mut s.work.queues[1].files {
                    if strip { f.pages.strip = !on; } else { f.pages.optimize = !on; }
                }
                let opts = &mut s.work.rename.opts;
                if strip { opts.strip = !on; } else { opts.optimize = !on; }
            }).hover(move |n| n.bg(rgb(c.tint))).active(move |n| n.border_color(rgb(c.accent)));
            explain(action, if strip { "이미지의 메타데이터(촬영 정보, 프로파일 등) 및 시스템 더미 파일을 제거합니다." }
                else { "이미지 압축" }, c)
        };
        let count = if all && interface::current() == 1 {
            if q.checked == 1 { "1 file".into() } else { interface::translated!("{}개 파일", number(q.checked)) }
        } else if all { interface::translated!("{}개", number(q.checked)) }
            else { interface::translated!("{}개 선택", number(q.checked)) };
        let title = heading(c).py(px(if self.archive_compact() { 8. } else { 11. }))
            .child(line("대상 압축파일", 13., 680., c.ink)).child(badge(count, false, c))
            .child(grow()).child(batch(false)).child(batch(true));
        let mut head = header(c).child(cell(0.32).justify_start().child(click(row().gap(px(8.)).w_full()
            .child(archive_check(q.checked, q.files.len(), c)).child(line("파일명", 12., 620., c.muted)),
            "archive-all", cx, move |s, _, _| s.work.queues[1].check_all(!all))));
        for (name, width) in [("누락페이지", 0.14), ("페이지수", 0.1), ("용량", 0.12), ("이미지 압축", 0.14),
            ("EXIF 제거", 0.09), ("삭제", 0.09)] {
            head = head.child(cell(width).px(px(4.)).child(line(name, 12., 620., c.muted)));
        }
        let rows = uniform_list("renamer-files", q.files.len(), cx.processor(|s, r: std::ops::Range<usize>, _, cx| {
            r.map(|i| s.archive_row(i, cx)).collect::<Vec<_>>()
        })).track_scroll(&q.scroll).size_full();
        shell(c).flex_1().child(title).child(self.table_view(false, head, rows, cx))
    }

    fn page_row(&self, file: usize, i: usize, offset: usize, cx: &Context<Self>) -> Div {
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
        let editing = matches!(&editor.editing, Some(Edit::Page { file: a, row: b, path, .. })
            if *a == file && *b == i && *path == f.path);
        let proposed = pages.proposed(i, offset, &f.path, &f.members, &editor.opts);
        let height = if compact { interface::size(24.).max(26.) } else { interface::size(28.).max(29.) };
        let field = row().w_full().h(px(height)).px(px(9.)).pb(px(2.)).rounded(px(7.)).border_1()
            .when(!item.deleted, |n| n.bg(rgb(c.bg)))
            .border_color(rgb(if invalid { c.danger } else if editing { c.accent } else { c.line }));
        let name = if item.deleted {
            cell(0.31).child(field.child(line("삭제", size, 510., c.muted)))
        } else if editing {
            cell(0.31).child(field.child(editor.input.clone()))
        } else {
            let hint = if invalid { interface::tr("변경 후 내부 경로가 중복됩니다").to_owned() } else { proposed.clone() };
            let input = click(field.child(line(proposed, size, 510., c.ink)), ("page-edit", i), cx,
                move |s, w, cx| s.edit_page(i, w, cx)).cursor_text()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            cell(0.31).child(explain(input, hint, c))
        };
        let last = pages.rows.len()-1;
        let mut moves = cell(0.16).px(px(0.)).gap(px(1.));
        for (k, (symbol, hint, to)) in [("ArrowUpToLine", "맨 위로", 0), ("ChevronUp", "위로", i.saturating_sub(1)),
            ("ChevronDown", "아래로", (i+1).min(last)), ("ArrowDownToLine", "맨 아래로", last)].into_iter().enumerate() {
            let node = center().size(px(interface::size(24.).max(27.))).rounded(px(4.))
                .group("renamer-order").child(icon(symbol, 15., mix(c.card, c.muted, 0.85))
                    .when(i != to, |n| n.group_hover("renamer-order", move |v| v.text_color(rgb(c.accent)))));
            if i == to {
                moves = moves.child(node.opacity(0.35));
            } else {
                let node = editor.focused_cell(node, navigation::MOVES[k], selected, c);
                let action = click(node, ("page-move", i*4+k), cx, move |s, w, cx| s.move_page(i, to, w, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .hover(move |n| n.bg(rgb(c.hover)));
                moves = moves.child(explain(action, hint, c));
            }
        }
        let old = pages::base(&member.name).to_owned();
        let drag = DragPage { file, row: i, text: old.clone(), c };
        let ink = if selected { c.accent } else { c.ink };
        let mark = editor.focused_cell(archive_check(usize::from(item.deleted), 1, c), Field::Delete, selected, c);
        let mark = click(mark, ("ren-delete", i), cx, move |s, w, cx| {
            s.work.queues[1].files[file].pages.toggle(i);
            s.work.queues[1].revision += 1;
            s.focus_page(i, w, cx);
        }).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let original = cell(0.31).justify_start().gap(px(7.)).id(("page-grip", i)).cursor_grab()
            .child(icon("GripVertical", 14., if selected { c.accent } else { mix(c.card, c.muted, 0.65) }))
            .child(line(old, size, 510., if item.deleted { c.danger } else { ink }).when(item.deleted, |n| n.line_through()));
        let content = record(selected, compact, c).child(cell(0.09).child(mark))
            .child(explain(original, member.name.clone(), c)).child(name)
            .child(cell(0.13).px(px(4.)).child(line(format!("{:.1} KB", member.size as f64 / 1024.), 12., 510., ink)))
            .child(moves);
        let entity = cx.entity();
        div().child(content.id(("rename-page", i)).cursor_pointer()
            .on_click(cx.listener(move |s, _, w, cx| s.focus_page(i, w, cx)))
            .on_drag(drag, move |info, _, w, cx| {
                entity.update(cx, |s, cx| s.focus_page(i, w, cx));
                cx.new(|_| info.clone())
            })
            .drag_over::<DragPage>(move |n, drag, _, _| {
                if drag.row == i || drag.file != file { return n; }
                if drag.row < i { n.border_b(px(3.)).border_color(rgb(c.accent)) }
                else { n.border_t(px(3.)).border_color(rgb(c.accent)) }
            })
            .on_drop(cx.listener(move |s, drag: &DragPage, w, cx| {
                cx.stop_propagation();
                if drag.file == file && s.work.queues[1].active == Some(file) { s.move_page(drag.row, i, w, cx); }
            })))
    }

    fn page_table(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let q = &self.work.queues[1];
        let Some(file) = q.active else { return shell(c).flex_1(); };
        let f = &q.files[file];
        let pages = &f.pages;
        let conflicts = self.work.rename.conflicts.rows.len();
        let mut title = heading(c)
            .child(line("내부 파일 리스트", 13., 680., c.ink).flex_none())
            .child(badge(interface::page_count(pages.rows.len()), false, c));
        if pages.deleted != 0 {
            title = title.child(badge(interface::translated!("삭제 예정 {}개", number(pages.deleted)), true, c));
        }
        if conflicts != 0 {
            let warning = badge(interface::translated!("경로 중복 {}", number(conflicts)), true, c);
            title = title.child(explain(warning.id("page-conflicts"), "변경 후 내부 경로가 중복됩니다", c));
        }
        title = title.child(explain(line(filename(&f.path), 12., 500., c.muted).id("page-active-name"),
            f.path.to_string_lossy().into_owned(), c)).child(grow())
            .child(row().gap(px(5.)).child(icon("GripVertical", 14., c.muted))
                .child(line("행을 끌어 순서 변경", if self.archive_compact() { 11. } else { 12. }, 510., c.muted)));
        let mut head = header(c);
        for (text, width, left) in [("삭제", 0.09, false), ("이전 파일 이름", 0.31, true),
            ("새 파일명", 0.31, true), ("용량", 0.13, false), ("순서 변경", 0.16, false)] {
            head = head.child(cell(width).px(px(4.)).when(left, |n| n.justify_start())
                .child(line(text, 12., 620., c.muted)));
        }
        let rows = uniform_list(("rename-pages", file), pages.rows.len(), cx.processor(move |s, r: std::ops::Range<usize>, _, cx| {
            let Some(f) = s.work.queues[1].files.get(file) else { return vec![]; };
            let mut offset = f.pages.offset(r.start);
            r.map(|i| {
                let node = s.page_row(file, i, offset, cx);
                offset += usize::from(!f.pages.rows[i].deleted);
                node
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&q.detail);
        shell(c).flex_1().child(title).child(self.table_view(true, head, rows, cx))
    }

    pub(crate) fn rename_screen(&mut self, body: Div, cx: &Context<Self>) -> Div {
        let c = self.c;
        let options = self.rename_options(cx);
        let q = &self.work.queues[1];
        let main = if q.files.is_empty() {
            col().flex_1().min_h_0().w_full().rounded(c.card_radius()).border_1().border_color(rgb(c.line))
                .bg(c.surface(c.card)).child(self.archive_empty(cx))
        } else {
            if let Some(file) = q.active.and_then(|i| q.files.get(i)) {
                let editor = &mut self.work.rename;
                editor.conflicts.update(file, q.revision, &editor.opts);
            }
            row().w_full().flex_1().gap(px(if self.width <= 1200. || self.height <= 810. { 9. } else { 12. })).min_h_0().child(self.preview_column())
                .child(col().flex_1().h_full().gap(px(12.)).child(self.archive_table(cx)).child(self.page_table(cx)))
        };
        body.child(options).child(main.mt(px(if self.width <= 1200. || self.height <= 810. { 9. } else { 12. })))
            .child(self.archive_run_bar(q.checked > 0, cx, Self::confirm_renamer))
    }
}
