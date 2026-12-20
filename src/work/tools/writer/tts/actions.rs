use super::*;

fn excerpt(text:&str,count:usize)->String {text.chars().take(count).collect()}

impl Desk {
    pub(in crate::work::tools::writer) fn writer_voice(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=t.session.as_ref() else {return;};
        if s.composing {return;}
        let v=&mut t.voice;
        v.reset();
        let span=s.flow.narration(t.body.read(cx).range());
        v.revision=s.project().revision;
        v.initial=match tts::words(s.project()) {
            Ok(list)=>list,
            Err(e)=>{self.message(e.to_string(),cx);return;}
        };
        v.entries=v.initial.clone();
        let a=span.current.as_ref();
        v.mode=match a.and_then(|v|v["mode"].as_str()) {
            Some("read")=>"read",Some("replace")=>"replace",Some("skip")=>"skip",_=>"auto",
        };
        let text=a.and_then(|v|v["text"].as_str()).unwrap_or_default();
        v.replacement.update(cx,|f,cx|f.set(text,w,cx));
        v.modified=false;
        v.full=span.range.is_empty();
        v.span=Some(span);
        v.selected(None,w,cx);
        for pane in [&v.original,&v.spoken] {pane.update(cx,|m,cx|m.load(Default::default(),0..0,w,cx));}
        self.writer_prompt(Dialog::Pronunciation,w,cx);
    }

    pub(in crate::work::tools::writer) fn voice_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::Writer || self.studio().dialog!=Dialog::Pronunciation {return;}
        let t=self.studio_mut();
        let v=&mut t.voice;
        let Some(s)=&t.session else {return;};
        if !v.pending || v.waiting {return;}
        v.pending=false;
        let draft=match v.prepare(s,cx) {
            Ok(d)=>d,
            Err(e)=>{v.warning=e.to_string();return;}
        };
        let assets=s.project().assets.clone();
        let range=v.span.as_ref().map(|s|s.range.clone()).unwrap_or_default();
        let full=v.full;
        let unchanged=Arc::ptr_eq(&s.current().content,&draft.root).then(||s.flow.clone());
        let version=v.version;
        let owner=s.work.id.clone();
        v.waiting=true;
        let work=cx.background_spawn(async move {
            let body=if full || range.is_empty() {draft.root} else {
                let updated=unchanged.unwrap_or_else(||Arc::new(Flow::new(&draft.root)));
                updated.fragment(&draft.root,range)?
            };
            tts::preview(&body,draft.words,&assets)
        });
        cx.spawn_in(w,async move |view,cx|{
            let result=work.await;
            let _=view.update_in(cx,|d,w,cx|{
                let t=d.studio_mut();
                let v=&mut t.voice;
                if v.span.is_none() || t.session.as_ref().is_none_or(|s|s.work.id!=owner) {return;}
                v.waiting=false;
                if version==v.version {
                    match result {
                        Ok(tts::Preview{original,spoken})=>{
                            v.limit=original.chars().count()>12000 || spoken.chars().count()>12000;
                            v.spoken_text=excerpt(&spoken,4000);
                            for (input,text) in [(&v.original,original),(&v.spoken,spoken)] {
                                input.update(cx,|m,cx|m.load(ropey::Rope::from_str(&excerpt(&text,12000)),0..0,w,cx));
                            }
                        }
                        Err(e)=>v.warning=e.to_string(),
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::work::tools::writer) fn apply_voice(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let v=&mut t.voice;
        if v.composing(cx) || v.confirm {return;}
        let Some(span)=&v.span else {return;};
        let range=span.range.clone();
        s.select=t.body.read(cx).range();
        let revision=s.project().revision;
        let result=v.prepare(s,cx).and_then(|draft|s.apply_voice(draft,range));
        if let Err(e)=result {v.warning=e.to_string();cx.notify();return;}
        v.reset();
        if s.project().revision!=revision {t.changed();}
        self.dismiss_tool_menu(w,cx);
        self.writer_sync(w,cx);
        self.studio().body.focus_handle(cx).focus(w,cx);
    }

    pub(in crate::work::tools::writer) fn cancel_voice(&mut self,discard:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let v=&mut t.voice;
        if !discard && v.dirty(cx) {
            v.confirm= !v.confirm;
            v.stop();
            cx.notify();
            return;
        }
        v.reset();
        self.dismiss_tool_menu(w,cx);
        self.studio().body.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn voice_mode(&mut self,mode:&'static str,w:&mut Window,cx:&mut Context<Self>) {
        let v=&mut self.studio_mut().voice;
        if v.span.as_ref().is_none_or(|span|!span.allowed) {return;}
        v.mode=mode;
        v.modified=true;
        v.recalculate();
        if mode=="replace" {v.replacement.focus_handle(cx).focus(w,cx);}
        cx.notify();
    }

    pub(super) fn voice_word(&mut self,next:Option<usize>,remove:bool,w:&mut Window,cx:&mut Context<Self>) {
        let v=&mut self.studio_mut().voice;
        if v.composing(cx) {return;}
        let mut list=v.edited_words(cx);
        if remove {
            if let Some(i)=v.active {list.remove(i);}
            else {list=v.entries.clone();}
        }
        if let Err(e)=tts::settings(&list) {v.warning=e.to_string();cx.notify();return;}
        v.entries=list;
        v.selected(next,w,cx);
        v.source.focus_handle(cx).focus(w,cx);
        cx.notify();
    }

    pub(super) fn listen_voice(&mut self,cx:&mut Context<Self>) {
        let automated=self.automated;
        let v=&mut self.studio_mut().voice;
        let playing=v.speaking;
        v.stop();
        if playing || automated || v.busy() {cx.notify();return;}
        if v.spoken_text.trim().is_empty() || !v.player.start(&v.spoken_text,100,"") {
            v.warning="읽을 문장과 시스템의 낭독 음성을 확인하세요.".into();
            cx.notify();
            return;
        }
        v.speaking=true;
        let token=v.ticket;
        cx.spawn(async move|view,cx|loop {
            cx.background_executor().timer(Duration::from_millis(330)).await;
            let keep=view.update(cx,|d,cx|{
                let v=&mut d.studio_mut().voice;
                if token!=v.ticket {return false;}
                let active=v.player.status().0;
                if !active {v.stop();cx.notify();}
                active
            }).unwrap_or(false);
            if !keep {break;}
        }).detach();
        cx.notify();
    }
}
