use super::*;

impl Editor {
    pub(in crate::work) fn tree_focused(&self, w: &Window) -> bool { self.tree_focus.is_focused(w) }
}

#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub header: f32,
    pub root: f32,
    pub child: f32,
    pub narrow: bool,
}

impl Metrics {
    pub fn new(width: f32, height: f32) -> Self {
        let compact = width <= 1200. || height <= 810.;
        let font = interface::size(13.);
        Self {
            header: if width < interface::size(850.) { (interface::size(12.) * 2.36 + 9.).ceil().max(34.) }
                else { (interface::size(28.) + 5.).max(34.) },
            root: if compact { (font * 3.2).max(43.) } else { (font * 3.8).max(57.) },
            child: if compact { interface::size(23.).max(25.) } else { (interface::size(28.) + 2.).max(32.) },
            narrow: width <= 1100.,
        }
    }

    // Each root before the row replaces one child height. Use the existing
    // group offsets to avoid measuring the whole archive on every scroll.
    pub fn top(self, layout: &Layout, i: usize) -> f32 {
        let roots = layout.rows.get(i).map_or(layout.groups.len(), |r| r.group + usize::from(r.at.is_some()));
        i as f32 * self.child + roots as f32 * (self.root - self.child)
    }

    pub fn at(self, layout: &Layout, y: f32) -> usize {
        let group = layout.groups.partition_point(|g| self.top(layout,g.start) <= y).saturating_sub(1);
        let Some(g) = layout.groups.get(group) else { return 0; };
        let inner = y - self.top(layout,g.start) - self.root;
        if inner < 0. { return g.start; }
        (g.start + 1 + (inner / self.child) as usize).min(layout.rows.len() - 1)
    }
}

pub(super) struct Area {
    start:[f32;2],
    end:[f32;2],
    keep:HashSet<usize>,
    moved:bool,
}

impl Desk {
    pub(super) fn organizer_highlight(&mut self,index:usize,shift:bool,add:bool,w:&mut Window,cx:&mut Context<Self>) {
        let tree=&mut self.work.organizer.layout;
        let Some(row)=tree.rows.get(index) else {return;};
        let same=tree.rows[tree.active].at.is_some()==row.at.is_some();
        tree.select(index, shift && same && row.at.is_some(), add && same);
        self.work.organizer.tree_focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn organizer_start(&mut self,i:usize,e:&MouseDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        let add=e.modifiers.control || e.modifiers.platform;
        let shift=e.modifiers.shift;
        let handle=self.work.queues[0].scroll.0.borrow().base_handle.clone();
        let start=[f32::from(e.position.x-handle.bounds().origin.x),f32::from(e.position.y-handle.bounds().origin.y-handle.offset().y)];
        self.organizer_highlight(i,shift,add,w,cx);
        let state=&mut self.work.organizer;
        if state.layout.rows.get(i).is_none_or(|r|r.at.is_none()) {return;}
        if e.click_count==2 {
            state.area=None;
            self.organizer_names(w,cx);
        } else {
            let keep=if add || shift {state.layout.selected.clone()} else {HashSet::new()};
            state.area=Some(Area{start,end:start,keep,moved:false});
        }
    }

    pub(crate) fn organizer_motion(&mut self,e:&MouseMoveEvent,cx:&mut Context<Self>)->bool {
        let state=&mut self.work.organizer;
        let Some(area)=&mut state.area else {return false;};
        if e.pressed_button!=Some(MouseButton::Left) || self.menu!=Menu::None || state.layout.rows.is_empty() {
            state.area=None;
            cx.notify();
            return false;
        }
        let handle=self.work.queues[0].scroll.0.borrow().base_handle.clone();
        let bounds=handle.bounds();
        let x=f32::from(e.position.x-bounds.origin.x).clamp(0.,f32::from(bounds.size.width));
        let y=f32::from(e.position.y-bounds.origin.y);
        let end=f32::from(bounds.size.height);
        let speed=if y<0. {y.max(-30.)} else if y>end {(y-end).min(30.)} else {0.};
        let offset=(-f32::from(handle.offset().y)+speed).clamp(0.,f32::from(handle.max_offset().y).max(0.));
        let y=y.clamp(0.,end)+offset;
        if !area.moved && (x-area.start[0]).abs().max((y-area.start[1]).abs())<4. {return true;}
        if speed!=0. {handle.set_offset(point(px(0.),px(-offset)));}
        area.end=[x,y];
        area.moved=true;
        let tree=&mut state.layout;
        let metrics = Metrics::new(self.width,self.height);
        let a = metrics.at(tree,area.start[1]);
        let b = metrics.at(tree,y);
        tree.selected.clone_from(&area.keep);
        tree.selected.extend((a.min(b)..=a.max(b)).filter(|&i|tree.rows[i].at.is_some()));
        tree.active=if tree.rows[b].at.is_some() {b} else {a};
        cx.notify();
        true
    }

    pub(crate) fn organizer_release(&mut self,cx:&mut Context<Self>)->bool {
        let moved=self.work.organizer.area.take().is_some_and(|v|v.moved);
        if moved {cx.notify();}
        moved
    }

    pub(super) fn organizer_area(&self)->Option<Div> {
        let a=self.work.organizer.area.as_ref().filter(|a|a.moved)?;
        let handle=self.work.queues[0].scroll.0.borrow().base_handle.clone();
        let offset=f32::from(handle.offset().y);
        let top=(a.start[1].min(a.end[1])+offset).max(0.);
        let bottom=(a.start[1].max(a.end[1])+offset).min(f32::from(handle.bounds().size.height));
        Some(div().absolute().left(px(a.start[0].min(a.end[0]))).top(px(top))
            .w(px((a.start[0]-a.end[0]).abs().max(1.))).h(px((bottom-top).max(1.)))
            .bg(rgba((self.c.accent<<8)|0x19)).border_1().border_color(rgb(self.c.accent)).rounded(px(3.)))
    }

    pub(super) fn organizer_remove(&mut self,group:Option<usize>,cx:&mut Context<Self>) {
        let tree=&mut self.work.organizer.layout;
        if group.is_none() && tree.selected.iter().any(|&i|tree.rows[i].at.is_some()) {return;}
        let targets=if let Some(g)=group {tree.groups[g].files.iter().copied().collect()} else {tree.selected_files()};
        if targets.is_empty() { return; }
        let q=&mut self.work.queues[0];
        let mut n=0;
        q.files.retain(|_|{n+=1;!targets.contains(&(n-1))});
        q.checked=q.files.iter().filter(|f|f.checked).count();
        q.active=(!q.files.is_empty()).then_some(0);
        q.revision+=1;
        tree.invalid=true;
        cx.notify();
    }

    pub(super) fn organizer_select_group(&mut self,g:usize) {
        let tree=&self.work.organizer.layout;
        let files=&tree.groups[g].files;
        let q=&mut self.work.queues[0];
        let check=files.iter().any(|&i|!q.files[i].checked);
        for &i in files {
            if q.files[i].checked!=check {q.toggle(i);}
        }
    }

    pub(super) fn organizer_scroll(&self) {
        keyboard::reveal(&self.work.queues[0].viewport, self.archive_scroll(19).bounds());
        let tree = &self.work.organizer.layout;
        let scroll = &self.work.queues[0].scroll.0.borrow().base_handle;
        let m = Metrics::new(self.width,self.height);
        let offset = -f32::from(scroll.offset().y);
        let height = f32::from(scroll.bounds().size.height);
        let i = tree.active;
        let top = m.top(tree,i);
        let bottom = m.top(tree,i+1);
        let inset = if tree.rows.get(i).is_some_and(|r|r.at.is_some()) { m.root } else { 0. };
        let new = if top < offset + inset { top - inset } else { (bottom - height).max(offset) };
        let end = (m.top(tree,tree.rows.len()) - height).max(0.);
        scroll.set_offset(point(px(0.),px(-new.clamp(0.,end))));
    }

    pub(crate) fn organizer_key(&mut self,key:&str,cmd:bool,shift:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.work.tab!=Tab::Organizer {return false;}
        let state = &self.work.organizer;
        if state.path_edit.is_some() && state.input.focus_handle(cx).is_focused(w) {
            if state.input.read(cx).marked_range.is_none() && matches!(key, "enter" | "escape") {
                state.tree_focus.focus(w,cx);
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            return true;
        }
        if self.menu!=Menu::None {return false;}
        if self.keys.focused(w) { return true; }
        if cmd && key=="enter" {return true;}
        let tree=&mut self.work.organizer.layout;
        let index=tree.active;
        let Some(&row)=tree.rows.get(index) else {return false;};
        let g=row.group;
        let last=tree.groups.len()-1;
        let inside=row.at.is_some();
        let next=match key {
            "a" if cmd=>{
                tree.selected=tree.groups.iter().map(|v|v.start).collect();
                tree.active=tree.groups[last].start;
                tree.anchor=0;
                None
            }
            "left"|"right" if tree.selected.is_empty() || inside => return true,
            "left"|"right"=>{
                let mut groups=tree.selected.iter().map(|&i|tree.rows[i].group).collect::<HashSet<_>>();
                groups.insert(g);
                for &i in &groups {
                    let id=&tree.groups[i].id;
                    if key=="left" {tree.collapsed.insert(id.clone());} else {tree.collapsed.remove(id);}
                }
                tree.build_rows(Some(g));
                tree.selected=groups.iter().map(|&i|tree.groups[i].start).collect();
                None
            }
            "home"=>Some(0),
            "end"=>Some(tree.groups[last].start),
            "up" | "down" if tree.selected.is_empty() || inside => Some(0),
            "up"=>Some(tree.groups[g.saturating_sub(1)].start),
            "down"=>Some(tree.groups[(g+1).min(last)].start),
            "pageup"=>Some(index.saturating_sub(10)),
            "pagedown"=>Some((index+10).min(tree.rows.len()-1)),
            "r" if shift && inside=>{self.organizer_names(w,cx);return true;}
            "enter" if inside=>{self.organizer_names(w,cx);return true;}
            "enter"=>{tree.expand(Some(g),tree.collapsed.contains(&tree.groups[g].id));None}
            "space"=>{
                if let Some((i,_))=row.at {self.work.queues[0].toggle(i);} else {self.organizer_select_group(g);}
                cx.notify();
                return true;
            }
            "escape"=>Some(tree.groups[g].start),
            "delete"|"backspace"=>{self.organizer_remove(None,cx);return true;}
            _=>return false,
        };
        if let Some(next)=next {self.organizer_highlight(next,false,false,w,cx);}
        self.organizer_scroll();
        cx.notify();
        true
    }
}
