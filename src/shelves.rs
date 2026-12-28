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
mod splitter;
mod index;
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
        self.width - self.left() - if self.right_detail { self.detail_span() } else { 0. }
    }

    fn detail_length(&self) -> f32 {
        let ratio = self.details_motion.visible(self.detail, self.right_detail);
        if ratio <= 0. { 0. } else { ratio * self.expanded_detail_length() }
    }

    fn detail_span(&self) -> f32 {
        let size = self.detail_length();
        if size > 0. { size + 1. } else { 0. }
    }

    fn expanded_detail_length(&self) -> f32 {
        if !self.has_detail_panel() {
            0.
        } else if self.right_detail {
            layout::panel_width(self.width - self.left(), self.manual_detail_width.then_some(self.detail_size))
        } else {
            let b = &self.browser;
            let width = self.width - self.left();
            let area = self.detail_area_height();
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
                .arrange(b.view, self.scales[b.view as usize], self.index_width(), b.entries.len(), &b.groups);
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
        let note = if self.browser.route.recent().is_some() {
            self.browser.recent_layout.hint_height.max(16. + (interface::size(11.) * 1.45).round())
        } else if self.extra_bar() { 35. } else { 0. };
        workspace_header_height() + self.path_bar_height() + filters + note
    }
    pub fn measure_grid(&self) -> Grid {
        let detail = self.detail_span();
        let width = self.width - self.left() - if self.right_detail { detail } else { 0. };
        let origin = self.shelf_content_top() + if self.browser.shelf_view() == View::Table { columns::table::header_height() } else { 0. };
        let height = self.height - origin - self.footer_height() - self.status_bar_height()
            - if self.right_detail { 0. } else { detail };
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
            self.index_width(), b.entries.len(), &b.groups)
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
        self.reveal(ix, ScrollStrategy::Top);
        self.jump.update(cx, |t, cx| t.set(&(ix + 1).to_string(), w, cx));
        self.grid_offset = ix;
        self.menu = Menu::None;
        cx.on_next_frame(w, |_, _, cx| cx.notify());
        cx.notify();
    }
    pub fn library_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        self.placeholders.update(c, w, cx);
        if self.browser.route.recent().is_some() {
            self.browser.recent_layout = self.measure_recent_toolbar(w);
        }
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
        let is_table = self.browser.shelf_view() == View::Table;
        let focused_control = self.keys.page_focus(w);
        let (mut body, author_detail, empty_panel, header) = self.controls(keyboard::Area::Toolbar, |s| {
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
            (body, detail, empty, is_table.then(|| s.table_header(focused_control, cx)))
        });
        let mut results = col().h_full().flex_1().children(header);
        let authors = self.browser.route == Route::Authors;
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
        if !profile && !self.browser.letters.is_empty() && g.height > 40. {
            list = list.child(self.initial_index(g, w, cx));
        }
        if is_table && self.table.max(g.width) > 0. {
            list = list.child(self.table_track(cx));
        }
        let status = self.controls(keyboard::Area::ShelfStatus, |s| s.status_bar(g.width, w, cx));
        results = results.child(list).child(status);
        let side = self.right_detail;
        let mut panel = if side {
            row().items_stretch().h_full().child(std::mem::replace(&mut body, div()).child(results))
        } else {
            col().flex_1().min_h_0().child(results)
        }.relative().w_full();
        let (edge, view) = self.controls(keyboard::Area::Details, |s| {
            if !s.has_detail_panel() { return (None, None); }
            let edge = Some(s.detail_edge(cx));
            let size = s.detail_span();
            if size <= 0. { return (edge, None); }
            let pane = if s.detail { s.details(w, cx) } else { keyboard::passive(|| s.details(w, cx)) };
            let clip = col().relative().flex_none().overflow_hidden().opacity(s.details_motion.amount)
                .border_color(rgb(c.line))
                .when_else(side, |n| n.w(px(size)).h_full().border_l_1(), |n| n.w_full().h(px(size)).border_t_1());
            (edge, Some(clip.child(pane).when(!s.detail, |n| n.child(div().absolute().size_full().occlude()))))
        });
        if let Some(view) = view {
            panel = panel.child(view);
            if self.detail { panel = panel.child(self.detail_resizer(cx)); }
        }
        if let Some(edge) = edge { panel = panel.child(edge); }
        if side { panel } else { body.child(panel) }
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
                View::Table => self.table_row(entry, cell, g.cover, active, self.browser.selection.active == Some(ix)),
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
    fn last_read_label(&self, entry: Entry) -> Option<String> {
        if self.browser.route != Route::Recent { return None; }
        let timestamp = Route::Recent.date(&self.lib, entry.book(&self.lib)?);
        recent::reading_time(timestamp, chrono::Utc::now().timestamp_millis())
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
            if width >= 50. && (show_count || self.browser.view == View::Tile || width > 66.) {
                let font = interface::size(11.);
                let badge_height = (font + 6.).max(18.);
                let pill = || center().px(px(5.)).h(px(badge_height)).rounded(px(7.)).bg(rgba(0x11181fdc))
                    .border_1().border_color(rgba(0xffffff29));
                let symbol = |name, color| pill().w(px(20.)).h(px(18.)).flex_none().px_0()
                    .child(icon(name, interface::size(10.).min(16.), color));
                let pages = if self.show_pages && show_count { self.lib.page_count_label(id) } else { None };
                let row_height = if pages.is_some() { badge_height } else { 18. };
                let mut tags = row().absolute().right(px(5.)).top(px(5.)).max_w(px(width - 10.)).gap(px(4.));
                if let Some(count) = pages {
                    tags = tags.child(pill().child(line(format!("{count}p"), 11., 650., 0xffffff)
                        .line_height(px(font))));
                }
                if self.show_progress && b.percent > 0 {
                    tags = tags.child(if b.percent == 100 { symbol("DetailBook", 0xacaeb1) }
                        else { symbol("ReaderBookOpen", 0xf39c12) });
                }
                if b.marks > 0 {
                    tags = tags.child(symbol("ReaderBookmark", 0xf5c84b));
                }
                pic = pic.child(tags);
                if let Some(text) = self.last_read_label(entry) {
                    pic = pic.child(pill().absolute().right(px(5.)).top(px(9. + row_height))
                        .max_w(px((width - 10.).min(104.))).gap(px(4.))
                        .child(icon("DetailClock", 9., 0xffffff))
                        .child(line(text, 11., 650., 0xffffff).line_height(px(font))));
                }
                if self.show_progress && b.percent > 0 {
                    let color = if b.percent < 100 { if c.dark { c.gold } else { 0x985307 } } else { c.muted };
                    pic = pic.child(div().absolute().bottom(px(1.)).left(px(1.)).w(px(width - 2.)).h(px(4.))
                        .rounded_b(px(4.)).bg(rgb(c.bg)).overflow_hidden()
                        .child(div().h_full().w(relative(f32::from(b.percent) / 100.)).bg(rgb(color))));
                }
                if show_count && b.rating > 0 {
                    pic = pic.child(pill().absolute().left(px(5.))
                        .when_else(selected, |n| n.bottom(px(8.)), |n| n.top(px(5.)))
                        .gap(px(3.)).child(icon("StarFill", font, 0xffd95a))
                        .child(label(b.rating_label(), 11., 900., 0xffd95a).line_height(px(font))));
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
                self.lib.page_count_label(i).map_or_else(|| "-".to_owned(), |count| format!("{count}p"))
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
        self.browser.descending = self.browser.sort == sort && !self.browser.descending;
        self.browser.sort = sort;
        self.refresh(w, cx);
    }
    fn table_row(&self, entry: Entry, cell: f32, cover: f32, selected: bool, current: bool) -> Div {
        let c = self.c;
        let ink = if selected { c.accent } else { c.ink };
        let muted = if selected { c.accent } else { c.muted };
        let mut item = row().relative().ml(px(-self.table.offset)).h(px(self.grid.step)).flex_none().when(selected, |e| {
            e.bg(rgb(c.tint)).child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(rgb(c.accent)))
        });
        if current {
            item = item.child(div().absolute().inset_0().border_y_1().border_r_1().border_color(rgba(0x3498db8c)));
        }
        let book = entry.book(&self.lib).map(|id| &self.lib.books[id]);
        for column in self.table.saved.columns.iter().filter(|c| c.visible) {
            let (i, width) = (column.index(), column.width as f32);
            let mut field = row().w(px(width)).flex_none().px(px(if i < 2 { 4. } else { 6. })).overflow_hidden();
            match i {
                0 => {
                    if let Some(b) = book
                        && b.percent > 0
                    {
                        let done = b.percent == 100;
                        let color = if done { c.muted } else { c.gold };
                        let track = (width - 8.).clamp(1., 44.);
                        field = field.justify_center().child(col().w(px(track)).gap(px(5.))
                            .child(center().gap(px(3.))
                                .child(icon(if done { "DetailBook" } else { "ReaderBookOpen" }, interface::size(11.), color))
                                .child(label(format!("{}%", b.percent), 10., 400., color)))
                            .child(percentage(b.percent, track, 3., color, (c.soft << 8) | 255)));
                    }
                }
                1 => {
                    if book.is_some_and(|b| b.marks > 0) {
                        field = field.justify_center().child(center().size(px(24.)).rounded(px(5.)).bg(rgba(0xf5c84b14))
                            .child(icon("ReaderBookmark", interface::size(11.), 0xf5c84b)));
                    }
                }
                2 => {
                    let height = cover / 0.7;
                    let width = cover.min((width - 12.).max(1.));
                    field = field.justify_center().child(self.picture(entry, width, height, false, false)
                        .rounded(px(4.)).border_1().border_color(rgba(0xffffff24)).shadow(shadow(0x00000033, 2., 4.)));
                }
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
                    let value = line(text, if matches!(i, 6 | 13) { 11. } else { 12. }, if primary { 500. } else { 400. },
                        if primary { ink } else { muted });
                    field = field.when(columns::table::numeric(i), |v| v.justify_end())
                        .when(columns::table::centered(i), |v| v.justify_center());
                    if i == 8 && let Some(time) = self.last_read_label(entry) {
                        let primary_line = (interface::size(12.) * 1.44).round();
                        let secondary_line = interface::size(10.) * 1.2;
                        let scale = ((self.grid.step - 2.) / (primary_line + secondary_line)).min(1.);
                        field = field.child(col().gap(px(2.)).child(value.line_height(px(primary_line * scale)))
                            .child(row().gap(px(4.)).child(icon("DetailClock", 9., c.muted))
                                .child(line(time, 10., 400., c.muted).line_height(px(secondary_line * scale)))));
                    } else {
                        if primary && matches!(entry, Entry::Folder(_) | Entry::Collection(_)) {
                            field = field.gap(px(5.)).child(icon("FolderFill", interface::size(14.), c.accent));
                        }
                        field = field.child(value);
                    }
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
        let surface = if side { mix(c.panel, c.line, 0.20) } else { c.panel };
        let pane = col()
            .relative()
            .flex_none()
            .bg(c.surface(surface))
            .overflow_hidden()
            .when(side, |e| e.h_full().w(px(size)))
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
            layer = layer.child(self.empty_detail(side, size, w));
        }
        pane.child(layer)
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
                bar = bar.child(explain(self.detail_button("side-actions", "Ellipsis", false, cx,
                    |s, w, cx| s.show_context(w, cx)), "파일 작업", c));
            }
            bar = bar.child(explain(self.detail_button("side-clear", "X", false, cx, |s, w, cx| {
                s.browser.selection = Selection::default();
                s.focus.focus(w, cx);
            }), "선택 해제", c));
        }
        bar
    }
}
