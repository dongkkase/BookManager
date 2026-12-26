use super::*;

impl Desk {
    pub(in crate::work::tools) fn writer_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let key=k.key.as_str();
        let cmd=k.modifiers.platform || k.modifiers.control;
        let shift=k.modifiers.shift;
        let alt=k.modifiers.alt;
        if self.menu==Menu::None && self.studio().session.is_some() {
            if self.studio().body.read(cx).composing() || event.prefer_character_input {return true;}
            let device=self.studio().device.open;
            let source=self.studio().press.source.is_some() || device;
            let hot=cmd && alt && !shift && !event.is_held;
            match key {
                "w" if cmd && alt && shift && !event.is_held=>self.proof_reader(w,cx),
                "w" if hot=>self.writer_device(w,cx),
                "escape" if source && !device=>self.writer_source(w,cx),
                "u" if hot=>self.writer_source(w,cx),
                "e"|"v" if hot=>self.check_publication(key=="e",w,cx),
                "s" if source && cmd && alt && !event.is_held=>self.writer_prompt(Dialog::Css(shift),w,cx),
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
            if t.dialog==Dialog::Shortcuts && self.scroll_author_help(key,cx) {return true;}
            if matches!(t.dialog,Dialog::Css(_)) && t.sheets.composing(cx) {return true;}
            if t.dialog==Dialog::Pronunciation && t.voice.composing(cx) {return true;}
            if matches!(t.dialog,Dialog::Media{..}) && t.media.composing(cx) {return true;}
            if t.input.read(cx).marked_range.is_some() || t.css.read(cx).composing() || t.typography.field.read(cx).marked_range.is_some() {return true;}
            match key {
                "escape"=>self.close_writer_prompt(w,cx),
                "s" if cmd && !event.is_held && matches!(t.dialog,Dialog::Css(_))=>{
                    if t.sheets.open() {self.store_sheet(false,w,cx);} else {self.apply_writer_prompt(w,cx);}
                }
                "enter" if !event.is_held && (cmd || matches!(t.dialog,Dialog::Shortcuts|Dialog::Imported|Dialog::Merge|Dialog::Typography(_)))=>self.apply_writer_prompt(w,cx),
                "tab" if !matches!(t.dialog,Dialog::Css(_))=>{}
                _=>return true,
            }
        } else if self.menu!=Menu::None {return false;}
        else if t.leaving {return true;}
        else if key=="o" && cmd && alt && !shift && !event.is_held {self.begin_writer_text(None,w,cx);}
        else if key=="0" && alt && !cmd {self.writer_prompt(Dialog::Shortcuts,w,cx);}
        else if let Some(s)=&t.session {
            let field=[&t.title,&t.toc,&t.filter,&t.resources.query].into_iter().find(|f|f.focus_handle(cx).is_focused(w));
            if field.is_some_and(|f|f.read(cx).marked_range.is_some()) || t.body.read(cx).composing() {return true;}
            match key {
                "m" if cmd && alt && shift && !event.is_held=>self.writer_prompt(Dialog::Merge,w,cx),
                "s" if cmd && alt && !event.is_held=>self.writer_prompt(Dialog::Css(shift),w,cx),
                "s" if cmd && !event.is_held=>self.writer_save(shift,w,cx),
                "o" if cmd && !event.is_held=>self.pick_project(w,cx),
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
                    let t=self.studio_mut();
                    t.active_record=next;
                    t.recent_focus[next].focus(w,cx);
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
