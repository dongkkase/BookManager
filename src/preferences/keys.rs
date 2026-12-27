use super::*;

impl Panel {
    fn choice_key(&mut self,list:List,i:usize,k:&str)->Option<usize> {
        let size=self.titles(list).len();
        if size==0 {return None;}
        let n=match k {
            "down"|"right"=>(i+1).min(size-1),
            "up"|"left"=>i.saturating_sub(1),
            "pagedown"=>(i+8).min(size-1),
            "pageup"=>i.saturating_sub(8),
            "home"=>0,
            "end"=>size-1,
            _ if k.chars().count()==1=>{
                let now=std::time::Instant::now();
                let mut prefix=self.typeahead.take().filter(|(at,_)|now.duration_since(*at).as_millis()<750)
                    .map(|(_,word)|word).unwrap_or_default();
                let key=k.to_lowercase();
                if prefix!=key {prefix.push_str(&key);}
                let values=self.titles(list);
                let first=if prefix==key {i+1}else{i};
                let found=(0..size).map(|offset|(first+offset)%size)
                    .find(|n|view::choice_name(list,values[*n]).to_lowercase().starts_with(&prefix));
                self.typeahead=Some((now,prefix));
                return found;
            }
            _=>return None,
        };
        self.typeahead=None;
        Some(n)
    }

    fn page_scroll(&self,k:&str,shift:bool)->bool {
        let mut pos=self.scroll.offset();
        let range=self.scroll.max_offset().y.max(px(0.));
        let page=self.scroll.bounds().size.height*0.875;
        pos.y=match k {
            "home"=>px(0.),
            "end"=>-range,
            "up"=>pos.y+px(40.),
            "down"=>pos.y-px(40.),
            "pageup"=>pos.y+page,
            "space" if shift=>pos.y+page,
            "pagedown"|"space"=>pos.y-page,
            _=>return false,
        }.clamp(-range,px(0.));
        self.scroll.set_offset(pos);
        true
    }

    fn reveal_navigation(&self,compact:bool) {
        match self.focus {
            Focus::Pages=>self.navigation.scroll_to_item(self.page),
            Focus::Sections=>{
                // The compact layout uses a second horizontal scroll region.
                if compact {self.subnavigation.scroll_to_item(self.section);}
                else {self.show_section.set(Some(self.section));}
            }
            _=>{}
        }
    }
}

impl Desk {
    fn reveal_preference(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>){
        self.scroll_preference(index);
        match self.prefs.actions().get(index).copied() {
            Some(PrefAction::Service(action @ services::Action::Edit(_)))=>self.service_action(action,w,cx),
            Some(PrefAction::Credential(slot))=>self.credential_action(PrefAction::Credential(slot),slot,w,cx),
            _=>{}
        }
    }

    pub(crate) fn preference_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>){
        let k=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        if event.prefer_character_input {return;}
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
        self.reveal_folder_cursor(w,cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn preference_command(&mut self,k:&str,shift:bool,cmd:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.prefs.question.is_some() {return;}
        if self.service_dialog_key(k,shift,cx) {return;}
        if let Some(yes)=self.prefs.speech.confirm {
            match k {
                "escape"=>self.speech_confirm(false,cx),
                "tab"|"left"|"right"=>self.prefs.speech.confirm=Some(!yes),
                "enter"|"space"=>self.speech_confirm(yes,cx),
                _=>{}
            }
            return;
        }
        if let Some(accept)=self.prefs.associations.confirm {
            match k {
                "escape"=>self.prefs.associations.confirm=None,
                "left"|"right"|"tab"=>self.prefs.associations.confirm=Some(!accept),
                "enter"|"space" if accept=>self.confirm_associations(w,cx),
                "enter"|"space"=>self.prefs.associations.confirm=None,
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
            p.keyboard_nav=true;
            match k {
                "escape"=>{p.selected=None;return;}
                "tab"=>p.selected=None,
                "enter"|"space"=>{self.preference_choose(list,i);return;}
                _=>{
                    if !cmd && let Some(next)=p.choice_key(list,i,k) {
                        p.selected=Some((list,next));
                        p.choices.scroll_to_item(next,ScrollStrategy::Nearest);
                    }
                    return;
                }
            }
        }
        if k=="f5" && p.error.is_some() {self.read_preferences(cx);return;}
        if p.page==7 {
            if k=="escape" && let Some(i)=p.expanded.pop() {
                p.focus=Focus::Body(i);
                p.keyboard_nav=true;
                self.scroll_preference(i);
                return;
            }
            if cmd && k=="c" && let Focus::Body(index)=p.focus {
                self.copy_notice(index,cx);
                return;
            }
        }
        if k=="escape" || (cmd && matches!(k,"w"|"q")) {self.close_preferences(w,cx);return;}
        if cmd && matches!(k,"s"|"enter"){self.save_preferences(w,cx);return;}
        let actions=p.actions();
        p.keyboard_nav=true;
        if k=="tab"{
            p.typeahead=None;
            let mut order=vec![Focus::Dismiss,Focus::Pages];
            if p.page==4 {order.push(Focus::Sections);}
            order.push(Focus::Panel);
            if p.ready {order.extend((0..actions.len()).map(Focus::Body));}
            order.push(Focus::Close);
            if p.can_apply(){order.push(Focus::Apply);}
            let at=order.iter().position(|&v|v==p.focus).unwrap_or_default();
            let next=if shift {(at+order.len()-1)%order.len()}else{(at+1)%order.len()};
            p.focus=order[next];
            if let Focus::Body(i)=p.focus {self.reveal_preference(i,w,cx);}else{p.reveal_navigation(compact);}
            return;
        }
        if p.focus==Focus::Panel {p.page_scroll(k,shift);return;}
        if let Focus::Body(i)=p.focus {
            if let Some(&action)=actions.get(i){
                if let PrefAction::Show(list)=action && !cmd && !matches!(k,"enter"|"space")
                    && let Some(n)=p.choice_key(list,p.index(list),k) {
                    self.preference_choose(list,n);
                    return;
                }
                if action==PrefAction::Data && shift && matches!(k,"enter"|"space") {
                    self.preference_action(PrefAction::Native,1,w,cx);
                    return;
                }
                let step=match k {
                    "enter"|"space"=>1,
                    "delete"|"backspace" if matches!(action,PrefAction::Viewer(_))=>-1,
                    "left"|"down"|"-" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>if shift {-5}else{-1},
                    "right"|"up"|"+" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>if shift {5}else{1},
                    "home" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>-10000,
                    "end" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>10000,
                    _=>{if !cmd {p.page_scroll(k,shift);}return;}
                };
                self.preference_action(action,step,w,cx);
            }
            return;
        }
        if matches!(k,"enter"|"space"){
            match p.focus {
                Focus::Apply=>self.save_preferences(w,cx),
                Focus::Close|Focus::Dismiss=>self.close_preferences(w,cx),
                Focus::Sections=>if p.ready && !actions.is_empty() {
                    p.focus=Focus::Body(0);
                    self.reveal_preference(0,w,cx);
                },
                Focus::Pages=>{
                    p.focus=if p.page==4 {Focus::Sections}else{Focus::Body(0)};
                    if p.page==4 {p.reveal_navigation(compact);}else{self.scroll_preference(0);}
                }
                _=>{}
            }
            return;
        }
        let sub=p.focus==Focus::Sections;
        if !sub && p.focus!=Focus::Pages{return;}
        let count=if sub{API.len()}else{PAGES.len()};
        let i=if sub{p.section}else{p.page};
        let next=match k{
            "home"=>0,"end"=>count-1,
            "up"|"left"=>(i+count-1)%count,
            "down"|"right"=>(i+1)%count,
            _=>return,
        };
        if sub {p.set_section(next);p.reveal_navigation(compact);}else{p.set_page(next);}
    }
}
