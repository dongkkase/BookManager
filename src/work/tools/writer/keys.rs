use super::*;

impl Desk {
    fn writer_panel_tab(&self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        let fields = [&t.title, &t.toc].into_iter().chain(t.inspector.fields.iter())
            .chain(t.inspector.details.fields.iter()).chain(t.illustration.fields.iter());
        if fields.clone().chain([&t.paper_title, &t.filter, &t.resources.query]).any(|f| f.read(cx).marked_range.is_some()) {
            return;
        }
        if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        let active = |input: &Entity<TextInput>| input.focus_handle(cx).is_focused(w);
        let target = if let Some(f) = fields.into_iter().find(|f| active(f)) {
            f.read(cx).rendered_bounds().map(|b| (55, b))
        } else if let Some(f) = [&t.filter, &t.resources.query].into_iter().find(|f| active(f)) {
            f.read(cx).rendered_bounds().map(|b| (53, b))
        } else {
            self.toolbar_target(w).and_then(|(name, bounds)| {
                let i = match name {
                    "write-to-format" | "write-toc" | "write-local" | "opt-img" | "edit-pixels" | "image-unit" | "image-decor"
                    | "inspector-color" => 55,
                    n if n.starts_with("book-") || n.starts_with("element-") => 55,
                    "write-add" | "write-chapter-action" | "write-structure" | "write-element" | "writer-import-assets"
                    | "writer-asset-filter" | "asset-title" | "asset-preview" => 53,
                    _ => return None,
                };
                Some((i, bounds))
            })
        };
        if let Some((i, bounds)) = target { keyboard::reveal(&self.writer_panel_scroll(i), bounds); }
        cx.stop_propagation();
        cx.notify();
    }

    pub(in crate::work::tools) fn writer_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let key=k.key.as_str();
        let cmd=k.modifiers.platform || k.modifiers.control;
        let shift=k.modifiers.shift;
        let alt=k.modifiers.alt;
        if self.menu==Menu::None && self.studio().session.is_some() {
            if self.studio().body.read(cx).composing() || self.studio().css.read(cx).composing() || event.prefer_character_input {return true;}
            let t = self.studio();
            if key == "tab" && !cmd && !alt && t.find.open && t.find.active.is_some() {
                self.writer_search_tab(shift, w, cx);
                cx.stop_propagation();
                return true;
            }
            if key == "tab" && !cmd && !alt && !t.body.focus_handle(cx).is_focused(w)
                && t.press.source.is_none() {
                self.writer_panel_tab(shift, w, cx);
                return true;
            }
            let device=self.studio().device.open;
            let source=self.studio().press.source.is_some() || device;
            if source && self.inspector_key(event, w, cx) { return true; }
            let hot=cmd && alt && !shift && !event.is_held;
            match key {
                "w" if cmd && alt && shift && !event.is_held=>self.proof_reader(w,cx),
                "w" if hot=>self.writer_device(w,cx),
                "escape" if source && !device && !self.studio().css.focus_handle(cx).is_focused(w)
                    && !self.studio().press.source_focused(w, cx) => self.writer_source(w, cx),
                "u" if hot=>self.source_tab(None, w, cx),
                "e"|"v" if hot=>self.check_publication(key=="e",w,cx),
                "s" if source && cmd && alt && !event.is_held=>self.source_tab(Some(shift), w, cx),
                "s" if source && cmd && !event.is_held=>self.writer_save(shift,w,cx),
                "0" if source && alt && !cmd=>self.writer_prompt(Dialog::Shortcuts,w,cx),
                _ if device=>return self.device_keys(event,w,cx),
                _ if source=>return true,
                _=>return self.writer_edit_key(event,w,cx),
            }
            cx.stop_propagation();
            return true;
        }
        self.writer_edit_key(event,w,cx)
    }

    fn writer_edit_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let key=k.key.as_str();
        let cmd=k.modifiers.platform || k.modifiers.control;
        let shift=k.modifiers.shift;
        let alt=k.modifiers.alt;
        if self.illustration_key(event,w,cx) {return true;}
        if self.inspector_key(event,w,cx) {return true;}
        if self.preset_key(event,w,cx) {return true;}
        if self.writer_inline_key(event,w,cx) {return true;}
        if self.menu==Menu::None && self.studio().session.as_ref().is_some_and(|s|!s.composing) && self.writer_find_key(event,w,cx) {return true;}
        if self.menu==Menu::None && self.studio().session.is_some() && self.typeface_key(event,w,cx) {cx.stop_propagation();return true;}
        if self.menu==Menu::Writer && matches!(self.studio().dialog,Dialog::Table(_)) && self.table_key(event,w,cx) {return true;}
        let t=self.studio();
        if matches!(self.menu,Menu::TxtSymbols(_)) {return self.symbol_key(event,w,cx);}
        if self.menu==Menu::Writer {
            if t.dialog == Dialog::Shortcuts { return self.writer_help_key(event, w, cx); }
            if matches!(t.dialog,Dialog::Css(_)) && t.sheets.composing(cx) {return true;}
            if t.dialog==Dialog::Pronunciation && t.voice.composing(cx) {return true;}
            if t.dialog == Dialog::Media && t.media.composing(cx) {return true;}
            if t.input.read(cx).marked_range.is_some() || t.css.read(cx).composing() || t.typography.field.read(cx).marked_range.is_some() {return true;}
            match key {
                "escape"=>self.close_writer_prompt(w,cx),
                "s" if cmd && !event.is_held && matches!(t.dialog,Dialog::Css(_))=>{
                    self.store_sheet(false, w, cx);
                }
                "enter" if !event.is_held && !matches!(t.dialog, Dialog::Remove(_) | Dialog::Delete | Dialog::Leave | Dialog::Overwrite | Dialog::OverwriteEpub | Dialog::Imported)
                    && (cmd || matches!(t.dialog, Dialog::Typography(_))
                        || t.dialog == Dialog::Pronunciation && t.voice.dictionary_focused(w, cx)
                        || matches!(t.dialog, Dialog::Merge | Dialog::Plain) && t.input.focus_handle(cx).is_focused(w))
                    => self.apply_writer_prompt(w, cx),
                "tab" if !matches!(t.dialog,Dialog::Css(_))=>{}
                _=>return true,
            }
        } else if self.menu!=Menu::None {return false;}
        else if t.leaving {return true;}
        else if key=="o" && cmd && alt && !shift && !event.is_held {self.begin_writer_text(None,w,cx);}
        else if key=="0" && alt && !cmd {self.writer_prompt(Dialog::Shortcuts,w,cx);}
        else if let Some(s)=&t.session {
            let field=[&t.title,&t.paper_title,&t.toc,&t.filter,&t.resources.query].into_iter().find(|f|f.focus_handle(cx).is_focused(w));
            if field.is_some_and(|f|f.read(cx).marked_range.is_some()) || t.body.read(cx).composing() {return true;}
            match key {
                "m" if cmd && alt && shift && !event.is_held=>self.writer_prompt(Dialog::Merge,w,cx),
                "s" if cmd && alt && !event.is_held=>self.source_tab(Some(shift), w, cx),
                "s" if cmd && !event.is_held=>self.writer_save(shift,w,cx),
                "o" if cmd && !event.is_held=>self.pick_project(w,cx),
                "escape" if t.resources.query.focus_handle(cx).is_focused(w) && !t.resources.query.read(cx).content.is_empty() => {
                    t.resources.query.update(cx, |input, cx| input.set("", w, cx));
                }
                "escape"|"enter" if field.is_some()=>t.body.focus_handle(cx).focus(w,cx),
                _ if field.is_some()=>return true,
                "k" if cmd=>{}
                "enter" if cmd && !event.is_held=>self.writer_chapter(chapters::Change::Split,w,cx),
                "escape" if t.focus=>self.studio_mut().focus=false,
                "f" if cmd && shift=>self.studio_mut().focus = !t.focus,
                "b"|"i"|"u" if cmd=>{
                    let kind=match key {"b"=>"bold","i"=>"italic",_=>"underline"};
                    self.writer_format(format::Style::Mark(kind),w,cx);
                }
                "z"|"y" if cmd=>self.writer_history(shift || key=="y",false,w,cx),
                "up"|"down" if alt && !cmd && !shift=>{
                    let i=if key=="up" {s.i.saturating_sub(1)} else {s.i+1};
                    self.writer_choose(i,w,cx);
                }
                _=>return true,
            }
        } else {
            let i=t.active_record;
            match key {
                "o" if cmd=>self.pick_project(w,cx),
                "k" if cmd=>return false,
                "up"|"down"|"home"|"end" if !t.records.is_empty()=>{
                    let max=t.records.len()-1;
                    let next=match key {"home"=>0,"end"=>max,"up"=>i.saturating_sub(1),_=>(i+1).min(max)};
                    self.focus_writer_record(next, w, cx);
                }
                "enter" if !event.is_held && !t.records.is_empty()=>self.writer_resume(i,w,cx),
                "escape"=>self.tool_back(w,cx),
                _=>return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
