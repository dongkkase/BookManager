use super::*;
use order::Slot;

impl Panel {
    pub(in crate::preferences) fn folder_tab(&mut self,reverse:bool)->bool {
        if !self.editing_folders() {return false;}
        let browse=self.folder_cursor();
        let setup=self.guiding_library();
        let after = if !setup { Focus::Body(2) }
            else if self.folder_inputs().is_some() { Focus::FolderClose }
            else { Focus::Close };
        if !browse && self.focus!=if reverse {after}else{Focus::Body(0)} {return false;}
        let state=self.folders.as_mut().unwrap();
        let current=browse.then_some((state.cursor,state.part));
        let Some((index,part))=order::tab(&state.rows,current,reverse,!setup) else {return false;};
        self.focus=Focus::Body(1);
        state.cursor=index;
        state.part=part;
        state.reveal();
        true
    }

    pub(in crate::preferences) fn folder_inputs(&self)->Option<&[Entity<TextInput>;2]> {
        if self.page!=2 {return None;}
        let state=self.folders.as_ref()?;
        state.active.map(|_|&state.fields)
    }
}

impl Desk {
    pub(in crate::preferences) fn scroll_folder_action(&self,index:usize) {
        let panel=&self.prefs;
        match index {
            0=>panel.scroll.scroll_to_top_of_item(0),
            1=>if let Some(state)=&panel.folders {state.reveal();},
            2=>panel.scroll.scroll_to_item(2),
            _=>panel.scroll.scroll_to_bottom(),
        }
    }

    pub(in crate::preferences) fn reveal_folder_cursor(&self,w:&mut Window,cx:&mut Context<Self>) {
        let p=&self.prefs;
        if !p.folder_cursor() || !p.keyboard_nav {return;}
        let Some(state)=p.folders.as_ref() else {return;};
        let Some(index)=state.reveal() else {return;};
        let outer=p.scroll.clone();
        let list=if state.part==Part::Preview {state.preview.clone()}else{state.list.clone()};
        // Project the selected row into the list viewport before its own
        // scroll is applied. Both scroll regions can then move in one frame.
        if let Some(mut bounds)=list.bounds_for_item(index) {
            let view=list.bounds();
            let bottom=(view.bottom()-bounds.size.height).max(view.top());
            bounds.origin.y=(bounds.top()+list.offset().y).clamp(view.top(),bottom);
            crate::keyboard::reveal(&outer,bounds);
        }
        // Opening the editor may shrink the outer viewport on the next layout.
        let entity=cx.entity();
        w.on_next_frame(move|_,cx|{
            if let Some(mut bounds)=list.bounds_for_item(index) {
                bounds.origin+=list.offset();
                if crate::keyboard::reveal(&outer,bounds)!=px(0.) {
                    entity.update(cx,|_,cx|cx.notify());
                }
            }
        });
    }

    // Let the normal input handler receive typing, IME composition and the
    // clipboard shortcuts. Only handle commands that leave or move a field.
    pub(in crate::preferences) fn folder_field(&self,w:&Window,cx:&App)->Option<usize>{
        if self.prefs.page!=2 || self.prefs.confirm_reset.is_some() {return None;}
        let state=self.prefs.folders.as_ref()?;
        state.active?;
        state.fields.iter().position(|field|field.focus_handle(cx).is_focused(w))
    }

    pub(in crate::preferences) fn preference_folder_key(&mut self,key:&str,alt:bool,shift:bool,cmd:bool,
        w:&mut Window,cx:&mut Context<Self>)->bool{
        let p=&mut self.prefs;
        if !p.editing_folders() || p.selected.is_some() {return false;}
        let browse=p.folder_cursor();
        let state=p.folders.as_mut().unwrap();
        let focused=state.fields.iter().position(|field|field.focus_handle(cx).is_focused(w));
        if let Some(i)=focused {
            if state.fields[i].read(cx).marked_range.is_some(){return false;}
            state.sync(cx);
        }
        if key=="f5" && p.error.is_some() {
            self.focus.focus(w,cx);
            self.read_preferences(cx);
            return true;
        }
        if cmd {
            if matches!(key,"s"|"enter") {self.save_preferences(w,cx);return true;}
            if matches!(key,"w"|"q") {self.close_preferences(w,cx);return true;}
            return false;
        }
        let cursor=state.cursor;
        let len=state.rows.len();
        match key {
            "escape" if state.active.is_some()=>self.dismiss_folder_editor(w,cx),
            "up"|"down" if alt && (browse || focused.is_some())=>{
                let down=key=="down";
                let whole=shift || browse && state.part==Part::Group;
                if let Some(slot)=order::adjacent(&state.rows,cursor,whole,down) {
                    self.move_preference_folder(cursor,whole,slot,down,w,cx);
                }
            }
            "tab" if focused.is_some()=>{
                p.focus=Focus::FolderInput(focused.unwrap());
                self.focus.focus(w,cx);
                return false;
            }
            "enter" if focused.is_some()=>{
                if focused==Some(1) {self.dismiss_folder_editor(w,cx);}
                else{
                    p.focus=Focus::FolderInput(1);
                    state.fields[1].focus_handle(cx).focus(w,cx);
                }
            }
            _ if focused.is_some()=>return false,
            "backspace"|"delete" if browse && len>0=>self.remove_preference_folder(cursor,w,cx),
            "up"|"down"|"home"|"end" if browse && len>0=>{
                let slot=match key {
                    "home"=>order::groups(&state.rows).first().map(|g|Slot::Entry(g.rows[0])),
                    "end"=>order::groups(&state.rows).last().and_then(|g|g.rows.last().copied().map(Slot::Entry)),
                    _=>order::adjacent(&state.rows,cursor,false,key=="down"),
                };
                if let Some(Slot::Entry(i))=slot {
                    let preview=state.part==Part::Preview;
                    if state.active.is_some(){state.select(i,w,cx);}
                    else{state.cursor=i;}
                    state.part=if preview {Part::Preview}else{Part::Name};
                    state.reveal();
                }
            }
            _=>return false,
        }
        self.prefs.keyboard_nav=true;
        true
    }
}
