use super::*;

impl Panel {
    fn choice_key(&mut self, list: List, i: usize, key: &str) -> Option<usize> {
        let open = self.selected.is_some();
        let size = self.titles(list).len();
        if size == 0 { return None; }
        // On macOS a collapsed select leaves Home/End and page keys to the
        // scrolling pane. Opening it replaces native select key handling.
        if key.chars().count() != 1 {
            if !open && cfg!(target_os = "macos") { return None; }
            let next = match key {
                "down" => (i + 1).min(size - 1),
                "up" => i.saturating_sub(1),
                "right" if !open => (i + 1).min(size - 1),
                "left" if !open => i.saturating_sub(1),
                "pagedown" => (i + 8).min(size - 1),
                "pageup" => i.saturating_sub(8),
                "home" => 0,
                "end" => size - 1,
                _ => return None,
            };
            if !open { self.typeahead = None; }
            return Some(next);
        }
        let now = std::time::Instant::now();
        let timeout = if open { 800 } else { 1000 };
        let mut prefix = self.typeahead.take().filter(|(at, _)| now.duration_since(*at).as_millis() < timeout)
            .map(|(_, word)| word).unwrap_or_default();
        let key = key.to_lowercase();
        if open || prefix != key { prefix.push_str(&key); }
        let first = if open { 0 } else if prefix == key { i + 1 } else { i };
        let values = self.titles(list);
        let found = (0..size).map(|offset| (first + offset) % size)
            .find(|n| list.display(*n, values[*n]).to_lowercase().starts_with(&prefix));
        self.typeahead = Some((now, prefix));
        found
    }

    pub(super) fn page_scroll(&self, key: &str, shift: bool, w: &Window, cx: &mut App) {
        crate::style::scroll::vertical(&self.scroll, crate::style::scroll::page_key(key, shift), w, cx);
    }

    pub(super) fn reveal_page(&self, w: &Window, cx: &mut App) {
        let list = &self.navigation;
        // Focus moves while the old list is still mounted. The expanded API
        // section is one extra child, before the speech and privacy pages.
        let expanded = list.bounds_for_item(PAGES.len()).is_some();
        let index = self.page + usize::from(self.page > 4 && expanded);
        if let Some(mut row) = list.bounds_for_item(index)
            && list.bounds().size.height > px(0.) && list.max_offset().x == px(0.) {
            let before = list.offset();
            row.origin += before;
            keyboard::reveal_navigation(list, row);
            crate::style::scroll::reveal(list, before, w, cx);
        } else {
            crate::style::scroll::reveal_item(list, self.page, w, cx);
        }
    }

    pub(super) fn reveal_navigation(&self, compact: bool, section_changed: bool, w: &Window, cx: &mut App) {
        match self.focus {
            Focus::Pages => self.reveal_page(w, cx),
            Focus::Sections=>{
                // The compact layout uses a second horizontal scroll region.
                if compact {
                    crate::style::scroll::reveal_item(&self.subnavigation, self.section, w, cx);
                } else if let Some(mut target) = self.subnavigation.bounds_for_item(self.section) {
                    let list = &self.navigation;
                    let before = list.offset();
                    keyboard::reveal_navigation(list, target);
                    // Tab reveals the focused control. Only a section change
                    // also scrolls its parent tab into view.
                    if section_changed && let Some(mut parent) = list.bounds_for_item(self.page) {
                        parent.origin += list.offset();
                        keyboard::reveal_nearest(list, parent, px(0.));
                        target.origin += list.offset() - before;
                        keyboard::reveal_nearest(list, target, px(0.));
                    }
                    crate::style::scroll::reveal(list, before, w, cx);
                }
            }
            _=>{}
        }
    }
}

impl Desk {
    fn reveal_preference(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>){
        let mut outer=index;
        let actions=self.prefs.actions();
        let action=actions.get(index).copied();
        match action {
            Some(PrefAction::Service(services::Action::Remove(group,item)))=>{
                crate::controls::exclusions::reveal_remove(&self.prefs.form.terms[group], item, w, cx);
                let edit=PrefAction::Service(services::Action::Edit(group+3));
                outer=actions.iter().position(|v|*v==edit).unwrap_or(index);
            }
            Some(PrefAction::Service(services::Action::Edit(i))) if i>=3=>{
                crate::controls::exclusions::reveal_editor(&self.prefs.form.terms[i-3], w, cx);
            }
            _=>{}
        }
        let before = self.prefs.scroll.offset();
        self.scroll_preference(outer);
        crate::style::scroll::reveal(&self.prefs.scroll, before, w, cx);
        match action {
            Some(PrefAction::Service(action @ services::Action::Edit(_)))=>self.service_action(action,w,cx),
            Some(PrefAction::ViewerPath(i))=>if let Some(fields)=&self.prefs.viewer_fields {
                fields[i].focus_handle(cx).focus(w,cx);
                fields[i].update(cx, |input, cx| input.highlight_all(w, cx));
            },
            Some(PrefAction::Credential(slot))=>self.credential_action(PrefAction::Credential(slot),slot,w,cx),
            _=>{}
        }
    }

    pub(crate) fn preference_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>){
        let k=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        if event.prefer_character_input {return;}
        if self.prefs.selected.is_some() && mods.alt && k == "up" {
            self.prefs.selected = None;
            self.prefs.typeahead = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.prefs.active_viewer_path(w,cx).is_some() &&
            !matches!(k,"tab"|"escape"|"f5") && !((mods.control || mods.platform) && matches!(k,"w"|"q"|"s"|"enter")) {
            if !mods.modified() && matches!(k, "up" | "down" | "pageup" | "pagedown" | "home" | "end") {
                self.prefs.page_scroll(k, false, w, cx);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if let Some(slot)=self.prefs.focused_credential(w,cx) {
            if self.credential_key(slot,k,mods.shift,mods.platform||mods.control,w,cx) {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if self.service_editor_focused(w,cx) {
            if self.service_field_key(k,mods.shift,mods.platform||mods.control,w,cx) {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if !self.preference_folder_key(k,mods.alt,mods.shift,mods.platform||mods.control,w,cx) {
            if self.folder_field(w,cx).is_some() {return;}
            self.preference_command(k,mods.shift,mods.platform||mods.control,w,cx);
        }
        if k == "tab" { self.reveal_folder_cursor(w, cx); }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn preference_command(&mut self,k:&str,shift:bool,cmd:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.question.is_some() || self.prefs.guiding_library() && self.prefs.saving {return;}
        if let Some(yes) = self.prefs.restart_choice {
            match k {
                "escape" => self.answer_restart(false, w, cx),
                "tab" | "left" | "right" => self.prefs.restart_choice = Some(!yes),
                "enter" | "space" => self.answer_restart(yes, w, cx),
                _ => {}
            }
            return;
        }
        if self.service_dialog_key(k,shift,w,cx) {return;}
        if let Some(yes)=self.prefs.speech.confirm {
            match k {
                "escape"=>self.speech_confirm(false,cx),
                "tab"|"left"|"right"=>self.prefs.speech.confirm=Some(!yes),
                "enter"|"space"=>self.speech_confirm(yes,cx),
                _=>{}
            }
            return;
        }
        let compact=self.preference_compact();
        let p=&mut self.prefs;
        if let Some(accept)=p.confirm_reset {
            match k {
                "escape"=>p.confirm_reset=None,
                "left"|"right"|"tab"=>p.confirm_reset=Some(!accept),
                "enter"|"space" if accept=>self.commit_preferences(w,cx),
                "enter"|"space"=>p.confirm_reset=None,
                _=>{}
            }
            return;
        }
        if let Some((list,i))=p.selected {
            if cmd && k != "tab" {return;}
            p.keyboard_nav=true;
            match k {
                "escape" | "f4" => { p.selected = None; p.typeahead = None; return; }
                "tab" => p.selected = None,
                "space" if shift && list == List::Sound => { self.preview_chime(i, cx); return; }
                "enter" | "space" => { self.accept_preference_choice(list, i); return; }
                "delete" | "backspace" if list.uploads().is_some() => { p.delete_media(list, i); return; }
                _=>{
                    if let Some(next)=p.choice_key(list,i,k) {
                        p.selected=Some((list,next));
                    }
                    return;
                }
            }
        }
        if k=="f5" && p.error.is_some() {self.read_preferences(cx);return;}
        if p.page==7 && cmd && k=="c" && let Focus::Body(index)=p.focus {
            self.copy_notice(index,cx);
            return;
        }
        if k=="escape" || (cmd && matches!(k,"w"|"q")) {self.close_preferences(w,cx);return;}
        if cmd && matches!(k,"s"|"enter"){self.save_preferences(w,cx);return;}
        if let Some(index)=p.active_viewer_path(w,cx) {
            if let Some(i)=p.actions().iter().position(|a|*a==PrefAction::ViewerPath(index)) {
                p.focus=Focus::Body(i);
            }
            if k!="tab" {return;}
            self.focus.focus(w,cx);
        }
        let actions=p.actions();
        p.keyboard_nav=true;
        if k=="tab"{
            p.typeahead=None;
            if p.folder_tab(shift) {return;}
            let mut order=vec![Focus::Dismiss,Focus::Pages];
            if p.page==4 {order.push(Focus::Sections);}
            order.push(Focus::Panel);
            if p.ready {
                order.extend(actions.iter().enumerate()
                    .filter_map(|(i, action)| {
                        let enabled = match *action {
                            PrefAction::Association(action) => p.associations.enabled(action) && !p.choosing_viewer && !p.saving,
                            _ => p.folder_stop(*action),
                        };
                        // Keep a disabled current control as the starting point for the next Tab.
                        (enabled || p.focus == Focus::Body(i)).then_some(Focus::Body(i))
                    }));
            }
            if p.folder_inputs().is_some() {
                order.extend([Focus::FolderClose,Focus::FolderInput(0),Focus::FolderInput(1)]);
            }
            order.push(Focus::Close);
            if p.can_apply(){order.push(Focus::Apply);}
            let at=order.iter().position(|&v|v==p.focus).unwrap_or(if shift {0}else{order.len()-1});
            let next=if shift {(at+order.len()-1)%order.len()}else{(at+1)%order.len()};
            p.focus=order[next];
            if let Focus::Body(i)=p.focus {self.reveal_preference(i,w,cx);}
            else if let Focus::FolderInput(i)=p.focus && let Some(fields)=p.folder_inputs() {
                fields[i].focus_handle(cx).focus(w,cx);
                fields[i].update(cx, |input, cx| input.highlight_all(w, cx));
            }else{p.reveal_navigation(compact, false, w, cx);}
            return;
        }
        if p.focus==Focus::Panel {p.page_scroll(k,shift,w,cx);return;}
        if let Focus::Body(i)=p.focus {
            if let Some(&action)=actions.get(i){
                if let PrefAction::Show(list) = action && !cmd {
                    if matches!(k, "up" | "down" | "enter" | "space" | "f4") {
                        self.preference_action(action, 1, w, cx);
                        return;
                    }
                    if let Some(n) = p.choice_key(list, p.index(list), k) {
                        if n != p.index(list) { self.preference_choose(list, n); }
                        return;
                    }
                }
                if action==PrefAction::Data && shift && matches!(k,"enter"|"space") {
                    self.preference_action(PrefAction::Native,1,w,cx);
                    return;
                }
                let step=match k {
                    "pageup"|"pagedown" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>{
                        let slider=if action==PrefAction::Quality {Slider::Quality}else{Slider::Threads};
                        let range = slider.limit().saturating_sub(1) as i32;
                        // Match range input rounding at a half step in either direction.
                        if k=="pageup" {((range+5)/10).max(1)}else{-((range+4)/10).max(1)}
                    }
                    "enter"|"space" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>return,
                    "enter"|"space"=>1,
                    "left"|"down" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>-1,
                    "right"|"up" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>1,
                    "-" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>if shift {-5}else{-1},
                    "+" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>if shift {5}else{1},
                    "home" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>-10000,
                    "end" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>10000,
                    _=>{if !cmd {p.page_scroll(k,shift,w,cx);}return;}
                };
                self.preference_action(action,step,w,cx);
            }
            return;
        }
        if matches!(k,"enter"|"space"){
            match p.focus {
                Focus::FolderClose=>self.dismiss_folder_editor(w,cx),
                Focus::Apply=>self.save_preferences(w,cx),
                Focus::Close|Focus::Dismiss=>self.close_preferences(w,cx),
                Focus::Sections=>p.set_section(p.section, compact, w, cx),
                Focus::Pages=>p.set_page(p.page, w, cx),
                _=>{}
            }
            return;
        }
        let sub=p.focus==Focus::Sections;
        if !sub && p.focus!=Focus::Pages{return;}
        if matches!(k, "pageup" | "pagedown") {
            if !compact && !shift && !cmd {
                crate::style::scroll::vertical(&p.navigation, k, w, cx);
            }
            return;
        }
        let count=if sub{API.len()}else{PAGES.len()};
        let i=if sub{p.section}else{p.page};
        let next=match k{
            "home"=>0,"end"=>count-1,
            "up"|"left"=>(i+count-1)%count,
            "down"|"right"=>(i+1)%count,
            _=>return,
        };
        if sub {p.set_section(next, compact, w, cx);}else{p.set_page(next, w, cx);}
    }
}
