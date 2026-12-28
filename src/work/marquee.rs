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
    pub before:Selection,
    start:[f64;2],
    position:[f64;2],
    add:bool,
    moved:bool,
    scheduled:bool,
    last:Option<Span>,
    revision:u64,
    tick:Instant,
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

fn auto_speed(x:f32,y:f32,width:f32,height:f32)->f32 {
    if x<0. || x>=width || height<68. {return 0.;}
    let edge=(height*0.13).min(56.);
    if y<edge {-((edge-y)/edge).clamp(0.,1.)*1250.}
    else if y>height-edge {((y-height+edge)/edge).clamp(0.,1.)*1250.}
    else {0.}
}

impl Desk {
    pub(super) fn blank_row_area(&self,i:usize,p:Point<Pixels>,w:&Window)->bool {
        if self.browser.view!=View::Table {return false;}
        let handle=self.grid_scroll.0.borrow().base_handle.clone();
        let rows=self.shelf_rows();
        let y=f32::from(p.y-handle.bounds().origin.y)+(rows.offset(&handle)-rows.top(i)) as f32-self.grid.step*0.5;
        let mut x=f32::from(p.x-handle.bounds().origin.x)+self.table.offset;
        for field in self.table.saved.columns.iter().filter(|f|f.visible) {
            if x<=field.width as f32 {
                let k=field.index();
                let width=field.width as f32;
                if k==2 {
                    return (x-width*0.5).abs()>self.grid.cover*0.5+3. || y.abs()>self.grid.cover*0.75+2.;
                }
                if y.abs()>11. {return true;}
                let entry=self.browser.entries[i];
                if k==0 {return !entry.book(&self.lib).is_some_and(|id|self.lib.books[id].percent>0);}
                if k==1 {return !entry.book(&self.lib).is_some_and(|id|self.lib.books[id].marks>0);}
                let text=columns::table::text(&self.lib,entry,k,false,self.browser.route);
                if text.is_empty() {return true;}
                let style=w.text_style();
                let run=TextRun {len:text.len(),font:style.font(),color:style.color,background_color:None,underline:None,strikethrough:None};
                let shaped=w.text_system().shape_line(text.into(),px(if matches!(k,8|9){12.}else{11.}),&[run],None);
                let hit=f32::from(shaped.width)+9.;
                return if self.browser.route == Route::Notes {
                    x > hit
                } else if columns::table::numeric(k) {
                    x < width - hit
                } else if columns::table::centered(k) {
                    (x - width * 0.5).abs() > hit * 0.5
                } else {
                    x > hit
                };
            }
            x-=field.width as f32;
        }
        true
    }

    pub fn begin_area(&mut self,e:&MouseDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::None || self.drag.is_some() || self.work_busy() {return;}
        let scroll=self.grid_scroll.0.borrow().base_handle.clone();
        let bounds=scroll.bounds();
        self.focus.focus(w,cx);
        if self.browser.entries.is_empty() || !bounds.contains(&e.position) {return;}
        let start=[f64::from(f32::from(e.position.x-bounds.origin.x)),
            f64::from(f32::from(e.position.y-bounds.origin.y))+self.shelf_rows().offset(&scroll)];
        let add=e.modifiers.control || e.modifiers.platform || e.modifiers.shift;
        let area=Area {start,position:start,before:self.browser.selection.clone(),moved:false,scheduled:false,add,
            revision:self.browser.revision,last:None,tick:Instant::now()};
        self.set_area_start(area,e.position);
        cx.stop_propagation();
    }

    pub(super) fn move_area(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let p=self.area_point();
        let folder=self.work.folder();
        let rows=self.shelf_rows();
        let Some(area)=self.work.transfer.area.as_mut() else {return;};
        if self.browser.revision!=area.revision || !folder {
            self.work.transfer.area=None;
            return;
        }
        let scroll=self.grid_scroll.0.borrow().base_handle.clone();
        let rect=scroll.bounds();
        let (x,y)=(f32::from(p.x-rect.origin.x),f32::from(p.y-rect.origin.y));
        let (width,height)=(f32::from(rect.size.width),f32::from(rect.size.height));
        let mut offset=rows.offset(&scroll);
        if !area.moved && (f64::from(x)-area.start[0]).abs().max((f64::from(y)+offset-area.start[1]).abs())<=3. {return;}
        area.moved=true;
        let v=auto_speed(x,y,width,height);
        let elapsed=area.tick.elapsed().as_secs_f32().clamp(0.001,0.04);
        area.tick=Instant::now();
        let next=(offset+f64::from(v*elapsed)).clamp(0.,rows.limit(height));
        let mut schedule=false;
        if v!=0. && (next-offset).abs()>0.001 {
            rows.set_offset(&scroll,next,height);
            offset=next;
            if !area.scheduled {area.scheduled=true;schedule=true;}
        }
        let to=[f64::from(x.clamp(0.,width)),f64::from(y.clamp(0.,height))+offset];
        area.position=to;
        let grid=self.grid;
        let b=&mut self.browser;
        let range=span(grid,b.view,area.start,to,&rows);
        if area.last!=Some(range) {
            area.last=Some(range);
            let mut indices=if area.add {area.before.indices.clone()} else {BTreeSet::new()};
            for row in range.row0..range.row1 {
                let bounds=rows.range(row);
                let end=(bounds.start+range.columns.1).min(bounds.end);
                indices.extend(bounds.start+range.columns.0..end);
            }
            let active=if to[1]<area.start[1] {indices.first()} else {indices.last()}.copied();
            b.selection=Selection::from_indices(indices,active,&b.entries,&self.lib);
        }
        self.mark_area_move();
        if schedule {
            cx.on_next_frame(w,|s,w,cx|{
                if let Some(a)=s.work.transfer.area.as_mut() && a.scheduled {
                    a.scheduled=false;
                    s.move_area(w,cx);
                }
            });
        }
        cx.notify();
    }

    pub(super) fn end_area(&mut self,cx:&mut Context<Self>)->bool {
        let Some(area)=self.work.transfer.area.take() else {return false;};
        if !area.moved && !area.add {self.browser.selection=Selection::default();}
        cx.notify();
        area.moved
    }

    pub(super) fn area_layer(&self)->Option<Div> {
        let a=self.work.transfer.area.as_ref().filter(|v|v.moved)?;
        let scroll=self.grid_scroll.0.borrow().base_handle.clone();
        let b=scroll.bounds();
        let offset=-self.shelf_rows().offset(&scroll);
        let top=(a.start[1].min(a.position[1])+offset).max(0.) as f32;
        let bottom=(a.start[1].max(a.position[1])+offset).min(f64::from(f32::from(b.size.height))) as f32;
        let left=a.start[0].min(a.position[0]) as f32;
        Some(div().absolute().left(b.origin.x+px(left)).top(b.origin.y-self.titlebar+px(top))
            .w(px((a.start[0]-a.position[0]).abs().max(1.) as f32)).h(px((bottom-top).max(1.)))
            .bg(rgba((self.c.accent<<8)|0x19)).border_1().border_color(rgb(self.c.accent)).rounded(px(3.)))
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
    fn logical_range_reaches_unmounted_rows_and_clamps_short_final_rows() {
        let mut g=Grid {width:910.,cols:5,step:224.,cover:111.,tile_width:370.,..Default::default()};
        let range=span(g,View::Grid,[16.,20.],[850.,9050.],&Rows::new(184,&[],g.cols,g.step,40.));
        assert_eq!((range.row0,range.row1,range.columns),(0,37,(0,5)));
        let tile=span(g,View::Tile,[90.,2300.],[26.,224.],&Rows::new(360,&[],g.cols,g.step,40.));
        assert_eq!((tile.row0,tile.row1,tile.columns),(1,11,(0,1)));
        g.cols=1;
        let table=span(g,View::Table,[56.,0.],[89.,5190.],&Rows::new(600,&[],g.cols,g.step,40.));
        assert_eq!(table.row1,24);
        assert_eq!(auto_speed(6.,450.,800.,900.),0.);
        assert_eq!(auto_speed(820.,920.,800.,900.),0.);
        assert!(auto_speed(6.,890.,800.,900.)>0. && auto_speed(6.,5.,800.,900.)<0.);
    }
}
