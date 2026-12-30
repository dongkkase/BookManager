//! One run per group. Headings take vertical space but never occupy a
//! selection index or fill the last line of the preceding group.
use super::*;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

#[derive(PartialEq)]
struct Key {
    generation:usize,
    revision:u64,
    count:usize,
    columns:usize,
    step:f32,
    heading:f32,
    author_width:f32,
    caption_scale:f32,
    author_list:bool,
}

#[derive(Default)]
pub(crate) struct Cache(RefCell<Option<(Key,Rc<Rows>)>>);

struct Run {
    start:usize,
    end:usize,
    row:usize,
    top:f64,
    step:f64,
    group:Option<usize>,
}

pub(crate) struct Rows {
    runs:Vec<Run>,
    count:usize,
    len:usize,
    columns:usize,
    step:f64,
    heading:f64,
    height:f64,
    focus_gap: f64,
}

impl Desk {
    pub(crate) fn shelf_rows(&self)->Rc<Rows> { self.layout_rows(None) }

    pub(super) fn layout_rows(&self, window:Option<&Window>)->Rc<Rows> {
        let columns=self.grid.cols.max(1);
        let step=self.grid.step.max(1.);
        let authors = self.browser.route == Route::Authors;
        let profile = matches!(self.browser.route, Route::Author(_));
        let edges = if profile { self.author_book_edges() } else { (0., 0., 0.) };
        let heading = if profile { edges.0 }
            else if authors { 36. + 2. * (interface::size(16.) * 0.71).ceil() }
            // FileTableView interleaves headings and files at the same row height.
            else if self.browser.view == View::Table { step }
            else { layout::GROUP_STEP };
        let count=self.browser.entries.len();
        let author_width = if authors || profile { self.grid.cover } else { 0. };
        let caption_scale = if authors || profile { interface::scale() } else { 0. };
        let author_list = profile && self.browser.author_list;
        let key=Key{generation:self.generation,revision:self.browser.revision,count,columns,step,heading,author_width,caption_scale,author_list};
        let mut current=self.row_cache.0.borrow_mut();
        if let Some((saved,rows))=&*current && *saved==key {return rows.clone();}
        let mut rows=Rows::new(count,&self.browser.groups,columns,step,heading);
        if author_list && let Some(w) = window {
            rows.expand_rows(|start, _| self.author_list_extra(start, w));
        } else if (authors || profile) && let Some(w) = window {
            let face = Lettering::listing(12., if profile { 650. } else { 620. }, self.c.ink);
            rows.wrap_authors(leading(face.size, if profile { 1.36 } else { 1.5 }), |ix, column| {
                let name = self.browser.entries[ix].title(&self.lib);
                let width = if profile { author_width } else { layout::cell_width(author_width, column) - 12. };
                // Avoid shaping the entire catalog of short names on a resize.
                name.chars().count() as f32 * face.size * 1.3 > width && face.shape(name, w).width > px(width)
            });
        }
        // Browser focus reveals the card itself, without the gutter before the next row.
        rows.focus_gap = if authors { 14. } else { f64::from(edges.2) };
        if profile {
            for run in &mut rows.runs { run.top += f64::from(heading); }
            rows.height += f64::from(heading + edges.1);
        } else if self.browser.shelf_view() != View::Table {
            let inset = if authors { 26. } else { f64::from(layout::PADDING) };
            for run in &mut rows.runs {run.top+=inset;}
            rows.height+=2.*inset;
        }
        let rows=Rc::new(rows);
        if !(authors || profile) || window.is_some() { *current=Some((key,rows.clone())); }
        rows
    }
}

impl Rows {
    pub(crate) fn new(len:usize,groups:&[(usize,String,usize)],columns:usize,step:f32,heading:f32)->Self {
        let mut runs=Vec::with_capacity(groups.len()+1);
        let mut count=0;
        let mut height=0.;
        let (step,heading)=(f64::from(step),f64::from(heading));
        let mut append=|start:usize,end:usize,group:Option<usize>| {
            runs.push(Run{start,end,row:count,top:height,step,group});
            let rows=(end-start).div_ceil(columns);
            count+=rows;
            height+=(if group.is_some(){heading}else{0.}) + rows as f64*step;
        };
        let prefix=groups.first().map_or(len,|g|g.0);
        if prefix>0 {append(0,prefix,None);}
        for (i,(start,_,_)) in groups.iter().enumerate() {
            let end=groups.get(i+1).map_or(len,|g|g.0);
            append(*start,end,Some(i));
        }
        Self{runs,count,len,columns,step,heading,height,focus_gap:0.}
    }

    // CSS grid rows expand together when a name needs a second line.
    // Split only at a height change and keep the heading on the first run.
    fn wrap_authors(&mut self, line: f32, wraps: impl Fn(usize, usize) -> bool) {
        self.expand_rows(|start, end| {
            if (start..end).any(|ix| wraps(ix, ix - start)) { line } else { 0. }
        });
    }

    fn expand_rows(&mut self, extra: impl Fn(usize, usize) -> f32) {
        let groups = std::mem::take(&mut self.runs);
        self.height = 0.;
        self.runs.reserve(groups.len());
        for run in groups {
            let mut group = run.group;
            for (local, start) in (run.start..run.end).step_by(self.columns).enumerate() {
                let end = (start + self.columns).min(run.end);
                let step = self.step + f64::from(extra(start, end));
                if local > 0 && let Some(prev) = self.runs.last_mut() && prev.step == step {
                    prev.end = end;
                } else {
                    self.runs.push(Run { start, end, row: run.row + local, top: self.height, step, group });
                }
                if group.take().is_some() { self.height += self.heading; }
                self.height += step;
            }
        }
    }

    fn for_entry(&self,i:usize)->&Run {
        &self.runs[self.runs.partition_point(|r|r.start<=i)-1]
    }

    fn for_row(&self,row:usize)->&Run {
        &self.runs[self.runs.partition_point(|r|r.row<=row)-1]
    }

    fn data_top(&self,run:&Run)->f64 {
        run.top+if run.group.is_some(){self.heading}else{0.}
    }

    pub(crate) fn index(&self,i:usize)->(usize,usize) {
        let r=self.for_entry(i);
        let offset=i-r.start;
        (r.row+offset/self.columns,offset%self.columns)
    }

    pub(crate) fn range(&self,row:usize)->Range<usize> {
        let run=self.for_row(row);
        let start=run.start+(row-run.row)*self.columns;
        start..(start+self.columns).min(run.end)
    }

    pub(crate) fn row_step(&self, i: usize) -> f32 {
        self.for_entry(i).step as f32
    }

    pub(crate) fn top(&self,i:usize)->f64 {
        let r=self.for_entry(i);
        self.data_top(r)+((i-r.start)/self.columns) as f64*r.step
    }

    pub(crate) fn target(&self,active:Option<usize>,key:&str,view:View,viewport:f32)->Option<usize> {
        if self.len==0 || view==View::Table && matches!(key,"left"|"right") {return None;}
        let last=self.len-1;
        if key=="home" {return Some(0);}
        if key=="end" {return Some(last);}
        let Some(i)=active.filter(|i|*i<self.len) else {return Some(0)};
        let (row,col)=self.index(i);
        let page=((f64::from(viewport)/self.step) as usize).max(1);
        let next=match key {
            "left"=>return Some(i.saturating_sub(1)),
            "right"=>return Some((i+1).min(last)),
            "up"=>row.saturating_sub(1),
            "down"=>(row+1).min(self.count-1),
            "pageup"=>row.saturating_sub(page),
            "pagedown"=>(row+page).min(self.count-1),
            _=>return None,
        };
        let bounds=self.range(next);
        Some((bounds.start+col).min(bounds.end-1))
    }

    fn at(&self,y:f64)->&Run {
        &self.runs[self.runs.partition_point(|r|r.top<=y).saturating_sub(1)]
    }

    fn row_limit(&self,y:f64,end:bool)->usize {
        if self.count==0 {return 0;}
        let run=self.at(y);
        let local=y-self.data_top(run);
        let n=(run.end-run.start).div_ceil(self.columns);
        let covered=if local<0. {0} else {(local/run.step).floor() as usize+usize::from(end)};
        run.row+covered.min(n)
    }

    pub(crate) fn overlap(&self,y0:f64,y1:f64,inset:f32)->Range<usize> {
        self.row_limit(y0,false)..self.row_limit(y1-f64::from(inset),true)
    }

    // Keep the backing element in the pixel range where f32 still resolves
    // individual points. Only very tall catalogs need a compressed scrollbar.
    pub(crate) fn physical_height(&self)->f64 {self.height.min(8_000_000.)}

    pub(crate) fn limit(&self,height:f32)->f64 {(self.height-f64::from(height)).max(0.)}

    pub(crate) fn grouped(&self)->bool {
        self.height>self.physical_height() || self.runs.len()>1 || self.runs.first().is_some_and(|r|r.group.is_some())
    }

    fn scale(&self,view:f64)->f64 {
        if self.height==self.physical_height() {return 1.;}
        (self.height-view).max(1.)/(self.physical_height()-view).max(1.)
    }

    pub(crate) fn offset(&self,scroll:&ScrollHandle)->f64 {
        let height=f64::from(f32::from(scroll.bounds().size.height));
        -f64::from(f32::from(scroll.offset().y))*self.scale(height)
    }

    pub(crate) fn set_offset(&self,scroll:&ScrollHandle,y:f64,view:f32) {
        let height=f64::from(view.max(1.));
        let value=y.clamp(0.,(self.height-height).max(0.))/self.scale(height);
        scroll.set_offset(point(px(0.),px(-value as f32)));
    }

    pub(crate) fn group_range(&self, i: usize) -> Option<std::ops::Range<f64>> {
        let first=usize::from(self.runs.first()?.group.is_none());
        self.runs.get(first+i).filter(|run| run.group == Some(i))
            .or_else(|| self.runs.iter().find(|run| run.group == Some(i)))
            .map(|run| run.top..run.top + self.heading)
    }

    // On a view change, move only far enough to show the selected item.
    // Space after the row belongs to the gap and can remain offscreen.
    pub(crate) fn initial_offset(&self, i: usize, height: f32, view: View) -> f64 {
        if i >= self.len { return 0.; }
        let top = self.top(i);
        let bottom = top + self.for_entry(i).step - f64::from(row_gap(view));
        (bottom - f64::from(height.max(1.))).clamp(0., top)
    }

    // Direction keys reveal the item's actual box, excluding the gap below it.
    // Select all and invert only scroll if the active item is already mounted
    // in the virtualized view, so a large library stays at its current page.
    pub(super) fn selection_offset(&self, i: usize, height: f32, view: View, current: f64, mounted: bool) -> Option<f64> {
        if i >= self.len || height <= 0. { return None; }
        let top = self.top(i);
        let bottom = top + self.for_entry(i).step - f64::from(row_gap(view));
        let end = current + f64::from(height);
        if mounted {
            if view == View::Table {
                if self.len > 60 {
                    let count = (f64::from(height + columns::table::header_height() - 1.) / self.step).ceil() as usize + 24;
                    let run = self.for_entry(i);
                    let row = run.row + i - run.start + run.group.map_or(0, |group| group + 1);
                    let total = self.len + self.runs.len() - usize::from(self.runs[0].group.is_none());
                    let start = ((current / self.step) as usize).saturating_sub(12).min(total.saturating_sub(count));
                    if row < start || row >= start + count { return None; }
                }
            } else if bottom < current - self.step * 2. || top > end + self.step * 2. {
                return None;
            }
        }
        if top < current { Some(top) }
        else if bottom > end { Some((bottom - f64::from(height)).min(top)) }
        else { None }
    }

    pub(crate) fn reveal(&self,i:usize,how:ScrollStrategy,scroll:&ScrollHandle,view:f32) {
        if self.len==0 {return;}
        let i=i.min(self.len-1);
        let r=self.for_entry(i);
        let height=f64::from(view.max(1.));
        let y=self.top(i);
        let bottom = y + r.step - self.focus_gap;
        let start=if r.start==i && r.step+self.heading<=height {r.top} else {y};
        let current=self.offset(scroll);
        let offset=match how {
            ScrollStrategy::Top if i==0 && r.start==i && r.top<=18.=>0.,
            ScrollStrategy::Top=>start,
            ScrollStrategy::Bottom if i+1==self.len && self.height-y-r.step<=18.=>self.height-height,
            ScrollStrategy::Bottom=>y+r.step-height,
            ScrollStrategy::Center=>y-(height-r.step)*0.5,
            ScrollStrategy::Nearest if start<current=>start,
            ScrollStrategy::Nearest if bottom > current + height => bottom - height,
            ScrollStrategy::Nearest=>return,
        };
        self.set_offset(scroll,offset,view);
    }
}

impl Desk {
    fn shelf_heading(&self,i:usize,rows:&Rows,cx:&Context<Self>)->Div {
        let (_,name,n)=&self.browser.groups[i];
        let closed=self.browser.folded.contains(name);
        let c=self.c;
        if self.browser.route == Route::Authors {
            return row().h(px(rows.heading as f32)).w_full().flex_none().gap(px(14.))
                .pl(px(28.)).pr(px(74.)).pt(px(14.)).pb(px(22.))
                .child(label(name.clone(), 16., interface::list_weight(700.), c.ink))
                .child(div().flex_1().h(px(1.)).bg(rgb(c.line)).opacity(0.55))
                .child(label(number(*n), 11., 400., c.muted));
        }
        let table = self.browser.view == View::Table;
        let key = shell::BarButton::Browse("section-toggle", i);
        let title = interface::translated!("{} ({} 항목)", name, number(*n));
        let color = mix(c.ink, c.accent, self.bar_hover.amount(key));
        let font = Lettering::listing(12., 650., color);
        let content = row().w_full().flex_none().h(px(25.)).gap(px(8.))
            .px(px(6.)).min_w_0()
            .child(icon(if closed { "ChevronRight" } else { "ChevronDown" }, 14., c.accent))
            .child(icon("Layers", 15., c.accent)).child(font.ellipsis(title, leading(font.size, 1.25)).flex_1());
        let toggle = click(content, ("section-toggle", i), cx, move |s,w,cx| {
            s.fold_groups(Some(i), !closed, w, cx);
        }).on_mouse_down(MouseButton::Left, |_,_,cx| cx.stop_propagation());
        let head = row().w_full().flex_none().h(px(rows.heading as f32 - if table { 0. } else { 4. }))
            .bg(rgb(c.panel)).border_color(rgb(c.line))
            .when_else(table, |n| {
                let width = self.table.viewport(self.grid.width) + self.table.max(self.grid.width) - self.index_width();
                n.w(px(width.max(1.))).ml(px(1. - self.table.offset)).px(px(12.)).border_b_1()
            }, |n| n.rounded(px(6.)).border_1())
            .child(self.bar_button(toggle, key, cx));
        let rail = !self.browser.letters.is_empty() && self.grid.height > 92.;
        let trailing = if rail { 36. } else { 0. } + if rows.height > self.grid.height as f64 { 10. } else { 0. };
        col().w_full().flex_none().h(px(rows.heading as f32))
            .when(!table, |n| n.pl(px(layout::PADDING)).pr(px(layout::PADDING + trailing)))
            .child(head)
    }

    pub(super) fn grouped_list(&mut self,rows:&Rows,g:Grid,scroll:&ScrollHandle,w:&mut Window,cx:&mut Context<Self>)->Stateful<Div> {
        let mut block=div().relative().w_full().flex_none().h(px(rows.physical_height() as f32));
        let actual=f32::from(scroll.bounds().size.height);
        let view=f64::from(if actual>0. {actual} else {g.height.max(1.)});
        let y=rows.offset(scroll).clamp(0.,(rows.height-view).max(0.));
        let pixel=y/rows.scale(view);
        let start=rows.runs.partition_point(|r|r.top<=y).saturating_sub(1);
        let bottom=y+view+rows.step;
        let mut visible=None;
        let runs = &rows.runs[start..];
        block = self.controls(keyboard::Area::Sections, |s| {
            let mut block = block;
            for run in runs.iter().take_while(|r| r.top < bottom) {
                if let Some(group) = run.group && run.top + rows.heading > y {
                    block = block.child(s.shelf_heading(group, rows, cx).absolute().left_0()
                        .top(px((run.top - y + pixel) as f32)));
                }
            }
            block
        });
        for run in runs {
            if run.top>=bottom {break;}
            let top=rows.data_top(run);
            let first=((y-top)/run.step).max(0.) as usize;
            let end=(((bottom-top)/run.step).ceil().max(0.) as usize).min((run.end-run.start).div_ceil(rows.columns));
            for local in first..end {
                let left=run.start+local*rows.columns;
                let right=(left+rows.columns).min(run.end);
                visible.get_or_insert(left..right).end=right;
                let pos=top+local as f64*run.step;
                let grid=Grid{step:run.step as f32,..g};
                block=block.child(self.result_row(left..right,grid,w,cx).absolute().left_0()
                    .top(px((pos-y+pixel) as f32)));
            }
        }
        self.visible=visible.unwrap_or(0..0);
        col().size_full().id("shelf-groups").track_scroll(scroll).overflow_y_scroll()
            .on_scroll(cx.listener(Self::shelf_scrolled)).child(block)
    }
}

#[cfg(test)]
mod tests {
    use super::{Rows,View,ScrollHandle,ScrollStrategy};

    #[test]
    fn arrow_keys_stop_at_the_tile_edge_and_select_all_does_not_jump_across_a_large_library() {
        let mut tiles = Rows::new(10, &[], 2, 174., 36.);
        tiles.runs[0].top = 18.;
        assert_eq!(tiles.selection_offset(2, 288., View::Tile, 0., false), Some(66.));
        assert_eq!(tiles.selection_offset(0, 288., View::Tile, 66., false), Some(18.));
        assert_eq!(tiles.selection_offset(9, 288., View::Tile, 0., true), None);
        assert_eq!(tiles.selection_offset(9, 288., View::Tile, 350., true), Some(588.));
        let list = Rows::new(128_640, &[], 1, 68., 33.);
        assert_eq!(list.selection_offset(128_639, 268., View::Table, 0., true), None);
        assert_eq!(list.selection_offset(4, 268., View::Table, 0., true), Some(72.));
        let short = Rows::new(60, &[], 1, 68., 33.);
        assert_eq!(short.selection_offset(59, 268., View::Table, 0., true), Some(3812.));
    }

    #[test]
    fn author_grid_expands_only_the_rows_with_wrapped_names() {
        let mut rows = sections(0, &[7, 2], 2);
        rows.wrap_authors(18., |i, _| matches!(i, 2 | 5 | 8));
        assert_eq!(rows.group_range(1), Some(476.0..516.0));
        assert_eq!(rows.top(1), 40.);
        assert_eq!(rows.top(3), 140.);
        assert_eq!(rows.top(4), 258.);
        assert_eq!(rows.top(6), 376.);
        assert_eq!(rows.top(8), 516.);
        assert_eq!(rows.height, 634.);
        assert_eq!(rows.overlap(252., 260., 0.), 1..3);
        assert_eq!(rows.target(Some(2), "down", View::Grid, 160.), Some(4));
        assert_eq!(rows.target(Some(6), "down", View::Grid, 160.), Some(7));
        assert_eq!(rows.range(4), 7..9);
    }

    #[test]
    fn changing_views_preserves_the_first_visible_row_and_skips_the_final_gap() {
        let mut tiles = Rows::new(8, &[], 1, 171., 36.);
        tiles.runs[0].top = 18.;
        assert_eq!(tiles.initial_offset(0, 278., View::Tile), 0.);
        assert_eq!(tiles.initial_offset(1, 278., View::Tile), 70.);
        assert_eq!(tiles.initial_offset(2, 278., View::Tile), 241.);
        assert_eq!(tiles.initial_offset(1, 80., View::Tile), 189.);
        assert_eq!(tiles.initial_offset(8, 278., View::Tile), 0.);
        let list = Rows::new(8, &[], 1, 68., 33.);
        assert_eq!(list.initial_offset(1, 243., View::Table), 0.);
        assert_eq!(list.initial_offset(6, 243., View::Table), 233.);
        let grouped = sections(2, &[4], 2);
        assert_eq!(grouped.initial_offset(2, 190., View::Grid), 30.);
    }

    fn sections(prefix:usize,counts:&[usize],cols:usize)->Rows {
        let mut ix=prefix;
        let groups=counts.iter().enumerate().map(|(i,&n)|{
            let line=(ix,i.to_string(),n.max(1));
            ix+=n;
            line
        }).collect::<Vec<_>>();
        Rows::new(ix,&groups,cols,100.,40.)
    }

    #[test]
    fn headings_do_not_share_cells_and_folded_runs_have_no_hits() {
        let rows=sections(2,&[7,0,0,2,5,0],4);
        assert_eq!(rows.count,6);
        assert_eq!(rows.group_range(0), Some(100.0..140.0));
        assert_eq!(rows.top(0),0.);
        assert_eq!(rows.top(2),140.);
        assert_eq!(rows.top(8),240.);
        assert_eq!(rows.top(9),460.);
        assert_eq!(rows.top(11),600.);
        assert_eq!(rows.top(15),700.);
        assert_eq!(rows.height,840.);
        assert_eq!(rows.range(0),0..2);
        assert_eq!(rows.range(2),6..9);
        assert_eq!(rows.range(3),9..11);
        assert_eq!(rows.overlap(100.,139.,0.),1..1);
        assert_eq!(rows.overlap(340.,459.,0.),3..3);
        assert_eq!(rows.overlap(340.,472.,13.),3..3);
        assert_eq!(rows.overlap(340.,473.,13.),3..4);
        assert_eq!(rows.overlap(0.,99999.,0.),0..6);
        let empty=sections(0,&[0,0,0],5);
        assert_eq!(empty.height,120.);
        assert_eq!(empty.overlap(0.,1000.,0.),0..0);
        assert_eq!(empty.target(None,"down",View::Grid,100.),None);
    }

    #[test]
    fn arrows_choose_the_closest_column_in_the_previous_and_next_nonempty_run() {
        let rows=sections(0,&[6,0,2,7],4);
        let mov=|i,key|rows.target(Some(i),key,View::Grid,300.).unwrap();
        assert_eq!(mov(3,"down"),5);
        assert_eq!(mov(5,"down"),7);
        assert_eq!(mov(7,"up"),5);
        assert_eq!(mov(11,"up"),7);
        assert_eq!(mov(11,"down"),14);
        assert_eq!(mov(7,"right"),8);
        assert_eq!(mov(8,"left"),7);
        assert_eq!(mov(13,"down"),13);
        assert_eq!(mov(2,"up"),2);
        assert_eq!(mov(11,"pageup"),3);
        for key in ["up","down","left","right"] {
            assert_eq!(rows.target(None,key,View::Tile,200.),Some(0));
        }
        for key in ["left","right"] {assert_eq!(rows.target(Some(2),key,View::Table,200.),None);}
    }

    #[test]
    fn variable_width_rows_cover_each_book_once_even_when_the_final_group_is_partial() {
        for cols in 1..=18 {
            let rows=sections(3,&[17,0,1,0,19,200,12,0],cols);
            let mut next=0;
            for row in 0..rows.count {
                let items=rows.range(row);
                assert_eq!(items.start,next);
                assert!(!items.is_empty() && items.len()<=cols);
                next=items.end;
                for (col,i) in items.enumerate() {
                    assert_eq!(rows.index(i),(row,col));
                    let y=rows.top(i);
                    assert_eq!(rows.overlap(y+1.,y+99.,0.),row..row+1);
                }
            }
            assert_eq!(next,rows.len);
        }
    }

    #[test]
    fn author_focus_scrolls_to_the_bottom_of_the_card_without_the_grid_gap() {
        let mut rows = Rows::new(14, &[], 4, 270., 0.);
        rows.runs[0].top = 300.;
        rows.height += 300.;
        rows.focus_gap = 18.;
        let handle = ScrollHandle::new();
        rows.reveal(0, ScrollStrategy::Nearest, &handle, 460.);
        assert_eq!(rows.offset(&handle), 92.);
        rows.reveal(3, ScrollStrategy::Nearest, &handle, 460.);
        assert_eq!(rows.offset(&handle), 92.);
        rows.reveal(4, ScrollStrategy::Nearest, &handle, 460.);
        assert_eq!(rows.offset(&handle), 362.);
        rows.reveal(0, ScrollStrategy::Nearest, &handle, 460.);
        assert_eq!(rows.offset(&handle), 300.);
    }

    #[test]
    fn long_scroll_uses_one_run_per_group_and_reaches_the_final_row() {
        let tall=sections(0,&[100_000,0,61_770],1);
        assert!(tall.physical_height()<tall.height);
        let handle=ScrollHandle::new();
        tall.reveal(161_769,ScrollStrategy::Bottom,&handle,525.);
        assert_eq!(-f32::from(handle.offset().y),7_999_475.);
        assert_eq!(tall.runs.len(),3);
    }
}
