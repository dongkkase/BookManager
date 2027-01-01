use crate::*;
use crate::shell::BarButton;
use super::{Kind, day, filters::hit_size, index::{Feedback, Filter, PAGE}};

// The page inherits -.025em from the 14px annotations browser. Only the
// calc() captions keep fractional sizes when the interface scale changes.
fn face(size: f32, weight: f32, ink: u32) -> Lettering {
    let weight = if cfg!(target_os = "macos") && weight < 600. && interface::uses_bundled_face() {
        400.
    } else { weight };
    Lettering { size, weight, ink, spacing: -0.025 * interface::size(14.) / size }
}

pub(super) fn scaled(points: f32, weight: f32, ink: u32) -> Lettering {
    face(points * interface::scale(), weight, ink)
}

pub(super) fn note_text(points: f32, weight: f32, ink: u32) -> Lettering {
    face(interface::size(points), weight, ink)
}

pub(super) fn link_label(label: &'static str, font: Lettering, w: &Window) -> Div {
    let line = font.shape(interface::tr(label), w);
    let width = f32::from(line.width);
    shaped_paragraph(vec![line], width, leading(font.size, 1.35))
        .w(px(width)).text_color(rgb(font.ink)).group_hover("notes-link", |v| v.underline())
}

fn expand_caption(expanded: bool) -> &'static str {
    match (interface::current(), expanded) {
        (1, true) => "Collapse passage",
        (1, false) => "Expand passage",
        (2, true) => "文章を折りたたむ",
        (2, false) => "文章を展開",
        (_, true) => "접기",
        (_, false) => "펼치기",
    }
}

fn count_label(n: usize) -> String {
    let suffix = match interface::current() {
        1 if n == 1 => " annotation",
        1 => " annotations",
        2 => "件",
        _ => "개",
    };
    format!("{}{suffix}", number(n))
}

fn date_label(time: Option<i64>) -> String {
    if time.is_none() && interface::current() == 2 { "日付情報なし".to_owned() }
    else if time.is_none() { interface::tr("날짜 정보 없음").to_owned() }
    else { day(time).replace('-', ".") }
}

pub(super) struct QuoteLayout {
    width: f32,
    size: f32,
    ink: u32,
    strike: Option<u32>,
    shortened: bool,
    paragraph: std::rc::Rc<Paragraph>,
}

fn preview(text: &str) -> Option<String> {
    let (end, _) = text.char_indices().nth(36)?;
    Some(format!("{}…", &text[..end]))
}

fn month_period(key: &str) -> String {
    let year = &key[..4];
    let month = key[5..].parse::<usize>().unwrap_or(1).clamp(1, 12);
    match interface::current() {
        1 => {
            let name = ["January", "February", "March", "April", "May", "June",
                "July", "August", "September", "October", "November", "December"][month - 1];
            format!("{name} {year}")
        }
        2 => format!("{year}年{month}月"),
        _ => format!("{year}년 {month}월"),
    }
}

fn month_name(key: &str) -> String {
    let m = key[5..].parse::<usize>().unwrap_or(1);
    if interface::current() == interface::language("en") {
        ["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"][m-1].to_owned()
    } else if interface::current() == interface::language("ja") {
        format!("{m}月")
    } else { format!("{m}월") }
}

impl Desk {
    pub(crate) fn note_feed(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        self.notebook.refresh(&self.lib);
        self.placeholders.update(self.c, w, cx);
        let c = self.c;
        let width = (self.width - self.left() - 10.).min(1680.);
        let tight = width <= 465_f32.max(interface::size(14.) * 27.);
        let small = width <= 660_f32.max(interface::size(14.) * 40.);
        let pad = if tight { 12. } else if width <= 950. { 20. } else { (self.width * 0.027).clamp(20., 52.) };
        let end = self.notebook.limit.min(self.notebook.catalog.indices.len());
        let mut books = self.notebook.catalog.indices[..end].iter().map(|&ix| self.lib.notes[ix].0).collect::<HashSet<_>>();
        if self.menu == Menu::NoteFilter(Kind::Book) {
            let query = self.notebook.book_query.read(cx).content.clone();
            books.extend(self.notebook.matching_books(&self.lib, &query).iter()
                .take(self.notebook.more_books).map(|b| b.0));
        }
        for id in books { self.request_cover(id, w, cx); }
        self.visible = 0..end.min(self.browser.entries.len());
        let n = &self.notebook;
        let results = &n.catalog.indices;
        let mut page = col().w_full().flex_none().max_w(px(1680.)).px(px(pad)).pt(px(18.)).pb(px(44.))
            .child(self.note_heading(width, width - 2. * pad, small, w, cx));
        if self.annotation_warning() {
            page = page.child(row().w_full().gap(px(10.)).flex_none().mb(px(14.)).py(px(12.)).px(px(15.))
                .bg(rgb(mix(c.card, c.gold, 0.11))).rounded(c.round(9.))
                .child(div().flex_1().text_color(rgb(c.gold)).child(interface::tr("일부 도서의 주석을 읽지 못했습니다. 저장된 주석은 변경하지 않았습니다.").to_owned()))
                .child(click(label("다시 읽기", 12., 550., c.accent), "notes-refresh", cx, Self::rescan).hover(|n| n.underline())));
        }
        let top = n.feedback_top.clone();
        let scroll = n.scroll.clone();
        let filters = col().w_full().flex_none().child(self.note_filters(width, w, cx))
            .on_children_prepainted(move |items, _, _| {
                if let Some(bounds) = items.first() {
                    top.set(bounds.bottom() - scroll.bounds().top() - scroll.offset().y);
                }
            });
        page = page.child(self.timeline(width, width - 2. * pad, w, cx)).child(filters);
        let message = match n.feedback() {
            Some(Feedback::CopyFailed) => Some(super::actions::COPY_FAILED),
            Some(Feedback::DeleteFailed) => Some("주석을 삭제하지 못했습니다. 다시 시도해 주세요."),
            _ => None,
        };
        let pinned = n.feedback_top.get() + n.scroll.offset().y < px(10.);
        let banner = |text: &'static str| label(text, 13., 450., c.danger)
            .w_full().flex_none().whitespace_normal().px(px(15.)).py(px(12.)).rounded(c.round(8.))
            .bg(rgb(mix(c.card, c.danger, 0.12)));
        if let Some(text) = message {
            page = page.child(banner(text).mb(px(14.)).when(pinned, |n| n.hidden()));
        }
        if results.is_empty() {
            let empty = self.lib.annotation_count == 0;
            let title = if empty { "기억하고 싶은 문장을 모아보세요" } else { "조건에 맞는 주석이 없습니다" };
            let hint = if empty {
                "텍스트·EPUB 뷰어에서 문장을 선택하고 하이라이트·밑줄·취소선을 남기면 이곳에 표시됩니다."
            } else { "상단 검색어나 색상·도서 필터를 바꿔보세요." };
            let room = width - 2. * pad;
            page = page.child(center().flex_col().py(px(32.)).w_full()
                .child(icon("BookOpenText", 32., c.muted))
                .child(note_text(15., 700., c.ink).centered_lines(interface::tr(title), room, w)
                    .mt(px(12.)).mb(px(6.)))
                .child(note_text(13., 450., c.muted).centered_lines(interface::tr(hint), room, w)));
        }
        for group in n.catalog.groups.iter().take_while(|r| r.start < end) {
            let (id, note) = &self.lib.notes[results[group.start]];
            let name = if n.filter.by_book { self.lib.books[*id].title.clone() } else { date_label(note.time()) };
            let total = note_text(12., 450., c.muted).shape(&count_label(group.len()), w);
            let room = (px(width - 2. * pad - 8.) - total.width).max(px(1.));
            let title = note_text(14., 630., mix(c.ink, c.muted, 0.41)).truncate(&name, room, w);
            let title = shaped_caption(title, leading(interface::size(14.), 1.22)).id(("note-group-title", group.start));
            let header = row().w_full().flex_none().mt(px(20.)).mb(px(9.)).gap(px(8.))
                .child(title_hint(title, name, c))
                .child(shaped_caption(total, leading(interface::size(12.), 1.22)));
            page = page.child(header);
            for (i, &ix) in results[group.start..group.end.min(end)].iter().enumerate() {
                page = page.child(self.passage_card(ix, width - 2. * pad, small, tight, w, cx).when(i > 0, |v| v.mt(px(10.))));
            }
        }
        if results.len() > end {
            page = page.child(center().w_full().py(px(32.))
                .child(label(format!("{} / {}", number(end), number(results.len())), 13., 450., c.muted)));
        }
        let feed = col().id("passage-cards").size_full().overflow_y_scroll().pr(px(10.)).items_center().child(page)
            .on_scroll(cx.listener(|s,_,_,cx| s.more_notes(cx)));
        col().flex_1().h_full().relative().bg(rgb(c.bg)).child(self.scroll_region(feed, &n.scroll, 72, cx))
            .when_some(message.filter(|_| pinned), |v, text| {
                v.child(col().absolute().top(px(10.)).left_0().right(px(10.)).items_center()
                    .child(col().w_full().max_w(px(1680.)).px(px(pad)).child(banner(text).occlude())))
            })
    }

    pub(crate) fn more_notes(&mut self, cx: &mut Context<Self>) {
        let scroll = &self.notebook.scroll;
        if self.notebook.limit < self.notebook.catalog.indices.len() && scroll.max_offset().y + scroll.offset().y < px(240.) {
            self.notebook.limit += PAGE;
            cx.notify();
        }
    }

    pub(super) fn reset_note_filters(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.notebook.filter == Filter::default() && self.notebook.search.read(cx).content.is_empty() { return; }
        self.notebook.filter = Filter::default();
        self.notebook.search.update(cx, |field,cx| field.reset(w,cx));
        self.notebook.change();
        if self.notebook.search.focus_handle(cx).is_focused(w) { self.focus.focus(w,cx); }
    }

    fn note_heading(&self, width: f32, content: f32, small: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let n = &self.notebook;
        let key = BarButton::Browse("back-notes", 0);
        let ink = mix(c.muted, c.accent, self.bar_hover.amount(key));
        let back = row().gap(px(6.)).min_h(px(28.)).rounded(px(7.)).group("notes-link")
            .child(icon("ArrowLeft", 15., ink))
            .child(link_label("서재로 돌아가기", scaled(12.5, 550., ink), w));
        let back = click(back, "back-notes", cx, |s,w,cx| {
            if s.browser.back.is_empty() { s.go(Route::Dashboard, w, cx) } else { s.history(false, w, cx) }
        });
        let field_width = if width > 950. { 239. } else { 189_f32.max(interface::size(14.) * 11.) };
        let space = if small { content } else { content - field_width - 16. };
        let title = Lettering { spacing: -0.045, ..scaled(25., 690., c.ink) };
        let body = note_text(13., 400., c.muted);
        let description = interface::tr("책을 읽으며 남긴 하이라이트, 밑줄과 취소선을 모았습니다.");
        let lines = body.normal_lines(description, px(space), None, w);
        let head = col().gap(px(7.)).when_else(small, |v| v.w_full(), |v| v.flex_1().min_w_0())
            .child(shaped_caption(title.shape(interface::tr("주석"), w), leading(title.size, 1.25)))
            .child(shaped_paragraph(lines, space, leading(body.size, 1.6)));
        let focused = self.query_focused(w, cx);
        let mut field = row().flex_none().h(px(interface::size(28.).max(37.))).px(px(6.))
            .when_else(small, |v| v.w_full(), |v| v.w(px(field_width)))
            .bg(rgb(if focused { c.card } else { c.soft })).rounded(c.round(9.)).border_1().border_color(rgb(if focused { c.accent } else { c.line }))
            .when(focused, |n| n.shadow(vec![BoxShadow {
                color: rgb(c.accent).opacity(0.18).into(), inset: false, offset: point(px(0.), px(0.)),
                blur_radius: px(0.), spread_radius: px(3.),
            }]))
            .child(self.query_button("notes-search", "Search", 28., cx, |s,w,cx| {
                s.submit_query(s.notebook.search.read(cx).content.to_string(), w, cx);
            }))
            .child(TextInput::padded(&n.search, row().flex_1().min_w_0().h(px(header_hit())).overflow_hidden()
                .px(px(3.)).font(interface::ui_font(450.)).text_size(px(interface::size(13.))).text_color(rgb(c.ink))
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    if s.menu == Menu::None && !s.lib.searches.is_empty() { s.start_search(w, cx); }
                }))));
        field = if n.search.read(cx).content.is_empty() {
            field.child(crate::controls::search_shortcut(c, true)
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| {
                    if s.lib.searches.is_empty() { s.notebook.search.focus_handle(cx).focus(w, cx); }
                    else { s.start_search(w, cx); }
                })))
        } else {
            field.child(self.query_button("clear-note-query", "X", 28., cx, |s,w,cx| {
                s.submit_query(String::new(), w, cx);
            }))
        };
        col().w_full().flex_none().items_start()
            .child(self.bar_button(back, key, cx))
            .child(row().w_full().mt(px(18.)).mb(px(24.)).gap(px(16.)).when(small, |v| v.flex_col().items_start())
                .child(head).child(self.query_form(field, cx)))
    }

    fn timeline(&self, width: f32, content: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let catalog = &self.notebook.catalog;
        let months = &catalog.months;
        let small = width <= 660_f32.max(interface::size(14.) * 40.);
        let tight = width <= 465_f32.max(interface::size(14.) * 27.);
        let pad = if width <= 950. { 12. } else { 18. };
        let gap = if width <= 950. { 2. } else { 8. };
        let year = &months[0].0[..4];
        let title_text = if months.iter().map(|m| m.1).sum::<usize>() < catalog.before_month {
            interface::tr("전체 주석").to_owned()
        } else if months[11].0.starts_with(year) {
            interface::translated!("{}년 주석", year)
        } else { interface::tr("최근 12개월").to_owned() };
        let legend_width = ((content - 2. * pad - 2. - 12. * gap) * 1.6 / 13.6).max(112.);
        let mut legend = if small { row().w_full().flex_wrap().gap(px(8.)) }
            else { col().w(px(legend_width)).flex_none().items_start() };
        let period = format!("{} – {}", month_period(&months[0].0), month_period(&months[11].0));
        let title = scaled(12.5, 560., c.muted);
        let room = if small { content - 2. * pad - 2. } else { legend_width };
        let mut heading = col().flex_none().max_w_full().id("notes-period");
        for line in title.normal_lines(&title_text, px(room), None, w) {
            let height = f32::from(line.ascent.round() + line.descent.round());
            heading = heading.child(shaped_caption(line, height));
        }
        let total = if small { note_text(16., 700., c.ink) } else { scaled(21., 700., c.ink) };
        let mut count = col().flex_none().max_w_full().when(!small, |v| v.mt(px(6.)));
        for line in total.normal_lines(&count_label(catalog.before_month), px(room), None, w) {
            count = count.child(shaped_caption(line, leading(total.size, 1.25)));
        }
        legend = legend.child(title_hint(heading, period, c)).child(count);
        if self.notebook.filter.month.is_some() {
            let caption = if interface::current() == 1 { "All months" } else { "전체 기간" };
            let link = row().group("notes-link").rounded(px(7.)).min_h(px(interface::size(24.)))
                .when_else(small, |v| v.ml_auto(), |v| v.mt(px(5.)))
                .child(link_label(caption, note_text(12., 550., c.accent), w));
            legend = legend.child(click(link, "note-all-months", cx, |s,_,_| {
                s.notebook.filter.month = None;
                s.notebook.change();
            }));
        }
        let peak = months.iter().map(|m| m.1).max().unwrap_or_default().max(1);
        let mut chart = row().w_full().flex_none().p(px(pad)).mb(px(19.)).border_1().border_color(rgb(c.line))
            .rounded(c.card_radius_or(15.)).bg(rgb(c.card)).gap(px(gap))
            .when(small, |v| v.flex_col().gap(px(8.))).child(legend);
        let height = if tight { 59. } else { 78_f32.max(interface::size(14.) * 5.5) };
        let text = leading(interface::size(12.), 1.33);
        for (block, slice) in months.chunks(if tight { 6 } else { 12 }).enumerate() {
            let mut bars = row().gap(px(gap)).when_else(small, |n| n.w_full(), |n| n.flex_1());
            for (i, (month, count)) in slice.iter().enumerate() {
                let ix = block * 6 + i;
                let selected = self.notebook.filter.month.as_ref() == Some(month);
                let active = selected || w.last_input_was_keyboard() && keyboard::was_focused(("note-month", ix), w);
                let button = BarButton::Browse("note-month", ix);
                let t = if active { 1. } else { self.bar_hover.amount(button) };
                let color = if *count == 0 { c.line } else { mix(c.card, c.accent, 0.55) };
                let face = note_text(12., if selected { 700. } else { 500. }, mix(c.muted, c.accent, t));
                let caption = face.shape(&month_name(month), w);
                let width = (f32::from(caption.width).max(26.) * 0.8).min(26.);
                let bar = div().h(px(((height - text - 18.) * *count as f32 / peak as f32).max(3.)))
                    .rounded_t(px(4.)).w(px(width)).max_w(relative(0.8)).bg(rgb(mix(color, c.accent, t)));
                let cell = col().flex_1().min_w_0().h(px(height)).items_center().justify_end().py(px(6.))
                    .px(px(if small { 1. } else { 6. })).gap(px(6.)).rounded(px(7.))
                    .bg(rgba((c.tint << 8) | (255. * t).round() as u32)).child(bar)
                    .child(shaped_caption(caption, text));
                let hint = format!("{} · {}", month_period(month), count_label(*count));
                let key = month.clone();
                let hit = click(cell, ("note-month", ix), cx, move |s,_,_| {
                    s.notebook.filter.month = (!selected).then(|| key.clone());
                    s.notebook.change();
                });
                bars = bars.child(title_hint(self.bar_button(hit, button, cx), hint, c));
            }
            chart = chart.child(bars);
        }
        chart
    }

    pub(super) fn note_cover(&self, id: usize, width: f32) -> Div {
        let height = width * 1.5;
        let mut shade = shadow(0x0b1b3624, 3., 4.);
        shade.extend(shadow(0x0b1b3618, 1., 1.));
        if self.lib.books[id].cover.is_some() || matches!(self.pictures.get(&id), Some(Some(_))) {
            self.book_cover(id, width, height, 3.).shadow(shade)
        } else {
            self.file_art(width, height, false).flex_none().rounded(px(3.)).shadow(shade)
        }
    }


    fn passage_card(&self, ix: usize, width: f32, small: bool, tight: bool, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let n = &self.notebook;
        let trash_focus = keyboard::was_focused(("note-trash", ix), w);
        let focused = trash_focus || ["note-title", "note-read", "note-copy", "note-expand"]
            .into_iter().any(|id| keyboard::was_focused((id, ix), w));
        let (book_id, note) = &self.lib.notes[ix];
        let id = *book_id;
        let book = &self.lib.books[id];
        let gap = if small { 8. } else { 15. };
        let key = BarButton::Browse("note-title", ix);
        let title = note_text(14., 650., mix(c.ink, c.accent, self.bar_hover.amount(key)));
        let secondary = note_text(12., 430., c.muted);
        let credit = book.credit();
        let natural = title.shape(&book.title, w).width.max(secondary.shape(&credit, w).width);
        let mut byline = col().w(natural).gap(px(4.))
            .child(title.ellipsis(book.title.clone(), leading(title.size, 1.3)).w_full());
        if !credit.is_empty() {
            byline = byline.child(secondary.ellipsis(credit, leading(secondary.size, 1.33)).w_full());
        }
        let link = row().rounded(px(7.)).gap(px(if small { 8. } else { 12. }))
            .child(self.note_cover(id, 34.)).child(byline);
        let open = click(link, ("note-title", ix), cx, move |s,w,cx| s.read(id,w,cx));
        let open = self.bar_button(open, key, cx);
        let mut heading = row().gap(px(gap)).when(tight, |n| n.flex_wrap())
            .child(title_hint(open, format!("{}: {}", interface::tr("도서 열기"), book.title), c));
        if note.page > 0 {
            heading = heading.child(row().flex_none().pl(px(if tight { 42. } else { gap }))
                .when(!tight, |v| v.border_l_1().border_color(rgb(c.line)))
                .child(shaped_caption(secondary.shape(&interface::translated!("{}쪽", number(note.page as usize)), w),
                    leading(secondary.size, 1.33))));
        }
        let copied = n.feedback() == Some(Feedback::Copied(ix));
        let mut actions = row().flex_none().gap(px(if tight { 0. } else { 4. }));
        let items = [
            ("note-read", "BookOpen", "도서 열기"),
            ("note-copy", if copied { "Check" } else { "Copy" }, super::actions::copy_label(copied)),
            ("note-trash", "Trash2Outline", "주석 삭제"),
        ];
        for (i, (name, glyph, tip)) in items.into_iter().enumerate() {
            let key = BarButton::Browse(name, ix);
            let t = if i == 2 && trash_focus && w.last_input_was_keyboard() { 1. }
                else { self.bar_hover.amount(key) };
            let ink = if i == 1 && copied { c.good } else { mix(c.muted, if i == 2 { c.danger } else { c.ink }, t) };
            let hover = if i == 2 { mix(c.card, c.danger, 0.12) } else { c.hover };
            let target = center().size(px(hit_size())).rounded(px(7.))
                .bg(rgba((hover << 8) | (255. * t).round() as u32))
                .child(icon(glyph, 16., ink));
            if i == 2 && !self.lib.local {
                actions = actions.child(target.opacity(0.5));
                continue;
            }
            let action = click(target, (name, ix), cx, move |s,w,cx| match i {
                0 => s.read(id, w, cx),
                1 => s.copy_note(ix, w, cx),
                _ => s.ask_delete_note(ix, w, cx),
            });
            actions = actions.child(explain(self.bar_button(action, key, cx), tip, c));
        }
        let top = row().w_full().items_start().justify_between().gap(px(if small { 8. } else { 16. }))
            .child(heading).child(actions);
        let color = [0xe7ac27, 0x449858, 0x4b8fe3, 0xdf78a4, 0x9762d9, 0xeb8631,
            0xdf5454, 0xa8b95f, 0x269c9b, 0x8c95a5].get(note.marker()).copied().unwrap_or(c.muted);
        let time = note.time();
        let meta_label = |caption: &str| shaped_caption(secondary.shape(caption, w), leading(secondary.size, 1.33));
        let date = meta_label(&date_label(time)).id(("note-time", ix));
        let date = if let Some(at) = time.and_then(chrono::DateTime::from_timestamp_millis) {
            title_hint(date, interface::local_time(at.with_timezone(&chrono::Local)), c)
        } else { date };
        let kind = meta_label(interface::tr(note.kind())).id(("note-kind", ix));
        let meta = row().gap(px(11.))
            .child(title_hint(kind, super::filters::color_caption(note.marker()), c))
            .child(meta_label("·"))
            .child(date);
        let expanded = n.expanded.contains(&ix);
        let short = if n.compact { preview(&note.text) } else { None };
        let text = if expanded { &note.text } else { short.as_ref().unwrap_or(&note.text) };
        let card_pad = if small { 14. } else { 20. };
        let line_width = width - 2. * (card_pad + 1.) - 3. - 14. - if small { 0. } else { 14. };
        let size = 16. * interface::scale();
        let strike = (note.style() == 2).then_some(c.muted);
        let shortened = !expanded && short.is_some();
        // Page through the same shaped rows on hover and selection. Invalidation
        // of the note catalogue discards cached rows before indices are reused.
        let mut quotes = n.quotes.borrow_mut();
        let layout = quotes.get(&ix).filter(|q| q.width == line_width && q.size == size && q.ink == c.ink
            && q.strike == strike && q.shortened == shortened);
        let paragraph = if let Some(layout) = layout { layout.paragraph.clone() } else {
            let face = face(size, 400., c.ink);
            let paragraph = std::rc::Rc::new(Paragraph::quotation(text, face, line_width, leading(size, 1.65), strike, w));
            quotes.insert(ix, QuoteLayout { width: line_width, size, ink: c.ink, strike, shortened, paragraph: paragraph.clone() });
            paragraph
        };
        let quote = self.selectable_paragraph(Passage::Annotation(ix), 0, paragraph, cx).mt(px(5.));
        let mut body = col().w_full().items_start().border_l(px(3.)).border_color(rgb(color)).pl(px(14.)).py(px(2.))
            .when(!small, |v| v.pr(px(14.))).child(meta)
            .child(quote);
        if short.is_some() {
            let more = row().group("notes-link").min_h(px(interface::size(24.))).mt(px(7.)).rounded(px(7.))
                .child(link_label(expand_caption(expanded), note_text(12., 550., c.accent), w));
            body = body.child(click(more,
                ("note-expand", ix), cx, move |s,_,_| {
                    if !s.notebook.expanded.remove(&ix) { s.notebook.expanded.insert(ix); }
                }));
        }
        let mut shade = shadow(0x10182806, 1., 1.);
        shade.extend(shadow(0x10182804, 3., 6.));
        col().w_full().flex_none().rounded(c.card_radius_or(15.)).border_1().border_color(rgb(c.line)).bg(rgb(c.card))
            .shadow(if c.dark { shadow(0x080b1314, 2., 2.5) } else { shade })
            .px(px(card_pad)).py(px(if small { 14. } else { 17. }))
            .gap(px(if small { 12. } else { 16. })).child(top).child(body)
            .when(focused, |n| n.border_color(rgb(c.edge)))
            .id(("annotation", ix)).hover(move |n| n.border_color(rgb(c.edge)))
    }
}

#[cfg(test)]
mod tests {
    use super::{count_label, interface, month_period, preview};

    #[test]
    fn annotation_totals_and_periods_use_the_notebook_language() {
        for (id, title, one, many) in [
            (0, "2026년 주석", "1개", "10개"),
            (1, "2026", "1 annotation", "10 annotations"),
            (2, "2026年の注釈", "1件", "10件"),
        ] {
            interface::with_language(id, || {
                assert_eq!(interface::translated!("{}년 주석", "2026"), title);
                assert_eq!(month_period("2026-02"), ["2026년 2월", "February 2026", "2026年2月"][id]);
                assert_eq!(count_label(1), one);
                assert_eq!(count_label(10), many);
            });
        }
    }

    #[test]
    fn compact_quotes_count_characters_across_lines_and_preserve_surrogate_pairs() {
        let full = "앞\n𠀀".repeat(12);
        assert_eq!(preview(&full), None);
        assert_eq!(preview(&(full.clone() + "끝")), Some(full + "…"));
    }
}
