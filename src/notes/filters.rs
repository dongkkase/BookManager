use crate::*;
use crate::shell::BarButton;
use super::{COLORS, NAMES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind { Style, Color, Book, Group }

const STYLES: [&str; 3] = ["하이라이트", "밑줄", "취소선"];
const GROUPS: [&str; 2] = ["날짜별", "도서별"];

impl Kind {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Style => "표시 방식",
            Self::Color => "색상 필터",
            Self::Book => "도서 필터",
            Self::Group => "주석 묶기",
        }
    }

    pub(crate) fn width(self) -> f32 {
        match self {
            Self::Book => 310.,
            Self::Group => 172.,
            _ => 196.,
        }
    }

    fn all(self) -> &'static str {
        match self {
            Self::Style => "모든 표시",
            Self::Color => "모든 색상",
            Self::Book => "모든 도서",
            Self::Group => "",
        }
    }

    fn selected(self, s: &Desk) -> Option<usize> {
        let f = &s.notebook.filter;
        match self {
            Self::Style => f.style,
            Self::Color => f.color,
            Self::Book => f.book,
            Self::Group => Some(f.by_book as usize),
        }
    }

    fn caption(self, index: Option<usize>, s: &Desk) -> String {
        let Some(i) = index else { return interface::tr(self.all()).to_owned(); };
        let name = match self {
            Self::Style => STYLES[i],
            Self::Color => NAMES[i],
            Self::Book => return s.lib.books[i].title.clone(),
            Self::Group => GROUPS[i],
        };
        interface::tr(name).to_owned()
    }
}

impl Desk {
    fn note_trigger(&self, kind: Kind, small: bool, width: f32, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let value = kind.selected(self);
        let menu = Menu::NoteFilter(kind);
        let active = self.menu == menu || (kind != Kind::Group && value.is_some());
        let ink = if active { c.accent } else { c.ink };
        let node = row().min_w_0().max_w(px((if small { 140_f32 } else { 240. }).min(width * 0.38)))
            .h(px(interface::row_height(32.))).rounded(px(9.)).border_1()
            .border_color(rgb(if active { mix(c.line, c.accent, 0.55) } else { c.line }))
            .bg(rgb(if active { c.tint } else { c.card })).justify_between()
            .pl(px(if small { 8. } else { 11. })).pr(px(if small { 5. } else { 6. }))
            .gap(px(if kind == Kind::Group { 4. } else { 9. }))
            .child(line(kind.caption(value, self), if small { 12. } else { 12.5 }, 440., ink))
            .child(icon("ChevronDown", 13., ink));
        click(node, ("notes-filter", kind as usize), cx, move |s,w,cx| s.pop(menu,w,cx))
            .when(!active, |n| n.hover(move |n| n.border_color(rgb(c.edge)).bg(rgb(c.panel))))
    }

    pub(super) fn note_filters(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let small = width <= 950.;
        let gap = px(if small { 5. } else { 8. });
        let reset = row().h(px(32.)).gap(px(6.)).rounded(px(7.)).child(icon("RotateCcw", 14., c.accent))
            .child(label("초기화", 12., 500., c.accent).group_hover("notes-link", |v| v.underline()));
        let filters = row().flex_wrap().min_w_0().gap(gap)
            .child(self.note_trigger(Kind::Style, small, width, cx))
            .child(self.note_trigger(Kind::Color, small, width, cx))
            .child(self.note_trigger(Kind::Book, small, width, cx))
            .child(click(reset.group("notes-link"), "reset-notes", cx, Self::reset_note_filters));
        let oldest = self.notebook.filter.oldest;
        let sort = center().size(px(interface::row_height(32.))).rounded(px(7.)).group("note-sort")
            .child(icon(if oldest { "ArrowUp" } else { "ArrowDown" }, 16., c.muted)
                .group_hover("note-sort", move |n| n.text_color(rgb(c.ink))));
        let sort = click(sort, "sort-notes", cx, |s,_,_| {
            s.notebook.filter.oldest = !s.notebook.filter.oldest;
            s.notebook.change();
        }).hover(move |n| n.bg(rgb(c.hover)));
        let compact = self.notebook.compact;
        let density = row().gap(px(6.)).h(px(32.)).rounded(px(7.)).group("notes-link")
            .child(icon(if compact { "SquareCheck" } else { "Square" }, 15., c.accent))
            .child(label("간결하게 보기", 12., 500., c.accent).group_hover("notes-link", |v| v.underline()));
        let view = row().gap(gap).ml_auto().flex_wrap()
            .child(self.note_trigger(Kind::Group, small, width, cx))
            .child(explain(sort, if oldest { "오래된순" } else { "최신순" }, c))
            .child(click(density, "compact-notes", cx, |s,_,_| {
                s.notebook.compact = !s.notebook.compact;
                s.notebook.expanded.clear();
            }));
        row().w_full().flex_none().flex_wrap().gap(gap).child(filters).child(view)
    }

    pub(crate) fn note_filter_anchor(&self, kind: Kind, button: Bounds<Pixels>, cx: &Context<Self>) -> Anchored {
        let count = match kind {
            Kind::Style => 4,
            Kind::Group => 2,
            Kind::Color => 11 + self.notebook.catalog.colors[10..].iter().filter(|n| **n > 0).count(),
            Kind::Book => 1,
        };
        let mut height = interface::row_height(33.) * (count + 1) as f32 + 18.;
        if kind == Kind::Book {
            let total = self.notebook.matching_books(&self.lib, &self.notebook.book_query.read(cx).content).len();
            height += interface::row_height(44.) + total.min(self.notebook.more_books) as f32 * interface::row_height(51.);
            if total == 0 || total > self.notebook.more_books { height += interface::row_height(33.); }
        }
        let right = kind == Kind::Group;
        let above = f32::from(button.bottom()) + height + 14. > self.height && button.top() > px(self.height) - button.bottom();
        let (target, origin) = match (above, right) {
            (true, true) => (Anchor::TopRight, Anchor::BottomRight),
            (true, false) => (Anchor::TopLeft, Anchor::BottomLeft),
            (false, true) => (Anchor::BottomRight, Anchor::TopRight),
            (false, false) => (Anchor::BottomLeft, Anchor::TopLeft),
        };
        anchored().anchor(origin).attach(button, target).offset(point(px(0.), px(if above { -6. } else { 6. })))
    }

    pub(crate) fn note_options(&self, kind: Kind, cx: &Context<Self>) -> Div {
        let c = self.c;
        let n = &self.notebook;
        let catalog = &n.catalog;
        let mut pane = col().w_full().flex_none();
        if kind == Kind::Book {
            let heading = interface::translated!("주석을 남긴 도서 · {}권", number(catalog.books.len()));
            pane = pane.child(row().h(px(interface::row_height(33.))).px(px(8.)).child(line(heading, 12., 650., c.muted)))
                .child(row().gap(px(7.)).mt(px(2.)).mx(px(4.)).mb(px(8.)).px(px(9.)).rounded(c.round(8.))
                    .h(px(interface::row_height(34.))).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                    .child(icon("Search", 14., c.muted)).child(div().flex_1().min_w_0().text_size(px(interface::size(13.))).child(n.book_query.clone()))
                    .id("note-book-query").track_focus(&n.book_query.focus_handle(cx))
                    .in_focus(move |n| n.border_color(rgb(c.accent))));
        } else {
            pane = pane.child(popup::menu_heading(kind.title(), c));
        }
        if kind != Kind::Group {
            let total = if kind == Kind::Book { catalog.books.len() } else { catalog.styles.iter().sum() };
            pane = pane.child(self.note_option(kind, None, total, cx));
        }
        if kind == Kind::Book {
            let list = n.matching_books(&self.lib, &n.book_query.read(cx).content);
            for &(id, count) in list.iter().take(n.more_books) {
                pane = pane.child(self.note_option(kind, Some(id), count, cx));
            }
            if list.is_empty() {
                pane = pane.child(label("검색한 도서가 없습니다.", 13., 450., c.muted).m(px(12.)));
            }
            if list.len() > n.more_books {
                pane = pane.child(button(center().w_full().h(px(interface::row_height(33.))).rounded(px(7.))
                    .child(label("도서 더 보기", 13., 500., c.accent)), "notes-more-books", c, cx, |s,_,_| s.notebook.more_books += 20));
            }
        } else {
            let counts: &[usize] = match kind {
                Kind::Style => &catalog.styles,
                Kind::Color => &catalog.colors,
                _ => &[1, 1],
            };
            for (id, &count) in counts.iter().enumerate() {
                if id < COLORS.len() || count > 0 {
                    pane = pane.child(self.note_option(kind, Some(id), count, cx));
                }
            }
        }
        pane
    }

    fn note_option(&self, kind: Kind, value: Option<usize>, count: usize, cx: &Context<Self>) -> AnyElement {
        let c = self.c;
        let active = value == kind.selected(self);
        let id = value.unwrap_or(usize::MAX);
        let name = match kind {
            Kind::Style => "note-style",
            Kind::Color => "note-ink",
            Kind::Book => "note-book",
            Kind::Group => "note-group",
        };
        let key = BarButton::Browse(name, id);
        let t = self.bar_hover.amount(key);
        let ink = if active { c.accent } else { mix(c.ink, c.accent, t) };
        let bg = if active { rgb(mix(c.tint, c.hover, t)) } else { rgba((c.hover << 8) | (255. * t) as u32) };
        let book = kind == Kind::Book && value.is_some();
        let mut item = row().w_full().flex_none().px(px(9.)).gap(px(9.)).rounded(px(7.)).bg(bg)
            .h(px(interface::row_height(if book { 51. } else { 33. })));
        if kind == Kind::Color && value.is_some() {
            item = item.child(if id == super::UNDERLINE { div().w(px(10.)).h(px(2.)).bg(rgb(c.muted)) }
                else if id == super::STRIKE { center().child(icon("Strikethrough", 11., c.muted)) }
                else { dot(10., COLORS[id]) });
        }
        let mut words = col().flex_1().min_w_0().child(line(kind.caption(value, self), 13., 450., ink));
        if book {
            item = item.child(self.note_cover(id, 26.));
            let author = &self.lib.books[id].author;
            if !author.is_empty() { words = words.child(line(author.clone(), 12., 450., c.muted)); }
        }
        item = item.child(words);
        if kind != Kind::Group { item = item.child(label(number(count), 12., 450., c.muted)); }
        item = item.child(center().size(px(15.)).flex_none().when(active, |n| n.child(icon("Check", 15., ink))));
        if count == 0 && !active { return item.opacity(0.45).into_any_element(); }
        let button = click(item, (name, id), cx, move |s,w,cx| {
            match kind {
                Kind::Style => s.notebook.filter.style = value,
                Kind::Color => s.notebook.filter.color = value,
                Kind::Group => s.notebook.filter.by_book = id == 1,
                Kind::Book => return s.choose_note_book(value, w, cx),
            }
            if !active { s.notebook.change(); }
            s.menu = Menu::None;
            s.focus.focus(w, cx);
        });
        keyboard::checked(active);
        self.bar_button(button, key, cx).into_any_element()
    }
}
