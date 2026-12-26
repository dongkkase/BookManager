use super::*;

impl Desk {
    pub(in crate::preferences) fn service_action(&mut self,action:Action,delta:i32,w:&mut Window,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        let Some(state)=&mut p.search else {return;};
        if state.active() || p.page!=4 || p.selected.is_some() || state.composing(cx) {return;}
        state.prepare(w,cx);
        if !matches!(action,Action::Edit(_)) {self.focus.focus(w,cx);}
        match action {
            Action::Switch(provider)=>{
                let disabled=&mut state.draft.current.disabled;
                if !disabled.remove(&provider) {disabled.insert(provider);}
                p.changed();
            }
            Action::Type(n)=>{
                if n!=state.media && n<api::TYPES.len() {
                    for i in 3..6 {state.sync(i,cx);}
                    state.media=n;
                    state.bind(w,cx);
                }
            }
            Action::Help(provider)=>state.dialog=Some(Dialog::Guide(provider,0)),
            Action::Edit(i)=>state.fields[i].focus_handle(cx).focus(w,cx),
            Action::Key(i)=>{
                let text=if delta<0 {None}
                    else if self.automated {return;}
                    else {Some(cx.read_from_clipboard().and_then(|item|item.text()).unwrap_or_default())};
                self.stage_service_key(i,text.as_deref());
            }
            Action::Clear=>state.dialog=Some(Dialog::Clear(false)),
        }
        cx.notify();
    }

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

    pub(in crate::preferences) fn service_field_key(&mut self,k:&str,shift:bool,cmd:bool,
        w:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(i)=self.service_editor(w,cx) else {return false;};
        let p=&mut self.prefs;
        let action=PrefAction::Service(Action::Edit(i));
        if let Some(index)=p.actions().iter().position(|&v|v==action) {p.focus=Focus::Body(index);}
        let state=p.search.as_mut().unwrap();
        let field=state.fields[i].clone();
        if field.read(cx).marked_range.is_some() {return false;}
        if state.sync(i,cx) {p.changed();}
        match k {
            "tab"=>{
                self.focus.focus(w,cx);
                self.preference_command(k,shift,cmd,w,cx);
            }
            "s"|"enter"|"w"|"q" if cmd=>self.preference_command(k,shift,cmd,w,cx),
            "f5" if p.error.is_some()=>{
                self.focus.focus(w,cx);
                self.read_preferences(cx);
            }
            "enter" if i>=2=>field.update(cx,|f,cx|f.newline(w,cx)),
            "up"|"down" if i>=2 && !cmd=>field.update(cx,|f,cx|f.vertical(k=="down",shift,w,cx)),
            "escape"|"enter"=>{
                self.focus.focus(w,cx);
                p.keyboard_nav=true;
            }
            _=>return false,
        }
        true
    }

    pub(super) fn service_dialog_select(&mut self,index:usize,cx:&mut Context<Self>) {
        let Some(state)=&mut self.prefs.search else {return;};
        match state.dialog.take() {
            Some(Dialog::Clear(_)) if index==1=>{
                api::clear();
                self.prefs.status=Some(interface::tr("검색 결과 캐시를 비웠습니다.").into());
            }
            Some(Dialog::Guide(provider,_)) if index>0 && !self.automated=>{
                let (home,registration)=urls(provider);
                if let Some(url)=if index==1 {Some(home)} else {registration} {
                    cx.open_url(url);
                }
            }
            _=>{}
        }
    }

    pub(in crate::preferences) fn service_dialog_key(&mut self,key:&str,shift:bool,cx:&mut Context<Self>)->bool {
        let Some(state)=&mut self.prefs.search else {return false;};
        let Some(dialog)=state.dialog else {return false;};
        let (index,size)=match dialog {
            Dialog::Clear(yes)=>(usize::from(yes),2),
            Dialog::Guide(provider,index)=>(index,2+usize::from(urls(provider).1.is_some())),
        };
        match key {
            "escape"=>state.dialog=None,
            "left"|"right"|"tab"=>{
                let back=key=="left" || (key=="tab" && shift);
                let next=if back {(index+size-1)%size} else {(index+1)%size};
                state.dialog=Some(match dialog {
                    Dialog::Clear(_)=>Dialog::Clear(next!=0),
                    Dialog::Guide(provider,_)=>Dialog::Guide(provider,next),
                });
            }
            "enter"|"space"=>self.service_dialog_select(index,cx),
            _=>{}
        }
        true
    }
}
