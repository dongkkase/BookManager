use super::*;
use chrono::{DateTime, Local};
use crate::metadata::Field;
pub(crate) mod rows;
pub(crate) mod placeholder;
mod layout;
mod stack;
mod media;
pub(crate) mod batch;
mod effects;
mod empty;
mod disclosure;
mod splitter;
mod index;
pub(crate) use disclosure::Disclosure;
pub(crate) use effects::Effects;
#[cfg(target_os = "macos")]
pub(crate) use gpui_platform_apple::card::animate as animate_cover;
#[cfg(target_os = "windows")]
pub(crate) use gpui_renderer_d3d11::card::animate as animate_cover;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn animate_cover(node: Div, lift: f32, _: f32, contents: impl FnOnce(Div) -> Div) -> Div {
    contents(node.top(px(lift)))
}
pub(crate) use layout::row_gap;

#[derive(Clone, Copy)]
enum CoverSlot<'a> {
    Grid(&'a Window),
    Tile(&'a Window),
    Table,
    Detail,
}

fn thumbnail_shadow() -> Vec<BoxShadow> {
    let mut layers = shadow(0x111d2f20, 3., 4.5);
    layers.extend(shadow(0x00000011, 1., 1.));
    layers
}

#[derive(Clone, Copy)]
struct ShelfItem {
    ix: usize,
    entry: Entry,
    selected: bool,
    current: bool,
    preview: Option<bool>,
    cursor: CursorStyle,
    handle_cursor: CursorStyle,
}

impl ShelfItem {
    fn handle(self, node: Div, cx: &Context<Desk>) -> Div {
        let ix = self.ix;
        node.cursor(self.handle_cursor).on_mouse_down(MouseButton::Left, cx.listener(move |s, e, _, _| {
            s.arm_file_handle(ix, e);
        }))
    }

    fn mark(self, node: Div, c: Colors) -> Div {
        node.when(self.preview == Some(true), |n| n.bg(rgb(c.tint)).shadow(vec![
            style::outline_ring(c.tint, 3.), style::outline_ring(c.accent, 1.),
        ]))
    }
}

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
                return layout::panel_height(area, Some(self.detail_size), None, 0.);
            }
            let content = b.selection.active.filter(|_| b.selection.indices.len() == 1)
                .and_then(|ix| b.entries.get(ix).copied()).filter(|entry| Some(*entry) == self.detail_entry)
                .and_then(|_| media::content_height(&self.detail_scroll));
            let preferred = layout::panel_height(area, None, content, 0.);
            if b.view == View::Table || b.entries.is_empty() || matches!(b.route, Route::Author(_)) {
                return preferred;
            }
            let grid = Grid { width, height: area - preferred - 1., ..Grid::default() }
                .arrange(b.view, self.scales[b.view as usize], self.index_width(), b.entries.len(), &b.groups);
            let heading = if b.groups.is_empty() { 0. } else { layout::GROUP_STEP };
            let first = layout::PADDING + heading + grid.step - row_gap(b.view);
            layout::panel_height(area, None, content, first)
        }
    }
    fn shelf_content_top(&self) -> f32 {
        let filters = self.filter_bar_height();
        let note = if self.browser.route.recent().is_some() {
            self.browser.recent_layout.hint_height.max(16. + (interface::size(11.) * 1.45).round())
        } else { self.search_notice_height() };
        workspace_header_height() + self.path_bar_height() + filters + note
    }
    fn shows_table(&self) -> bool {
        self.browser.shelf_view() == View::Table && (!self.browser.entries.is_empty() || !self.browser.groups.is_empty())
    }

    pub(crate) fn table_without_columns(&self) -> bool {
        self.shows_table() && !self.table.saved.columns.iter().any(|column| column.visible)
    }

    fn has_table_header(&self) -> bool {
        self.shows_table() && !self.table_without_columns()
    }

    pub fn measure_grid(&mut self) -> Grid {
        self.grid_for_detail(self.detail_span())
    }

    fn grid_for_detail(&mut self, detail: f32) -> Grid {
        let width = self.width - self.left() - if self.right_detail { detail } else { 0. };
        let origin = self.shelf_content_top() + if self.has_table_header() { columns::table::header_height() } else { 0. };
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
            let step = 166. + leading(interface::size(12.), 1.5);
            return Grid { width, height, origin, cols, cover, step, ..Grid::default() };
        }
        let rail = self.index_width();
        let mut grid = Grid { width, height, origin, ..Grid::default() }.arrange(b.view, self.scales[b.view as usize],
            rail, b.entries.len(), &b.groups);
        if self.has_table_header() {
            let content = grid.step * (b.entries.len() + b.groups.len()) as f32;
            self.table.measure(&mut grid, content, rail);
        }
        grid
    }
    pub(crate) fn shelf_tab_stop(&self) -> bool {
        self.work.folder() && !matches!(self.browser.route, Route::Authors | Route::Author(_) | Route::Notes | Route::Dashboard)
    }

    pub(crate) fn shelf_focus_visible(&self, w: &Window) -> bool {
        self.shelf_tab_stop() && self.menu == Menu::None && self.keys.focus_visible(&self.focus, w)
    }

    fn scroll_selection(&self, ix: usize, mounted: bool) {
        let rows = self.shelf_rows();
        let mut state = self.grid_scroll.0.borrow_mut();
        let y = rows.offset(&state.base_handle);
        if let Some(offset) = rows.selection_offset(ix, self.grid.height, self.browser.shelf_view(), y, mounted) {
            state.deferred_scroll_to_item = None;
            rows.set_offset(&state.base_handle, offset, self.grid.height);
        }
    }

    pub(crate) fn reveal_selection(&self, ix: usize, w: &Window, cx: &mut App) {
        let handle = self.grid_scroll.0.borrow().base_handle.clone();
        let before = handle.offset();
        self.scroll_selection(ix, true);
        style::scroll::reveal(&handle, before, w, cx);
    }

    pub(crate) fn select_shelf(&mut self, invert: bool, w: &Window, cx: &mut App) {
        if invert { self.browser.invert(&self.lib); } else { self.browser.all(&self.lib); }
        if let Some(ix) = self.browser.selection.active && !matches!(self.browser.route, Route::Authors | Route::Author(_)) {
            self.reveal_selection(ix, w, cx);
        }
    }

    pub fn reveal(&self, ix: usize, strategy: ScrollStrategy) {
        if matches!(strategy, ScrollStrategy::Nearest) && !matches!(self.browser.route, Route::Authors | Route::Author(_)) {
            self.scroll_selection(ix, false);
            return;
        }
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

    // Explicit navigation aligns the file itself with the top edge, even
    // when the file is already visible or follows a group heading.
    fn align_shelf_item(&self, ix: usize, w: &Window, cx: &mut App) {
        let handle = self.grid_scroll.0.borrow().base_handle.clone();
        let height = f32::from(handle.bounds().size.height);
        if height <= 0. || !self.shelf_tab_stop() {
            self.reveal(ix, ScrollStrategy::Top);
            return;
        }
        self.grid_scroll.0.borrow_mut().deferred_scroll_to_item = None;
        let rows = self.shelf_rows();
        let before = handle.offset();
        rows.set_offset(&handle, rows.top(ix), height);
        // A drag follows the pointer directly. Opening a folded group can
        // also put the destination beyond the previous frame's scroll range.
        if !matches!(self.drag, Some(Drag::Letters)) && -handle.offset().y <= handle.max_offset().y {
            style::scroll::reveal(&handle, before, w, cx);
        }
    }

    pub fn jump_to(&mut self, ix: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.browser.entries.is_empty() {
            return;
        }
        let ix = ix.min(self.browser.entries.len() - 1);
        self.align_shelf_item(ix, w, cx);
        self.jump.update(cx, |t, cx| t.set(&(ix + 1).to_string(), w, cx));
        self.grid_offset = ix;
        self.menu = Menu::None;
        cx.on_next_frame(w, |_, _, cx| cx.notify());
        cx.notify();
    }
    pub fn library_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        self.restore_folder_focus(w, cx);
        self.placeholders.update(c, w, cx);
        self.filters = self.measure_filters(w);
        if self.browser.route.recent().is_some() {
            self.browser.recent_layout = self.measure_recent_toolbar(w);
        }
        // At large text sizes the totals can be taller than the controls.
        // Resolve the wrap before measuring the grid and the bottom panel.
        let status = self.controls(keyboard::Area::ShelfStatus, |s| s.status_bar(w, cx));
        let last = self.grid;
        let detail = self.detail_span();
        let settled = self.details_motion.settled_changed(detail);
        let goal = self.grid_for_detail(detail);
        let view = self.browser.shelf_view();
        let key = (self.browser.route, view, self.scales[view as usize]);
        let zoom = &mut self.shelf_effects.zoom;
        let was_zooming = zoom.running();
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let g = zoom.frame(key, last, goal, Instant::now(), reduced);
        let resizing = zoom.running();
        if resizing { w.request_animation_frame(); }
        self.thumbnails.set_resizing(resizing);
        let rows_changed=last.cols!=g.cols || last.step!=g.step
            || self.browser.route == Route::Authors && last.cover != g.cover;
        let resized=rows_changed || last.height!=g.height;
        let keep=resized && last.cols>0 && !self.visible.is_empty() &&
            self.grid_scroll.0.borrow().base_handle.bounds().size.height>px(0.);
        let reflow = keep && rows_changed && self.shelf_tab_stop();
        let previous = (reflow && view != View::Table).then(|| self.shelf_rows());
        self.grid = g;
        let map = self.layout_rows(Some(w));
        let scroll = self.grid_scroll.0.borrow().base_handle.clone();
        if view == View::Table && self.shelf_tab_stop() {
            let current = scroll.offset();
            let limit = px((map.physical_height() as f32 - g.height).max(0.));
            let y = self.table.zoom_offset(-current.y, limit, reflow);
            if y != -current.y { scroll.set_offset(point(current.x, -y)); }
        }
        if let Some(previous) = previous {
            if self.grid_scroll.0.borrow().deferred_scroll_to_item.is_none() {
                let animation = if resizing || was_zooming { Some(&mut self.shelf_effects.zoom.anchor) }
                    else { self.details_motion.resizing().then_some(&mut self.details_motion.anchor) };
                let y = map.reflow_offset(&previous, previous.offset(&scroll), last.height, view, animation);
                map.set_offset(&scroll, y, g.height);
            }
        } else if keep && !reflow && !self.shelf_tab_stop() {
            if let Some(i)=self.browser.selection.active.filter(|i|self.visible.contains(i)) {
                self.reveal(i,ScrollStrategy::Nearest);
            } else if rows_changed {
                // A height-only change keeps row positions. Restoring the old
                // first row would undo a simultaneous Home or End navigation.
                self.reveal(self.visible.start,ScrollStrategy::Top);
            }
        }
        if settled && self.shelf_tab_stop() && self.grid_scroll.0.borrow().deferred_scroll_to_item.is_none()
            && let Some(i) = self.browser.selection.active
        {
            self.scroll_selection(i, true);
        }
        if last.cols != g.cols || last.height != g.height || last.step != g.step || last.origin != g.origin {
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
        self.sync_area_scroll(&scroll, &map);
        self.set_profile_focus(self.keys.profile_focused(w));
        let is_table = self.has_table_header();
        if !is_table {
            self.table.wheel.stop();
        } else {
            self.table.advance_wheel(g.width, w, cx);
        }
        let no_columns = !is_table && self.shows_table();
        let focused_control = self.keys.page_focus(w);
        let (mut body, author_detail, empty_panel, header) = self.controls(keyboard::Area::Toolbar, |s| {
            let body = col().relative().h_full().flex_1().child(s.path_bar(w, cx))
                .when_some(s.find.retry_return.as_ref().filter(|p| p.is_focused(w)), |n, position| {
                    n.child(div().absolute().size(px(0.)).track_focus(position))
                });
            let detail = if let Route::Author(id) = s.browser.route {
                Some(s.author_detail(id, g, &map, &scroll, w, cx))
            } else { None };
            let body = if s.browser.route.recent().is_some() {
                body.child(s.recent_hint())
            } else if s.search_notice_height() > 0. {
                body.child(crate::style::scroll::Area(s.search_notice(cx)))
            } else { body };
            let empty = (s.browser.entries.is_empty() && s.browser.groups.is_empty()
                && !matches!(s.browser.route, Route::Authors | Route::Author(_) | Route::Notes | Route::Missing | Route::Checked(_)))
                .then(|| s.empty_browse(w, cx));
            (body, detail, empty, is_table.then(|| s.table_header(focused_control, w, cx)))
        });
        // Match view-container's tabIndex before the column and index controls.
        let mut contents = col().relative().flex_1().w_full()
            .when(self.shelf_tab_stop(), |n| n.track_focus(&self.focus.clone().tab_stop(true)))
            .when_some(self.keys.shelf_return.as_ref().filter(|p| p.is_focused(w)), |n, position| {
                n.child(div().absolute().size(px(0.)).track_focus(position))
            })
            .when(is_table, |n| n.border_b_1().border_r_1().border_color(rgb(c.line))
                .pt(px(columns::table::header_height())));
        let authors = self.browser.route == Route::Authors;
        let n = self.browser.entries.len();
        let rows = n.div_ceil(g.cols);
        let mut list=col().relative().flex_1().w_full().overflow_hidden().id("content-area")
            .when(authors || is_table || no_columns, |n| n.bg(c.surface(c.panel)))
            .when(authors && n > 0, |n| n.track_focus(&self.author_focus.shelf))
            .when(n > 0 && !no_columns && !authors && !matches!(self.browser.route, Route::Author(_)), |n| n.cursor_crosshair())
            .when(!no_columns && !matches!(self.browser.route, Route::Authors | Route::Author(_)), |n| n.on_mouse_down(MouseButton::Left,cx.listener(Self::begin_area)));
        if is_table { list = list.on_scroll(cx.listener(Self::table_wheel)); }
        let profile = author_detail.is_some();
        if let Some(detail) = author_detail {
            list = list.child(detail);
        } else if no_columns {
            // An explicitly empty layout has no row hit targets. Leave the
            // toolbar, status and character index available to change views.
            self.visible = 0..0;
            list = list.border_1().border_color(rgb(c.line))
                .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.focus.focus(w, cx)));
        } else if map.grouped() {
            let items=self.grouped_list(&map,g,&scroll,w,cx);
            list = list.child(items);
            if !is_table { list = list.child(self.scroll_thumb(&scroll, g.height, 1, cx)); }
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
            .smooth_scroll_if(&self.grid_scroll, move |e| !is_table || columns::Table::horizontal_delta(e).is_none())
            .on_scroll(cx.listener(Self::shelf_scrolled));
            list = list.child(items);
            if !is_table { list = list.child(self.scroll_thumb(&scroll, g.height, 1, cx)); }
        }
        contents = contents.child(list).children(header);
        // The focus outline lies outside the viewport. Only the top edge
        // shows between the toolbar and the fixed status bar.
        if self.shelf_focus_visible(w) {
            contents = contents.child(div().absolute().top(px(-4.)).left_0().right_0().h(px(2.)).bg(rgb(c.accent)));
        }
        let mut area = g.height;
        if is_table {
            let track = g.height + columns::table::header_height() - 1.;
            area = track + 2.;
            if self.table.max(g.width) > 0. {
                contents = contents.child(self.table_track(cx));
                area += 10.;
            }
            contents = contents.child(div().absolute().left_0().top_0().bottom_0().w(px(1.)).bg(rgb(c.line)))
                .child(self.scroll_thumb(&scroll, track, 1, cx).top(px(1.)).h(px(track)));
        }
        if !profile && !self.browser.letters.is_empty() && area > 40. {
            contents = contents.child(self.initial_index(g, area, w, cx));
        }
        let results = col().h_full().flex_1().child(contents).child(status);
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
                out = out.child(self.author_card(id, ix, width, g.step - 14., w, cx));
                continue;
            }
            let modifier = w.modifiers();
            let preview = self.marquee_mark(ix, active);
            let draggable = self.shelf_draggable(ix);
            let handle_cursor = if preview.is_some() { CursorStyle::Crosshair }
                else if !draggable { CursorStyle::PointingHand }
                else if self.lifting() && self.dragged_item() { CursorStyle::ClosedHand }
                else if modifier.control || modifier.platform || modifier.shift { CursorStyle::Crosshair }
                else { CursorStyle::OpenHand };
            let cursor = if !active && handle_cursor == CursorStyle::OpenHand { CursorStyle::Crosshair } else { handle_cursor };
            let item = ShelfItem {
                ix, entry, selected: active && preview != Some(false),
                current: self.browser.selection.active == Some(ix) && preview != Some(false),
                preview, cursor, handle_cursor,
            };
            let hover = self.shelf_effects.values(ix, entry);
            let child = match view {
                View::Grid => self.thumbnail(item, width, g, hover, w, cx),
                View::Tile => {
                    let paint = self.shelf_effects.highlight(item, view, hover.1, w, cx);
                    self.tile(item, width, g, paint, w, cx)
                }
                View::Table => {
                    let paint = self.shelf_effects.highlight(item, view, hover.1, w, cx);
                    self.table_row(item, self.table.viewport(g.width) + 1., g.cover, paint, cx)
                }
            };
            let hint = if view == View::Table || self.menu.shelf_popup() { None } else {
                Some(match entry {
                    Entry::Book(i) => self.lib.books[i].name(),
                    _ => self.display_title(entry),
                })
            };
            let item = child
                .id(("result", ix))
                .cursor(item.cursor)
                .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(move |s, over, _, cx| {
                    if !s.marquee_active() && s.shelf_effects.hover(ix, entry, view, *over) {
                        cx.notify();
                    }
                }))
                .when_some(hint.filter(|_| preview.is_none()), |n, text| n.tooltip(move |_, cx| style::explanation(text.clone(), c, cx)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s,e,w,cx|s.begin_lift(ix,e,w,cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.context_row(ix,w,cx);
                        s.keys.pointer_context = matches!(s.menu, Menu::Context(_) | Menu::FolderContext(_, false) | Menu::Collection(_));
                    }),
                )
                .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    // Mouse-up must still reach end_drag, even for a Shift
                    // click or a short drag released over its original row.
                    if s.dragged_item() {return;}
                    let m = e.modifiers();
                    if e.click_count() >= 2 {
                        s.show_entry(entry, w, cx);
                    } else {
                        s.choose(ix, m.shift, m.platform || m.control, w, cx);
                        if let Some(active) = s.browser.selection.active { s.reveal_selection(active, w, cx); }
                    }
                }));
            out = out.child(item);
        }
        self.resize_thumbnails(cx);
        out
    }
    fn last_read_label(&self, entry: Entry) -> Option<String> {
        if self.browser.route != Route::Recent { return None; }
        let timestamp = Route::Recent.date(&self.lib, entry.book(&self.lib)?);
        recent::reading_time(timestamp, chrono::Utc::now().timestamp_millis())
    }

    pub(crate) fn shelf_jacket(&self, id: usize, width: f32, height: f32, light: f32) -> Div {
        let edge = rgba((self.c.ink << 8) | 23);
        self.framed_cover(id, width, height, light, 4.)
            .rounded(px(5.)).rounded_l(px(3.)).border_color(edge).shadow(thumbnail_shadow())
    }

    fn framed_cover(&self, id: usize, width: f32, height: f32, light: f32, radius: f32) -> Div {
        if self.lib.local && !self.has_picture(id) {
            self.lit_art(width, height, false, light)
        } else {
            let cover = self.book_cover(id, (width - 2.).max(1.), (height - 2.).max(1.), radius);
            div().flex_none().w(px(width)).h(px(height)).bg(rgb(self.c.bg)).border_1()
                .child(cover.opacity(self.shelf_effects.opacity(id)))
        }
    }

    fn picture(&self, entry: Entry, width: f32, height: f32, selected: bool, slot: CoverSlot<'_>, light: f32) -> Div {
        let thumbnail = if let CoverSlot::Grid(w) = slot { Some(w) } else { None };
        let show_count = thumbnail.is_some();
        let detail = matches!(slot, CoverSlot::Detail);
        let tile = matches!(slot, CoverSlot::Tile(_));
        let radius = if tile || detail { 5. } else { 3. };
        if let Entry::Author(id)=entry {
            return center().w(px(width)).h(px(height)).child(self.author_avatar(id,width.min(height)));
        }
        let c = self.c;
        let mut pic = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(5.)).rounded_l(px(radius))
            .when(!show_count, |n| n.bg(rgb(c.soft)));
        if let Some(id) = entry.book(&self.lib) {
            let b = &self.lib.books[id];
            let jacket = if show_count {
                self.shelf_jacket(id, width, height, light)
            } else if tile {
                self.framed_cover(id, width, height, light, radius).rounded(px(radius))
                    .border_color(rgb(c.line))
            } else if self.lib.local && !self.has_picture(id) {
                self.lit_art(width, height, false, light)
                    .when(detail, |n| n.rounded(px(radius)).border_color(rgb(c.line)))
            } else {
                self.book_cover(id, width, height, radius).opacity(self.shelf_effects.opacity(id))
            };
            pic = if tile { animate_cover(pic, 0., light, |p| p.child(jacket)) } else { pic.child(jacket) };
            if width >= 50. && !matches!(slot, CoverSlot::Table) {
                let font = interface::size(11.);
                let badge_height = (font + 6.).max(18.);
                let pill = || center().px(px(5.)).h(px(badge_height)).rounded(px(7.)).bg(rgba(0x11181fdc))
                    .border_1().border_color(rgba(0xffffff29));
                let scale = interface::scale();
                let symbol = |name, color| pill().flex_none().px_0()
                    .when_else(detail, |n| n.size(px(21.)).rounded(px(5.25)), |n| n.w(px(20.)).h(px(18.)))
                    .child(icon(name, (if detail { 12. } else { 10. }) * scale, color));
                let pages = if self.show_pages && show_count { self.shelf_pages(id) } else { None };
                let row_height = if pages.is_some() { badge_height } else { 18. };
                let inset = if detail { 6. } else { 5. };
                let mut tags = row().absolute().right(px(inset)).top(px(inset)).max_w(px(width - 10.))
                    .gap(px(if detail { 3. } else { 4. }));
                if let (Some(count), Some(w)) = (pages, thumbnail) {
                    let face = Lettering::listing(11., 650., 0xffffff);
                    tags = tags.child(pill().flex_none().child(shaped_caption(face.shape(&format!("{count}p"), w), font)));
                }
                if self.show_progress && b.percent > 0 {
                    let done = b.percent == 100;
                    let reading = if done { symbol("DetailBook", 0xacaeb1) } else { symbol("ReaderBookOpen", 0xf39c12) };
                    tags = if detail {
                        let status = if done { "모두 읽음" } else { "읽는 중" };
                        tags.child(title_hint(reading.id(("detail-reading", id)), status, c))
                    } else { tags.child(reading) };
                }
                if b.marks > 0 {
                    let mark = symbol("ReaderBookmark", 0xf5c84b);
                    tags = if detail {
                        let status = interface::translated!("책갈피 {}개", b.marks);
                        tags.child(title_hint(mark.id(("detail-marks", id)), status, c))
                    } else { tags.child(mark) };
                }
                pic = pic.child(tags);
                if let CoverSlot::Grid(w) | CoverSlot::Tile(w) = slot && let Some(text) = self.last_read_label(entry) {
                    let face = Lettering::listing(11., 650., 0xffffff);
                    let clock = 9. * scale;
                    let limit = (width - 10.).min(104.);
                    let caption = face.shape(&text, w).width.min(px((limit - 16. - clock).max(0.)));
                    pic = pic.child(pill().absolute().right(px(5.)).top(px(9. + row_height))
                        .max_w(px(limit)).gap(px(4.))
                        .child(icon("DetailClock", clock, 0xffffff))
                        .child(face.ellipsis(text, font).w(caption)));
                }
                if self.show_progress && b.percent > 0 {
                    let color = if b.percent < 100 { c.gold } else { c.muted };
                    let pages = self.shelf_caption(entry).and_then(|info| info.pages);
                    let progress = self.lib.cover_progress(id, pages);
                    let edge = if detail { 0. } else { 1. };
                    let radius = px(5. - edge);
                    let bar = div().absolute().bottom(px(edge)).left(px(edge)).w(px(width - edge * 2.)).h(px(4.))
                        .rounded_b(radius).bg(rgb(c.bg)).overflow_hidden()
                        .child(div().h_full().w(relative(f32::from(progress) / 100.)).bg(rgb(color))
                            .rounded_bl(radius).when(progress == 100, |n| n.rounded_br(radius)));
                    let name = if detail { "detail-progress" } else { "cover-progress" };
                    pic = pic.child(title_hint(bar.id((name, id)), self.lib.progress_hint(id, pages, progress), c));
                }
                if let Some(w) = thumbnail && b.rating > 0 {
                    let face = Lettering::listing(11., 650., 0xffd95a);
                    let text = format!("★ {}", b.rating_label());
                    pic = pic.child(pill().absolute().left(px(5.))
                        .when_else(selected, |n| n.bottom(px(8.)), |n| n.top(px(5.)))
                        .child(shaped_caption(face.shape(&text, w), font)));
                }
            }
        } else {
            pic = self.folder_picture(entry, width, height, if show_count { View::Grid } else { View::Tile }, light);
        }
        if selected && show_count {
            pic = pic.child(center().absolute().top(px(6.))
                .when_else(matches!(entry, Entry::Folder(_) | Entry::Collection(_)),
                    |n| n.right(px(10.)), |n| n.left(px(6.)))
                .size(px(20.)).rounded(px(5.)).bg(rgb(c.accent)).shadow(shadow(0x00000044, 1., 2.))
                .child(icon("Check", 14., c.button)));
        }
        pic
    }
    fn shelf_caption(&self, entry: Entry) -> Option<&crate::publication::info::ShelfCaption> {
        let Entry::Book(id) = entry else { return None; };
        self.cover_cache.shelf_caption(id).filter(|_| self.gap(entry).is_none())
    }

    fn shelf_pages(&self, id: usize) -> Option<String> {
        self.shelf_caption(Entry::Book(id)).and_then(|info| info.pages).map(|n| n.to_string())
            .or_else(|| self.lib.page_count_label(id))
    }

    fn display_title(&self, entry: Entry) -> String {
        if let Some(info) = self.shelf_caption(entry) { return info.title.clone(); }
        self.gap(entry).map_or_else(|| entry.display(&self.lib,self.browser.route).to_owned(), |g| g.title.clone())
    }
    fn thumbnail(&self, state: ShelfItem, cover: f32, grid: Grid, hover: (f32, f32), w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let ShelfItem { entry, selected, current, .. } = state;
        let step = grid.step;
        let height = (grid.cover * 1.5).round();
        let subtitle = match (self.browser.route, entry) {
            (Route::Missing, Entry::Book(i)) if !self.lib.local => match i {
                4 => "3, 6권 누락",
                8 => "2권 누락",
                _ => "4, 5권 누락",
            }
            .to_owned(),
            _ if let Some(info) = self.shelf_caption(entry) => {
                let format = entry.format(&self.lib);
                if info.writer.is_empty() { format.to_owned() } else { format!("{} · {format}", info.writer) }
            }
            _ => self.gap(entry).map_or_else(|| entry.info(&self.lib), |g| g.label()),
        };
        let inset = if current { 4. } else { 3. };
        let picture = self.picture(entry, cover, height, selected, CoverSlot::Grid(w), hover.1).when(selected, |n| n.child(
            div().absolute().inset(px(-inset)).rounded(px(5. + inset)).rounded_l(px(3. + inset))
                .border_2().border_color(rgb(c.accent))));
        let labels = col().w_full().gap(px(3.)).mt(px(7.))
            .child(Lettering::listing(12., 650., if selected { c.accent } else { c.ink })
                .ellipsis(self.display_title(entry), leading(interface::size(12.), 1.36)).w_full())
            .child(Lettering::listing(11., 450., c.muted)
                .ellipsis(subtitle, leading(interface::size(11.), 1.36)).w_full());
        let item = col().w(px(cover)).h(px(step - row_gap(View::Grid))).flex_none().relative()
            .when(selected, |n| n.child(div().absolute().inset(px(-5.)).rounded(px(9.)).bg(rgb(c.tint))))
            .child(animate_cover(col().relative().w_full(), hover.0, hover.1, |card| {
                card.child(state.handle(picture, cx)).child(state.handle(labels, cx))
            }));
        state.mark(item, c)
    }

    fn tile(&self, state: ShelfItem, cell: f32, grid: Grid, paint: effects::RowPaint, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let ShelfItem { entry, selected, .. } = state;
        let hover = paint.hover;
        let cover = grid.cover;
        let height = (cover * 1.5).round();
        let body_height = grid.step - row_gap(View::Tile) - 18.;
        let width = (cell - 18. - cover - 14. - 2.).max(1.);
        let title = Lettering::listing(13., 670., c.ink);
        let meta = Lettering::workspace(11., 480., c.muted);
        let row_height = leading(meta.size, 1.35);
        let mut edge = 0.;
        let mut details = col().flex_1().h(px(body_height)).pt(px(3.)).pr(px(2.)).overflow_hidden()
            .child(state.handle(title.ellipsis(self.display_title(entry), (title.size * 1.45).round())
                .w_full().mb(px(7.)).flex_none(), cx));
        let summary = if let Some(i) = entry.book(&self.lib) {
            let book = &self.lib.books[i];
            let desc = if let Some(note) = entry.note(&self.lib) {
                note.label()
            } else if let Some(gap) = self.gap(entry) {
                gap.label()
            } else {
                let author = if book.author.trim().is_empty() { self.lib.field(i, Field::Creators) } else { &book.author };
                let fields: [&str; 3] = if let Some(info) = self.shelf_caption(entry) {
                    [&info.writer, &info.publisher, &info.genre]
                } else { [author, &book.publisher, &book.genre] };
                fields.into_iter().map(str::trim)
                    .filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ")
            };
            let counts = self.lib.duration(i).or_else(|| self.shelf_pages(i).map(|count| format!("{count}p")))
                .unwrap_or_else(|| "-".to_owned());
            let desc = if desc.is_empty() { "-".to_owned() } else { desc };
            let first = snapped_height(&mut edge, row_height, w.scale_factor());
            let second = snapped_height(&mut edge, row_height, w.scale_factor());
            let pages = row().h(px(second)).flex_none().overflow_hidden()
                .child(shaped_caption(meta.shape(&counts, w), second))
                .when(book.rating > 0, |n| n
                    .child(shaped_caption(Lettering { ink: c.accent, ..meta }.shape(" · ", w), second))
                    .child(div().ml(px(1.)).mr(px(2.)).child(icon("StarFill", interface::size(10.), c.muted)))
                    .child(shaped_caption(meta.shape(&format!(" {}", book.rating_label()), w), second)));
            details = details.child(meta.ellipsis(desc, first).w_full().flex_none()).child(pages);
            entry.note(&self.lib).map(|n| n.snippet()).or_else(|| self.lib.summary(i))
                .filter(|s| !s.trim().is_empty()).unwrap_or_else(|| interface::tr("줄거리 정보가 없습니다.").to_owned())
        } else {
            let (kind, description) = match entry {
                Entry::Folder(i) => (entry.format(&self.lib), self.lib.folders[i].path.display().to_string()),
                Entry::Collection(_) => (interface::tr("컬렉션"), entry.info(&self.lib)),
                _ => (entry.format(&self.lib), entry.size_label(&self.lib)),
            };
            details = details.child(meta.ellipsis(kind.to_owned(), row_height).w_full().flex_none());
            description
        };
        let lines = meta.normal_lines(&summary, px(width), Some(6), w);
        details = details.child(shaped_paragraph(lines, width, leading(meta.size, 1.45)).mt(px(11.)));
        // The virtualized tile has a fixed radius in CollectionWorkspace.css.
        let radius = px(9.);
        let tile = row().relative().items_start().w(px(cell)).h(px(body_height + 18.)).flex_none()
            .rounded(radius).border_1().border_color(rgb(if selected { c.accent } else { c.line }))
            .bg(rgb(mix(mix(c.card, c.panel, hover), c.tint, paint.fill)))
            .p(px(8.)).gap(px(14.)).overflow_hidden()
            .when(hover > 0. && !selected && state.preview.is_none(), |n| n.child(div().absolute().inset_0()
                .rounded((radius - px(1.)).max(px(0.))).border_1().border_color(rgba(0x31a8ff00 | (hover * 89.) as u32))))
            .when(paint.selected > 0. && state.preview.is_none(), |n| n.child(div().absolute().inset_0()
                .rounded((radius - px(1.)).max(px(0.))).border_2().border_color(rgb(c.accent)).opacity(paint.selected)))
            .when(paint.current > 0. && state.preview.is_none(), |n| n.child(div().absolute().inset(px(2.))
                .rounded((radius - px(3.)).max(px(0.))).border_1().border_color(rgba(0xffffff8c)).opacity(paint.current)))
            .child(state.handle(self.picture(entry, cover, height, selected, CoverSlot::Tile(w), hover), cx))
            .child(details);
        state.mark(tile, c)
    }
}

pub(crate) fn format_date(seconds: i64, with_seconds: bool) -> String {
    let date = DateTime::from_timestamp(seconds, 0).unwrap_or_default().with_timezone(&Local);
    let (d, t) = if with_seconds { ("%Y. %m. %d.", "%I:%M:%S") } else { ("%Y. %m. %d.", "%I:%M") };
    let period = if date.format("%p").to_string() == "PM" { "오후" } else { "오전" };
    // FileTableView fixes its date formatter to ko-KR even in translated sessions.
    let period = if with_seconds { interface::tr(period) } else { period };
    format!("{} {} {}", date.format(d), period, date.format(t))
}
impl Desk {
    pub fn set_sort(&mut self, sort: Sort, w: &mut Window, cx: &mut Context<Self>) {
        self.browser.descending = self.browser.sort == sort && !self.browser.descending;
        self.browser.sort = sort;
        // FolderTab clears the selection only when changing recent-list options.
        if self.browser.route.recent().is_some() {
            self.browser.selection = Selection::default();
        }
        self.reorder_shelf(w, cx);
    }

    // Sorting, grouping and editing columns keep the same scroll container.
    pub(crate) fn reorder_shelf(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.browser.update_stats(&self.lib);
        self.letter_at = None;
        self.letters.set_offset(Point::default());
        self.shelf_effects.clear_hover();
        self.menu = Menu::None;
        self.focus.focus(w, cx);
        cx.notify();
    }

    fn table_row(&self, state: ShelfItem, cell: f32, cover: f32, paint: effects::RowPaint, cx: &Context<Self>) -> Div {
        let c = self.c;
        let ShelfItem { entry, preview, .. } = state;
        let base = if preview == Some(false) { c.panel } else { mix(c.card, c.soft, paint.hover) };
        let ink = mix(c.ink, c.accent, paint.fill);
        let muted = mix(if preview == Some(false) { c.ink } else { c.muted }, c.accent, paint.fill);
        let mut item = row().relative().ml(px(1. - self.table.offset)).h(px(self.grid.step)).flex_none()
            .bg(rgb(mix(base, c.tint, paint.fill))).border_b_1().border_color(rgba(0xffffff0f))
            .when(paint.selected > 0., |e| e.child(div().absolute().left_0().top_0().bottom_0()
                .w(px(3.)).bg(rgb(c.accent)).opacity(paint.selected)));
        if paint.current > 0. {
            item = item.child(div().absolute().inset_0().border_y_1().border_r_1()
                .border_color(rgba(0x3498db8c)).opacity(paint.current));
        }
        let book = entry.book(&self.lib).map(|id| &self.lib.books[id]);
        let mut left = 1. - self.table.offset;
        let mut before = 0.;
        for column in self.table.saved.columns.iter().filter(|c| c.visible) {
            let width = self.table.span(before, column);
            before += f32::from(column.width);
            let right = left + width;
            // Keep the full row background but avoid formatting off-screen metadata.
            if right <= 0. || left >= cell {
                item = item.child(div().w(px(width)).flex_none());
                left = right;
                continue;
            }
            left = right;
            let i = column.index();
            let mut hint = None;
            let mut field = row().w(px(width)).h_full().flex_none().px(px(if i < 2 { 4. } else { 6. })).overflow_hidden();
            match i {
                0 => {
                    if let Some(id) = entry.book(&self.lib)
                        && self.lib.books[id].percent > 0
                    {
                        let done = self.lib.books[id].percent == 100;
                        let pages = self.shelf_caption(entry).and_then(|info| info.pages);
                        let percent = self.lib.cover_progress(id, pages);
                        let color = if done { c.muted } else { c.gold };
                        let track = (width - 8.).clamp(1., 44.);
                        hint = Some(self.lib.progress_hint(id, pages, percent));
                        field = field.justify_center().child(col().w(px(track)).gap(px(5.))
                            .child(center().gap(px(3.))
                                .child(icon(if done { "DetailBook" } else { "ReaderBookOpen" }, 11. * interface::scale(), color))
                                .child(label(format!("{percent}%"), 10., 400., color)
                                    .line_height(px(interface::size(10.) * 1.35)).flex_none()))
                            .child(percentage(percent, track, 3., color, (c.soft << 8) | 255)));
                    }
                }
                1 => {
                    if let Some(b) = book.filter(|b| b.marks > 0) {
                        hint = Some(interface::translated!("책갈피 {}개", b.marks));
                        field = field.justify_center().child(center().size(px(24.)).rounded(px(5.)).bg(rgba(0xf5c84b14))
                            .child(icon("ReaderBookmark", 11. * interface::scale(), 0xf5c84b)));
                    }
                }
                2 => {
                    let height = cover / 0.7;
                    let room = (width - 12.).max(1.);
                    let picture = self.table_picture(entry, room, height);
                    field = field.justify_center().child(picture);
                }
                3 if let Entry::Book(id) = entry => {
                    if let Some(&count) = self.lib.duplicate_counts.get(&id).filter(|&&n| n > 0)
                        && let Some((score, info)) = self.tracking.summary(id) {
                        let badge = interface::translated!("{}개 / {}%", count, duplicates::percentage(score));
                        let tag = line(badge, 10., 600., c.danger).line_height(px(interface::size(14.)))
                            .py(px(2.)).px(px(5.)).border_1().border_color(rgba(0xff686833)).bg(rgba(0xff686814))
                            .rounded(px(4.));
                        field = field.child(tag);
                        if preview.is_none() && !keyboard::is_passive() && keyboard::pointer_hints_enabled() {
                            item = item.child(field.id(("duplicate-cell", id)).tooltip(move |_, cx| explanation(info(), c, cx)));
                            continue;
                        }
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
                    if !text.is_empty() {
                        let face = Lettering::workspace(12., 560., if i == 8 { ink } else { muted });
                        hint = Some(text.clone());
                        field = field.child(face.ellipsis(text, leading(face.size, 1.35)).w_full());
                    }
                }
                _ => {
                    let text = match i {
                        9 if self.gap(entry).is_some() => self.gap(entry).unwrap().label(),
                        7 if self.gap(entry).is_some() => self.display_title(entry),
                        4 if let Some((w, h)) = self.shelf_caption(entry).and_then(|info| info.resolution) => format!("{w}x{h}"),
                        22 if let Some(pages) = self.shelf_caption(entry).and_then(|info| info.pages) => pages.to_string(),
                        7 | 9 | 12 | 16 | 20 if let Some(info) = self.shelf_caption(entry) => match i {
                            7 => info.series_or(entry.title(&self.lib)).to_owned(),
                            9 => info.title.clone(),
                            12 => info.writer.clone(),
                            16 => info.publisher.clone(),
                            _ => info.genre.clone(),
                        },
                        _ => columns::table::text(&self.lib, entry, i, false,self.browser.route),
                    };
                    if !text.is_empty() {
                        hint = Some(text.clone());
                        let primary = matches!(i, 8 | 9);
                        let face = Lettering::workspace(if matches!(i, 6 | 13) { 11. } else { 12. },
                            if primary { 500. } else { 400. }, if primary { ink } else { muted });
                        let height = leading(face.size, 1.35);
                        if matches!(i, 18 | 23) {
                            let badge = line(text.to_uppercase(), 10., 600., c.ink)
                                .line_height(px(leading(interface::size(10.), 1.4))).py(px(2.)).px(px(5.))
                                .border_1().rounded(px(4.)).border_color(rgba(0xffffff1f)).bg(rgb(c.soft));
                            field = field.justify_center().child(badge);
                        } else if i == 8 && let Some(time) = self.last_read_label(entry) {
                            let caption = Lettering::workspace(10., 400., c.muted);
                            let small = leading(caption.size, 1.2);
                            let scale = ((self.grid.step - 3.) / (height + small)).min(1.);
                            let secondary = row().gap(px(4.)).child(icon("DetailClock", 9. * interface::scale(), c.muted))
                                .child(caption.ellipsis(time.clone(), small * scale).flex_1());
                            field = field.child(col().w_full().gap(px(2.)).child(face.ellipsis(text, height * scale).w_full())
                                .child(title_hint(secondary.id("read-time"), time, c)));
                        } else {
                            if primary && matches!(entry, Entry::Folder(_) | Entry::Collection(_)) {
                                field = field.gap(px(8.)).child(icon("FolderFill", interface::size(14.), c.gold));
                            }
                            let align = if columns::table::numeric(i) { TextAlign::Right }
                                else if columns::table::centered(i) { TextAlign::Center } else { TextAlign::Left };
                            field = field.child(face.aligned(text, height, align).flex_1());
                        }
                    }
                }
            }
            if matches!(i, 2 | 8 | 9) { field = state.handle(field, cx); }
            item = if let Some(text) = hint.filter(|_| preview.is_none()) {
                item.child(title_hint(field.id(("column-value", i)), text, c))
            } else { item.child(field) };
        }
        row().items_start().w(px(cell)).h(px(self.grid.step)).overflow_hidden()
            .when_some(preview, |n, inside| n.bg(rgb(if inside { c.tint } else { c.panel }))).child(item)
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
        let pane = if side { pane.child(self.side_detail_heading(selected, w, cx)) } else { pane };
        let mut layer = col().flex_1().relative().w_full().overflow_hidden();
        if self.browser.selection.indices.len()>1 {
            layer = layer.child(self.selection_information(side, w, cx));
        } else if let Some(entry) = selected {
            self.request_entry_covers(entry,w,cx);
            layer = layer.child(self.media_panel(entry, size, side, &self.detail_scroll, w, cx));
            if let Some(old) = &self.details_motion.outgoing {
                let contents = keyboard::passive(|| self.media_panel(old.entry, size, side, &old.scroll, w, cx));
                layer = layer.child(col().absolute().size_full().top_0().left_0().bg(rgb(surface))
                    .opacity(old.opacity).id("outgoing-details").child(contents));
            }
        } else {
            layer = layer.child(crate::style::scroll::Area(self.empty_detail(side, size, w)));
        }
        pane.child(layer)
    }

    fn side_detail_heading(&self, selected: Option<Entry>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let batch = self.browser.selection.indices.len() > 1;
        let heading = if batch { "선택한 항목" } else if matches!(selected, Some(Entry::Folder(_))) {
            "폴더 상세"
        } else { "상세 정보" };
        let face = Lettering { spacing: -0.025, ..Lettering::listing(15., 700., c.ink) };
        let mut bar = row().w_full().flex_none().h(px(55.)).px(px((self.width * 0.0135).clamp(16., 25.))).gap(px(2.))
            .child(shaped_caption(face.shape(interface::tr(heading), w), leading(face.size, 1.4))).child(grow());
        if selected.is_some() || batch {
            if !matches!(self.browser.route, Route::Author(_)) {
                bar = bar.child(explain(self.detail_button("side-actions", "Ellipsis", false, cx,
                    |s, w, cx| s.show_context(w, cx)), "파일 작업", c));
            }
            bar = bar.child(explain(self.detail_button("side-clear", "X", false, cx, |s, w, cx| {
                s.browser.selection = Selection::default();
                s.keys.cleared_detail = true;
                s.focus.focus(w, cx);
            }), "선택 해제", c));
        }
        bar
    }
}
