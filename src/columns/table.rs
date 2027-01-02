use crate::*;
use super::{Column, NamedLayouts, normalize, sort, FIELDS};
use serde::{Serialize, Deserialize};

#[derive(Clone, Serialize, Deserialize, Eq, PartialEq)]
pub struct Layouts {
    pub columns: Vec<Column>,
    pub named: NamedLayouts,
}

impl Default for Layouts {
    fn default() -> Self {
        Self { columns: normalize(&serde_json::Value::Null), named: NamedLayouts::new() }
    }
}

#[derive(Default)]
pub struct Table {
    pub saved: Layouts,
    pub editor: super::editor::Editor,
    pub removing: Option<String>,
    pub name_error: Option<&'static str>,
    pub confirming: bool,
    pub offset: f32,
    pub(crate) wheel: crate::style::scroll::Wheel,
    wheel_origin: f32,
    clipped_zoom: Option<(Pixels, Pixels)>,
    pub(crate) header: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub exporting: bool,
    vertical: bool,
    rail: f32,
    scale: f32,
}

impl Table {
    pub fn restore(workspace: &settings::Workspace, lib: &Library) -> Self {
        let mut saved = workspace.layouts.clone().or_else(|| {
            let b = &lib.snapshot.as_ref()?.display.browse;
            Some(Layouts { columns: b.folder_column_layout.clone(), named: b.folder_saved_layouts.clone() })
        }).unwrap_or_default();
        saved.columns = normalize(&serde_json::json!(saved.columns));
        for preset in saved.named.values_mut() {
            preset.columns = normalize(&serde_json::json!(preset.columns));
        }
        Self { saved, ..Default::default() }
    }

    // A shorter table can temporarily clip the user's scroll position. Only
    // restore it while the same viewport is still at that clipped edge.
    pub(crate) fn zoom_offset(&mut self, current: Pixels, limit: Pixels, resizing: bool) -> Pixels {
        if self.clipped_zoom.is_some_and(|(edge, _)| current != edge || !resizing && limit != edge) {
            self.clipped_zoom = None;
        }
        if !resizing { return current; }
        let wanted = self.clipped_zoom.map_or(current, |(_, y)| y);
        self.clipped_zoom = (wanted > limit).then_some((limit, wanted));
        wanted.min(limit)
    }

    fn used(&self) -> f32 {
        self.saved.columns.iter().filter(|c| c.visible).map(|c| c.width as f32).sum()
    }

    // The table scrolls under the character index. Its trailing padding
    // lets the last column move all the way clear of the index.
    pub(crate) fn measure(&mut self, grid: &mut Grid, content: f32, rail: f32) {
        self.rail = rail;
        grid.height -= 1.;
        self.vertical = content > grid.height;
        if self.max(grid.width) > 0. {
            grid.height -= 10.;
            self.vertical = content > grid.height;
        }
        self.scale = ((self.viewport(grid.width) - rail) / self.used().max(1.)).max(1.);
        self.clamp(grid.width);
    }

    pub(crate) fn viewport(&self, width: f32) -> f32 {
        (width - 2. - if self.vertical { 10. } else { 0. }).max(1.)
    }

    // CSS min-width: 100% stretches narrow layouts proportionally. Share
    // the rounded boundaries between the heading, row and pointer hit tests.
    pub(crate) fn span(&self, before: f32, column: &Column) -> f32 {
        let scale = self.scale.max(1.);
        ((before + f32::from(column.width)) * scale).round() - (before * scale).round()
    }

    pub fn max(&self, width: f32) -> f32 { (self.used() + self.rail - self.viewport(width)).max(0.) }

    pub fn clamp(&mut self, width: f32) { self.offset = self.offset.clamp(0., self.max(width)); }

    pub(crate) fn advance_wheel(&mut self, width: f32, w: &mut Window, cx: &App) {
        if let Some(distance) = self.wheel.displacement(w, cx) {
            // Avoid accumulating rounding error across the intermediate frames.
            self.offset = self.wheel_origin - f32::from(distance);
            self.clamp(width);
        }
    }

    pub(crate) fn horizontal_delta(event: &ScrollEvent) -> Option<Pixels> {
        let delta = event.delta.pixel_delta(px(36.));
        if event.modifiers.shift && delta.x == px(0.) { return Some(delta.y); }
        (event.modifiers.shift || delta.x.abs() > delta.y.abs()).then_some(delta.x)
    }

    pub(crate) fn reveal(&mut self, index: usize, width: f32) {
        self.wheel.stop();
        if self.max(width) <= 0. { self.offset = 0.; return; }
        let available = self.viewport(width);
        let mut left = 0.;
        for column in self.saved.columns.iter().filter(|c| c.visible) {
            let right = left + f32::from(column.width);
            if column.index() == index {
                // Tab focuses the button inside the padded heading. Chromium
                // scrolls only when the button has left the viewport entirely.
                let start = left + 18.;
                let end = right - 10.;
                self.offset = if right - left > available {
                    left
                } else if start >= self.offset + available || end <= self.offset {
                    ((start + end - available) * 0.5).round()
                } else {
                    self.offset
                }.clamp(0., self.max(width));
                return;
            }
            left = right;
        }
    }

    pub(crate) fn track_width(&self, width: f32) -> f32 { (self.viewport(width) - 4.).max(1.) }

    pub fn thumb(&self, width: f32) -> f32 {
        ((width + 4.).powi(2) / (self.used() + self.rail).max(1.) - 4.).clamp(12., width.max(12.))
    }

    // A drop targets the whole visible heading. Its index is the column's
    // final position, including hidden fields in the saved layout.
    pub(crate) fn column_at(&self, position: Point<Pixels>) -> Option<usize> {
        let visible = self.header.get();
        if !visible.contains(&position) { return None; }
        let x = f32::from(position.x - visible.left()) + self.offset;
        let mut right = 0.;
        for (slot, col) in self.saved.columns.iter().enumerate().filter(|(_, c)| c.visible) {
            right += f32::from(col.width);
            if x < (right * self.scale.max(1.)).round() { return Some(slot); }
        }
        None
    }

    pub(crate) fn column_bounds(&self, slot: usize) -> Option<Bounds<Pixels>> {
        let columns = &self.saved.columns;
        let column = columns.get(slot).filter(|c| c.visible)?;
        let left = columns[..slot].iter().filter(|c| c.visible).map(|c| f32::from(c.width)).sum::<f32>();
        let mut bounds = self.header.get();
        bounds.origin.x += px((left * self.scale.max(1.)).round() - self.offset);
        bounds.size.width = px(self.span(left, column));
        Some(bounds)
    }

    fn reorder(&mut self, slot: usize, target: usize) -> bool {
        let cols = &mut self.saved.columns;
        if slot == target || slot >= cols.len() || target >= cols.len() { return false; }
        let moved = cols.remove(slot);
        cols.insert(target, moved);
        true
    }
}

// Table, layout chooser and CSV share the same captions, including both status columns.
pub(crate) fn heading(index: usize) -> &'static str {
    match index {
        0 => "읽기현황",
        1 => "책갈피현황",
        2 => "커버",
        3 => "중복 검사",
        4 if interface::current() == 1 => "Res",
        5 => "용량",
        6 => "생성일",
        8 if crate::interface::current() == 1 => "이름",
        12 => "작가",
        13 => "수정일",
        15 => "제작진",
        17 => "파일경로",
        19 => "출판 레이블",
        21 => "전체권수",
        22 => "페이지수",
        23 => "포맷",
        _ => FIELDS.get(index).map_or("파일명", |v| v.1),
    }
}

pub(crate) fn header_height() -> f32 { (footer_hit() + 2.).max(35.) }

pub(crate) fn numeric(index: usize) -> bool {
    matches!(index, 5 | 10 | 11 | 21 | 22)
}

pub(crate) fn centered(index: usize) -> bool {
    matches!(index, 0 | 1 | 4 | 18 | 23)
}

pub fn text(lib: &Library, entry: Entry, i: usize, csv: bool, route: Route) -> String {
    let id = entry.book(lib);
    let b = id.map(|id| &lib.books[id]);
    match i {
        0 if csv => return crate::interface::tr(match b.map_or(0, |b| b.percent) {
            0 => "", 100 => "모두 읽음", _ => "읽는 중",
        }).to_owned(),
        0 => return b.map(|b| match b.percent {
            100 => "완독".into(), 0 => "읽지 않음".into(), p => format!("{p}%"),
        }).unwrap_or_default(),
        1 => return b.filter(|b| b.marks > 0).map(|b| crate::interface::translated!("책갈피 {}개", b.marks)).unwrap_or_default(),
        2 => return if id.is_some_and(|id| lib.books[id].cover.is_some()
            || lib.snapshot.as_ref().is_some_and(|s| s.has_cover(id))) { crate::interface::tr("커버 이미지").into() } else { String::new() },
        3 if csv => return id.and_then(|j| lib.duplicate_counts.get(&j)).copied().unwrap_or(0).to_string(),
        3 => return id.and_then(|j| lib.duplicate_counts.get(&j)).map(|&n| number(n)).unwrap_or_default(),
        5 if matches!(entry, Entry::Collection(_)) => return if csv { "0".into() } else { entry.info(lib) },
        5 => return if csv { entry.known_size(lib).map_or_else(String::new, |n| n.to_string()) } else { entry.size_label(lib) },
        6 | 13 => {
            if csv && i == 6 && let Entry::Collection(index) = entry {
                return lib.collections[index].created_at.clone();
            }
            let time = if i == 6 { entry.created_ms(lib) } else { entry.modified_ms(lib) };
            if time == 0 { return String::new(); }
            if csv {
                return chrono::DateTime::from_timestamp_millis(time)
                    .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)).unwrap_or_default();
            }
            return shelves::format_date(time / 1000, false);
        }
        7 if !lib.local && let Some(j) = id => return lib.series_title(j).to_owned(),
        8 => return b.map_or_else(|| entry.display(lib,route).to_owned(), |b| b.name()),
        9 => return entry.display(lib,route).to_owned(),
        15 if csv && let Some(id) = id && sort::field(lib, id, 15).is_empty() => return lib.books[id].author.clone(),
        17 if matches!(entry, Entry::Collection(_)) => return interface::tr("컬렉션").to_owned(),
        17 if let Entry::Folder(id) = entry => return lib.folders[id].path.parent()
            .map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
        18 | 23 if !csv && matches!(entry, Entry::Folder(_) | Entry::Collection(_)) => {
            return entry.format(lib).to_owned();
        }
        18 => return b.map(|b| format!(".{}", b.format.to_lowercase())).unwrap_or_default(),
        22 => return id.and_then(|i| lib.page_count_label(i)).unwrap_or_default(),
        _ => {}
    }
    id.map_or_else(String::new, |id| sort::field(lib, id, i).to_owned())
}

impl Desk {
    pub fn persist_layout(&mut self) {
        if self.lib.local {
            self.workspace.layouts = Some(self.table.saved.clone());
            self.workspace.changed = true;
        }
    }

    pub fn end_drag(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.organizer_release(cx) || self.end_lift(e,w,cx) {return;}
        match self.drag.take() {
            Some(Drag::Mini(id, bounds, _)) => {
                self.commit_mini(id, bounds, e.position.x);
                cx.notify();
            }
            Some(Drag::AppearanceSlider(..)) => self.flush_appearance(w, cx),
            Some(Drag::PreferenceSlider(_)) => cx.notify(),
            Some(Drag::MetadataField(key, bulk, start, height)) => {
                self.resize_metadata_field(key, bulk, height + f32::from(e.position.y) - start, cx);
            }
            Some(Drag::AuthorBiography(start, height)) => {
                self.resize_biography(height + f32::from(e.position.y) - start, cx);
            }
            Some(Drag::PreferenceRules(start, height)) => {
                self.resize_preference_rules(height + f32::from(e.position.y) - start, cx);
            }
            Some(Drag::Sidebar(offset, _)) => {
                self.sidebar = sidebar::width(f32::from(e.position.x) + offset, self.width);
                cx.notify();
            }
            Some(Drag::Detail { side, anchor, .. }) => {
                if self.right_detail == side && self.has_detail_panel() && self.detail {
                    self.detail_size = self.detail_resize(side, anchor, e.position);
                    self.detail_sizes[usize::from(side)] = self.detail_size;
                    if side { self.manual_detail_width = true; } else { self.manual_detail_height = true; }
                }
                cx.notify();
            }
            Some(Drag::LayoutColumn { from, position: Some(_), .. }) => {
                if let Some(to) = self.column_drop(e.position) {
                    self.reorder_layout_column(from, to.saturating_sub(usize::from(from < to)));
                }
                cx.notify();
            }
            Some(Drag::Shortcut { from, start, .. }) => {
                if start.is_none() && let Some(to) = self.link_drop(from, e.position) {
                    self.move_link(from, to, cx);
                }
                cx.notify();
            }
            Some(Drag::Chapter { from, active, .. }) => {
                if active { self.drop_chapter(from, e.position, w, cx); }
                cx.notify();
            }
            Some(Drag::ColumnOrder { slot, target, .. }) => {
                if let Some(to) = target && self.table.reorder(slot, to) {
                    self.persist_layout();
                }
                cx.notify();
            }
            Some(Drag::Zoom(start, span)) => {
                self.scale_from_pointer(f32::from(e.position.x), start, span, cx);
                cx.notify();
            }
            Some(Drag::RenameWidth(slot, start, width)) => {
                self.files.resize(slot, width + f32::from(e.position.x) - start);
                cx.notify();
            }
            Some(Drag::ColumnWidth(slot, start, width)) => {
                self.resize_column(slot, width + f32::from(e.position.x) - start);
                self.persist_layout();
                cx.notify();
            }
            _ => {}
        }
    }

    pub(crate) fn resize_column(&mut self, slot: usize, width: f32) {
        if let Some(column) = self.table.saved.columns.get_mut(slot) {
            column.width = width.round().clamp(40., 600.) as u16;
        }
        self.table.clamp(self.grid.width);
    }

    pub(crate) fn cancel_table_drag(&mut self) -> bool {
        match self.drag {
            Some(Drag::ColumnWidth(slot, _, width)) => self.resize_column(slot, width),
            Some(Drag::ColumnOrder { .. } | Drag::LayoutColumn { .. }) => {}
            _ => return false,
        }
        self.drag = None;
        true
    }

    pub(crate) fn pan_table(&mut self, delta: Pixels, event: Option<&ScrollEvent>, cx: &App) {
        self.table.wheel_origin = self.table.offset;
        let smooth = match event {
            Some(event) => self.table.wheel.push(event, delta, cx),
            None => self.table.wheel.step(delta, cx),
        };
        if !smooth {
            self.table.offset -= f32::from(delta);
            self.table.clamp(self.grid.width);
        }
    }

    pub fn table_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(delta) = Table::horizontal_delta(event) else { return; };
        self.pan_table(delta, Some(event), cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub fn table_track(&self, cx: &Context<Self>) -> Div {
        let width = self.table.track_width(self.grid.width);
        let thumb = self.table.thumb(width);
        let pos = self.table.offset * (width - thumb) / self.table.max(self.grid.width).max(1.);
        let c = self.c;
        div().relative().w_full().flex_none().h(px(10.)).bg(rgb(c.panel)).child(
            div().id("table-x").absolute().left(px(pos + 3.)).top(px(2.)).h(px(6.)).rounded_full()
                .bg(rgb(c.edge)).hover(move |n| n.bg(rgb(c.muted))).w(px(thumb))
                .on_mouse_down(MouseButton::Left, cx.listener(|s,e:&MouseDownEvent,_,cx| {
                    s.table.wheel.stop();
                    s.drag = Some(Drag::TableScroll(f32::from(e.position.x), s.table.offset));
                    cx.stop_propagation();
                })))
    }

    fn table_heading(&self, i: usize) -> &'static str {
        match (self.browser.route, i) {
            (Route::Notes, 3) => "구분", (Route::Notes, 4) => "위치", (Route::Notes, 6) => "기록일",
            (Route::Notes, 7) => "제목", (Route::Notes, 8) => "내용", (Route::Notes, 9) => "작가",
            (Route::Missing, 9) => "누락 권·화", _ => heading(i),
        }
    }

    pub(crate) fn column_preview(&self) -> Option<Div> {
        let Drag::ColumnOrder { slot, position, start, .. } = self.drag? else { return None; };
        let column = self.table.saved.columns.get(slot)?;
        let bounds = self.content_bounds(self.table.column_bounds(slot)?);
        // The browser pane is the containing block of the fixed drag preview.
        // Keep the drop indicator visible and clip the preview to the table.
        let viewport = self.content_bounds(self.table.header.get());
        let pane = point(px(self.left()), px(workspace_header_height()));
        let origin = bounds.origin - viewport.origin + (position - start) + pane;
        let label = self.table_heading(column.index());
        let c = self.c;
        let face = Lettering::workspace(12., 800., c.ink);
        let preview = row().absolute().left(origin.x).top(origin.y).w(bounds.size.width).h(bounds.size.height)
            .pl(px(16.)).pr(px(22.)).bg(rgb(c.soft)).border_1().border_color(rgb(c.accent))
            .rounded(px(4.)).shadow(shadow(0x00000073, 8., 18.)).opacity(0.9).cursor_grabbing()
            .child(center().absolute().left(px(4.)).w(px(11.)).h(px(18.))
                .child(icon("ToolGripVertical", 10. * interface::scale(), c.muted)))
            .child(face.ellipsis(interface::tr(label).to_owned(), leading(face.size, 1.15)).w_full());
        Some(div().absolute().left(viewport.left()).top(viewport.top()).w(px(self.grid.width - 1.))
            .h(viewport.size.height + px(self.grid.height)).overflow_hidden().child(preview))
    }

    pub fn table_header(&self, focus: Option<ElementId>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut header = row().relative().h_full().flex_none().ml(px(-self.table.offset));
        let mut edges = Vec::new();
        let mut x = 0.;
        let mut before = 0.;
        let resizing = matches!(self.drag, Some(Drag::ColumnWidth(..)));
        let viewport = self.table.header.get();
        let pointer = w.mouse_position();
        let pointer_x = (self.menu == Menu::None && viewport.contains(&pointer))
            .then_some(f32::from(pointer.x - viewport.left()) + self.table.offset);
        let (source, target) = match self.drag {
            Some(Drag::ColumnOrder { slot, target, .. }) => (Some(slot), target),
            _ => (None, None),
        };
        for (slot,col) in self.table.saved.columns.iter().enumerate().filter(|(_,c)| c.visible) {
            let i = col.index();
            let width = self.table.span(before, col);
            let saved_width = f32::from(col.width);
            before += saved_width;
            let dragging = source == Some(slot);
            let sorted = Some(self.browser.sort) == col.sort();
            let ink = if sorted && !dragging { c.accent } else { c.ink };
            let focused = focus.as_ref() == Some(&ElementId::from(("column-sort", i)));
            let mut cell = row().relative().h_full().w(px(width)).flex_none().group("table-column")
                .pb(px(1.))
                .child(div().absolute().left_0().bottom_0().h(px(1.)).w_full()
                    .bg(rgb(if sorted && !dragging { c.accent } else { c.line })))
                .when(sorted && !dragging, |n| n.bg(rgb(c.tint)))
                .when(dragging, |n| n.opacity(0.72).child(div().absolute().inset(px(2.))
                    .border_1().border_dashed().border_color(rgb(c.accent))))
                .when(target == Some(slot), |n| n.child(div().absolute().bg(rgb(0x31a8ff))
                    .when_else(dragging, |n| n.bottom_0().w_full().h(px(2.)), |n| n.left_0().w(px(3.)).h_full())));
            // The last four pixels of a resize handle overlap the next cell.
            let at_end = pointer_x.is_some_and(|p| p >= x + width - 5. && p < x + width + 4.);
            let at_previous = x > 0. && pointer_x.is_some_and(|p| (x..x + 4.).contains(&p));
            let grip = center().w(px(11.)).h(px(24.)).absolute().left(px(4.)).id(("column-grip", i))
                .cursor_grab().active(|n| n.cursor_grabbing()).child(center().when(!focused && !at_end, |n| n.opacity(0.35))
                    .when(!at_previous, |n| n.group_hover("table-column", |n| n.opacity(1.)))
                    .child(icon("ToolGripVertical", 10. * interface::scale(), c.muted)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s,e:&MouseDownEvent,_,cx| {
                    s.drag = Some(Drag::ColumnOrder { slot, start: e.position, position: e.position, target: None });
                    cx.notify();
                    cx.stop_propagation();
                }));
            let mut node = row().size_full().gap(px(5.)).pl(px(if i < 2 { 16. } else { 18. }))
                .pr(px(if i < 2 { 12. } else { 10. }));
            if i < 2 {
                node = node.justify_center().child(icon(if i == 0 { "DetailBook" } else { "ReaderBookmark" }, interface::size(12.), ink));
            } else {
                let label = interface::tr(self.table_heading(i));
                let face = Lettering::listing(11., 600., ink);
                let arrow = sorted.then(|| Lettering::workspace(9., 500., c.accent)
                    .shape(if self.browser.descending { "▼" } else { "▲" }, w));
                let available = (px(width - 28.) - arrow.as_ref().map_or(px(0.), |line| line.width + px(5.))).max(px(0.));
                let text = face.truncate(label, available, w);
                node = node.when(centered(i) && self.browser.route != Route::Notes, |n| n.justify_center())
                    .when(numeric(i), |n| n.justify_end())
                    .child(div().max_w(available).overflow_hidden().child(shaped_caption(text, leading(face.size, 1.35))))
                    .children(arrow.map(|line| shaped_caption(line, interface::size(9.))));
            }
            if let Some(sort) = col.sort() {
                cell = cell.child(title_hint(keyboard::click(node, ("column-sort",i).into(), cx, move |s, w, cx| {
                    s.set_sort(sort, w, cx);
                }), self.table_heading(i), c));
            } else {
                cell = cell.child(title_hint(node.id(("column-label", i)), self.table_heading(i), c));
            }
            // Four pixels of the resize handle sit over the next heading.
            // Paint all handles last so a resize cannot focus or sort that column.
            x += width;
            let edge = center().id(("column-resize",i)).absolute().left(px(x - 5.)).top_0().w(px(9.)).h_full()
                .cursor(CursorStyle::ResizeLeftRight).group("column-resizer")
                .child(rule(if resizing { c.tint } else { c.soft }, header_height() - 18.)
                    .group_hover("column-resizer", move |n| n.bg(rgb(c.tint))))
                .hover(|n| n.bg(rgba(0x31a8ff2e))).on_mouse_down(MouseButton::Left,
                    cx.listener(move |s,e:&MouseDownEvent,_,cx| {
                        s.drag = Some(Drag::ColumnWidth(slot, f32::from(e.position.x), saved_width));
                        cx.stop_propagation();
                        cx.notify();
                    }));
            edges.push(edge);
            header = header.child(cell.child(if source.is_some() { grip } else { title_hint(grip, "컬럼 순서 변경", c) }));
        }
        let viewport = self.table.header.clone();
        // The sticky heading casts its shadow and the keyboard outline onto the first row.
        row().absolute().top_0().left_0().w(px(1. + self.table.viewport(self.grid.width))).h(px(header_height()))
            .bg(rgb(c.panel))
            .shadow(shadow(0x0000003d, 1., 3.)).border_t_1().border_l_1().border_color(rgb(c.line))
            .on_scroll(cx.listener(Self::table_wheel))
            .child(canvas(move |bounds, _, _| viewport.set(bounds), |_, _, _, _| {})
                .absolute().top_0().left_0().size_full())
            .child(row().absolute().top_0().left_0().w_full().h(px(header_height() + 2.))
                .items_start().overflow_hidden().child(header.h(px(header_height() - 1.)).children(edges)))
    }
}

#[cfg(test)]
mod tests {
    use super::Table;
    use gpui::{Bounds, point, px, size};

    #[test]
    fn captions_and_cell_alignment_follow_the_column_across_moves() {
        let mut table = Table::default();
        table.saved.columns.swap(4, 5);
        let size = &table.saved.columns[4];
        let resolution = &table.saved.columns[5];
        assert_eq!(super::heading(size.index()), "용량");
        assert_eq!(size.label(), "용량");
        assert!(super::numeric(size.index()));
        assert!(super::centered(resolution.index()));
        assert_eq!(super::heading(resolution.index()), "해상도");
        for i in 0..super::FIELDS.len() {
            assert!(!super::heading(i).is_empty());
            assert!(!(super::numeric(i) && super::centered(i)));
        }
    }

    #[test]
    fn focused_column_excludes_hidden_neighbours_and_aligns_oversize_headings() {
        let mut table = Table::default();
        let mut grid = crate::Grid { width: 1056., height: 279., ..Default::default() };
        table.measure(&mut grid, 680., 36.);
        table.reveal(8, grid.width);
        assert_eq!(table.offset, 0.);
        table.reveal(9, grid.width);
        assert_eq!(table.offset, 604.);
        table.reveal(8, grid.width);
        assert_eq!(table.offset, 604.);
        let mut table = Table::default();
        table.saved.columns[2].visible = false;
        table.reveal(3, 160.);
        assert_eq!(table.offset, 0.);
        table.reveal(8, 160.);
        let start: f32 = table.saved.columns[..8].iter().filter(|c| c.visible).map(|c| c.width as f32).sum();
        assert_eq!(table.offset, start);
        table.reveal(0, 160.);
        assert_eq!(table.offset, 0.);
    }

    #[test]
    fn tab_centers_hidden_sort_buttons_and_leaves_partial_ones_in_place() {
        let mut table = Table::default();
        let mut grid = crate::Grid { width: 668., height: 279., ..Default::default() };
        table.measure(&mut grid, 680., 36.);
        assert_eq!(table.viewport(grid.width), 656.);
        for (i, expected) in [(6, 0.), (7, 0.), (8, 598.), (9, 598.), (10, 598.),
            (11, 978.), (12, 978.), (13, 978.), (14, 978.), (13, 978.), (10, 978.),
            (8, 978.), (7, 378.), (6, 378.), (5, 378.), (4, 0.), (3, 0.)] {
            table.reveal(i, grid.width);
            assert_eq!(table.offset, expected, "column {i}");
        }
    }

    #[test]
    fn row_zoom_keeps_the_pixel_offset_until_the_user_scrolls_away() {
        let mut table = Table::default();
        let start = px(4556.);
        assert_eq!(table.zoom_offset(start, px(7004.), true), start);
        assert_eq!(table.zoom_offset(start, px(3394.), true), px(3394.));
        assert_eq!(table.zoom_offset(px(3394.), px(3394.), false), px(3394.));
        assert_eq!(table.zoom_offset(px(3394.), px(3489.), true), px(3489.));
        assert_eq!(table.zoom_offset(px(3489.), px(7004.), true), start);
        table.zoom_offset(start, px(3394.), true);
        table.zoom_offset(px(120.), px(3394.), false);
        assert_eq!(table.zoom_offset(px(3394.), px(7004.), true), px(3394.));
    }

    #[test]
    fn both_scrollbars_leave_room_for_the_last_row_and_character_index() {
        let mut table = Table::default();
        let mut grid = crate::Grid { width: 1056., height: 279., ..Default::default() };
        table.measure(&mut grid, 272., 36.);
        assert_eq!(grid.height, 268.);
        assert_eq!(table.viewport(grid.width), 1044.);
        let last = table.saved.columns.iter().rfind(|c| c.visible).unwrap().index();
        table.reveal(last, grid.width);
        assert_eq!(table.offset, table.max(grid.width));
        assert_eq!(table.used() - table.offset, 1044. - 36.);
        table.saved.columns.truncate(2);
        grid.height = 279.;
        table.measure(&mut grid, 136., 36.);
        assert_eq!((grid.height, table.offset), (278., 0.));
        assert_eq!(table.viewport(grid.width), 1054.);
        let first = table.span(0., &table.saved.columns[0]);
        let second = table.span(56., &table.saved.columns[1]);
        assert_eq!(first + second, 1054. - 36.);
        table.header.set(Bounds::new(point(px(1.), px(1.)), size(px(1054.), px(34.))));
        assert_eq!(table.column_at(point(px(first), px(4.))), Some(0));
        assert_eq!(table.column_at(point(px(first + 1.), px(4.))), Some(1));
        assert_eq!(table.column_bounds(1).unwrap().size.width, px(second));
    }

    #[test]
    fn moving_columns_ignores_hidden_slots_and_accounts_for_horizontal_scroll() {
        let mut table = Table::default();
        table.saved.columns[1].visible = false;
        table.offset = 56.;
        table.header.set(Bounds::new(point(px(140.), px(50.)), size(px(720.), px(34.))));
        let target = |x, y| table.column_at(point(px(x), px(y)));
        assert_eq!(target(147., 60.), Some(2));
        assert_eq!(target(199., 60.), Some(2));
        assert_eq!(target(200., 60.), Some(3));
        assert_eq!(target(210., 93.), None);
        assert_eq!(target(139., 65.), None);
        assert_eq!(target(861., 65.), None);
        assert!(table.column_bounds(1).is_none());
        assert_eq!(table.column_bounds(2).unwrap().left(), px(140.));
        let name = table.saved.columns[8].key.clone();
        assert!(table.reorder(8, 2));
        assert_eq!(table.saved.columns[2].key, name);
        assert!(!table.saved.columns[1].visible);
        assert!(!table.reorder(2, 2));
        assert!(table.reorder(2, 8));
        assert_eq!(table.saved.columns[8].key, name);
        table.offset = 10000.;
        table.clamp(720.);
        assert_eq!(table.offset, table.max(720.));
    }
}
