use super::*;

pub(super) const HEIGHT:f32=40.;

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
        tree.select(index,shift && same,add && same);
        self.focus.focus(w,cx);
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
        let last=tree.rows.len()-1;
        let a=((area.start[1]/HEIGHT) as usize).min(last);
        let b=((y/HEIGHT) as usize).min(last);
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

    fn organizer_scroll(&self) {
        let tree=&self.work.organizer.layout;
        let q=&self.work.queues[0];
        let first=(-f32::from(q.scroll.0.borrow().base_handle.offset().y)/HEIGHT) as usize;
        let index=tree.active;
        if index<=first+1 {q.scroll.scroll_to_item(index.saturating_sub(1),ScrollStrategy::Top);}
        else {q.scroll.scroll_to_item(index,ScrollStrategy::Nearest);}
    }

    pub(crate) fn organizer_key(&mut self,key:&str,cmd:bool,shift:bool,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.work.tab!=Tab::Organizer {return false;}
        if self.menu==Menu::OrgPath {
            if self.work.organizer.input.read(cx).marked_range.is_some() {return true;}
            if key=="enter" {self.apply_organizer_dir(w,cx);}
            if key=="escape" {self.menu=Menu::None;self.focus.focus(w,cx);cx.notify();}
            return true;
        }
        if self.menu==Menu::OrgConfirm && key=="enter" {self.run_organizer(w,cx);return true;}
        if self.menu!=Menu::None {return false;}
        if cmd && key=="enter" {self.confirm_organizer(w,cx);return true;}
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
            "up" if inside=>Some(index-1),
            "down" if inside=>Some((index+1).min(tree.rows.len()-1)),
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
        if let Some(next)=next {self.organizer_highlight(next,shift,false,w,cx);}
        self.organizer_scroll();
        cx.notify();
        true
    }
}
