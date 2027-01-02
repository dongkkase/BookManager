//! Carry one immutable selection across tab hovers. Internal drags never open
//! documents when released on the library where they started.
use super::*;
use std::{cell::Cell,rc::Rc};
use super::marquee::Area;

mod overlay;
mod fan;
#[cfg(any(test, feature = "visual-checks"))]
use fan::card_rect;

const HOVER:Duration=Duration::from_millis(350);
type Rect=Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Clone,Copy,PartialEq)]
pub(super) enum DraftDrop {Registered,Insert,Register,Text,Open}

#[derive(Default)]
pub(super) struct Transfer {
    tabs:[Rect;7],
    #[cfg(feature = "visual-checks")]
    pub(super) tab_icons: [Rect; 7],
    metadata_toolbar: Rect,
    file_toolbar: Rect,
    #[cfg(feature="visual-checks")]
    pub(super) deliveries:(usize,Option<&'static str>,bool),
    point:Point<Pixels>,
    start:Option<(Point<Pixels>,usize)>,
    selection: Option<fan::Selection>,
    card: Option<usize>,
    visual: Option<Box<fan::Renderer>>,
    external:bool,
    cover_images: Option<bool>,
    draft:Option<DraftDrop>,
    external_paths: Option<ExternalPaths>,
    hovering:Option<Tab>,
    epoch:u64,
    deadline:Option<Instant>,
    moved:bool,
    pub(super) area:Option<Area>,
}

pub(super) fn replace(tab:Tab,y:f32,top:f32,height:f32)->bool {
    tab.slot().is_some() && height>0. && y.is_finite() && y>=top && y-top<height*overlay::REPLACE_RATIO
}

impl Transfer {
    pub(super) fn file_toolbar_height(&self) -> Pixels {
        self.file_toolbar.get().map_or(px(0.), |bounds| bounds.size.height)
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn fan_probe(&self) -> serde_json::Value {
        self.selection.as_ref().map(|s| serde_json::json!({
            "total": s.total, "counts": s.counts, "active": self.card,
        })).unwrap_or_default()
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn fan_point(&self, index: usize, width: f32, height: f32, titlebar: Pixels) -> Point<Pixels> {
        let (x, y, w, h) = card_rect(width, height, index);
        point(px(x + w * 0.5), titlebar + px(y + h * 0.5))
    }

    fn target(&self)->Option<Tab> {
        ORDER.iter().enumerate().find_map(|(i,&tab)|{
            (tab.available() && self.tabs[i].get().is_some_and(|b|b.contains(&self.point))).then_some(tab)
        })
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn tab_center(&self,tab:Tab)->Point<Pixels> {
        self.tabs[ORDER.iter().position(|t|t==&tab).unwrap()].get().unwrap().center()
    }

    fn eligible(&self)->Option<Tab> {
        self.target().filter(|t| t.slot().is_some() || (*t == Tab::Folder && self.start.is_none()))
    }

    fn destination(&self,current:Tab,titlebar:Pixels)->Option<Tab> {
        // A header gap, shortcut or non-file tab is never an implicit drop
        // onto the queue that happens to be visible underneath it.
        if self.point.y < titlebar { return None; }
        if self.point.y - titlebar < px(workspace_header_height()) { self.eligible() } else { Some(current) }
    }

    fn arm(&mut self,current:Tab,now:Instant)->Option<u64> {
        let target=self.eligible();
        if self.hovering==target {return None;}
        self.hovering=target;
        self.epoch=self.epoch.wrapping_add(1);
        self.deadline=target.filter(|&t|t!=current).map(|_|now+HOVER);
        self.deadline.map(|_|self.epoch)
    }

    fn due(&mut self,epoch:u64,now:Instant,allowed:bool)->Option<Tab> {
        if self.epoch!=epoch || now<self.deadline? {return None;}
        self.deadline=None;
        self.hovering.filter(|t|allowed && self.eligible()==Some(*t))
    }

    fn reset(&mut self) {
        self.selection = None;
        self.card = None;
        self.start=None;
        self.external=false;
        self.cover_images = None;
        self.draft=None;
        self.external_paths = None;
        self.hovering=None;
        self.deadline=None;
        self.epoch=self.epoch.wrapping_add(1);
    }

    fn card_at(&self,width:f32,height:f32,titlebar:Pixels)->Option<Tab> {
        let (x,y)=(f32::from(self.point.x),f32::from(self.point.y-titlebar));
        fan::hit(width, height, x, y, self.card).map(|i| TARGETS[i])
    }
}

impl Desk {
    pub(super) fn dragging_over_tab(&self, tab: Tab) -> bool {
        self.work.transfer.hovering == Some(tab)
    }

    pub(super) fn tab_target(&self,item:Div,tab:Tab,i:usize,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let cell=self.work.transfer.tabs[i].clone();
        let badge=canvas(move |b,_,_|cell.set(Some(b)),|_,_,_,_|{}).absolute().size_full();
        let item=item.child(badge).when(self.dragging_over_tab(tab),|e|e.child(
            div().absolute().inset_0().rounded(c.round(8.)).border_1().border_color(rgb(c.accent))));
        click(item,("tabs",i),cx,move |s,w,cx|s.open_workspace_tab(tab,w,cx))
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

    pub(crate) fn work_target_paths(&self, target: Entry, single: bool) -> Vec<PathBuf> {
        if !self.lib.local { return vec![]; }
        if !single && self.browser.route != Route::Dashboard && self.browser.selection.indices.iter().any(|&i| {
            self.browser.entries.get(i).is_some_and(|&v| v == target || matches!(target, Entry::Book(id) if v.book(&self.lib) == Some(id)))
        }) { return self.selected_work_paths(None); }
        match target {
            Entry::Folder(id) => self.lib.folders.get(id).map(|f| f.path.clone()).into_iter().collect(),
            Entry::Book(id) => self.lib.path(id).into_iter().collect(),
            _ => vec![],
        }
    }

    pub(crate) fn work_destinations(&self, target: Entry, single: bool, items: &mut crate::popup::ContextItems<'_, '_>) {
        for (i, tab) in TARGETS.into_iter().enumerate() {
            let name = tab.caption();
            items.command(("task-send", i), ("", name, ["F1", "F2", "F3"][i]), true, false, move |s, w, cx| {
                let paths = s.work_target_paths(target, single);
                s.receive_work(tab, paths, false, w, cx);
            });
        }
    }

    pub(crate) fn shelf_draggable(&self, i: usize) -> bool {
        self.lib.local && matches!(self.browser.entries.get(i), Some(Entry::Book(_) | Entry::Note(_) | Entry::Folder(_)))
    }

    // Child handles see the press first. Let it bubble to the item so a click
    // on the same cover or title still selects or opens the file.
    pub(crate) fn arm_file_handle(&mut self, i: usize, e: &MouseDownEvent) {
        self.work.transfer.start = Some((e.position, i));
    }

    pub fn begin_lift(&mut self, i: usize, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let draggable = self.shelf_draggable(i);
        let tr = &mut self.work.transfer;
        tr.moved = false;
        let handle = tr.start.take() == Some((e.position, i));
        let m = e.modifiers;
        if !(m.control || m.platform || m.shift)
            && (handle || self.browser.selection.indices.contains(&i))
            && draggable
        {
            tr.start = Some((e.position, i));
        } else {
            self.start_area(e, true, w, cx);
        }
    }

    pub fn lifting(&self)->bool {
        let tr=&self.work.transfer;
        tr.start.is_some() || tr.area.is_some() || tr.external
    }

    pub fn dragged_item(&self)->bool {self.work.transfer.moved}

    fn schedule_hover(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let Some(epoch)=self.work.transfer.arm(self.work.tab,Instant::now()) else {return;};
        cx.spawn_in(w,async move |view,cx|{
            cx.background_executor().timer(HOVER).await;
            let _=view.update_in(cx,|s,w,cx|{
                let allowed=s.menu==Menu::None && !s.transfer_locked()
                    && (!s.work.transfer.external || cx.has_active_drag());
                if let Some(tab)=s.work.transfer.due(epoch,Instant::now(),allowed) {
                    s.select_tab(tab,w,cx);
                }
            });
        }).detach();
    }

    pub(super) fn transfer_locked(&self)->bool {
        self.work_busy() || self.saving_catalog || self.pending || self.find.index.busy()
            || self.exit.active() || self.direct_overlay_open() || self.splash.is_some()
    }

    pub(super) fn registered_asset_move(&mut self,pos:Point<Pixels>,cx:&mut Context<Self>) {
        let tr=&mut self.work.transfer;
        tr.point=pos;
        tr.draft=Some(DraftDrop::Registered);
        cx.notify();
    }

    pub(crate) fn file_drop_events(&self, root: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        // Drop sessions can change before the next frame. Clear the cached
        // paths even when a pinned row hides the root from on_file_drop_exit.
        let end = cx.listener(|s, _: &FileDropEvent, _, cx| {
            if s.work.transfer.external_paths.is_some() {
                s.work.transfer.reset();
                cx.notify();
            }
        });
        root.on_drag_move::<ExternalPaths>(cx.listener(Self::external_moved))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| s.external_drop(paths.paths(), w, cx)))
            .child(canvas(|_, _, _| (), move |_, _, w, _| {
                w.on_mouse_event(move |e, phase, w, cx| {
                    if phase == DispatchPhase::Capture && matches!(e, FileDropEvent::Exited | FileDropEvent::Ended) {
                        end(e, w, cx);
                    }
                });
            }).absolute().size_0())
    }

    fn external_moved(&mut self,e:&DragMoveEvent<ExternalPaths>,w:&mut Window,cx:&mut Context<Self>) {
        // A sticky table cell can occlude the root hitbox, just like keyboard
        // input can suppress its hover. GPUI then skips the root on_drop and
        // routes an in-window file release to on_mouse_up_out instead.
        self.work.transfer.external_paths.get_or_insert_with(|| e.drag(cx).clone());
        if self.menu!=Menu::None || self.transfer_locked() {return;}
        let tr=&mut self.work.transfer;
        tr.point=e.event.position;
        tr.external=true;
        if self.work.tab == Tab::Tools && self.work.tools.current == tools::Tool::Cover {
            tr.cover_images.get_or_insert_with(|| {
                let paths = e.drag(cx).paths();
                !paths.is_empty() && paths.iter().all(|p| images::supported(&intake::filename(p)))
            });
        }
        tr.draft=if self.work.tab==Tab::Tools && self.work.tools.current==tools::Tool::Writer {
            Some(Self::draft_drop_kind(e.drag(cx).paths()))
        } else {None};
        self.schedule_hover(w,cx);
        cx.notify();
    }

    pub(crate) fn release_outside(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>){
        // A sticky organizer heading can move under the pointer while the user scrolls a selection.
        if self.organizer_release(cx) { return; }
        // A popup occludes the workspace hitbox. A drag inside it still needs
        // its final pointer position, even if the release lands over another control.
        if matches!(self.drag, Some(Drag::Shortcut { .. } | Drag::LayoutColumn { .. } | Drag::RenameWidth(..)
            | Drag::AuthorBiography(..) | Drag::PreferenceRules(..) | Drag::MetadataField(..))) {
            self.end_drag(e, w, cx);
            return;
        }
        let p=e.position;
        let viewport=w.viewport_size();
        let inside = p.x>=px(0.) && p.y>=self.titlebar && p.x<viewport.width && p.y<viewport.height;
        if inside && cx.has_active_drag()
            && let Some(paths) = self.work.transfer.external_paths.take()
        {
            cx.stop_active_drag(w);
            cx.stop_propagation();
            self.external_drop(paths.paths(),w,cx);
            return;
        }
        if inside && self.work.transfer.selection.is_some() && self.end_lift(e,w,cx) {
            cx.stop_propagation();
            return;
        }
        if matches!(self.drag, Some(Drag::AppearanceSlider(..))) { self.flush_appearance(w, cx); }
        self.drag=None;
        self.cancel_lift(w,cx);
        cx.notify();
    }

    pub fn external_drop(&mut self,paths:&[PathBuf],w:&mut Window,cx:&mut Context<Self>) {
        let tr=&mut self.work.transfer;
        tr.point=w.mouse_position();
        let target=tr.destination(self.work.tab, self.titlebar);
        let y=f32::from(tr.point.y - self.titlebar);
        tr.reset();
        let (top, height) = self.drop_area();
        #[cfg(feature="visual-checks")]
        {
            self.work.transfer.deliveries=(self.work.transfer.deliveries.0+1,target.map(Tab::id),self.transfer_locked());
        }
        cx.notify();
        if y < 0. { return; }
        if self.menu==Menu::None && self.work.tab==Tab::Tools && target==Some(Tab::Tools)
            && self.work.job.as_ref().is_some_and(|j|j.accepts_more) && !self.exit.active() && !self.direct_overlay_open() {
            self.active_tool_files(paths.to_vec(),replace(Tab::Tools, y, top, height),w,cx);
            return;
        }
        if self.menu == Menu::Preferences {
            if !self.transfer_locked() { self.drop_preference_media(paths, w.mouse_position(), cx); }
            return;
        }
        if self.transfer_locked() || self.drop_writer_text(paths,w,cx) {return;}
        if let Menu::AuthorEdit(_)=self.menu {self.author_drop(paths,cx);return;}
        if self.menu!=Menu::None {return;}
        match target {
            Some(Tab::Folder)=>{
                self.return_folder(w,cx);
                self.dropped_books(paths.to_vec(),w,cx);
            }
            Some(tab) if tab.slot().is_some()=>{
                self.drop_task_paths(tab, paths.to_vec(), (y >= workspace_header_height()).then_some(y), w, cx);
            }
            _=>{}
        }
    }

    // Tab and card drops append directly. A drop inside the visible workspace
    // also uses its replace zone and, for metadata, the file/folder prompt.
    fn drop_task_paths(&mut self, tab: Tab, paths: Vec<PathBuf>, body_y: Option<f32>, w: &mut Window, cx: &mut Context<Self>) {
        let replace = body_y.is_some_and(|y| {
            let (top, height) = self.drop_area();
            replace(tab, y, top, height)
        });
        if tab == Tab::Metadata && body_y.is_some() {
            self.metadata_drop(paths, replace, w, cx);
            return;
        }
        if tab == Tab::Tools {
            let accepts = match self.work.tools.current {
                tools::Tool::Home => false,
                tools::Tool::Writer => body_y.is_some(),
                tools::Tool::Cleaner => body_y.is_some() || paths.iter().any(|p| intake::ext(p) == "txt"),
                _ => true,
            };
            if !accepts {
                self.select_tab(tab, w, cx);
                return;
            }
        }
        self.receive_work(tab, paths, replace, w, cx);
    }

    pub(super) fn drop_boundary(&self, bar: Div) -> Div {
        let bounds = match self.work.tab {
            Tab::Metadata => self.work.transfer.metadata_toolbar.clone(),
            Tab::Tools => self.work.transfer.file_toolbar.clone(),
            _ => return bar,
        };
        bar.relative().child(canvas(move |r, _, _| bounds.set(Some(r)), |_, _, _, _| {})
            .absolute().top_0().left_0().size_full())
    }

    // Use the same painted bounds for the preview and the eventual drop.
    // Archive queues scroll independently between two fixed action bars.
    pub(super) fn drop_area(&self) -> (f32, f32) {
        let top = workspace_header_height();
        let bottom = (self.height - self.footer_height()).max(top);
        let tr = &self.work.transfer;
        let toolbar = match self.work.tab {
            Tab::Organizer | Tab::Renamer => {
                let slot = usize::from(self.work.tab == Tab::Renamer);
                let view = self.work.queues[slot].viewport.bounds();
                let y = f32::from(view.top() - self.titlebar).clamp(top, bottom);
                let end = f32::from(view.bottom() - self.titlebar).clamp(y, bottom);
                return (y, end - y);
            }
            Tab::Metadata => tr.metadata_toolbar.get(),
            Tab::Tools if self.work.tools.current != tools::Tool::Cleaner => tr.file_toolbar.get(),
            _ => None,
        };
        let top = toolbar.map(|r| f32::from(r.bottom() - self.titlebar)).unwrap_or(top).clamp(top, bottom);
        (top, bottom - top)
    }

    pub fn pointer_motion(&mut self,e:&MouseMoveEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let locked=self.transfer_locked();
        let tr=&mut self.work.transfer;
        tr.point=e.position;
        if tr.start.is_none() && tr.area.is_none() {return false;}
        if e.pressed_button!=Some(MouseButton::Left) || self.menu!=Menu::None || locked {
            self.cancel_lift(w,cx);
            return true;
        }
        if tr.area.is_some() {self.move_area(w,cx);return true;}
        if let Some((start,i))=tr.start && !tr.moved {
            if f32::from(e.position.x-start.x).abs().max(f32::from(e.position.y-start.y).abs())<=3. {return true;}
            tr.moved=true;
            let paths=self.selected_work_paths(Some(i));
            if paths.is_empty() {self.cancel_lift(w,cx);return true;}
            self.work.transfer.selection = Some(fan::Selection::new(paths, |path| self.lib.directory(path).is_some()));
        }
        let tr = &mut self.work.transfer;
        tr.card = tr.card_at(self.width, self.height, self.titlebar).and_then(Tab::slot)
            .filter(|&i| tr.selection.as_ref().is_some_and(|selection| selection.counts[i] > 0));
        self.schedule_hover(w,cx);
        cx.notify();
        true
    }

    pub fn end_lift(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let tr=&mut self.work.transfer;
        if tr.area.is_some() {return self.end_area(e.position,cx);}
        if tr.start.take().is_none() {return false;}
        if !tr.moved {return false;}
        tr.point=e.position;
        let card = tr.card_at(self.width, self.height, self.titlebar);
        let paths = tr.selection.take().map(|selection| selection.take(card)).unwrap_or_default();
        let direct = tr.target().or(card);
        tr.reset();
        if self.menu!=Menu::None || self.transfer_locked() || paths.is_empty() {cx.notify();return true;}
        if let Some(tab) = direct {
            if tab.slot().is_some() { self.drop_task_paths(tab, paths, None, w, cx); }
        } else if self.work.tab.slot().is_some() {
            let (x,y)=(f32::from(e.position.x),f32::from(e.position.y-self.titlebar));
            let (top, height) = self.drop_area();
            if x>=0. && x<self.width && (top..top + height).contains(&y) {
                self.drop_task_paths(self.work.tab, paths, Some(y), w, cx);
            }
        }
        cx.notify();
        true
    }

    pub fn cancel_lift(&mut self,_w:&mut Window,cx:&mut Context<Self>)->bool {
        let tr=&mut self.work.transfer;
        let started=tr.start.is_some();
        let active=started || tr.area.is_some() || tr.external;
        if tr.area.take().is_some() { tr.moved = true; }
        tr.reset();
        if active {cx.notify();}
        active
    }

    #[cfg(feature = "visual-checks")]
    pub(crate) fn drag_cards_moving(&self) -> bool {
        self.work.transfer.visual.as_ref().is_some_and(|visual| visual.moving())
    }

    pub fn transfer_layer(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.menu!=Menu::MetadataScope {self.work.incoming=None;}
        let tr=&mut self.work.transfer;
        if (tr.external_paths.is_some() || tr.draft.is_some()) && !cx.has_active_drag() {tr.reset();}
        if tr.selection.is_none() && let Some(mut visual) = tr.visual.take() {
            visual.release(w, cx);
        }
        if tr.area.is_some() {return self.area_layer();}
        if let Some(draft)=tr.draft && self.work.tab==Tab::Tools && self.work.tools.current==tools::Tool::Writer {
            let pos=tr.point;
            return self.draft_drop_guide(draft,pos,cx);
        }
        if tr.external {
            let y = f32::from(tr.point.y - self.titlebar);
            return self.external_overlay(y, cx);
        }
        let selection = tr.selection.as_ref()?;
        let visual = tr.visual.get_or_insert_with(Default::default);
        // Follow a shelf drag across pinned rows that hide the window's hover hitbox.
        Some(visual.render(selection, tr.card, self.c, [self.width, self.height], w, cx)
            .on_mouse_move(cx.listener(|s, e, w, cx| {
                if s.pointer_motion(e, w, cx) { cx.stop_propagation(); }
            })))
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
    use super::{Bounds,Duration,Instant,HOVER,ORDER,TARGETS,Tab,Transfer,card_rect,point,px,replace,size};

    fn fixture()->Transfer {
        let tr=Transfer::default();
        for (i,cell) in tr.tabs.iter().enumerate(){
            cell.set(Some(Bounds::new(point(px(i as f32*60.),px(0.)),size(px(55.),px(56.)))));
        }
        tr
    }

    #[test]
    fn hover_uses_one_deadline_per_target_and_aborts_on_lock_or_exit(){
        let mut tr=fixture();
        let start=Instant::now();
        tr.point=point(px(75.),px(30.));
        let first=tr.arm(Tab::Folder,start).unwrap();
        let just_before=start+Duration::from_millis(349);
        assert!(tr.arm(Tab::Folder,just_before).is_none());
        assert!(tr.due(first,just_before,true).is_none());
        tr.point.x=px(135.);
        let second=tr.arm(Tab::Folder,just_before).unwrap();
        assert!(tr.due(first,start+HOVER,true).is_none());
        assert_eq!(tr.due(second,just_before+HOVER,true),Some(Tab::Renamer));
        assert!(tr.due(second,just_before+HOVER,true).is_none());
        tr.reset();
        let delayed=tr.arm(Tab::Folder,start).unwrap();
        assert!(tr.due(delayed,start+HOVER,false).is_none());
        assert!(tr.due(delayed,start+HOVER,true).is_none());
        tr.reset();
        let ended=tr.arm(Tab::Folder,start).unwrap();
        tr.reset();
        assert!(tr.due(ended,start+HOVER,true).is_none());
    }

    #[test]
    fn header_rejects_gaps_and_non_file_tabs_without_falling_through(){
        let mut tr=fixture();
        for (i,tab) in ORDER.into_iter().enumerate(){
            tr.point=point(px(i as f32*60.+17.),px(30.));
            let expected=(i<=4).then_some(tab);
            assert_eq!(tr.destination(Tab::Organizer,px(0.)),expected);
            assert_eq!(tr.arm(Tab::Sharing,Instant::now()).is_some(),expected.is_some());
            tr.point.x+=px(40.);
            assert!(tr.destination(Tab::Organizer,px(0.)).is_none());
            assert!(tr.arm(Tab::Sharing,Instant::now()).is_none());
        }
        tr.point.y=px(109.);
        assert_eq!(tr.destination(Tab::Organizer,px(0.)),Some(Tab::Organizer));
    }

    #[test]
    fn titlebar_and_shifted_header_gaps_do_not_accept_files() {
        let mut tr = fixture();
        let top = px(crate::titlebar::HEIGHT);
        tr.point = point(px(15.), top - px(1.));
        assert!(tr.destination(Tab::Organizer, top).is_none());
        tr.point = point(px(57.), top + px(crate::style::workspace_header_height() - 1.));
        assert!(tr.destination(Tab::Organizer, top).is_none());
        tr.point.y += px(1.);
        assert_eq!(tr.destination(Tab::Organizer, top), Some(Tab::Organizer));
        let (x, y, w, h) = card_rect(1280., 720., 1);
        tr.point = point(px(x + w * 0.5), top + px(y + h - 1.));
        assert_eq!(tr.card_at(1280., 720., top), Some(TARGETS[1]));
    }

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
