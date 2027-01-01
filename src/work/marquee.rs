//! A marquee is anchored in the scrollable book grid, not the rendered subset.
use super::*;
use std::collections::BTreeSet;
use crate::shelves::rows::Rows;

#[derive(Clone,Copy,PartialEq)]
struct Span {
    row0:usize,
    row1:usize,
    columns:(usize,usize),
}

pub(super) struct Area {
    origin: Point<Pixels>,
    start: [f64; 2],
    position: [f64; 2],
    add: bool,
    clear_on_click: bool,
    scheduled: bool,
    preview: Option<Span>,
    revision: u64,
    tick: Option<Instant>,
}

impl Span {
    fn contains(self, row: usize, column: usize) -> bool {
        (self.row0..self.row1).contains(&row) && (self.columns.0..self.columns.1).contains(&column)
    }

    // Commit once at mouseup. The active path belongs to the swept rows,
    // even if a modifier kept an earlier selection beyond the rectangle.
    fn collect(self, rows: &Rows, indices: &mut BTreeSet<usize>, reverse: bool) -> Option<usize> {
        let mut active = None;
        for row in self.row0..self.row1 {
            let bounds = rows.range(row);
            let first = bounds.start + self.columns.0;
            let end = (bounds.start + self.columns.1).min(bounds.end);
            if first >= end { continue; }
            if reverse { active.get_or_insert(first); } else { active = Some(end - 1); }
            indices.extend(first..end);
        }
        active
    }
}

fn span(g:Grid,view:View,start:[f64;2],end:[f64;2],rows:&Rows)->Span {
    let (cell,gap,left)=g.cell_metrics(view);
    let (x0,x1)=(start[0].min(end[0]),start[0].max(end[0]));
    let (y0,y1)=(start[1].min(end[1]),start[1].max(end[1]));
    let mut columns=(0,0);
    for col in 0..g.cols {
        let x=left+(cell+gap)*col as f32;
        if f64::from(x+cell)>=x0 && f64::from(x)<=x1 {
            if columns.1==0 {columns.0=col;}
            columns.1=col+1;
        }
    }
    let hits=rows.overlap(y0+f64::from(crate::shelves::row_gap(view)),y1,0.);
    Span {row0:hits.start,row1:hits.end,columns}
}

fn auto_speed(y: f32, height: f32) -> f32 {
    if height <= 0. { return 0.; }
    let band = (height / 3.).min(54.);
    let distance = y.min(height - y);
    if distance >= band { return 0.; }
    let factor = (1. - distance / band).min(1.);
    let direction = if y < height * 0.5 { -1. } else { 1. };
    direction * (2. + 27. * factor * factor) / 0.016
}

fn project(p: Point<Pixels>, bounds: Bounds<Pixels>, offset: f64) -> [f64; 2] {
    let x = f32::from(p.x - bounds.left()).clamp(0., f32::from(bounds.size.width));
    let y = f32::from(p.y - bounds.top()).clamp(0., f32::from(bounds.size.height));
    [f64::from(x), f64::from(y) + offset]
}

impl Desk {
    pub fn begin_area(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.start_area(e, false, w, cx);
    }

    pub(super) fn start_area(&mut self, e: &MouseDownEvent, item: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::None || self.drag.is_some() || self.work_busy() { return; }
        let scroll = self.grid_scroll.0.borrow().base_handle.clone();
        let bounds = scroll.bounds();
        self.focus.focus(w, cx);
        if self.browser.entries.is_empty() || !bounds.contains(&e.position) { return; }
        let start = project(e.position, bounds, self.shelf_rows().offset(&scroll));
        let add = e.modifiers.control || e.modifiers.platform;
        let area = Area {
            origin: e.position, start, position: start, add, clear_on_click: !item && !add && !e.modifiers.shift,
            scheduled: false, preview: None, revision: self.browser.revision, tick: None,
        };
        self.set_area_start(area, e.position);
        cx.stop_propagation();
    }

    pub(crate) fn marquee_mark(&self, ix: usize, selected: bool) -> Option<bool> {
        let area = self.work.transfer.area.as_ref()?;
        let preview = area.preview.filter(|_| area.revision == self.browser.revision)?;
        let (row, column) = self.shelf_rows().index(ix);
        Some(preview.contains(row, column) || area.add && selected)
    }

    pub(crate) fn marquee_active(&self) -> bool {
        self.work.transfer.area.as_ref().is_some_and(|a| a.preview.is_some())
    }

    pub(crate) fn shelf_scrolled(&mut self, _: &ScrollEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.marquee_active() {
            cx.on_next_frame(w, |s, w, cx| s.move_area(w, cx));
        }
        cx.notify();
    }

    pub(super) fn move_area(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = self.area_point();
        let folder = self.work.folder();
        let rows = self.shelf_rows();
        let Some(area) = self.work.transfer.area.as_mut() else { return; };
        if self.browser.revision != area.revision || !folder {
            self.work.transfer.area = None;
            cx.notify();
            return;
        }
        if area.preview.is_none() && (p.x - area.origin.x).abs().max((p.y - area.origin.y).abs()) <= px(3.) {
            return;
        }
        let scroll = self.grid_scroll.0.borrow().base_handle.clone();
        let rect = scroll.bounds();
        let height = f32::from(rect.size.height);
        let mut offset = rows.offset(&scroll);
        let v = auto_speed(f32::from(p.y - rect.top()), height);
        let now = Instant::now();
        let elapsed = area.tick.replace(now).map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.036));
        let next = (offset + f64::from(v * elapsed)).clamp(0., rows.limit(height));
        if v != 0. && (next - offset).abs() > 0.001 {
            rows.set_offset(&scroll, next, height);
            offset = next;
            if !area.scheduled {
                area.scheduled = true;
                cx.on_next_frame(w, |s, w, cx| {
                    if let Some(a) = s.work.transfer.area.as_mut() && a.scheduled {
                        a.scheduled = false;
                        s.move_area(w, cx);
                    }
                });
            }
        }
        self.update_area_preview(p, rect, offset, &rows);
        self.mark_area_move();
        cx.notify();
    }

    // The wheel can move the document for several frames with no new
    // pointer event. Keep the preview at the same position as mouseup.
    pub(crate) fn sync_area_scroll(&mut self, scroll: &ScrollHandle, rows: &Rows) {
        if !self.marquee_active() { return; }
        let rect = scroll.bounds();
        let p = self.area_point();
        let offset = rows.offset(scroll);
        if self.work.transfer.area.as_ref().is_some_and(|a| a.position != project(p, rect, offset)) {
            self.update_area_preview(p, rect, offset, rows);
        }
    }

    fn update_area_preview(&mut self, p: Point<Pixels>, rect: Bounds<Pixels>, offset: f64, rows: &Rows) {
        let Some(area) = self.work.transfer.area.as_mut() else { return; };
        area.position = project(p, rect, offset);
        let view = self.browser.shelf_view();
        area.preview = Some(span(self.grid, view, area.start, area.position, rows));
        // GPUI suppresses the normal hover listener while a click is held.
        // Recompute the item under the pointer after edge or wheel scrolling.
        let point = span(self.grid, view, area.position, area.position, rows);
        let hovered = if rect.contains(&p) && point.row0 < point.row1 && point.columns.0 < point.columns.1 {
            let row = rows.range(point.row0);
            let ix = row.start + point.columns.0;
            (ix < row.end).then(|| (ix, self.browser.entries[ix]))
        } else { None };
        self.shelf_effects.drag_hover(hovered, view);
    }

    pub(super) fn end_area(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(area) = self.work.transfer.area.take() else { return false; };
        let moved = area.preview.is_some();
        if area.revision == self.browser.revision && self.work.folder() {
            if moved {
                let rows = self.shelf_rows();
                let scroll = self.grid_scroll.0.borrow().base_handle.clone();
                let end = project(position, scroll.bounds(), rows.offset(&scroll));
                let b = &mut self.browser;
                let range = span(self.grid, b.shelf_view(), area.start, end, &rows);
                let mut indices = if area.add { std::mem::take(&mut b.selection.indices) } else { BTreeSet::new() };
                let active = range.collect(&rows, &mut indices, end[1] < area.start[1]);
                b.selection = Selection::from_indices(indices, active, &b.entries, &self.lib);
            } else if area.clear_on_click {
                self.browser.selection = Selection::default();
            }
        }
        cx.notify();
        moved
    }

    pub(super) fn area_layer(&self)->Option<Div> {
        let a=self.work.transfer.area.as_ref().filter(|v|v.preview.is_some())?;
        let scroll=self.grid_scroll.0.borrow().base_handle.clone();
        let b=scroll.bounds();
        let offset=-self.shelf_rows().offset(&scroll);
        let top=(a.start[1].min(a.position[1])+offset).max(0.) as f32;
        let bottom=(a.start[1].max(a.position[1])+offset).min(f64::from(f32::from(b.size.height))) as f32;
        let left=a.start[0].min(a.position[0]) as f32;
        Some(div().absolute().left(b.origin.x+px(left)).top(b.origin.y-self.titlebar+px(top))
            .w(px((a.start[0]-a.position[0]).abs().max(1.) as f32)).h(px((bottom-top).max(1.)))
            .cursor_crosshair().bg(rgba((self.c.accent<<8)|0x24)).border_1().border_color(rgb(self.c.accent)).rounded(px(3.)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Grid,View,Rows,auto_speed,span};

    #[test]
    fn empty_space_between_covers_does_not_extend_a_selection() {
        let g=Grid {width:1216.,cols:9,step:234.,cover:112.89,..Default::default()};
        let rows=Rows::new(50,&[],g.cols,g.step,36.);
        let between=span(g,View::Grid,[133.,20.],[145.,25.],&rows);
        assert_eq!(between.columns,(0,0));
        let below=span(g,View::Grid,[20.,216.],[30.,230.],&rows);
        assert_eq!(below.row0,below.row1);
        let next=span(g,View::Grid,[20.,216.],[150.,235.],&rows);
        assert_eq!((next.row0,next.row1,next.columns),(1,2,(0,2)));
    }

    #[test]
    fn a_reverse_sweep_activates_the_first_hit_and_keeps_additive_items_outside() {
        let rows = Rows::new(11, &[], 3, 68., 36.);
        let range = super::Span { row0: 1, row1: 4, columns: (1, 3) };
        let mut selected = [0, 3].into_iter().collect();
        assert_eq!(range.collect(&rows, &mut selected, true), Some(4));
        assert_eq!(selected, [0, 3, 4, 5, 7, 8, 10].into_iter().collect());
        assert_eq!(range.collect(&rows, &mut selected, false), Some(10));
        assert_eq!(auto_speed(54., 600.), 0.);
        assert!((auto_speed(27., 600.) + 8.75 / 0.016).abs() < 0.01);
        assert!((auto_speed(573., 600.) - 8.75 / 0.016).abs() < 0.01);
        assert_eq!(auto_speed(19., 52.), 0.);
    }

    #[test]
    fn logical_range_reaches_unmounted_rows_and_clamps_short_final_rows() {
        let mut g=Grid {width:910.,cols:5,step:224.,cover:111.,tile_width:370.,..Default::default()};
        let range=span(g,View::Grid,[16.,20.],[850.,9050.],&Rows::new(184,&[],g.cols,g.step,40.));
        assert_eq!((range.row0,range.row1,range.columns),(0,37,(0,5)));
        let tile=span(g,View::Tile,[90.,2300.],[26.,224.],&Rows::new(360,&[],g.cols,g.step,40.));
        assert_eq!((tile.row0,tile.row1,tile.columns),(1,11,(0,1)));
        g.cols=1;
        let table=span(g,View::Table,[56.,0.],[89.,5190.],&Rows::new(600,&[],g.cols,g.step,40.));
        assert_eq!(table.row1,24);
        assert_eq!(auto_speed(450.,900.),0.);
        assert_eq!(auto_speed(920., 900.), 29. / 0.016);
        assert!(auto_speed(890.,900.)>0. && auto_speed(5.,900.)<0.);
    }
}
