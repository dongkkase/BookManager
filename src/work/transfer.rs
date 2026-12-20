//! Carry one immutable selection across tab hovers. Internal drags never open
//! documents when released on the library where they started.
use super::*;
use std::{cell::Cell,rc::Rc};
use super::marquee::Area;

const HOVER:Duration=Duration::from_millis(350);
type Rect=Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Default)]
pub(super) struct Transfer {
    tabs:[Rect;7],
    point:Point<Pixels>,
    start:Option<(Point<Pixels>,usize)>,
    files:Vec<PathBuf>,
    external:bool,
    hovering:Option<Tab>,
    epoch:u64,
    moved:bool,
    pub(super) area:Option<Area>,
}

pub(super) fn replace(tab:Tab,y:f32,top:f32,height:f32)->bool {
    tab.slot().is_some() && height>0. && y.is_finite() && y>=top && y-top<height*0.3
}

fn card_rect(width:f32,height:f32,i:usize)->(f32,f32,f32,f32) {
    let length=(width*0.235).clamp(178.,230.);
    let col=i as f32-1.;
    ((width-length)*0.5+(length+9.)*col,height-151.+col.abs()*15.,length,88.)
}

impl Transfer {
    fn target(&self)->Option<Tab> {
        ORDER.iter().enumerate().find_map(|(i,&tab)|{
            (tab.available() && self.tabs[i].get().is_some_and(|b|b.contains(&self.point))).then_some(tab)
        })
    }

    fn reset(&mut self) {
        self.files.clear();
        self.start=None;
        self.external=false;
        self.hovering=None;
        self.epoch=self.epoch.wrapping_add(1);
    }

    fn card_at(&self,width:f32,height:f32)->Option<Tab> {
        let (x,y)=(f32::from(self.point.x),f32::from(self.point.y));
        TARGETS.iter().enumerate().find_map(|(i,&tab)|{
            let (a,b,w,h)=card_rect(width,height,i);
            (x>=a && x<=a+w && y>=b && y<=b+h).then_some(tab)
        })
    }
}

impl Desk {
    pub(super) fn tab_target(&self,item:Div,tab:Tab,i:usize,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let cell=self.work.transfer.tabs[i].clone();
        let badge=canvas(move |b,_,_|cell.set(Some(b)),|_,_,_,_|{}).absolute().size_full();
        button(item.child(badge).when(self.work.transfer.hovering==Some(tab),|e|e.bg(rgb(c.tint))),
            ("tabs",i),c,cx,move |s,w,cx|s.select_tab(tab,w,cx))
    }

    pub(crate) fn selected_work_paths(&self,one:Option<usize>)->Vec<PathBuf> {
        if self.browser.route==Route::Dashboard || !self.lib.local {return Vec::new();}
        let selected=&self.browser.selection.indices;
        let entries=&self.browser.entries;
        let path=|&i:&usize|->Option<PathBuf>{
            let entry=*entries.get(i)?;
            match entry {
                Entry::Folder(id)=>Some(self.lib.folders[id].path.clone()),
                _=>self.lib.path(entry.book(&self.lib)?),
            }
        };
        if let Some(i)=one && !selected.contains(&i) {return path(&i).into_iter().collect();}
        selected.iter().filter_map(path).collect()
    }

    pub fn send_work_key(&mut self,slot:usize,w:&mut Window,cx:&mut Context<Self>) {
        let paths=self.selected_work_paths(None);
        if paths.is_empty() {return;}
        self.menu=Menu::None;
        self.receive_work(TARGETS[slot],paths,false,w,cx);
    }

    pub(in crate::work) fn work_target_paths(&self,target:Entry)->Vec<PathBuf> {
        if !self.lib.local {return Vec::new();}
        if self.browser.route!=Route::Dashboard && self.browser.selection.indices.iter().any(|&i|{
            self.browser.entries.get(i).is_some_and(|&v|v==target || matches!(target,Entry::Book(id) if v.book(&self.lib)==Some(id)))
        }) {return self.selected_work_paths(None);}
        match target {
            Entry::Folder(id)=>self.lib.folders.get(id).map(|f|f.path.clone()).into_iter().collect(),
            Entry::Book(id)=>self.lib.path(id).into_iter().collect(),
            _=>Vec::new(),
        }
    }

    pub fn work_destinations(&self,mut body:Div,target:Entry,cx:&Context<Self>)->Div {
        let c=self.c;
        for (i,tab) in TARGETS.into_iter().enumerate() {
            body=body.child(button(row().h(px(34.)).rounded(px(7.)).px(px(9.)).gap(px(8.)).w_full()
                .child(icon(tab.icon(),15.,c.muted)).child(label(tab.name(),12.5,580.,c.ink))
                .child(grow()).child(label(format!("F{}",i+1),11.,560.,c.muted)),("task-send",i),c,cx,
                move |s,w,cx|{
                    let paths=s.work_target_paths(target);
                    s.menu=Menu::None;
                    s.receive_work(tab,paths,false,w,cx);
                }));
        }
        self.folder_tools(body.child(hairline(c.line).my(px(4.))),target,cx)
    }

    pub fn begin_lift(&mut self,i:usize,e:&MouseDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        cx.stop_propagation();
        let tr=&mut self.work.transfer;
        tr.moved=false;
        if !self.lib.local || !matches!(self.browser.entries.get(i),Some(Entry::Book(_)|Entry::Note(_)|Entry::Folder(_))) {return;}
        if self.blank_row_area(i,e.position,w) {self.begin_area(e,w,cx);return;}
        self.work.transfer.start=Some((e.position,i));
    }

    pub fn lifting(&self)->bool {
        let tr=&self.work.transfer;
        tr.start.is_some() || tr.area.is_some() || tr.external
    }

    pub fn dragged_item(&self)->bool {self.work.transfer.moved}

    fn schedule_hover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.transfer;
        let target=state.target();
        if state.hovering==target {return;}
        state.hovering=target;
        state.epoch=state.epoch.wrapping_add(1);
        let epoch=state.epoch;
        let Some(tab)=target.filter(|t|*t!=self.work.tab) else {return;};
        cx.spawn_in(w,async move |view,cx|{
            cx.background_executor().timer(HOVER).await;
            let _=view.update_in(cx,|s,w,cx|{
                let tr=&s.work.transfer;
                if tr.epoch==epoch && tr.hovering==Some(tab) && tr.target()==Some(tab)
                    && (!tr.external || cx.has_active_drag()) && s.menu==Menu::None {
                    s.select_tab(tab,w,cx);
                }
            });
        }).detach();
    }

    pub fn external_moved(&mut self,e:&DragMoveEvent<ExternalPaths>,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::None || self.work_busy() || self.saving_catalog || self.pending {return;}
        let tr=&mut self.work.transfer;
        tr.point=e.event.position;
        tr.external=true;
        self.schedule_hover(w,cx);
        cx.notify();
    }

    pub fn external_drop(&mut self,paths:&[PathBuf],w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab==Tab::Tools && self.menu==Menu::None && self.work.job.as_ref().is_some_and(|j|j.accepts_more) {
            let replace=replace(Tab::Tools,f32::from(w.mouse_position().y),109.,self.work_height());
            self.active_tool_files(paths.to_vec(),replace,w,cx);
            return;
        }
        if self.work_busy() || self.saving_catalog || self.pending {return;}
        let tr=&mut self.work.transfer;
        tr.point=w.mouse_position();
        let target=tr.target().unwrap_or(self.work.tab);
        let y=f32::from(tr.point.y);
        tr.reset();
        cx.notify();
        if self.drop_writer_text(paths,w,cx) {return;}
        match self.menu {
            Menu::AuthorEdit(_)=>self.author_drop(paths,cx),
            Menu::None if target==Tab::Folder=>{
                self.return_folder(w,cx);
                self.open_paths(&intake::unique(paths.iter().cloned(),false),w,cx);
            }
            Menu::None if target.slot().is_some()=>{
                self.receive_work(target,paths.to_vec(),replace(target,y,109.,self.work_height()),w,cx);
            }
            _=>{}
        }
    }

    fn work_height(&self)->f32 {
        (self.height-109.-35.-if self.audio.is_some(){64.}else{0.}).max(0.)
    }

    pub fn pointer_motion(&mut self,e:&MouseMoveEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let tr=&mut self.work.transfer;
        tr.point=e.position;
        if tr.start.is_none() && tr.area.is_none() {return false;}
        if e.pressed_button!=Some(MouseButton::Left) || self.menu!=Menu::None {
            self.cancel_lift(w,cx);
            return true;
        }
        if tr.area.is_some() {self.move_area(w,cx);return true;}
        if let Some((start,i))=tr.start && !tr.moved {
            if f32::from(e.position.x-start.x).abs().max(f32::from(e.position.y-start.y).abs())<=3. {return true;}
            tr.moved=true;
            let paths=self.selected_work_paths(Some(i));
            if paths.is_empty() {self.cancel_lift(w,cx);return true;}
            self.work.transfer.files=intake::unique(paths,false);
        }
        self.schedule_hover(w,cx);
        cx.notify();
        true
    }

    pub fn end_lift(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let tr=&mut self.work.transfer;
        if tr.area.is_some() {return self.end_area(cx);}
        if tr.start.take().is_none() {return false;}
        if !tr.moved {return false;}
        tr.point=e.position;
        let tab=tr.target().or_else(||tr.card_at(self.width,self.height)).or_else(||{
            let (x,y)=(f32::from(e.position.x),f32::from(e.position.y));
            if x>=0. && x<self.width && (109.0..109.+self.work_height()).contains(&y) {Some(self.work.tab)} else {None}
        });
        let paths=std::mem::take(&mut self.work.transfer.files);
        self.work.transfer.reset();
        if let Some(tab)=tab.filter(|t|t.slot().is_some()) {
            self.receive_work(tab,paths,false,w,cx);
        } else {self.return_folder(w,cx);}
        cx.notify();
        true
    }

    pub fn cancel_lift(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        let tr=&mut self.work.transfer;
        let started=tr.start.is_some();
        let active=started || tr.area.is_some() || tr.external;
        if let Some(area)=tr.area.take() {self.browser.selection=area.before;}
        tr.reset();
        if started {self.return_folder(w,cx);}
        if active {cx.notify();}
        active
    }

    pub fn transfer_layer(&mut self,cx:&mut Context<Self>)->Option<Div> {
        if self.menu!=Menu::MetadataScope {self.work.incoming=None;}
        let tr=&mut self.work.transfer;
        if tr.external && !cx.has_active_drag() {tr.reset();}
        if tr.area.is_some() {return self.area_layer();}
        let c=self.c;
        let mut overlay=div().absolute().size_full().left_0().top_0();
        if tr.external {
            let tab=self.work.tab;
            if tab==Tab::Tools && !self.work.tools.current.accepts_files() {return None;}
            tab.slot()?;
            let y=f32::from(tr.point.y);
            let height=self.work_height();
            let replacing=replace(tab,y,109.,height);
            for (i,(title,h)) in [("목록 교체",height*0.3),("목록에 추가",height*0.7)].into_iter().enumerate() {
                let active=replacing==(i==0);
                let ink=if active {c.accent} else {c.muted};
                overlay=overlay.child(center().absolute().left(px(9.)).right(px(9.)).h(px((h-10.).max(1.)))
                    .top(px(114.+if i==0 {0.} else {height*0.3})).rounded(px(10.)).border_2().border_color(rgb(ink))
                    .bg(rgba(((if active {c.tint} else {c.card})<<8)|0xec)).gap(px(10.))
                    .child(icon(if i==0 {"RefreshCw"} else {"Plus"},22.,ink)).child(label(title,18.,660.,ink)));
            }
            return Some(overlay);
        }
        if tr.files.is_empty() {return None;}
        let hot=tr.card_at(self.width,self.height).or(tr.hovering);
        let len=tr.files.len();
        let point=tr.point;
        for (i,tab) in TARGETS.into_iter().enumerate() {
            let (x,y,width,height)=card_rect(self.width,self.height,i);
            let active=hot==Some(tab);
            let ink=if active {c.button} else {c.accent};
            overlay=overlay.child(col().absolute().left(px(x)).top(px(y-if active {5.} else {0.})).h(px(height))
                .w(px(width)).rounded(px(13.)).border_1().border_color(rgb(if active {c.accent} else {c.line}))
                .bg(rgb(if active {c.accent} else {c.card})).shadow(shadow(0x0a193543,7.,20.)).p(px(14.)).gap(px(9.))
                .child(row().gap(px(8.)).child(icon(tab.icon(),18.,ink)).child(label(tab.name(),14.,650.,ink))
                    .child(grow()).child(label(format!("F{}",i+1),11.,600.,ink)))
                .child(label(format!("선택 항목 {}개 보내기",number(len)),12.,540.,if active {c.button} else {c.muted})));
        }
        if hot.is_none() {
            overlay=overlay.child(row().absolute().left(px((f32::from(point.x)+16.).min(self.width-116.)))
                .top(px((f32::from(point.y)+14.).min(self.height-52.))).bg(rgb(c.accent)).px(px(12.)).h(px(33.))
                .shadow(shadow(0x16244836,3.,9.)).rounded(px(8.)).gap(px(8.)).child(icon("Files",15.,c.button))
                .child(label(format!("{}개",number(len)),13.,640.,c.button)));
        }
        Some(overlay)
    }

    pub(super) fn area_point(&self)->Point<Pixels> {self.work.transfer.point}
    pub(super) fn set_area_start(&mut self,area:Area,p:Point<Pixels>) {
        let tr=&mut self.work.transfer;
        tr.reset();
        tr.point=p;
        tr.moved=false;
        tr.area=Some(area);
    }
    pub(super) fn mark_area_move(&mut self) {self.work.transfer.moved=true;}
}

#[cfg(test)]
mod tests {
    use super::{replace,Tab,HOVER,Duration};

    #[test]
    fn replacement_excludes_header_and_the_thirty_percent_boundary() {
        assert_eq!(HOVER,Duration::from_millis(350));
        for tab in [Tab::Organizer,Tab::Renamer,Tab::Metadata] {
            assert!(!replace(tab,108.,109.,500.));
            assert!(replace(tab,254.,109.,500.));
            assert!(!replace(tab,259.,109.,500.));
            assert!(!replace(tab,600.,109.,500.));
        }
        assert!(!replace(Tab::Folder,110.,109.,500.));
    }
}
