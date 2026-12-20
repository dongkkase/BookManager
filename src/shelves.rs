use super::*;
use chrono::{DateTime, Local};
use crate::metadata::Field;
pub(crate) mod rows;

impl Desk {
    fn detail_length(&self) -> f32 {
        if !self.detail {
            0.
        } else if self.right_detail {
            self.detail_size.clamp(215., ((self.width - self.left()) * 0.50).max(215.))
        } else {
            let selected = !self.browser.selection.indices.is_empty();
            let available = self.height - self.search_extra() - if self.audio.is_some() { 64. } else { 0. }
                - if self.extra_bar() { 35. } else { 0. };
            (self.detail_size - if selected { 13. } else { 0. }).min((available - 435.).max(105.))
        }
    }
    fn extra_bar(&self) -> bool {
        self.show_initials || self.browser.filter_on() || self.browser.group != Group::Off || self.browser.route.recent().is_some()
    }
    pub fn measure_grid(&self) -> Grid {
        let detail = self.detail_length();
        let width = self.width - self.left() - if self.right_detail { detail } else { 0. };
        let origin =
            156. + self.search_extra() + self.author_header_size() + if self.extra_bar() { 35. } else { 0. } + if self.browser.view == View::Table { 35. } else { 0. };
        let height = self.height - origin - 35. - 47. - if self.right_detail { 0. } else { detail }
            - if self.audio.is_some() { 64. } else { 0. };
        let content = (width - 82.).max(132.);
        let size = self.scales[self.browser.view as usize];
        let (cols, cover, step) = match self.browser.view {
            View::Grid => {
                let caption_height=68.+2.*(interface::size(17.)-17.);
                let limit = ((height - caption_height) / 1.5).max(45.);
                let requested = (72. + size * 0.52 + (size - 75.).max(0.)).round().min(limit);
                let n = ((content + 18.) / (requested + 18.)).floor().max(1.);
                let cover = ((content + 18.) / n - 18.).min(requested * 1.1).min(limit).floor().max(40.);
                (n as usize, cover, (cover * 1.5).round() + caption_height)
            }
            View::Tile => {
                let desired = ((234. + size * 1.8)*interface::scale().max(1.)).round().max(260.);
                let n = ((content + 16.) / (desired + 16.)).floor().max(1.);
                let cover = (52. + size * 0.56).round().min(((content + 16.) / n - 16.) * 0.36)
                    .min(((height - 30.) / 1.5).max(45.));
                (n as usize, cover, ((cover * 1.5).round() + 30.).max(30.+interface::size(93.)))
            }
            View::Table => {
                let cover = (32. + size * 0.28).round() / 1.5;
                (1, cover, interface::row_height((36. + size * 0.42).round()))
            }
        };
        Grid { cols, cover, step, origin, width, height }
    }
    pub fn reveal(&self, ix: usize, strategy: ScrollStrategy) {
        let rows=self.shelf_rows();
        if rows.grouped() {
            let handle=&self.grid_scroll.0.borrow().base_handle;
            let actual=f32::from(handle.bounds().size.height);
            rows.reveal(ix,strategy,handle,if actual>0. {actual} else {self.grid.height});
            return;
        }
        let cols = self.grid.cols.max(1);
        let last = self.browser.entries.len().saturating_sub(1);
        self.grid_scroll.scroll_to_item(ix.min(last) / cols, strategy);
    }
    pub fn jump_to(&mut self, ix: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.browser.entries.is_empty() {
            return;
        }
        let ix = ix.min(self.browser.entries.len() - 1);
        self.reveal(
            ix,
            if ix == 0 {
                ScrollStrategy::Top
            } else if ix + 1 == self.browser.entries.len() {
                ScrollStrategy::Bottom
            } else {
                ScrollStrategy::Center
            },
        );
        self.jump.update(cx, |t, cx| t.set(&(ix + 1).to_string(), w, cx));
        self.grid_offset = ix;
        self.focus.focus(w, cx);
        self.menu = Menu::None;
        cx.on_next_frame(w, |_, _, cx| cx.notify());
        cx.notify();
    }
    pub fn library_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let last = self.grid;
        let g = self.measure_grid();
        let resized=last.cols!=g.cols || last.step!=g.step || last.height!=g.height;
        let keep=resized && last.cols>0 && !self.visible.is_empty() &&
            self.grid_scroll.0.borrow().base_handle.bounds().size.height>px(0.);
        self.grid = g;
        if keep {
            if let Some(i)=self.browser.selection.active.filter(|i|self.visible.contains(i)) {
                self.reveal(i,ScrollStrategy::Nearest);
            } else {
                self.reveal(self.visible.start,ScrollStrategy::Top);
            }
        }
        self.table.clamp(g.width);
        if last.cols != g.cols || last.height != g.height || last.step != g.step || last.origin != g.origin {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        let mut body = self.controls(keyboard::Area::Toolbar,|s| {
            col().relative().h_full().flex_1().child(s.path_bar(cx)).child(s.filter_bar(cx))
        });
        if let Route::Author(id)=self.browser.route {
            self.request_author(id,w,cx);
            body=body.child(self.author_header(id,false,cx));
        }
        if self.extra_bar() {
            body = body.child(self.filter_tags(cx));
        }
        let mut results = col().h_full().flex_1();
        let is_table = self.browser.view == View::Table;
        if is_table {
            results = results.child(self.table_header(cx));
        }
        let scroll = self.grid_scroll.0.borrow().base_handle.clone();
        let n = self.browser.entries.len();
        let rows = n.div_ceil(g.cols);
        let mut list=col().relative().flex_1().w_full().overflow_hidden().id("content-area")
            .on_mouse_down(MouseButton::Left,cx.listener(Self::begin_area));
        if is_table { list = list.on_scroll(cx.listener(Self::table_wheel)); }
        let map=self.shelf_rows();
        if rows==0 && let Some(notice)=self.directory_notice(false,cx) {
            self.visible=0..0;
            list=list.child(notice);
        } else if map.grouped() {
            let items=self.grouped_list(&map,g,&scroll,w,cx);
            list=list.child(items).child(self.scroll_thumb(&scroll,g.height,1,cx));
        } else if rows == 0 {
            self.visible = 0..0;
            let missing = self.browser.route == Route::Missing;
            let text = if self.browser.needs_results(&self.lib) {
                "서재를 검색하고 있습니다."
            } else if missing && self.lib.detecting_gaps {
                "서재의 시리즈와 권·화 번호를 확인하고 있습니다."
            } else if missing && self.volumes.warning.is_some() {
                self.volumes.warning.unwrap_or_default()
            } else if !self.browser.groups.is_empty() {
                "모든 그룹이 접혀 있습니다."
            } else if self.browser.filter_on() {
                "검색 조건에 맞는 항목이 없습니다."
            } else if missing {
                "파일명에서 누락된 권·화를 찾지 못했습니다."
            } else if self.browser.route == Route::Notes {
                "책을 읽으며 저장한 책갈피와 강조가 여기에 표시됩니다."
            } else if self.browser.route == Route::Collections {
                "함께 보고 싶은 책과 폴더를 모아 보세요."
            } else if matches!(self.browser.route, Route::Collection(_)) {
                "서재에서 책이나 폴더를 우클릭해 이 컬렉션에 추가하세요."
            } else {
                "표시할 항목이 없습니다."
            };
            let mut empty = col()
                .items_center()
                .justify_center()
                .flex_1()
                .gap(px(13.))
                .child(icon("SearchX", 33., c.edge))
                .child(label(text, 14., 640., c.muted));
            if !self.browser.groups.is_empty() {
                empty = empty.child(button(chip("ChevronDown", "모두 펼치기", c), "expand-groups", c, cx,
                    |s,w,cx| s.fold_groups(None, false, w, cx)));
            } else if self.browser.filter_on() {
                empty = empty.child(button(
                    chip("RotateCcw", "검색 조건 초기화", c),
                    "reset-search",
                    c,
                    cx,
                    |s, w, cx| {
                        s.browser.reset_filters();
                        s.apply_search(String::new(), w, cx);
                    },
                ));
            } else if self.lib.local && self.browser.route == Route::Collections {
                empty = empty.child(button(chip("Plus", "새 컬렉션", c), "empty-new-list", c, cx, Desk::new_collection));
            } else if self.lib.local && matches!(self.browser.route, Route::Collection(_)) {
                empty = empty.child(button(chip("LibraryBig", "전체 도서 보기", c), "empty-list-all", c, cx,
                    |s, w, cx| s.go(Route::All, w, cx)));
            } else if self.lib.local && !missing && self.browser.route != Route::Notes {
                empty = empty.child(button(chip("FolderOpen", "폴더 열기", c), "empty-open", c, cx, Desk::pick));
            }
            list = list.child(empty);
        } else {
            let items = uniform_list(
                "entries",
                rows,
                cx.processor(move |s, range: std::ops::Range<usize>, w, cx| {
                    s.visible = (range.start * g.cols)..(range.end * g.cols).min(n);
                    range.map(|i| s.result_row(i*g.cols..((i+1)*g.cols).min(n), g, w, cx)).collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&self.grid_scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
            list = list.child(items);
            list = list.child(self.scroll_thumb(&scroll, g.height, 1, cx));
        }
        if !self.browser.letters.is_empty() && g.height > 92. {
            list = list.child(self.initial_index(g, cx));
        }
        if is_table && self.table.max(g.width) > 0. {
            list = list.child(self.table_track(cx));
        }
        results = results.child(list).child(self.status_bar(g.width, cx));
        let mut panel = if self.right_detail { row().items_stretch() } else { col() };
        panel = panel.relative().flex_1().w_full().min_h_0().child(results);
        if let Some(view)=self.controls(keyboard::Area::Details,|s|s.detail.then(||s.details(w,cx))) {
            panel = panel.child(view);
        }
        if !self.right_detail {
            let toggle = button(
                center()
                    .w(px(38.))
                    .h(px(24.))
                    .rounded(px(8.))
                    .bg(rgb(c.card))
                    .border_1()
                    .border_color(rgb(c.edge))
                    .shadow(shadow(0x1a29430a, 3., 13.))
                    .child(icon(if self.detail { "ChevronDown" } else { "ChevronUp" }, 14., c.muted)),
                "detail-handle",
                c,
                cx,
                |s, _, _| s.detail = !s.detail,
            );
            panel = panel.child(
                div()
                    .absolute()
                    .left(px(g.width * 0.5 - 19.))
                    .bottom(px((self.detail_length() - 15.).max(0.)))
                    .child(toggle),
            );
        }
        body.child(panel)
    }

    fn letter_jump(&mut self, slot: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&key) = self.browser.letters.get(slot) else { return; };
        let Some(ix) = self.browser.reveal_letter(key, &self.lib) else { return; };
        self.letter_at = Some(slot);
        self.jump_to(ix, w, cx);
        self.letters.scroll_to_item(slot, ScrollStrategy::Nearest);
        self.letter_focus.focus(w, cx);
        cx.notify();
    }
    pub fn letter_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let n = self.browser.initials.len();
        if n == 0 { return false; }
        let ix = self.letter_at.unwrap_or_default().min(n-1);
        let next = match key {
            "up" | "left" => ix.saturating_sub(1),
            "down" | "right" => (ix + 1).min(n-1),
            "home" => 0, "end" => n-1,
            "enter" | "space" => { self.focus.focus(w,cx); return true; }
            _ => return false,
        };
        self.letter_jump(next,w,cx);
        true
    }
    pub fn letter_pointer(&mut self, y: f32, w: &mut Window, cx: &mut Context<Self>) {
        let n = self.browser.initials.len();
        if n == 0 { return; }
        let step = ((self.grid.height - 30.) / n as f32).clamp(13., 21.);
        let handle = self.letters.0.borrow().base_handle.clone();
        let area = handle.bounds();
        let top = f32::from(area.origin.y);
        let height = f32::from(area.size.height);
        let mut offset = -f32::from(handle.offset().y);
        if y < top + 7. || y > top + height - 7. {
            offset = (offset + if y < top + 7. { -step } else { step })
                .clamp(0., f32::from(handle.max_offset().y).max(0.));
            handle.set_offset(point(px(0.), px(-offset)));
        }
        let ix = (((y-top).clamp(0.,height.max(0.))+offset)/step).floor() as usize;
        if self.letter_at != Some(ix.min(n-1)) { self.letter_jump(ix.min(n-1), w,cx); }
    }
    fn initial_index(&self, g: Grid, cx: &Context<Self>) -> Div {
        let c = self.c;
        let n = self.browser.initials.len();
        let step = ((g.height - 30.) / n.max(1) as f32).clamp(13., 21.);
        let height = (n as f32 * step + 12.).min(g.height - 14.);
        let index = col()
            .id("index-scroll")
            .track_focus(&self.letter_focus)
            .overflow_hidden()
            .h(px(height))
            .w(px(28.))
            .items_center()
            .py(px(5.))
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(c.line))
            .bg(rgb(c.panel));
        let rail = uniform_list("letters", n, cx.processor(move |s, range: std::ops::Range<usize>,_,cx| {
            range.map(|i| {
                let key = s.browser.letters[i];
                center().id(("index", i)).h(px(step)).flex_none().w(px(25.)).rounded(px(6.))
                    .when(s.letter_at == Some(i),|n| n.bg(rgb(c.tint))).cursor_pointer()
                    .child(label(library::initial_label(key),10.,680.,c.muted))
                    .on_mouse_down(MouseButton::Left,cx.listener(move |s,_,w,cx| {
                        if s.show_initials {
                            s.browser.initial_filter = Some(key);
                            s.show_initials = false;
                            s.refresh(w,cx);
                        } else {
                            s.drag = Some(Drag::Letters);
                            s.letter_jump(i,w,cx);
                        }
                        cx.stop_propagation();
                    }))
            }).collect::<Vec<_>>()
        })).size_full().track_scroll(&self.letters);
        div()
            .absolute()
            .right(px(if self.browser.entries.len() <= g.cols { 6. } else { 16. }))
            .top(px((g.height - height) * 0.5))
            .child(index.child(rail))
    }

    fn result_row(&mut self, entries: std::ops::Range<usize>, g: Grid, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let view = self.browser.view;
        let (cell,gap,left,top)=g.cell_metrics(view);
        let mut out=row().items_start().w_full().h(px(g.step)).flex_none().pt(px(top)).pl(px(left)).gap(px(gap));
        for ix in entries {
            let entry = self.browser.entries[ix];
            self.request_entry_covers(entry,w,cx);
            let active = self.browser.selection.indices.contains(&ix);
            let child = match view {
                View::Grid => self.thumbnail(entry, cell, g.cover, active),
                View::Tile => self.tile(entry, cell, g.cover, active),
                View::Table => self.table_row(entry, cell, g.cover, active),
            };
            let item = child
                .id(("result", ix))
                .cursor_pointer()
                .hover(move |n| n.bg(rgb(if active { c.tint } else { c.hover })))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s,e,w,cx|s.begin_lift(ix,e,w,cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.context_row(ix,w,cx);
                    }),
                )
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if s.dragged_item() {return;}
                    let m = e.modifiers();
                    if e.click_count() >= 2 {
                        s.show_entry(entry, w, cx);
                    } else {
                        s.choose(ix, m.shift, m.platform || m.control, w, cx);
                    }
                }));
            out = out.child(item);
        }
        out
    }
    fn picture(&self, entry: Entry, width: f32, height: f32, selected: bool, show_count: bool) -> Div {
        if let Entry::Author(id)=entry {
            return center().w(px(width)).h(px(height)).child(self.author_avatar(id,width.min(height)));
        }
        let c = self.c;
        let mut pic = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(4.))
            .shadow(shadow(0x121f3230, 3., 6.))
            .bg(rgb(c.soft));
        if let Some(id) = entry.book(&self.lib) {
            let b = &self.lib.books[id];
            if self.lib.local && width < 44. && self.pictures.get(&id).and_then(Option::as_ref).is_none() {
                pic = pic.child(self.file_art(width, height, false));
            } else {
                pic = pic.child(self.book_cover(id, width, height, 3.));
            }
            if width > 66. {
                let mut tags = row().absolute().right(px(4.)).top(px(4.)).gap(px(4.));
                let pill = || {
                    center()
                        .px(px(4.))
                        .h(px(18.))
                        .rounded(px(6.))
                        .bg(rgba(0x101821dc))
                        .border_1()
                        .border_color(rgba(0xffffff38))
                };
                if self.show_pages && show_count && b.pages > 0 {
                    let mut page = pill().gap(px(2.));
                    if b.rating > 0 && width > 105. && !selected {
                        page = page.child(icon("StarFill", 10., 0xfad052));
                    }
                    tags = tags.child(page.child(label(format!("{}p", b.pages), 10., 720., 0xffffff)));
                }
                if self.show_progress && b.percent > 0 && width > 81. {
                    tags = tags.child(pill().child(icon(
                        if b.percent == 100 { "BookCheck" } else { "BookOpenFill" },
                        10.,
                        if b.percent == 100 { 0xaeb8bc } else { 0xf6a22f },
                    )));
                }
                if b.marks > 0 && width > 90. {
                    tags = tags.child(pill().child(icon("BookmarkFill", 10., 0xf5cb43)));
                }
                pic = pic.child(tags);
                if let Some(&hits)=self.lib.duplicate_counts.get(&id).filter(|&&v|v>0) {
                    pic=pic.child(pill().absolute().left(px(4.)).bottom(px(if selected && show_count && b.rating>0 {27.} else {7.})).bg(rgb(0x855006))
                        .child(label(interface::translated!("후보 {}",number(hits)),10.,700.,0xffffff)));
                }
                if self.show_progress && b.percent > 0 {
                    pic = pic.child(
                        percentage(
                            b.percent,
                            width,
                            4.,
                            if b.percent < 100 { 0x985307 } else { c.muted },
                            0xf4f7ffde,
                        )
                        .absolute()
                        .bottom_0()
                        .left_0(),
                    );
                }
                if selected && show_count {
                    pic = pic.child(
                        center()
                            .absolute()
                            .left(px(5.))
                            .top(px(5.))
                            .size(px(20.))
                            .rounded(px(5.))
                            .bg(rgb(c.accent))
                            .child(icon("Check", 12., c.button)),
                    );
                    if b.rating > 0 {
                        pic = pic.child(
                            pill()
                                .absolute()
                                .left(px(5.))
                                .bottom(px(7.))
                                .gap(px(3.))
                                .child(icon("StarFill", 11., 0xfad052))
                                .child(label(b.rating_label(), 10., 650., 0xfad052)),
                        );
                    }
                }
            }
        } else {
            let samples = self.loaded_covers(entry);
            if self.lib.local && matches!(entry, Entry::Folder(_)) && samples.is_empty() {
                return pic.child(self.file_art(width, height, true));
            }
            if samples.is_empty() {
                pic = pic.child(center().size_full().bg(rgb(c.tint)).rounded(px(6.)).child(icon(
                    if matches!(entry, Entry::Author(_)) { "User" }
                        else if matches!(entry,Entry::Collection(_)) { "Layers" } else { "Folder" },
                    width * 0.47,
                    c.accent,
                )));
            } else {
                let offset = (width*0.063).clamp(1.,8.);
                let inset = offset * samples.len().saturating_sub(1) as f32;
                for (i, id) in samples.into_iter().enumerate().rev() {
                    pic = pic.child(
                        self.book_cover(id, width-inset, height-inset, 4.)
                            .absolute()
                            .left(px(i as f32 * offset))
                            .top(px(inset-i as f32 * offset))
                            .shadow(shadow(0x121f3230,2.,4.))
                            .border_1()
                            .border_color(rgb(c.bg)),
                    );
                }
                pic = pic.child(
                    center().absolute().left(px(3.)).top(px(3.)).size(px(26f32.min(width*0.65))).rounded(px(5.)).bg(rgb(c.card)).child(
                        icon(
                            if matches!(entry, Entry::Collection(_)) { "Layers" } else { "FolderFill" },
                            19f32.min(width*0.52),
                            c.accent,
                        ),
                    ),
                );
            }
        }
        if selected && show_count {
            pic = pic.child(
                div()
                    .absolute()
                    .left(px(-5.))
                    .top(px(-5.))
                    .w(px(width + 10.))
                    .h(px(height + 10.))
                    .rounded(px(8.))
                    .border_2()
                    .border_color(rgb(c.accent)),
            );
        }
        pic
    }
    fn display_title(&self, entry: Entry) -> String {
        self.gap(entry).map_or_else(|| entry.display(&self.lib,self.browser.route).to_owned(), |g| g.title.clone())
    }
    fn thumbnail(&self, entry: Entry, cell: f32, cover: f32, selected: bool) -> Div {
        let c = self.c;
        let height = (cover * 1.5).round() + 1.;
        let subtitle = match (self.browser.route, entry) {
            (Route::Missing, Entry::Book(i)) if !self.lib.local => match i {
                4 => "3, 6권 누락",
                8 => "2권 누락",
                _ => "4, 5권 누락",
            }
            .to_owned(),
            _ => self.gap(entry).map_or_else(|| entry.info(&self.lib), |g| g.label()),
        };
        col()
            .w(px(cell))
            .flex_none()
            .rounded(px(8.))
            .p(px(6.))
            .when(selected, |n| n.bg(rgb(c.tint)))
            .child(self.picture(entry, cover, height, selected, true))
            .child(
                line(self.display_title(entry), 12., 660., if selected { c.accent } else { c.ink })
                    .line_height(px(interface::size(17.)))
                    .mt(px(7.)),
            )
            .child(line(subtitle, 11., 520., c.caption()).line_height(px(interface::size(17.))).mt(px(2.)))
    }
    fn tile(&self, entry: Entry, cell: f32, cover: f32, selected: bool) -> Div {
        let c = self.c;
        let height = (cover * 1.5).round() + 1.;
        let body_height=height.max(interface::size(93.));
        let mut details = col()
            .flex_1()
            .h(px(body_height))
            .pt(px(3.))
            .child(line(self.display_title(entry), 13., 680., c.ink).mb(px(7.)));
        if let Some(i) = entry.book(&self.lib) {
            let book = &self.lib.books[i];
            let desc = if let Some(note) = entry.note(&self.lib) {
                note.label()
            } else if let Some(gap) = self.gap(entry) {
                gap.label()
            } else if book.author.is_empty() {
                book.name()
            } else {
                format!("{} · {} · {}", book.author, book.publisher, book.genre)
            };
            let mut counts = self.lib.duration(i).unwrap_or_else(|| {
                if book.pages > 0 { format!("{}p", book.pages) } else { bytes(book.size) }
            });
            if book.rating > 0 {
                counts.push_str(&format!(" · ★  {}", book.rating_label()));
            }
            if let Some(&n)=self.lib.duplicate_counts.get(&i) {counts.push_str(&format!(" · {}",interface::translated!("중복 후보 {}건",number(n))));}
            let summary = entry.note(&self.lib).map(|n| n.snippet()).or_else(|| self.lib.summary(i))
                .unwrap_or_else(|| "줄거리 정보가 없습니다.".to_owned());
            details = details
                .child(line(desc, 11., 520., c.muted))
                .child(line(counts, 11., 550., c.muted))
                .child(line(summary, 11., 500., c.muted).mt(px(9.)));
        } else {
            details = details.child(line(entry.info(&self.lib), 12., 530., c.muted)).child(label(
                entry.size_label(&self.lib),
                11.,
                570.,
                c.muted,
            ));
        }
        row()
            .w(px(cell))
            .h(px(body_height + 20.))
            .flex_none()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(c.line))
            .p(px(9.))
            .gap(px(15.))
            .overflow_hidden()
            .when(selected, |n| n.border_2().border_color(rgb(c.accent)).p(px(8.)).bg(rgb(c.tint)))
            .child(self.picture(entry, cover, height, selected, false))
            .child(details)
    }
}

pub(crate) fn format_date(seconds: i64, with_seconds: bool) -> String {
    let date = DateTime::from_timestamp(seconds, 0).unwrap_or_default().with_timezone(&Local);
    let (d, t) = if with_seconds { ("%Y. %m. %d.", "%I:%M:%S") } else { ("%Y. %m. %d.", "%I:%M") };
    format!(
        "{} {} {}",
        date.format(d),
        interface::tr(if date.format("%p").to_string() == "PM" { "오후" } else { "오전" }),
        date.format(t)
    )
}
impl Desk {
    pub fn set_sort(&mut self, sort: Sort, w: &mut Window, cx: &mut Context<Self>) {
        self.browser.descending = if self.browser.sort == sort {
            !self.browser.descending
        } else {
            matches!(sort, Sort::Activity | Sort::Date | Sort::Size | Sort::Rating | Sort::Progress | Sort::Column(6))
        };
        self.browser.sort = sort;
        self.refresh(w, cx);
    }
    fn table_row(&self, entry: Entry, cell: f32, cover: f32, selected: bool) -> Div {
        let c = self.c;
        let ink = if selected { c.accent } else { c.ink };
        let muted = if selected { c.accent } else { c.caption() };
        let mut item = row().relative().ml(px(-self.table.offset)).h(px(self.grid.step)).flex_none().when(selected, |e| {
            e.bg(rgb(c.tint)).child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(rgb(c.accent)))
        });
        let book = entry.book(&self.lib).map(|id| &self.lib.books[id]);
        for column in self.table.saved.columns.iter().filter(|c| c.visible) {
            let (i, width) = (column.index(), column.width as f32);
            let mut field = row().w(px(width)).flex_none().px(px(5.)).overflow_hidden();
            match i {
                0 => {
                    if let Some(b) = book
                        && b.percent > 0
                    {
                        let color = if b.percent == 100 { c.muted } else { c.gold };
                        field = field.child(
                            col()
                                .gap(px(3.))
                                .child(center().gap(px(1.)).child(icon("BookOpen", 11., color)).child(label(
                                    format!("{}%", b.percent),
                                    10.,
                                    530.,
                                    color,
                                )))
                                .child(percentage(b.percent, width - 12., 3., color, (c.line << 8) | 255)),
                        );
                    }
                }
                1 => {
                    if book.is_some_and(|b| b.marks > 0) {
                        field = field.justify_center().child(icon("BookmarkFill", 13., 0xeab639));
                    }
                }
                2 => field = field.justify_center().child(self.picture(entry, cover, cover * 1.5, false, false)),
                _ if let Some(note) = entry.note(&self.lib) => {
                    let text = match i {
                        3 => note.kind().to_owned(),
                        4 => interface::translated!("{}쪽", note.page),
                        6 => note.date.clone(),
                        7 => entry.title(&self.lib).to_owned(),
                        8 => note.snippet(),
                        9 => book.map(|b| b.author.clone()).unwrap_or_default(),
                        _ => String::new(),
                    };
                    field = field.child(line(text, 12., 560., if i == 8 { ink } else { muted }));
                }
                _ => {
                    let text = match i {
                        9 if self.gap(entry).is_some() => self.gap(entry).unwrap().label(),
                        7 if self.gap(entry).is_some() => self.display_title(entry),
                        _ => columns::table::text(&self.lib, entry, i, false,self.browser.route),
                    };
                    let primary = matches!(i, 8 | 9);
                    field = field.when(matches!(i, 3 | 5 | 10 | 11 | 21 | 22), |v| v.justify_end())
                        .child(line(text, if primary { 12. } else { 11. }, if primary { 600. } else { 530. },
                            if primary { ink } else { muted }));
                }
            }
            item = item.child(field);
        }
        row().w(px(cell)).h(px(self.grid.step)).overflow_hidden().child(item)
    }
    fn details(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let size = self.detail_length();
        let side = self.right_detail;
        let selected = self.browser.selection.active.map(|ix| self.browser.entries[ix]);
        let handle = div()
            .absolute()
            .left_0()
            .top_0()
            .when(side, |e| e.w(px(5.)).h_full().cursor(CursorStyle::ResizeLeftRight))
            .when(!side, |e| e.h(px(5.)).w_full().cursor(CursorStyle::ResizeUpDown))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.drag = Some(Drag::Detail);
                    cx.stop_propagation();
                }),
            );
        let mut pane = col()
            .relative()
            .flex_none()
            .bg(c.surface(c.panel))
            .overflow_hidden()
            .when(side, |e| e.h_full().w(px(size)).border_l_1().border_color(rgb(c.line)))
            .when(!side, |e| e.h(px(size)).w_full());
        if self.browser.selection.indices.len()>1 {
            pane = pane.child(self.selection_information(side,cx));
        } else if let Some(Entry::Author(id))=selected {
            self.request_author(id,w,cx);
            pane=pane.child(col().id("author-detail").size_full().overflow_y_scroll().p(px(12.))
                .child(self.author_header(id,side,cx)));
        } else if let Some(entry) = selected {
            self.request_entry_covers(entry,w,cx);
            pane = pane.child(self.detail_body(entry, size, side, cx));
        } else {
            let art = col()
                .items_center()
                .gap(px(8.))
                .child(
                    center()
                        .w(px(55.))
                        .h(px(80.))
                        .rounded(px(8.))
                        .bg(rgb(mix(c.panel, c.accent, 0.05)))
                        .border_1()
                        .border_color(rgb(c.line))
                        .child(icon("BookOpen", 31., mix(c.bg, c.accent, 0.76))),
                )
                .child(div().w(px(100.)).h(px(7.)).rounded_full().bg(rgb(c.line)))
                .child(div().w(px(72.)).h(px(7.)).rounded_full().bg(rgb(c.line)));
            let group = if side { col().items_center().justify_center() } else { center() };
            pane = pane.child(
                group.size_full().gap(px(22.)).child(art).child(
                    col()
                        .gap(px(5.))
                        .when(side, |n| n.items_center())
                        .child(label("선택한 항목이 없습니다", 15., 690., c.ink))
                        .child(line(
                            if side {
                                "폴더나 책을 선택해 주세요."
                            } else {
                                "폴더나 책을 선택하면 상세 정보와 파일 작업이 표시됩니다."
                            },
                            13.,
                            520.,
                            c.muted,
                        )),
                ),
            );
        }
        pane.child(handle)
    }

    fn detail_body(&self, entry: Entry, size: f32, side: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let width = if side { size } else { self.grid.width };
        let height = if side { 194. } else { (size - 34.).clamp(70., 175.) };
        let book = entry.book(&self.lib).map(|id| &self.lib.books[id]);
        let title = self.display_title(entry);
        let gap = self.gap(entry);
        let poster =
            click(self.picture(entry, height * 0.67, height, false, false).child(self.preview.anchor()),
                "detail-pic", cx, move |s, w, cx| {
                if let Some(id)=entry.book(&s.lib) {
                    s.preview_cover(id,cover::Source::Shelf,w,cx);
                } else { s.show_entry(entry,w,cx); }
            });
        let action = row()
            .gap(px(6.))
            .w_full()
            .mt(px(8.))
            .mb(px(6.))
            .child(click(
                center()
                    .flex_1()
                    .h(px(32.))
                    .gap(px(6.))
                    .rounded(px(5.))
                    .bg(rgb(c.accent))
                    .child(icon(if book.is_some() && gap.is_none() { "BookOpen" } else { "FolderOpen" }, 18., c.button))
                    .child(label(if gap.is_some() { "폴더 열기" } else { "열기" }, 12., 670., c.button)),
                "detail-open",
                cx,
                move |s, w, cx| s.show_entry(entry, w, cx),
            ))
            .when_some(entry.book(&self.lib).filter(|_|gap.is_none()),|n,id|
                n.child(button(square("Info",c).bg(rgb(c.card)),"detail-info",c,cx,move |s,w,cx|s.pop(Menu::Book(id),w,cx))))
            .child(button(square("EllipsisVertical", c).bg(rgb(c.card)), "detail-more", c, cx, move |s,w,cx| {
                if let Entry::Book(id)=entry {s.pop(Menu::DetailActions(id),w,cx);}
                else {s.show_context(w,cx);}
            }));
        let mut text = col()
            .w(px(if side { width - 38. } else { 215. }))
            .flex_none()
            .child(line(title, 18., 720., c.ink))
            .child(
                row()
                    .mt(px(4.))
                    .gap(px(6.))
                    .child(line(
                        entry.note(&self.lib).map(|n| n.label()).or_else(|| gap.map(|g| g.label()))
                            .or_else(|| book.map(|b| b.author.clone()))
                            .or_else(||if let Entry::Folder(id)=entry && !self.lib.folders[id].transient {Some(interface::translated!("도서 {}권",number(self.lib.folders[id].count)))} else {None})
                            .unwrap_or_else(|| entry.info(&self.lib)),
                        12.,
                        640.,
                        c.accent,
                    ))
                    .child(
                        label(entry.format(&self.lib).to_owned(), 10., 680., c.accent)
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .bg(rgb(c.tint)),
                    )
                    .when(book.is_some_and(|b| !b.genre.is_empty()), |n| {
                        n.child(
                            line(book.unwrap().genre.to_string(), 10., 580., c.muted)
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(rgb(c.hover)),
                        )
                    }),
            )
            .child(action);
        if let Some(b) = book {
            text = text
                .child(line(format!("{} ({})", b.name(), bytes(b.size)), 10., 510., c.muted))
                .child(line(format_date(b.modified, true), 10., 500., c.muted))
                .child(line(
                    if self.lib.local {
                        b.date()
                    } else {
                        format!("{} 오전 12:00:00", b.date().replace(".", ". "))
                    },
                    10.,
                    500.,
                    c.muted,
                ));
        } else {
            text = text.child(line(entry.size_label(&self.lib), 11., 540., c.muted));
        }
        let head = if side { col().flex_none().items_center().w_full() } else { row().flex_none() };
        let mut sections =
            if side { col().w_full().flex_none() } else { row().min_w_0().h_full().items_start().w_full() };
        sections = sections.gap(px(18.)).child(head.gap(px(17.)).child(poster).child(text));
        if let Some(note) = entry.note(&self.lib) {
            sections = sections.child(col().flex_1().min_w_0().gap(px(9.))
                .child(line(format!("{} · {}", note.label(), note.date), 12., 630., c.accent))
                .child(div().text_size(px(14.)).line_height(px(22.)).text_color(rgb(c.ink)).child(note.text.clone())));
        } else if let Entry::Book(i) = entry {
            let b = &self.lib.books[i];
            let value = |key,field| self.item_value(i,key,field);
            let comic = matches!(&*b.format, "CBZ" | "ZIP" | "CB7" | "7Z" | "RAR" | "CBR");
            let duration = self.lib.duration(i).or_else(||self.inspector.get(entry,"duration_seconds")
                .parse::<f64>().ok().filter(|v|v.is_finite() && *v>0.).map(audio::clock));
            let audio = inspect::audio_format(&b.format.to_ascii_lowercase());
            let fallback = |text:&str,key| if text.is_empty() {self.inspector.get(entry,key).to_owned()} else {text.to_owned()};
            let pages = if b.pages>0 {b.pages} else {self.inspector.get(entry,"page_count").parse().unwrap_or_default()};
            let fields = [
                if audio { ("Headphones", "앨범", value("album",Field::Album)) }
                    else if &*b.format=="PDF" { ("FileText","PDF 버전",self.inspector.get(entry,"pdf_version").to_owned()) }
                    else { ("FileText", "시리즈번호", fallback(self.lib.volume(i),"number")) },
                ("User", if audio {"아티스트"} else if comic {"제작진"} else {"작가"},
                    if comic && !self.lib.field(i,Field::Creators).is_empty() {value("creators",Field::Creators)} else {fallback(&b.author,"writer")}),
                ("Library", "출판사", fallback(&b.publisher,"publisher")),
                ("CalendarDays", "발행일", value("publish_date",Field::Published)),
                if comic { ("BookOpen", "전체 권수", value("volume_count",Field::VolumeCount)) }
                    else if audio { ("FileText", "코덱", value("codec",Field::Codec)) }
                    else { ("Tags", "ISBN", value("isbn",Field::Isbn)) },
                if comic { ("Tags", "연령 등급", value("age_rating",Field::AgeRating)) }
                    else if audio { ("User","작곡가",self.inspector.get(entry,"composer").to_owned()) }
                    else { ("Languages", "언어 코드", value("language",Field::Language)) },
                ("Star", "평점", b.rating_label()),
                (
                    "Clock3",
                    if audio { "재생 시간" } else { "예상 독서 시간" },
                    if audio {
                        duration.unwrap_or_default()
                    } else if pages > 0 {
                        let m = pages.div_ceil(3);
                        if m>=60 {interface::translated!("{}시간 {}분",m/60,m%60)}else{interface::translated!("{}분",m)}
                    } else {
                        "-".into()
                    },
                ),
            ];
            if side || width > 755. {
                let mut stats = col().w(px(if side { width - 38. } else { 382. })).flex_none();
                for group in fields.chunks(if side { 1 } else { 2 }) {
                    let mut each = row().h(px(34.)).flex_none().gap(px(9.)).border_b_1().border_color(rgb(c.line));
                    for (icon_name, name, value) in group {
                        let field = row()
                                .flex_1()
                                .min_w_0()
                                .gap(px(7.))
                                .child(icon(icon_name, 12., c.muted))
                                .child(line(*name, 11., 560., c.muted).w(px(67.)))
                                .child(line(
                                    if value.is_empty() { "-".to_owned() } else { value.to_owned() },
                                    11.5,
                                    630.,
                                    if matches!(*name,"작가"|"평점") { c.accent } else { c.ink },
                                ));
                        if *name == "평점" && self.lib.path(i).is_some() {
                            each = each.child(button(field.rounded(px(6.)), "detail-rating", c, cx,
                                move |s,w,cx|s.rate_book(i,w,cx)));
                        } else if matches!(*name,"작가"|"제작진"|"아티스트") && !b.author.is_empty() {
                            each=each.child(button(field.rounded(px(6.)), "detail-writer", c, cx,
                                move |s,w,cx|s.open_contributors(i,w,cx)));
                        } else {
                            each = each.child(field);
                        }
                    }
                    stats = stats.child(each);
                }
                if !side {
                    sections = sections.child(rule(c.line, height));
                }
                sections = sections.child(stats);
            }
            if side || width > 907. {
                if !side {
                    sections = sections.child(rule(c.line, height));
                }
                let desc = gap.map(|g| g.label()).or_else(|| self.lib.summary(i))
                    .or_else(||Some(self.inspector.get(entry,"summary").to_owned()).filter(|v|!v.is_empty()))
                    .unwrap_or_else(|| "-".into());
                let tags = self.lib.field(i, Field::Tags);
                sections = sections.child(
                    col()
                        .when(!side, |e| e.flex_1())
                        .when(side, |e| e.flex_none())
                        .pt(px(13.))
                        .gap(px(7.))
                        .child(row().gap(px(6.)).child(icon("FileText", 13., c.gold)).child(label(
                            if gap.is_some() { "누락 권·화" } else { "책설명" },
                            11.,
                            650.,
                            c.gold,
                        )))
                        .when(!tags.is_empty() && gap.is_none(), |n| n.child(line(tags.to_owned(), 11., 590., c.accent)))
                        .child(self.description(desc,"inspect-description",cx)),
                );
            }
        } else if let Entry::Folder(i) = entry {
            sections=sections.child(self.folder_information(i,side));
        }
        let mut content=col().id("item-details").w_full().h_full().overflow_y_scroll().px(px(19.)).py(px(16.))
            .child(sections.flex_none());
        if let Entry::Book(i)=entry && gap.is_none() {
            content=content.child(self.about_book(i,false,cx));
        }
        col().size_full().child(content)
    }
}

impl Desk {
    fn file_art(&self, width: f32, height: f32, directory: bool) -> Div {
        let c = self.c;
        let color = if directory { 0xe9a331 } else { c.accent };
        let edge = mix(0x132c44, color, 0.62);
        let frame = center().w(px(width)).h(px(height)).rounded(px(4.)).bg(linear_gradient(
            155.,
            linear_color_stop(rgb(mix(c.panel, color, 0.024)), 0.),
            linear_color_stop(rgb(mix(c.panel, color, 0.11)), 1.),
        ));
        if directory {
            return frame.child(icon("Folder", width * 0.59, color));
        }
        let book = col()
            .relative()
            .w(px(width * 0.5))
            .h(px(width * 0.62))
            .bg(rgb(edge))
            .rounded(px(width * 0.06))
            .child(
                div()
                    .h(px(width * 0.075))
                    .rounded_full()
                    .absolute()
                    .bottom(px(width * 0.02))
                    .left(px(width * 0.02))
                    .right(px(width * 0.022))
                    .bg(rgb(0xffffff)),
            )
            .child(
                center()
                    .w_full()
                    .h(px(width * 0.53))
                    .rounded(px(width * 0.048))
                    .border_1()
                    .border_color(rgb(edge))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(rgb(mix(color, 0xffffff, 0.32)), 0.),
                        linear_color_stop(rgb(mix(color, 0x101f4b, 0.25)), 1.),
                    ))
                    .child(icon("Brand", width * 0.2, 0xffffff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(width * 0.07))
                    .top_0()
                    .bottom(px(width * 0.08))
                    .w(px(1.))
                    .bg(rgba(0x1833636b)),
            )
            .child(
                div()
                    .absolute()
                    .right(px(width * 0.095))
                    .top_0()
                    .w(px(width * 0.075))
                    .h(px(width * 0.19))
                    .bg(rgb(0xf0b250)),
            );
        frame.child(book)
    }
}
