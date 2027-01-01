use super::*;

fn excerpt(text: &str, count: usize) -> &str {
    let mut remaining = count;
    for (i, c) in text.char_indices() {
        if c.len_utf16() > remaining { return &text[..i]; }
        remaining -= c.len_utf16();
    }
    text
}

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
        v.entries = v.initial.iter().map(|word| Entry::new(word, w, cx)).collect();
        let a=span.current.as_ref();
        v.mode=match a.and_then(|v|v["mode"].as_str()) {
            Some("read")=>"read",Some("replace")=>"replace",Some("skip")=>"skip",_=>"auto",
        };
        let text=a.and_then(|v|v["text"].as_str()).unwrap_or_default();
        v.replacement.update(cx, |f, cx| {
            let step = interface::size(13.) * 1.55;
            f.textarea(step * 3., step, cx);
            f.set(text, w, cx);
        });
        v.modified=false;
        v.span=Some(span);
        v.recalculate();
        for pane in [&v.original,&v.spoken] {pane.update(cx,|m,cx|m.load(Default::default(),0..0,w,cx));}
        let focus = if v.mode == "replace" { v.replacement.focus_handle(cx) } else { v.original.focus_handle(cx) };
        self.writer_prompt(Dialog::Pronunciation,w,cx);
        focus.focus(w, cx);
    }

    pub(in crate::work::tools::writer) fn voice_tick(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::Writer || self.studio().dialog!=Dialog::Pronunciation {return;}
        let t=self.studio_mut();
        let v=&mut t.voice;
        let Some(s)=&t.session else {return;};
        if !v.pending || v.waiting.is_some() {return;}
        v.pending=false;
        let draft=match v.prepare(s, true, cx) {
            Ok(d)=>d,
            Err(e)=>{v.warning=e.to_string();return;}
        };
        let assets=s.project().assets.clone();
        let range=v.span.as_ref().map(|s|s.range.clone()).unwrap_or_default();
        let unchanged=Arc::ptr_eq(&s.current().content,&draft.root).then(||s.flow.clone());
        let version=v.version;
        let owner=s.work.id.clone();
        v.waiting = Some(version);
        let work=cx.background_spawn(async move {
            let body=if range.is_empty() {draft.root} else {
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
                if v.waiting != Some(version) { return; }
                v.waiting = None;
                if version==v.version {
                    match result {
                        Ok(tts::Preview{original,spoken})=>{
                            v.limit = excerpt(&original, 12000).len() != original.len() || excerpt(&spoken, 12000).len() != spoken.len();
                            v.spoken_text = excerpt(&spoken, 4000).to_owned();
                            v.speech_limit = v.spoken_text.len() != spoken.len();
                            for (input,text) in [(&v.original,original),(&v.spoken,spoken)] {
                                input.update(cx,|m,cx|m.load(ropey::Rope::from_str(excerpt(&text,12000)),0..0,w,cx));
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
        if v.composing(cx) {return;}
        let Some(span)=&v.span else {return;};
        let range=span.range.clone();
        s.select=t.body.read(cx).range();
        let revision=s.project().revision;
        let result=v.prepare(s, false, cx).and_then(|draft|s.apply_voice(draft,range));
        if let Err(e)=result {v.warning=e.to_string();cx.notify();return;}
        v.reset();
        if s.project().revision!=revision {t.changed();}
        self.dismiss_tool_menu(w,cx);
        self.writer_sync(w,cx);
        self.studio().body.focus_handle(cx).focus(w,cx);
    }

    pub(in crate::work::tools::writer) fn cancel_voice(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.studio_mut().voice.reset();
        self.dismiss_tool_menu(w,cx);
        self.studio().body.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn view_voice(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let v = &self.studio().voice;
        if v.dirty(cx) || v.composing(cx) { return; }
        self.cancel_voice(w, cx);
        self.proof_reader(w, cx);
    }

    pub(super) fn voice_mode(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        let v = &mut self.studio_mut().voice;
        if v.span.as_ref().is_none_or(|span| !span.allowed) || v.composing(cx) { return; }
        v.mode = mode;
        v.modified = true;
        v.recalculate();
        cx.notify();
    }

    pub(super) fn add_voice_word(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let v = &mut self.studio_mut().voice;
        if v.composing(cx) || v.entries.len() >= 500 { return; }
        let empty = Word { id: crate::writer::uid("tts"), source: String::new(), replacement: String::new() };
        let entry = Entry::new(&empty, w, cx);
        entry.source.focus_handle(cx).focus(w, cx);
        v.entries.push(entry);
        v.removed = None;
        v.reveal_new = true;
        v.recalculate();
        cx.notify();
    }

    pub(super) fn remove_voice_word(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let v = &mut self.studio_mut().voice;
        if v.composing(cx) || index >= v.entries.len() { return; }
        v.entries.remove(index);
        v.removed = Some(index);
        v.reveal_new = false;
        v.recalculate();
        self.keys.focus_dialog_root(w, cx);
        cx.notify();
    }

    // Removing the focused row leaves a gap in Chromium's sequential focus order.
    // Keep that position until the first Tab, without putting a caret in another row.
    pub(crate) fn step_removed_voice_word(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.studio().dialog != Dialog::Pronunciation { return false; }
        let Some(index) = self.studio_mut().voice.removed.take() else { return false; };
        if !self.keys.dialog_focused(w) { return false; }
        let v = &self.studio().voice;
        if reverse {
            if index == 0 { self.focus_popup_option("voice-add", w, cx); }
            else { self.focus_popup_option(("voice-remove", index - 1), w, cx); }
        } else if let Some(row) = v.entries.get(index) {
            row.source.focus_handle(cx).focus(w, cx);
            self.reveal_voice_input(w, cx);
        } else {
            self.focus_popup_option(if v.dirty(cx) { "voice-cancel" } else { "voice-view" }, w, cx);
        }
        true
    }

    pub(in crate::work::tools::writer) fn reveal_voice_input(&self, w: &Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Writer || self.studio().dialog != Dialog::Pronunciation { return; }
        let v = &self.studio().voice;
        let animate = crate::style::scroll::capture([&self.keys.inner, &self.keys.scroll]);
        if let Some(f) = v.fields().find(|f| f.focus_handle(cx).is_focused(w)) {
            if let Some(mut rect) = f.read(cx).rendered_bounds() {
                // Include the field's border and scroll margin, not just its line of text.
                rect.origin.y = rect.center().y - px(19.);
                rect.size.height = px(38.);
                rect = rect.dilate(px(7.));
                rect.origin.y += keyboard::reveal_in_padded_view(&self.keys.inner, rect, px(7.));
                keyboard::reveal_in_padded_view(&self.keys.scroll, rect, px(7.));
            }
        } else if v.replacement.focus_handle(cx).is_focused(w) {
            if let Some(rect) = v.replacement.read(cx).rendered_bounds() {
                keyboard::reveal_in_padded_view(&self.keys.scroll, rect.dilate(px(7.)), px(7.));
            }
        } else if let Some(pane) = [&v.original, &v.spoken].into_iter().find(|f| f.focus_handle(cx).is_focused(w)) {
            // The preview viewport already spans the textarea up to its one-pixel border.
            keyboard::reveal_in_padded_view(&self.keys.scroll, pane.read(cx).viewport().dilate(px(1.)), px(7.));
        }
        animate(w, cx);
    }

    pub(super) fn listen_voice(&mut self,cx:&mut Context<Self>) {
        let automated=self.automated;
        let lang = self.studio().session.as_ref().map(|s| s.project().meta("language")).unwrap_or_default();
        let lang = lang.split(['-', '_']).next().filter(|s| !s.is_empty()).unwrap_or("ko").to_owned();
        let v=&mut self.studio_mut().voice;
        let playing=v.speaking;
        v.stop();
        v.speech_error = false;
        if playing || automated || v.busy() || v.invalid.is_some() {cx.notify();return;}
        let voice = crate::reader::speech::voices().into_iter().find(|v| v.supports(&lang));
        if v.spoken_text.trim().is_empty() || !v.player.start(&v.spoken_text, 100, voice.as_ref().map_or("", |v| &v.id)) {
            v.speech_error = true;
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

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn preview_limits_do_not_split_astral_characters() {
        assert_eq!(excerpt("A𠮷B", 2), "A");
        assert_eq!(excerpt("A𠮷B", 3), "A𠮷");
        assert_eq!(excerpt("가나다", 3), "가나다");
    }
}
