use super::*;

impl Desk {
    pub(in crate::preferences) fn service_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        let Some(state)=&mut p.search else {return;};
        if state.active() || p.page!=4 || p.selected.is_some() || state.composing(cx) {return;}
        state.prepare(w,cx);
        if !matches!(action,Action::Edit(_) | Action::Remove(..)) {self.focus.focus(w,cx);}
        match action {
            Action::Switch(provider)=>{
                let disabled=&mut state.draft.current.disabled;
                if !disabled.remove(&provider) {disabled.insert(provider);}
                p.changed();
            }
            Action::Remove(group,index)=>{
                // Mouse removal leaves the current editor (and its draft) in place.
                // Removing the focused button returns Tab to the modal's boundary.
                if let Focus::Body(current) = p.focus
                    && let Some(slot) = p.form.slot(PrefAction::Service(action)) {
                    if current == slot {
                        p.focus = Focus::Dialog;
                        self.focus.focus(w, cx);
                    } else if current > slot {
                        p.focus = Focus::Body(current - 1);
                    }
                }
                state.remove_term(group,index);
                p.changed();
            }
            Action::Help(provider)=>{
                state.help_scroll=ScrollHandle::new();
                state.dialog=Some(Dialog::Guide(provider,0));
            }
            Action::Edit(i)=>state.fields[i].focus_handle(cx).focus(w,cx),
            Action::Clear=>if !self.prefs.clearing_search_cache && !self.ask_preference(Question::Search,w,cx) && let Some(state)=&mut self.prefs.search {
                state.dialog=Some(Dialog::Clear(false));
            },
        }
        cx.notify();
    }

    #[cfg(feature="visual-checks")]
    pub(super) fn stage_service_key(&mut self,i:usize,value:Option<&str>) {
        let p=&mut self.prefs;
        let Some(state)=&mut p.search else {return;};
        // Do not include the rejected value or clipboard contents in the UI.
        if state.draft.replace(api::API_FIELDS[i].0,value,p.saving).is_err() {
            p.status=Some(interface::tr("인증 값의 형식을 확인하세요.").into());
        } else {
            p.changed();
        }
    }

    fn service_editor(&self,w:&Window,cx:&App)->Option<usize> {
        let p=&self.prefs;
        if p.page!=4 || p.selected.is_some() || p.confirm_reset.is_some() {return None;}
        let state=p.search.as_ref()?;
        if state.active() {return None;}
        state.fields.iter().position(|f|f.focus_handle(cx).is_focused(w))
    }

    pub(in crate::preferences) fn service_editor_focused(&self,w:&Window,cx:&App)->bool {
        self.service_editor(w,cx).is_some()
    }

    // A committed term can wrap the chips onto another line, and resizing the
    // rules editor moves the grip. Wait for their new layout before scrolling.
    pub(crate) fn reveal_service_field(&mut self) {
        if let Some(state)=&mut self.prefs.search {
            state.reveal=Some(self.prefs.section);
        }
    }

    pub(in crate::preferences) fn reveal_service_layout(&mut self,section:usize,w:&mut Window,cx:&mut Context<Self>) {
        cx.on_next_frame(w,move|s,w,cx|{
            let p=&mut s.prefs;
            let Some(state)=&mut p.search else {return;};
            if state.reveal!=Some(section) {return;}
            state.reveal=None;
            if s.menu!=Menu::Preferences || p.page!=4 || p.section!=section {return;}
            let i=if section==3 {0}else if let Focus::Body(i)=p.focus {i}else{return};
            // The chip may still be moving inside its own viewport. Only
            // reveal the field itself in the outer panel.
            let index = match p.form.at(i) {
                Some(PrefAction::Service(Action::Remove(group, _))) => {
                    p.form.slot(PrefAction::Service(Action::Edit(group + 3))).unwrap_or(i)
                }
                Some(PrefAction::Service(Action::Edit(field))) if field >= 3 => {
                    let group = field - 3;
                    let scroll = &p.form.terms[group];
                    if state.pending[group] || scroll.offset().y < px(0.) {
                        crate::controls::exclusions::reveal_editor(scroll, w, cx);
                    }
                    i
                }
                _ => i,
            };
            let Some(mut bounds)=p.form.bounds(index) else {return;};
            let height=(p.scroll.bounds().size.height-px(6.)).max(px(0.));
            if height==px(0.) {return;}
            if bounds.size.height>height {
                bounds.origin.y=bounds.bottom()-height;
                bounds.size.height=height;
            }
            let before = p.scroll.offset();
            if crate::keyboard::reveal(&p.scroll,bounds)!=px(0.) {
                crate::style::scroll::reveal(&p.scroll, before, w, cx);
                cx.notify();
            }
        });
    }

    pub(in crate::preferences) fn service_field_key(&mut self,k:&str,shift:bool,cmd:bool,
        w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(i)=self.service_editor(w,cx) else {return false;};
        let p=&mut self.prefs;
        let action=PrefAction::Service(Action::Edit(i));
        if let Some(index)=p.actions().iter().position(|&v|v==action) {p.focus=Focus::Body(index);}
        let state=p.search.as_mut().unwrap();
        let field=state.fields[i].clone();
        if field.read(cx).marked_range.is_some() {return false;}
        if i>=3 {
            let group=i-3;
            if !cmd && matches!(k,"enter"|","|"comma") {
                state.commit_terms(group,w,cx);
                p.focus=Focus::Body(p.actions().iter().position(|a|*a==action).unwrap());
                p.changed();
                self.reveal_service_field();
                return true;
            }
            if k=="backspace" && field.read(cx).content.is_empty() && !cmd {
                if let Some(last)=state.terms()[group].len().checked_sub(1) {
                    state.remove_term(group,last);
                    p.focus=Focus::Body(p.actions().iter().position(|a|*a==action).unwrap());
                    p.changed();
                }
                return true;
            }
            if matches!(k,"tab"|"escape") {
                state.commit_terms(group,w,cx);
                p.focus=Focus::Body(p.actions().iter().position(|a|*a==action).unwrap());
            }
        }else if state.sync(i,cx) {p.changed();}
        match k {
            "tab"=>{
                self.focus.focus(w,cx);
                self.preference_command(k,shift,cmd,w,cx);
                if i>=3 {self.reveal_service_field();}
            }
            "s"|"enter"|"w"|"q" if cmd=>self.preference_command(k,shift,cmd,w,cx),
            "f5" if p.error.is_some()=>{
                self.focus.focus(w,cx);
                self.read_preferences(cx);
            }
            "enter" if i==2=>field.update(cx,|f,cx|f.newline(w,cx)),
            "pageup"|"pagedown" if i==2 && !cmd=>field.update(cx,|f,cx|f.paragraph_page(k=="pagedown",shift,w,cx)),
            "up"|"down" if i==2 && !cmd=>field.update(cx,|f,cx|f.vertical(k=="down",shift,w,cx)),
            "escape" if i>=2=>self.close_preferences(w,cx),
            "escape"|"enter"=>{
                self.focus.focus(w,cx);
                p.keyboard_nav=true;
            }
            _=>return false,
        }
        true
    }

    pub(in crate::preferences) fn clear_search_cache(&mut self,cx:&mut Context<Self>) {
        let p = &mut self.prefs;
        if p.clearing_search_cache { return; }
        p.clearing_search_cache = true;
        p.maintenance_error = None;
        p.focus = Focus::Dialog;
        let revision = p.revision;
        cx.notify();
        let worker=cx.background_spawn(async {api::purge()});
        cx.spawn(async move |weak,cx|{
            let result=worker.await;
            let _=weak.update(cx,|s,cx|{
                s.prefs.clearing_search_cache = false;
                cx.notify();
                match result {
                    Ok(()) => s.search_cache_notice(cx),
                    Err(error) => {
                        let message = interface::translated!("API 캐시 초기화 실패: {}", format!("{error:#}"));
                        if s.prefs.opened && s.prefs.revision == revision {
                            s.prefs.maintenance_error = Some(message);
                        } else {
                            s.message(message, cx);
                        }
                    }
                }
            });
        }).detach();
    }

    pub(super) fn service_dialog_select(&mut self,index:usize,cx:&mut Context<Self>) {
        let Some(state)=&mut self.prefs.search else {return;};
        match state.dialog.take() {
            Some(Dialog::Clear(_)) if index==1=>{
                self.clear_search_cache(cx);
            }
            Some(Dialog::Guide(provider,_)) if index>0=>{
                if let Some((_,url))=links(provider).get(index-1) {
                    state.dialog=Some(Dialog::Guide(provider,index));
                    if !self.automated {cx.open_url(url);}
                }
            }
            _=>{}
        }
    }

    pub(in crate::preferences) fn service_dialog_key(&mut self,key:&str,shift:bool,w:&Window,cx:&mut Context<Self>)->bool {
        let Some(state)=&mut self.prefs.search else {return false;};
        let Some(dialog)=state.dialog else {return false;};
        self.prefs.keyboard_nav=true;
        let (index,size)=match dialog {
            Dialog::Clear(yes)=>(usize::from(yes),2),
            Dialog::Guide(provider,index)=>(index,2+links(provider).len()),
        };
        match key {
            "up"|"down"|"pageup"|"pagedown"|"home"|"end" if matches!(dialog,Dialog::Guide(..))=>{
                crate::style::scroll::vertical(&state.help_scroll, key, w, cx);
            }
            "escape"=>state.dialog=None,
            "left"|"right" if matches!(dialog,Dialog::Guide(..))=>{}
            "left"|"right"|"tab"=>{
                let back=key=="left" || (key=="tab" && shift);
                let next=if back {(index+size-1)%size} else {(index+1)%size};
                if let Dialog::Guide(provider,_)=dialog && next>0 && next+1<size {
                    // The two Naver setup blocks precede the links in the scrollable body.
                    let row = next + if provider.is_none() { 2 } else { 0 };
                    crate::style::scroll::reveal_item(&state.help_scroll, row, w, cx);
                }
                state.dialog=Some(match dialog {
                    Dialog::Clear(_)=>Dialog::Clear(next!=0),
                    Dialog::Guide(provider,_)=>Dialog::Guide(provider,next),
                });
            }
            // Space on a link scrolls the guide. Only Enter opens the external address.
            "space" if matches!(dialog,Dialog::Guide(..)) && index>0 && index+1<size=>{
                crate::style::scroll::vertical(&state.help_scroll, crate::style::scroll::page_key(key, shift), w, cx);
            }
            "enter"|"space"=>self.service_dialog_select(index,cx),
            _=>{}
        }
        true
    }
}
