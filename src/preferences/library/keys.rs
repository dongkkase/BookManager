use super::*;
use order::Slot;

impl Desk {
    pub(in crate::preferences) fn scroll_folder_action(&self,index:usize) {
        let panel=&self.prefs;
        match index {
            0=>panel.scroll.scroll_to_top_of_item(0),
            1=>if let Some(state)=&panel.folders {state.reveal();},
            2=>panel.scroll.scroll_to_item(1),
            _=>panel.scroll.scroll_to_bottom(),
        }
    }

    pub(in crate::preferences) fn reveal_folder_cursor(&self,w:&mut Window,cx:&mut Context<Self>) {
        let p=&self.prefs;
        if !p.folder_cursor() || !p.keyboard_nav {return;}
        let Some(state)=p.folders.as_ref() else {return;};
        let Some(index)=state.reveal() else {return;};
        let outer=p.scroll.clone();
        let list=state.list.clone();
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
                if let Some(slot)=order::adjacent(&state.rows,cursor,shift,down) {
                    self.move_preference_folder(cursor,shift,slot,down,w,cx);
                }
            }
            "tab"|"enter" if focused.is_some()=>{
                let field=focused.unwrap();
                if key=="enter" && field==1 {self.dismiss_folder_editor(w,cx);}
                else if shift && field==0 {
                    p.focus=Focus::Body(1);
                    self.focus.focus(w,cx);
                }else if !shift && field==1 {
                    p.focus=Focus::Body(2);
                    self.focus.focus(w,cx);
                    self.scroll_folder_action(2);
                }else{state.fields[1-field].focus_handle(cx).focus(w,cx);}
            }
            _ if focused.is_some()=>return false,
            "tab" if !shift && browse && state.active.is_some()=>state.fields[0].focus_handle(cx).focus(w,cx),
            "tab" if shift && p.focus==Focus::Body(2) && state.active.is_some()=>state.fields[1].focus_handle(cx).focus(w,cx),
            "backspace"|"delete" if browse && len>0=>self.remove_preference_folder(cursor,w,cx),
            "up"|"down"|"home"|"end" if browse && len>0=>{
                let slot=match key {
                    "home"=>order::groups(&state.rows).first().map(|g|Slot::Entry(g.rows[0])),
                    "end"=>order::groups(&state.rows).last().and_then(|g|g.rows.last().copied().map(Slot::Entry)),
                    _=>order::adjacent(&state.rows,cursor,false,key=="down"),
                };
                if let Some(Slot::Entry(i))=slot {
                    if state.active.is_some(){state.select(i,w,cx);}
                    else{state.cursor=i;state.reveal();}
                }
            }
            _=>return false,
        }
        self.prefs.keyboard_nav=true;
        true
    }
}
