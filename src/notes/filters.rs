use crate::*;
use crate::shell::BarButton;
use super::{COLORS, NAMES, feed::{link_label, note_text, scaled}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind { Style, Color, Book, Group }

const STYLES: [&str; 3] = ["하이라이트", "밑줄", "취소선"];
const GROUPS: [&str; 2] = ["날짜별", "도서별"];

pub(super) fn color_caption(index: usize) -> &'static str {
    match NAMES[index] {
        "회색" if interface::current() == 2 => "グレー",
        name => name,
    }
}

pub(super) fn hit_size() -> f32 {
    header_hit().max(32.)
}

fn book_height(author: bool) -> f32 {
    let lines = interface::size(13.) + if author { interface::size(12.) } else { 0. };
    (lines * 1.4).max(39.) + 12.
}

impl Kind {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Style => "표시 방식",
            Self::Color => "색상 필터",
            Self::Book => "도서 필터",
            Self::Group => "주석 묶기",
        }
    }

    pub(crate) fn width(self, w: &Window) -> f32 {
        match self {
            Self::Book => 310.,
            Self::Group => {
                // ToolbarDropdown uses max-content with a 172px minimum. Title
                // padding and the checkmark column contribute different widths.
                let heading = popup::menu_face(12., 650., 0);
                let row = popup::menu_face(13., 450., 0);
                let title = heading.shape(interface::tr(self.title()), w).width + px(34.);
                let widest = GROUPS.iter().map(|name| row.shape(interface::tr(name), w).width)
                    .fold(px(0.), Pixels::max);
                f32::from(title.max(widest + px(58.))).max(172.)
            }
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
            Self::Color => color_caption(i),
            Self::Book => return s.lib.books[i].title.clone(),
            Self::Group => GROUPS[i],
        };
        interface::tr(name).to_owned()
    }
}

impl Desk {
    fn note_trigger(&self, kind: Kind, small: bool, width: f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let value = kind.selected(self);
        let menu = Menu::NoteFilter(kind);
        let active = self.menu == menu || (kind != Kind::Group && value.is_some());
        let ink = if active { c.accent } else { c.ink };
        let key = BarButton::Browse("notes-filter", kind as usize);
        let t = self.bar_hover.amount(key);
        let border = if active { mix(c.line, c.accent, 0.55) } else { mix(c.line, c.edge, t) };
        let bg = if active { c.tint } else { mix(c.card, c.panel, t) };
        let caption = kind.caption(value, self);
        let face = if small { note_text(12., 440., ink) } else { scaled(12.5, 440., ink) };
        let gap = if kind == Kind::Group { 6. } else { 11. };
        let limit = if small { 140_f32.min(width * 0.38) } else { 240_f32.min(width * 0.32) };
        let space = limit - gap - if small { 27. } else { 31. };
        let text = face.truncate(&caption, px(space), w);
        let node = row().min_w_0().max_w(px(limit)).h(px(hit_size())).rounded(px(9.)).border_1()
            .border_color(rgb(border)).bg(rgb(bg)).justify_between()
            .pl(px(if small { 8. } else { 11. })).pr(px(if small { 5. } else { 6. })).gap(px(gap))
            .child(shaped_caption(text, face.size))
            .child(icon("ChevronDown", 12., ink));
        let trigger = click(node, ("notes-filter", kind as usize), cx, move |s,w,cx| s.pop(menu,w,cx));
        self.bar_button(trigger, key, cx)
    }

    pub(super) fn note_filters(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let small = width <= 950.;
        let gap = px(if small { 5. } else { 8. });
        let reset = row().h(px(32.)).gap(px(6.)).rounded(px(7.)).child(icon("RotateCcw", 14., c.accent))
            .child(link_label("초기화", note_text(12., 500., c.accent), w));
        let filters = row().flex_wrap().min_w_0().gap(gap)
            .child(self.note_trigger(Kind::Style, small, width, w, cx))
            .child(self.note_trigger(Kind::Color, small, width, w, cx))
            .child(self.note_trigger(Kind::Book, small, width, w, cx))
            .child(click(reset.group("notes-link"), "reset-notes", cx, Self::reset_note_filters));
        let oldest = self.notebook.filter.oldest;
        let key = BarButton::Browse("sort-notes", 0);
        let (ink, bg) = self.bar_colors(key, false);
        let sort = center().size(px(hit_size())).rounded(px(7.)).bg(bg)
            .child(icon(if oldest { "ArrowUp" } else { "ArrowDown" }, 16., ink));
        let sort = click(sort, "sort-notes", cx, |s,_,_| {
            s.notebook.filter.oldest = !s.notebook.filter.oldest;
            s.notebook.change();
        });
        let sort = self.bar_button(sort, key, cx);
        let compact = self.notebook.compact;
        let density = row().gap(px(6.)).h(px(32.)).rounded(px(7.)).group("notes-link")
            .child(icon(if compact { "SquareCheck" } else { "Square" }, 15., c.accent))
            .child(link_label("간결하게 보기", note_text(12., 500., c.accent), w));
        let view = row().gap(gap).ml_auto().flex_wrap()
            .child(self.note_trigger(Kind::Group, small, width, w, cx))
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
        let option = f32::from(popup::list_item_height());
        let mut height = 18. + 16. + 1.4 * interface::size(12.) + option * count as f32;
        if kind == Kind::Book {
            let list = self.notebook.matching_books(&self.lib, &self.notebook.book_query.read(cx).content);
            height += hit_size() + 12.;
            for &(id, _) in list.iter().take(self.notebook.more_books) {
                height += book_height(!self.lib.books[id].author.is_empty());
            }
            if list.is_empty() || list.len() > self.notebook.more_books { height += option; }
        }
        let measured = self.keys.scroll.bounds().size.height;
        if measured > px(0.) { height = f32::from(measured + self.keys.scroll.max_offset().y) + 2.; }
        let right = kind == Kind::Group;
        let (room, below) = self.room_around(button);
        let above = px(height + 14.) > below && room > below;
        let (target, origin) = match (above, right) {
            (true, true) => (Anchor::TopRight, Anchor::BottomRight),
            (true, false) => (Anchor::TopLeft, Anchor::BottomLeft),
            (false, true) => (Anchor::BottomRight, Anchor::TopRight),
            (false, false) => (Anchor::BottomLeft, Anchor::TopLeft),
        };
        anchored().anchor(origin).attach(button, target).offset(point(px(0.), px(if above { -6. } else { 6. })))
    }

    pub(crate) fn note_options(&self, kind: Kind, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let n = &self.notebook;
        let catalog = &n.catalog;
        let title = if kind == Kind::Book {
            interface::translated!("주석을 남긴 도서 · {}권", number(catalog.books.len()))
        } else { interface::tr(kind.title()).to_owned() };
        let font = popup::menu_face(12., 650., c.muted);
        let max_title = kind.width(w) - 34.;
        let title = font.normal_lines(&title, px(max_title), None, w);
        let mut pane = col().w_full().flex_none().child(
            div().flex_none().w_full().p(px(8.)).child(shaped_paragraph(title, max_title, leading(font.size, 1.4)))
        );
        if kind == Kind::Book {
            pane = pane.child(row().gap(px(7.)).mt(px(2.)).mx(px(4.)).mb(px(8.)).px(px(9.)).rounded(c.round(8.))
                .h(px(hit_size() + 2.)).flex_none().bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                .child(icon("Search", 14., c.muted)).child(self.inline_search("clear-note-book", &n.book_query, 13., w, cx)
                    .px(px(12.)).text_size(px(interface::size(13.))))
                .id("note-book-query").track_focus(&n.book_query.focus_handle(cx))
                .focus(move |n| n.border_color(rgb(c.accent))));
        }
        if kind != Kind::Group {
            let total = if kind == Kind::Book { catalog.books.len() } else { catalog.styles.iter().sum() };
            pane = pane.child(self.note_option(kind, None, total, w, cx));
        }
        if kind == Kind::Book {
            let list = n.matching_books(&self.lib, &n.book_query.read(cx).content);
            for &(id, count) in list.iter().take(n.more_books) {
                pane = pane.child(self.note_option(kind, Some(id), count, w, cx));
            }
            if list.is_empty() {
                pane = pane.child(label("검색한 도서가 없습니다.", 13., 450., c.muted).m(px(12.)));
            }
            if list.len() > n.more_books {
                pane = pane.child(button(center().w_full().h(popup::list_item_height()).rounded(px(7.))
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
                    pane = pane.child(self.note_option(kind, Some(id), count, w, cx));
                }
            }
        }
        pane
    }

    fn note_option(&self, kind: Kind, value: Option<usize>, count: usize, w: &Window, cx: &Context<Self>) -> AnyElement {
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
            .h(if book { px(book_height(!self.lib.books[id].author.is_empty())) } else { popup::list_item_height() });
        if kind == Kind::Color && value.is_some() {
            item = item.child(if id == super::UNDERLINE { div().w(px(10.)).h(px(2.)).bg(rgb(c.muted)) }
                else if id == super::STRIKE { center().child(icon("Strikethrough", 11., c.muted)) }
                else { dot(10., COLORS[id]) });
        }
        let text = popup::menu_face(13., 450., ink);
        let secondary = popup::menu_face(12., 450., c.muted);
        let mut words = col().flex_1().min_w_0()
            .child(text.ellipsis(kind.caption(value, self), leading(text.size, 1.4)).w_full());
        if book {
            item = item.child(self.note_cover(id, 26.));
            let author = &self.lib.books[id].author;
            if !author.is_empty() { words = words.child(secondary.ellipsis(author.clone(), leading(secondary.size, 1.4)).w_full()); }
        }
        item = item.child(words);
        if kind != Kind::Group {
            item = item.child(shaped_caption(secondary.shape(&number(count), w), leading(secondary.size, 1.4)));
        }
        item = item.child(center().size(px(15.)).ml(px(-2.)).flex_none().when(active, |n| n.child(icon("Check", 15., ink))));
        if count == 0 && !active { return item.opacity(0.5).into_any_element(); }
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
        let button = self.bar_button(button, key, cx);
        if book { title_hint(button, self.lib.books[id].title.clone(), c).into_any_element() }
        else { button.into_any_element() }
    }
}
