use super::*;
use chrono::{DateTime, Local};
use crate::metadata::Field;
pub(crate) mod rows;
pub(crate) mod placeholder;
mod layout;
mod media;
pub(crate) mod batch;
mod effects;
mod empty;
mod disclosure;
pub(crate) use disclosure::Disclosure;
pub(crate) use effects::Effects;
pub(crate) use layout::row_gap;

impl Desk {
    pub(crate) fn has_detail_panel(&self) -> bool {
        let b = &self.browser;
        !b.entries.is_empty() && !matches!(b.route, Route::Collections | Route::Authors)
            && (!matches!(b.route, Route::Author(_) | Route::Notes) || b.selection.active.is_some())
    }

    pub(crate) fn browse_width(&self) -> f32 {
        self.width - self.left() - if self.right_detail { self.detail_length() } else { 0. }
    }

    fn detail_length(&self) -> f32 {
        let ratio = self.details_motion.visible(self.detail, self.right_detail);
        if ratio <= 0. { 0. } else { ratio * self.expanded_detail_length() }
    }

    fn expanded_detail_length(&self) -> f32 {
        if !self.has_detail_panel() {
            0.
        } else if self.right_detail {
            self.detail_size.clamp(215., ((self.width - self.left()) * 0.50).max(215.))
        } else {
            let b = &self.browser;
            let width = self.width - self.left();
            let area = self.height - self.shelf_content_top() - 35. - 46.
                - if self.mini_visible() { 19. } else { 0. };
            if self.manual_detail_height {
                return layout::panel_height(area, Some(self.detail_size), false, 0.);
            }
            let single = width >= 1080. && b.selection.indices.len() == 1
                && b.selection.active.and_then(|i| b.entries.get(i)).is_some_and(|entry| match entry {
                    &Entry::Book(id) => self.short_media_panel(id),
                    _ => false,
                });
            let preferred = layout::panel_height(area, None, single, 0.);
            if b.view == View::Table || b.entries.is_empty() || matches!(b.route, Route::Author(_)) {
                return preferred;
            }
            let grid = Grid { width, height: area - preferred - 1., ..Grid::default() }
                .arrange(b.view, self.scales[b.view as usize], !b.letters.is_empty(), b.entries.len(), &b.groups);
            let heading = if b.groups.is_empty() { 0. } else { interface::row_height(36.) };
            let first = layout::PADDING + heading + grid.step - row_gap(b.view);
            layout::panel_height(area, None, single, first)
        }
    }
    fn extra_bar(&self) -> bool {
        self.search_result().is_some_and(|r| r.warning.is_some() || r.limited)
    }
    fn shelf_content_top(&self) -> f32 {
        let filters = self.filter_bar_height();
        let note = if self.browser.route.recent().is_some() { 32. } else if self.extra_bar() { 35. } else { 0. };
        107. + filters + self.search_extra() + note
    }
    pub fn measure_grid(&self) -> Grid {
        let detail = self.detail_length();
        let width = self.width - self.left() - if self.right_detail { detail } else { 0. };
        let origin = self.shelf_content_top() + if self.browser.shelf_view() == View::Table { 35. } else { 0. };
        let height = self.height - origin - 35. - 47. - if self.right_detail { 0. } else { detail }
            - if self.mini_visible() { 19. } else { 0. };
        let b = &self.browser;
        if matches!(b.route, Route::Author(_)) {
            return self.author_grid(width, height, origin);
        }
        if b.route == Route::Authors {
            let available = (width - 28. - 64. - 10.).max(1.);
            let cols = ((available + 14.) / 138.).floor().max(1.) as usize;
            let cover = (available + 14.) / cols as f32 - 14.;
            let step = 166. + (interface::size(12.) * 1.5).round();
            return Grid { width, height, origin, cols, cover, step, ..Grid::default() };
        }
        Grid { width, height, origin, ..Grid::default() }.arrange(b.view, self.scales[b.view as usize],
            !b.letters.is_empty(), b.entries.len(), &b.groups)
    }
    pub fn reveal(&self, ix: usize, strategy: ScrollStrategy) {
        let rows=self.shelf_rows();
        if rows.grouped() || matches!(self.browser.route, Route::Author(_)) {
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
        self.placeholders.update(c, w, cx);
        let last = self.grid;
        let g = self.measure_grid();
        let rows_changed=last.cols!=g.cols || last.step!=g.step;
        let resized=rows_changed || last.height!=g.height;
        let keep=resized && last.cols>0 && !self.visible.is_empty() &&
            self.grid_scroll.0.borrow().base_handle.bounds().size.height>px(0.);
        self.grid = g;
        if keep {
            if let Some(i)=self.browser.selection.active.filter(|i|self.visible.contains(i)) {
                self.reveal(i,ScrollStrategy::Nearest);
            } else if rows_changed {
                // A height-only change keeps row positions. Restoring the old
                // first row would undo a simultaneous Home or End navigation.
                self.reveal(self.visible.start,ScrollStrategy::Top);
            }
        }
        self.table.clamp(g.width);
        if last.cols != g.cols || last.height != g.height || last.step != g.step || last.origin != g.origin {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        let scroll = self.grid_scroll.0.borrow().base_handle.clone();
        let map = self.shelf_rows();
        self.set_profile_focus(self.keys.profile_focused(w));
        let (mut body, author_detail, empty_panel) = self.controls(keyboard::Area::Toolbar, |s| {
            let body = col().relative().h_full().flex_1().child(s.path_bar(w, cx)).child(s.filter_bar(cx));
            let detail = if let Route::Author(id) = s.browser.route {
                Some(s.author_detail(id, g, &map, &scroll, w, cx))
            } else { None };
            let body = if s.browser.route.recent().is_some() {
                body.child(s.recent_hint())
            } else if s.extra_bar() {
                body.child(s.search_notice(cx))
            } else { body };
            let empty = (s.browser.entries.is_empty() && s.browser.groups.is_empty()
                && !matches!(s.browser.route, Route::Authors | Route::Author(_) | Route::Notes | Route::Missing | Route::Checked(_)))
                .then(|| s.empty_browse(cx));
            (body, detail, empty)
        });
        let mut results = col().h_full().flex_1();
        let is_table = self.browser.shelf_view() == View::Table;
        let authors = self.browser.route == Route::Authors;
        if is_table {
            results = results.child(self.table_header(cx));
        }
        let n = self.browser.entries.len();
        let rows = n.div_ceil(g.cols);
        let mut list=col().relative().flex_1().w_full().overflow_hidden().id("content-area")
            .when(authors, |n| n.bg(c.surface(c.panel)))
            .when(!matches!(self.browser.route, Route::Authors | Route::Author(_)), |n| n.on_mouse_down(MouseButton::Left,cx.listener(Self::begin_area)));
        if is_table { list = list.on_scroll(cx.listener(Self::table_wheel)); }
        let profile = author_detail.is_some();
        if let Some(detail) = author_detail {
            list = list.child(detail);
        } else if rows==0 && let Some(notice)=self.directory_notice(false,cx) {
            self.visible=0..0;
            list=list.child(notice);
        } else if map.grouped() {
            let items=self.grouped_list(&map,g,&scroll,w,cx);
            list=list.child(items).child(self.scroll_thumb(&scroll,g.height,1,cx));
        } else if let Some(empty) = empty_panel {
            self.visible = 0..0;
            list = list.child(empty);
        } else if rows == 0 && authors {
            self.visible = 0..0;
            let filtered = !self.lib.authors.is_empty();
            list = list.child(col().w_full().pt(px(84.)).items_center().gap(px(16.))
                .child(icon("Users", 32., c.muted))
                .child(label(if filtered { "검색 조건에 맞는 저자가 없습니다." } else { "표시할 저자가 없습니다." }, 16., 700., c.muted))
                .child(label(if filtered { "저자 이름 또는 도서 제목으로 검색" } else {
                    "라이브러리를 스캔하고 도서 정보에 저자를 등록하면 이곳에 표시됩니다."
                }, 13., 400., c.muted).whitespace_normal()));
        } else if rows == 0 {
            self.visible = 0..0;
            let missing = self.browser.route == Route::Missing;
            let text = if missing && self.lib.detecting_gaps {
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
            } else {
                "표시할 항목이 없습니다."
            };
            let mut empty = col()
                .items_center()
                .justify_center()
                .flex_1()
                .gap(px(13.))
                .child(icon(if self.browser.route.reading_list() { "BookOpen" } else { "SearchX" }, 24., c.muted))
                .child(label(text, 12., 450., c.muted));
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
            } else if self.lib.local && !missing && !self.browser.route.reading_list() {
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
            .when(!is_table, |items| items.py(px(layout::PADDING)))
            .track_scroll(&self.grid_scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
            list = list.child(items);
            list = list.child(self.scroll_thumb(&scroll, g.height, 1, cx));
        }
        if !profile && !self.browser.letters.is_empty() && g.height > 92. {
            list = list.child(self.initial_index(g, cx));
        }
        if is_table && self.table.max(g.width) > 0. {
            list = list.child(self.table_track(cx));
        }
        results = results.child(list).child(self.status_bar(g.width, cx));
        let side = self.right_detail;
        let mut panel = if side {
            row().items_stretch().h_full().child(std::mem::replace(&mut body, div()).child(results))
        } else {
            col().flex_1().min_h_0().child(results)
        }.relative().w_full();
        if let Some(view) = self.controls(keyboard::Area::Details, |s| {
            let size = s.detail_length();
            if size <= 0. { return None; }
            let pane = if s.detail { s.details(w, cx) } else { keyboard::passive(|| s.details(w, cx)) };
            let clip = col().relative().flex_none().overflow_hidden().opacity(s.details_motion.amount)
                .when_else(side, |n| n.w(px(size)).h_full(), |n| n.w_full().h(px(size)));
            Some(clip.child(pane).when(!s.detail, |n| n.child(div().absolute().size_full().occlude())))
        }) {
            panel = panel.child(view);
        }
        if self.has_detail_panel() {
            let arrow = match (side, self.detail) {
                (true, true) => "ChevronRight",
                (true, false) => "ChevronLeft",
                (false, true) => "ChevronDown",
                (false, false) => "ChevronUp",
            };
            let toggle = center().rounded(px(8.)).bg(rgb(c.card)).border_1().border_color(rgb(c.edge))
                .shadow(shadow(0x1a29430a, 3., 13.))
                .when_else(side, |n| n.w(px(16.)).h(px(38.)), |n| n.w(px(38.)).h(px(24.)))
                .child(icon(arrow, 14., c.muted));
            let trigger = button(toggle, "detail-handle", c, cx, |s, _, _| s.detail = !s.detail);
            let title = if self.detail { "상세 패널 접기" } else { "상세 패널 열기" };
            let edge = px((self.detail_length() - if side { 12. } else { 15. }).max(0.));
            panel = panel.child(div().absolute().when_else(side,
                |n| n.top(px((self.height - 56. - if self.mini_visible() { 53. } else { 34. }) / 2. - 19.)).right(edge),
                |n| n.left(px(g.width * 0.5 - 19.)).bottom(edge)).child(explain(trigger, title, c)));
        }
        if side { panel } else { body.child(panel) }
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
                        s.drag = Some(Drag::Letters);
                        s.letter_jump(i, w, cx);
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
        let view = self.browser.shelf_view();
        let (cell,gap,left) = if self.browser.route == Route::Authors { (g.cover, 14., 28.) } else { g.cell_metrics(view) };
        let mut out=row().items_start().w_full().h(px(g.step)).flex_none().pl(px(left)).gap(px(gap));
        for (column, ix) in entries.enumerate() {
            let entry = self.browser.entries[ix];
            let width = layout::cell_width(cell, column);
            self.request_entry_covers(entry,w,cx);
            let active = self.browser.selection.indices.contains(&ix);
            if let Entry::Author(id) = entry {
                out = out.child(self.author_card(id, ix, width, g.step - 14., active, cx));
                continue;
            }
            let hover = self.shelf_effects.values(ix, entry);
            let child = match view {
                View::Grid => self.thumbnail(entry, width, g, active, hover),
                View::Tile => self.tile(entry, width, g.cover, g.step, active, hover.1),
                View::Table => self.table_row(entry, cell, g.cover, active),
            };
            let hint = if view == View::Table { None } else {
                Some(match entry {
                    Entry::Book(i) => self.lib.books[i].name(),
                    _ => self.display_title(entry),
                })
            };
            let item = child
                .id(("result", ix))
                .cursor_pointer()
                .when_else(view == View::Table, |n| n.hover(move |n| n.bg(rgb(if active { c.tint } else { c.hover }))),
                    |n| n.on_hover(cx.listener(move |s, over, _, cx| {
                        s.shelf_effects.hover(ix, entry, *over);
                        cx.notify();
                    })))
                .when_some(hint, |n, text| n.tooltip(move |_, cx| style::explanation(text.clone(), c, cx)))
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
    pub(crate) fn picture(&self, entry: Entry, width: f32, height: f32, selected: bool, show_count: bool) -> Div {
        if let Entry::Author(id)=entry {
            return center().w(px(width)).h(px(height)).child(self.author_avatar(id,width.min(height)));
        }
        let c = self.c;
        let mut pic = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(5.)).rounded_l(px(3.))
            .when(show_count, |n| {
                let mut shadows = shadow(0x111d2f20, 3., 9.);
                shadows.extend(shadow(0x00000011, 1., 2.));
                n.shadow(shadows)
            })
            .bg(rgb(c.soft));
        if let Some(id) = entry.book(&self.lib) {
            let b = &self.lib.books[id];
            if self.lib.local && !self.has_picture(id) {
                pic = pic.child(self.file_art(width, height, false));
            } else {
                pic = pic.child(self.book_cover(id, width, height, 3.).opacity(self.shelf_effects.opacity(id)));
            }
            if width > 66. {
                let mut tags = row().absolute().right(px(5.)).top(px(5.)).gap(px(4.));
                let pill = || center().px(px(5.)).h(px(18.)).rounded(px(7.)).bg(rgba(0x11181fdc))
                    .border_1().border_color(rgba(0xffffff29));
                if self.show_pages && show_count && b.pages > 0 {
                    tags = tags.child(pill().child(label(format!("{}p", b.pages), 11., 900., 0xffffff)));
                }
                if self.show_progress && b.percent > 0 && width > 81. {
                    tags = tags.child(pill().w(px(20.)).px_0().child(icon(
                        if b.percent == 100 { "BookCheck" } else { "BookOpenFill" },
                        10.,
                        if b.percent == 100 { 0xaeb8bc } else { 0xf6a22f },
                    )));
                }
                if b.marks > 0 && width > 90. {
                    tags = tags.child(pill().w(px(20.)).px_0().child(icon("BookmarkFill", 10., 0xf5c84b)));
                }
                pic = pic.child(tags);
                if self.show_progress && b.percent > 0 {
                    pic = pic.child(
                        percentage(
                            b.percent,
                            width,
                            4.,
                            if b.percent < 100 { if c.dark { c.gold } else { 0x985307 } } else { c.muted },
                            if c.dark { 0x0e161bde } else { 0xf4f7ffde },
                        )
                        .absolute()
                        .bottom_0()
                        .left_0(),
                    );
                }
                if show_count && b.rating > 0 {
                    pic = pic.child(pill().absolute().left(px(5.))
                        .when_else(selected, |n| n.bottom(px(8.)), |n| n.top(px(5.)))
                        .gap(px(3.)).child(icon("StarFill", 11., 0xffd95a))
                        .child(label(b.rating_label(), 11., 900., 0xffd95a)));
                }
            }
        } else {
            let samples = self.loaded_covers(entry);
            if matches!(entry, Entry::Collection(_)) || self.lib.local && matches!(entry, Entry::Folder(_)) && samples.is_empty() {
                pic = pic.child(self.file_art(width, height, true));
            } else if samples.is_empty() {
                pic = pic.child(center().size_full().bg(rgb(c.tint)).rounded(px(6.)).child(icon(
                    if matches!(entry, Entry::Author(_)) { "User" } else { "Folder" },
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
                            "FolderFill",
                            19f32.min(width*0.52),
                            c.accent,
                        ),
                    ),
                );
            }
        }
        if selected && show_count {
            pic = pic.child(center().absolute().top(px(6.))
                .when_else(matches!(entry, Entry::Folder(_) | Entry::Collection(_)),
                    |n| n.right(px(10.)), |n| n.left(px(6.)))
                .size(px(20.)).rounded(px(5.)).bg(rgb(c.accent)).shadow(shadow(0x00000044, 1., 4.))
                .child(icon("Check", 14., c.button)));
            pic = pic.child(
                div()
                    .absolute()
                    .left(px(-4.))
                    .top(px(-4.))
                    .w(px(width + 8.))
                    .h(px(height + 8.))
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
    fn thumbnail(&self, entry: Entry, cover: f32, grid: Grid, selected: bool, hover: (f32, f32)) -> Div {
        let c = self.c;
        let step = grid.step;
        let height = (grid.cover * 1.5).round();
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
            .w(px(cover))
            .h(px(step - row_gap(View::Grid)))
            .flex_none()
            .rounded(px(5.))
            .relative()
            .when(selected, |n| n.child(div().absolute().top(px(-5.)).left(px(-5.))
                .w(px(cover + 10.)).h(px(step - row_gap(View::Grid) + 10.))
                .rounded(c.round(8.)).bg(rgb(c.tint))))
            .child(col().relative().top(px(hover.0)).w_full()
                .child(effects::lit(self.picture(entry, cover, height, selected, true), hover.1))
                .child(line(self.display_title(entry), 12., 650., if selected { c.accent } else { c.ink })
                    .line_height(px(interface::size(16.32))).mt(px(7.)))
                .child(line(subtitle, 11., 450., c.caption()).line_height(px(interface::size(14.96))).mt(px(3.))))
    }
    fn tile(&self, entry: Entry, cell: f32, cover: f32, step: f32, selected: bool, hover: f32) -> Div {
        let c = self.c;
        let height = (cover * 1.5).round();
        let body_height = step - row_gap(View::Tile) - 18.;
        let mut details = col()
            .flex_1()
            .h(px(body_height))
            .pt(px(3.))
            .pr(px(2.)).overflow_hidden()
            .child(line(self.display_title(entry), 13., 670., c.ink).mb(px(7.)).flex_none());
        if let Some(i) = entry.book(&self.lib) {
            let book = &self.lib.books[i];
            let desc = if let Some(note) = entry.note(&self.lib) {
                note.label()
            } else if let Some(gap) = self.gap(entry) {
                gap.label()
            } else {
                [book.author.as_str(), &*book.publisher, &*book.genre]
                    .into_iter().filter(|v| !v.trim().is_empty()).collect::<Vec<_>>().join(" · ")
            };
            let mut counts = self.lib.duration(i).unwrap_or_else(|| {
                if book.pages > 0 { format!("{}p", book.pages) } else { "-".to_owned() }
            });
            if book.rating > 0 {
                counts.push_str(&format!(" · ★  {}", book.rating_label()));
            }
            let summary = entry.note(&self.lib).map(|n| n.snippet()).or_else(|| self.lib.summary(i))
                .filter(|s| !s.trim().is_empty()).unwrap_or_else(|| interface::tr("줄거리 정보가 없습니다.").to_owned());
            let meta = |value: String| line(value, 11., 480., c.muted).line_height(px(interface::size(14.85))).flex_none();
            let lines = ((body_height - 70.) / interface::size(15.95)).floor().clamp(1., 6.) as usize;
            details = details
                .child(meta(if desc.is_empty() { "-".to_owned() } else { desc }))
                .child(meta(counts))
                .child(label(summary, 11., 480., c.muted).whitespace_normal().line_clamp(lines)
                    .mt(px(11.)).line_height(px(interface::size(15.95))).overflow_hidden());
        } else {
            let (kind, description) = match entry {
                Entry::Folder(i) => (interface::tr("폴더"), self.lib.folders[i].path.display().to_string()),
                Entry::Collection(_) => (interface::tr("컬렉션"), entry.info(&self.lib)),
                _ => (entry.format(&self.lib), entry.size_label(&self.lib)),
            };
            details = details.child(line(kind.to_owned(), 11., 480., c.muted))
                .child(label(description, 11., 480., c.muted).mt(px(11.)).whitespace_normal().line_clamp(6));
        }
        row()
            .w(px(cell))
            .h(px(step - row_gap(View::Tile)))
            .flex_none()
            .rounded(c.round(9.))
            .border_1()
            .border_color(rgb(c.line))
            .bg(rgb(mix(c.card, c.panel, hover)))
            .p(px(8.))
            .gap(px(14.))
            .overflow_hidden()
            .when(selected, |n| n.border_2().border_color(rgb(c.accent)).p(px(7.)).bg(rgb(c.tint)))
            .child(effects::lit(self.picture(entry, cover, height, selected, false), hover))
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
                3 if let Entry::Book(id) = entry => {
                    if let Some(&count) = self.lib.duplicate_counts.get(&id).filter(|&&n| n > 0)
                        && let Some((score, info)) = self.tracking.summary(id) {
                        let badge = interface::translated!("{}개 / {}%", count, duplicates::percentage(score));
                        let tag = line(badge, 10., 600., c.danger).line_height(px(interface::size(14.)))
                            .py(px(2.)).px(px(5.)).border_1().border_color(rgba(0xff686833)).bg(rgba(0xff686814))
                            .rounded(px(4.)).id(("duplicate-cell", id)).tooltip(move |_, cx| explanation(info(), c, cx));
                        field = field.child(tag);
                    }
                }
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
                    field = field.when(columns::table::numeric(i), |v| v.justify_end())
                        .when(columns::table::centered(i), |v| v.justify_center())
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
        let size = self.expanded_detail_length();
        let side = self.right_detail;
        let selected = self.detail_entry;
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
        let surface = if side { mix(c.panel, c.line, 0.20) } else { c.panel };
        let pane = col()
            .relative()
            .flex_none()
            .bg(c.surface(surface))
            .overflow_hidden()
            .when(side, |e| e.h_full().w(px(size)).border_l_1().border_color(rgb(c.line)))
            .when(!side, |e| e.h(px(size)).w_full());
        let pane = if side { pane.child(self.side_detail_heading(selected, cx)) } else { pane };
        let mut layer = col().flex_1().relative().w_full().overflow_hidden();
        if self.browser.selection.indices.len()>1 {
            layer = layer.child(self.selection_information(side, w, cx));
        } else if let Some(entry) = selected {
            self.request_entry_covers(entry,w,cx);
            layer = layer.child(self.media_panel(entry, size, side, &self.detail_scroll, cx));
            if let Some(old) = &self.details_motion.outgoing {
                let contents = keyboard::passive(|| self.media_panel(old.entry, size, side, &old.scroll, cx));
                layer = layer.child(col().absolute().size_full().top_0().left_0().bg(rgb(surface))
                    .opacity(old.opacity).id("outgoing-details").child(contents));
            }
        } else {
            let art = col()
                .items_center()
                .gap(px(8.))
                .child(
                    center()
                        .w(px(55.))
                        .h(px(80.))
                        .rounded(px(8.))
                        .bg(rgb(mix(c.card, c.accent, 0.055)))
                        .border_1().border_dashed()
                        .border_color(rgb(c.line))
                        .child(icon("BookOpen", 31., mix(c.bg, c.accent, 0.76))),
                )
                .child(div().w(px(100.)).h(px(7.)).rounded_full().bg(rgb(c.line)))
                .child(div().w(px(72.)).h(px(7.)).rounded_full().bg(rgb(c.line)));
            let group = if side { col().items_center().justify_center() } else { center() };
            layer = layer.child(
                group.size_full().gap(px(22.)).child(art).child(
                    col()
                        .gap(px(5.))
                        .when(side, |n| n.items_center())
                        .child(label("선택한 항목이 없습니다", 15., 570., c.ink))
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
        pane.child(layer).child(handle)
    }

    fn side_detail_heading(&self, selected: Option<Entry>, cx: &Context<Self>) -> Div {
        let c = self.c;
        let batch = self.browser.selection.indices.len() > 1;
        let heading = if batch { "선택한 항목" } else if matches!(selected, Some(Entry::Folder(_))) {
            "폴더 상세"
        } else { "상세 정보" };
        let mut bar = row().w_full().flex_none().h(px(55.)).px(px((self.width * 0.0135).clamp(16., 25.))).gap(px(2.))
            .child(line(heading, 15., 700., c.ink).flex_1());
        if selected.is_some() || batch {
            if !matches!(self.browser.route, Route::Author(_)) {
                bar = bar.child(explain(button(square("Ellipsis", c), "side-actions", c, cx,
                    |s, w, cx| s.show_context(w, cx)), "파일 작업", c));
            }
            bar = bar.child(explain(button(square("X", c), "side-clear", c, cx, |s, w, cx| {
                s.browser.selection = Selection::default();
                s.focus.focus(w, cx);
            }), "선택 해제", c));
        }
        bar
    }
}
