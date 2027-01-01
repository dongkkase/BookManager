use super::*;

impl Panel {
    pub(in crate::preferences) fn folder_stop(&self, action: PrefAction) -> bool {
        match action {
            PrefAction::Folder(Action::Browse) => self.has_folders(),
            PrefAction::Folder(Action::Refresh) => self.folders.as_ref().is_some_and(|s| !s.saved.is_empty()),
            _ => true,
        }
    }

    pub(in crate::preferences) fn folder_tab(&mut self,reverse:bool)->bool {
        if !self.editing_folders() {return false;}
        let browse=self.folder_cursor();
        let setup=self.guiding_library();
        let after = if !setup {
            Focus::Body(if self.folder_stop(PrefAction::Folder(Action::Refresh)) { 2 } else { 3 })
        }
            else if self.folder_inputs().is_some() { Focus::FolderClose }
            else { Focus::Close };
        if !browse && self.focus!=if reverse {after}else{Focus::Body(0)} {return false;}
        let state=self.folders.as_mut().unwrap();
        let current=browse.then_some((state.cursor,state.part));
        let Some((index,part))=order::tab(&state.rows,current,reverse,!setup) else {return false;};
        self.focus=Focus::Body(1);
        state.cursor=index;
        state.part=part;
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
        if index != 1 && let Some(bounds)=panel.form.bounds(index) {
            crate::keyboard::reveal_navigation_above(&panel.scroll, bounds, self.folder_scroll_padding());
        }
    }

    pub(in crate::preferences) fn reveal_folder_cursor(&self,w:&mut Window,cx:&mut Context<Self>) {
        let p=&self.prefs;
        if !p.folder_cursor() || !p.keyboard_nav {return;}
        let Some(state)=p.folders.as_ref() else {return;};
        let Some((list,index))=state.cursor_target() else {return;};
        let padding = self.folder_scroll_padding();
        let outer=p.scroll.clone();
        let list=list.clone();
        let part=state.part;
        let cursor_bounds = move || list.bounds_for_item(index).map(|b| part.focus_bounds(b));
        if let Some(bounds)=cursor_bounds() {
            crate::keyboard::reveal_navigation_above(&outer, bounds, padding);
        }
        // Closing the editor can change both the item position and the scroll range.
        let entity=cx.entity();
        w.on_next_frame(move|_,cx|{
            if let Some(bounds)=cursor_bounds()
                && crate::keyboard::reveal_navigation_above(&outer, bounds, padding)!=px(0.) {
                entity.update(cx,|_,cx|cx.notify());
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
        match key {
            "escape" if state.active.is_some()=>self.dismiss_folder_editor(w,cx),
            "up" | "down" if alt && browse && matches!(state.part, Part::Group | Part::Grip) => {
                let down = key == "down";
                let whole = state.part == Part::Group;
                let cursor = state.cursor;
                if let Some(slot) = order::adjacent(&state.rows, cursor, whole, down) {
                    self.move_preference_folder(cursor, whole, slot, down, w, cx);
                    // Reordering restores focus with preventScroll. The next Tab
                    // reveals the destination after the list has settled.
                    self.prefs.keyboard_nav = true;
                }
            }
            "tab" if focused.is_some()=>{
                p.focus=Focus::FolderInput(focused.unwrap());
                self.focus.focus(w,cx);
                return false;
            }
            // The single-line fields keep focus on Enter. Tab moves to
            // the next field, while Esc closes just the editor.
            "enter" if focused.is_some() => return true,
            _ if focused.is_some() => return false,
            "up" | "down" if cfg!(target_os = "macos") && alt && browse => {
                p.page_scroll(if key == "down" { "pagedown" } else { "pageup" }, shift, w, cx);
            }
            _=>return false,
        }
        self.prefs.keyboard_nav=true;
        true
    }
}
