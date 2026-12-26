use super::*;

impl Panel {
    fn reveal_navigation(&self,compact:bool) {
        match self.focus {
            Focus::Pages=>self.navigation.scroll_to_item(self.page),
            Focus::Sections=>{
                // The compact layout uses a second horizontal scroll region.
                if compact {self.subnavigation.scroll_to_item(self.section);}
                else {self.navigation.scroll_to_item(self.page+1);}
            }
            _=>{}
        }
    }
}

impl Desk {
    fn reveal_preference(&mut self,index:usize,w:&mut Window,cx:&mut Context<Self>){
        self.scroll_preference(index);
        if let Some(&PrefAction::Service(action @ services::Action::Edit(_)))=self.prefs.actions().get(index) {
            self.service_action(action,1,w,cx);
        }
    }

    pub(crate) fn preference_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>){
        let k=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        if event.prefer_character_input {return;}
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
            let size=p.titles(list).len();
            let next=match k {
                "escape"|"tab"=>{p.selected=None;return;}
                "enter"|"space"=>{self.preference_choose(list,i);return;}
                "down"|"right"=>(i+1)%size,
                "up"|"left"=>(i+size-1)%size,
                "home"=>0,
                "end"=>size-1,
                _=>return,
            };
            p.selected=Some((list,next));
            p.choices.scroll_to_item(next,ScrollStrategy::Center);
            return;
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
            let mut order=vec![Focus::Pages];
            if p.page==4 {order.push(Focus::Sections);}
            if p.ready {order.extend((0..actions.len()).map(Focus::Body));}
            if p.can_apply(){order.push(Focus::Apply);}
            order.push(Focus::Close);
            let at=order.iter().position(|&v|v==p.focus).unwrap_or_default();
            let next=if shift {(at+order.len()-1)%order.len()}else{(at+1)%order.len()};
            p.focus=order[next];
            if let Focus::Body(i)=p.focus {self.reveal_preference(i,w,cx);}else{p.reveal_navigation(compact);}
            return;
        }
        if let Focus::Body(i)=p.focus {
            if let Some(&action)=actions.get(i){
                let step=match k {
                    "enter"|"space"=>1,
                    "delete"|"backspace" if matches!(action,PrefAction::Viewer(_)|PrefAction::Service(services::Action::Key(_)))=>-1,
                    "left"|"down"|"-" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>if shift {-5}else{-1},
                    "right"|"up"|"+" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>if shift {5}else{1},
                    "home" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>-10000,
                    "end" if matches!(action,PrefAction::Quality|PrefAction::Threads)=>10000,
                    _=>return,
                };
                self.preference_action(action,step,w,cx);
            }
            return;
        }
        if matches!(k,"enter"|"space"){
            match p.focus {
                Focus::Apply=>self.save_preferences(w,cx),
                Focus::Close=>self.close_preferences(w,cx),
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
