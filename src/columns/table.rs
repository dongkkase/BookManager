use crate::*;
use super::{Column, Preset, normalize, sort, FIELDS};
use serde::{Serialize, Deserialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize, Eq, PartialEq)]
pub struct Layouts {
    pub columns: Vec<Column>,
    pub named: BTreeMap<String, Preset>,
}

impl Default for Layouts {
    fn default() -> Self {
        Self { columns: normalize(&serde_json::Value::Null), named: BTreeMap::new() }
    }
}

#[derive(Default)]
pub struct Table {
    pub saved: Layouts,
    pub editor: super::editor::Editor,
    pub removing: Option<String>,
    pub confirming: bool,
    pub offset: f32,
    pub exporting: bool,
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

    fn used(&self) -> f32 {
        self.saved.columns.iter().filter(|c| c.visible).map(|c| c.width as f32).sum()
    }

    pub fn max(&self, width: f32) -> f32 { (self.used() - width + 10.).max(0.) }

    pub fn clamp(&mut self, width: f32) { self.offset = self.offset.clamp(0., self.max(width)); }

    pub fn thumb(&self, width: f32) -> f32 { (width * width / self.used().max(1.)).clamp(32., width.max(32.)) }

    pub fn hit(&self, x: f32) -> usize {
        let mut left = -self.offset;
        for (idx, col) in self.saved.columns.iter().enumerate().filter(|(_,c)| c.visible) {
            if x < left + col.width as f32 * 0.5 { return idx; }
            left += col.width as f32;
        }
        self.saved.columns.len()
    }

    pub fn reorder(&mut self, slot: usize, before: usize) {
        let cols = &mut self.saved.columns;
        if slot >= cols.len() || before > cols.len() { return; }
        let moved = cols.remove(slot);
        cols.insert(if slot < before { before - 1 } else { before }, moved);
    }
}

// Table, layout chooser and CSV share the same captions, including both status columns.
pub(crate) fn heading(index: usize) -> &'static str {
    match index {
        0 => "읽기현황",
        1 => "책갈피현황",
        2 => "커버",
        3 => "중복 검사",
        5 => "용량",
        6 => "생성일",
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
        2 => return if entry.sample(lib).is_some_and(|id| lib.books[id].cover.is_some()
            || lib.snapshot.as_ref().is_some_and(|s| s.cover(id).is_some())) { crate::interface::tr("커버 이미지").into() } else { String::new() },
        3 => return id.and_then(|j| lib.duplicate_counts.get(&j)).map(|&n| number(n)).unwrap_or_default(),
        5 => return if csv { entry.known_size(lib).map_or_else(String::new, |n| n.to_string()) } else { entry.size_label(lib) },
        6 | 13 => {
            let time = if i == 6 { entry.created(lib) } else { entry.date(lib) };
            return if time > 0 { shelves::format_date(time, false) } else { String::new() };
        }
        7 if !lib.local && let Some(j) = id => return lib.series_title(j).to_owned(),
        8 => return b.map_or_else(|| entry.display(lib,route).to_owned(), |b| b.name()),
        9 => return entry.display(lib,route).to_owned(),
        17 if let Entry::Folder(id) = entry => return lib.folders[id].path.parent()
            .map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
        18 => return b.map(|b| format!(".{}", b.format.to_lowercase())).unwrap_or_default(),
        22 => return b.filter(|b| b.pages > 0).map(|b| b.pages.to_string()).unwrap_or_default(),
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
            Some(Drag::LayoutColumn(from, _)) => {
                if let Some(to) = self.column_drop(e.position) {
                    self.reorder_layout_column(from, to.saturating_sub(usize::from(from < to)));
                }
                cx.notify();
            }
            Some(Drag::Shortcut(from,_,to)) => self.move_link(from,to,cx),
            Some(Drag::Chapter(from,_,to))=>self.drop_chapter(from,to,w,cx),
            Some(Drag::ColumnOrder(slot, start, target)) => {
                if let Some(target) = target {
                    self.table.reorder(slot, target);
                    self.persist_layout();
                } else if (f32::from(e.position.x) - start).abs() < 5.
                    && let Some(sort) = self.table.saved.columns.get(slot).and_then(Column::sort) {
                    self.set_sort(sort, w, cx);
                }
                cx.notify();
            }
            Some(Drag::ColumnWidth(..)) => self.persist_layout(),
            _ => {}
        }
    }

    pub fn table_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.browser.view != View::Table { return; }
        let delta = event.delta.pixel_delta(px(36.));
        let shift = event.modifiers.shift;
        if shift || delta.x.abs() > delta.y.abs() {
            let pixels = if shift && delta.x == px(0.) { delta.y } else { delta.x };
            self.table.offset -= f32::from(pixels);
            self.table.clamp(self.grid.width);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub fn table_track(&self, cx: &Context<Self>) -> Div {
        let width = (self.grid.width - 16.).max(1.);
        let thumb = self.table.thumb(width);
        let pos = self.table.offset * (width - thumb) / self.table.max(self.grid.width).max(1.);
        let c = self.c;
        div().absolute().bottom_0().left_0().w(px(width)).h(px(11.)).bg(rgb(c.card)).child(
            div().id("table-x").absolute().left(px(pos)).top(px(2.)).h(px(7.)).rounded_full()
                .bg(rgb(c.edge)).hover(move |n| n.bg(rgb(c.muted))).w(px(thumb))
                .on_mouse_down(MouseButton::Left, cx.listener(|s,e:&MouseDownEvent,_,cx| {
                    s.drag = Some(Drag::TableScroll(f32::from(e.position.x), s.table.offset));
                    cx.stop_propagation();
                })))
    }

    pub fn table_header(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut header = row().h_full().flex_none().ml(px(-self.table.offset));
        let target = if let Some(Drag::ColumnOrder(_,_,pos)) = self.drag { pos } else { None };
        for (slot,col) in self.table.saved.columns.iter().enumerate().filter(|(_,c)| c.visible) {
            let i = col.index();
            let width = col.width as f32;
            let sorted = Some(self.browser.sort) == col.sort();
            let ink = if sorted { c.accent } else { c.ink };
            let mut node = row().id(("column", i)).relative().h_full().w(px(width)).flex_none().gap(px(3.))
                .pl(px(5.)).pr(px(5.)).overflow_hidden().cursor_pointer()
                .when(sorted, |n| n.bg(rgb(c.tint)).border_b_1().border_color(rgb(c.accent)))
                .hover(move |n| n.bg(rgb(c.hover)))
                .when(target == Some(slot), |n| n.border_l_2().border_color(rgb(c.accent)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |s,e:&MouseDownEvent,_,cx| {
                    s.drag = Some(Drag::ColumnOrder(slot, f32::from(e.position.x), None));
                    cx.stop_propagation();
                })).child(icon("GripVertical", 11., c.edge));
            if i < 2 {
                node = node.child(icon(if i == 0 { "BookMarked" } else { "Bookmark" }, 13., ink));
            } else {
                let label = match (self.browser.route, i) {
                    (Route::Notes, 3) => "구분", (Route::Notes, 4) => "위치", (Route::Notes, 6) => "기록일",
                    (Route::Notes, 7) => "제목", (Route::Notes, 8) => "내용", (Route::Notes, 9) => "작가",
                    (Route::Missing, 9) => "누락 권·화", _ => heading(i),
                };
                let title = line(label, 11., 570., ink)
                    .when(centered(i) && self.browser.route != Route::Notes, |n| n.flex_1().text_center())
                    .when(numeric(i), |n| n.flex_1().text_right().pr(px(5.)));
                node = node.child(title);
            }
            if sorted {
                node = node.child(icon(if self.browser.descending { "ArrowDown" } else { "ArrowUp" }, 12., c.accent));
            }
            node = node.child(center().id(("column-resize",i)).absolute().right_0().w(px(7.)).h_full()
                .cursor(CursorStyle::ResizeLeftRight).child(rule(c.line, 19.))
                .hover(move |n| n.bg(rgb(c.tint))).on_mouse_down(MouseButton::Left,
                    cx.listener(move |s,e:&MouseDownEvent,_,cx| {
                        s.drag = Some(Drag::ColumnWidth(slot, f32::from(e.position.x), width));
                        cx.stop_propagation();
                    })));
            header = header.child(node);
        }
        if target == Some(self.table.saved.columns.len()) { header = header.child(rule(c.accent, 29.)); }
        row().w_full().h(px(35.)).flex_none().overflow_hidden().bg(rgb(c.panel))
            .border_b_1().border_color(rgb(c.edge)).on_scroll(cx.listener(Self::table_wheel))
            .child(header)
    }
}

#[cfg(test)]
mod tests {
    use super::Table;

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
    fn moving_columns_ignores_hidden_slots_and_accounts_for_horizontal_scroll() {
        let mut table = Table::default();
        table.saved.columns[1].visible = false;
        table.offset = 56.;
        assert_eq!(table.hit(7.), 2);
        let name = table.saved.columns[8].key.clone();
        table.reorder(8,2);
        assert_eq!(table.saved.columns[2].key, name);
        assert!(!table.saved.columns[1].visible);
        table.reorder(2,9);
        assert_eq!(table.saved.columns[8].key, name);
        table.offset = 10000.;
        table.clamp(720.);
        assert_eq!(table.offset, table.max(720.));
    }
}
