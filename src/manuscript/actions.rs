use super::*;

impl Manuscript {
    fn table_edge(&self,pos:Point<Pixels>)->Option<&layout::Frame> {
        if self.locked {return None;}
        self.layout.frames.iter().find(|f|f.column.is_some() && pos.y>=f.bounds.top() && pos.y<=f.bounds.bottom()
            && f32::from(f.bounds.right()-pos.x).abs()<=4.)
    }
    fn slide(&mut self,y:Pixels,offset:Pixels,cx:&mut Context<Self>) {
        let h=(self.layout.bounds.size.height-self.layout.bar.size.height).max(px(1.));
        let f=(y-self.layout.bounds.top()-offset)/h;
        self.jump=Jump::Fraction(f64::from(f.clamp(0.,1.)));
        self.sync=true;
        cx.notify();
    }
    pub(super) fn press(&mut self,e:&MouseDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        self.wheel_motion.stop();
        cx.stop_propagation();
        self.focus.focus(w,cx);
        self.escape_tab=false;
        self.floating=false;
        let bar=self.layout.bar;
        if bar.size.height>px(0.) && e.position.x>=bar.left()-px(3.) {
            let offset=if bar.contains(&e.position) {e.position.y-bar.top()} else {bar.size.height*0.5};
            self.drag=Some(Drag::Bar(offset));
            self.slide(e.position.y,offset,cx);
            return;
        }
        if self.composing() {self.unmark_text(w,cx);}
        if let Some(hit)=self.clip_control(e.position) {
            self.drag=Some(Drag::Video(hit));
            return;
        }
        if self.select_movie(e.position,w,cx) || self.select_picture(e.position,w,cx) {return;}
        if let Some(f)=self.table_edge(e.position) {
            self.drag=Some(Drag::Column{at:f.range.start,col:f.column.unwrap_or_default(),start:e.position.x,width:f.width});
            return;
        }
        let gutter = self.text_style == TextStyle::Numbered && self.sheet.is_none() && e.position.x < self.layout.left - px(5.);
        let clicks = if gutter { 3 } else if e.modifiers.shift { 1 } else { e.click_count };
        let at = self.doc.clip(self.layout.pointer_index(e.position, clicks >= 2));
        self.handle = None;
        if self.start_move(e.position, at, false, w, cx) { return; }
        let range = if clicks >= 2 { self.doc.span(at, clicks >= 3) } else { at..at };
        let anchor = if e.modifiers.shift && !gutter { self.doc.selection().anchor } else { range.start };
        self.doc.select(anchor, range.end);
        self.drag = Some(Drag::Text(crate::input::SelectionDrag::new(clicks, anchor, range.end)));
        self.moved(false,w,cx);
    }
    pub(super) fn motion(&mut self,e:&MouseMoveEvent,w:&mut Window,cx:&mut Context<Self>) {
        if !e.dragging() {
            self.drag=None;
            self.hover_block(e.position, cx);
            if self.text_style != TextStyle::Numbered || self.sheet.is_some() {
                let hovered = self.layout.bar.size.height > px(0.) && self.layout.bar.contains(&e.position);
                if hovered != self.over_scrollbar {
                    self.over_scrollbar = hovered;
                    cx.notify();
                }
            }
            let over=self.clip_control(e.position);
            if over!=self.over_video {self.over_video=over;cx.notify();}
            let edge=self.table_edge(e.position).is_some() || self.handle_at(e.position);
            if edge!=self.at_divider {self.at_divider=edge;cx.notify();}
            return;
        }
        match self.drag {
            Some(Drag::Bar(offset))=>self.slide(e.position.y,offset,cx),
            Some(Drag::Column{..}|Drag::Image(_)|Drag::Video(_))=>cx.notify(),
            Some(Drag::Block(mut drag))=>{drag.pos=e.position;self.drag=Some(Drag::Block(drag));cx.notify();}
            Some(Drag::Text(drag))=>{
                let at = self.doc.clip(self.layout.pointer_index(e.position, drag.clicks >= 2));
                let target = if drag.clicks >= 2 { self.doc.span(at, drag.clicks >= 3) } else { at..at };
                let (anchor, head) = drag.extend(target);
                self.doc.select(anchor, head);
                self.moved(false,w,cx);
            }
            None=>return,
        }
        cx.stop_propagation();
    }
    pub(super) fn release(&mut self,e:&MouseUpEvent,w:&mut Window,cx:&mut Context<Self>) {
        let drag=self.drag.take();
        if let Some(Drag::Video(hit))=drag && self.clip_control(e.position)==Some(hit) {
            self.focus_video_button(hit, w, cx);
            cx.emit(Signal::Quick(Quick::Video{at:hit.at,open:hit.open}));
        }
        if let Some(Drag::Image(grip))=drag {grip.release(e.position.x,cx);}
        if let Some(Drag::Block(moving))=drag {self.end_move(moving,e.position,cx);}
        if let Some(Drag::Column{at,col,start,width})=drag {
            if f32::from(start-e.position.x).abs()>2. {
                let value=f32::from(width+e.position.x-start).round().clamp(24.,10000.) as usize;
                cx.emit(Signal::Resize(at,col,value));
            }
            cx.notify();
        }
        if let Some(Drag::Text(_))=drag {
            self.floating=!self.locked && !self.range().is_empty();
            cx.notify();
        }
    }
    pub(super) fn wheel(&mut self,e:&ScrollEvent,_:&mut Window,cx:&mut Context<Self>) {
        if self.navigation.is_some() && self.chapter_wheel(e,cx) {
            self.wheel_motion.stop();
            cx.stop_propagation();
            return;
        }
        self.over_video=None;
        let dy = e.delta.pixel_delta(px(48.)).y;
        if self.code.is_some() {
            let view = &self.layout;
            if view.bar.size.height <= px(0.) || dy > px(0.) && view.bar.top() <= view.bounds.top()
                || dy < px(0.) && view.bar.bottom() >= view.bounds.bottom() {
                return;
            }
        }
        if dy == px(0.) { return; }
        if !self.wheel_motion.push(e, -dy, cx) {
            self.delta -= dy;
            self.sync = true;
        }
        self.jump=Jump::None;
        cx.stop_propagation();
        cx.notify();
    }

    fn destination(&mut self, key: &str, mods: gpui::Modifiers) -> usize {
        let cmd = mods.control || mods.platform;
        let pos=self.head();
        let text=self.text();
        let down=matches!(key,"right"|"down"|"end"|"pagedown");
        let span=self.range();
        if matches!(key,"left"|"right") {
            if !mods.shift && !span.is_empty() && !cmd && !mods.alt {return if down {span.end} else {span.start};}
            if mods.control { return self.doc.word_step(pos, down, false); }
            if !mods.platform || !cfg!(target_os="macos") {return self.doc.step(pos,down,mods.alt||cmd);}
        }
        if cmd && !matches!(key,"left"|"right") {return if down {text.len_bytes()} else {0};}
        let r=self.doc.span(pos,true);
        if matches!(key,"home"|"end"|"left"|"right") {
            let end=if r.end>r.start && text.byte(r.end-1)==b'\n' {r.end-1} else {r.end};
            return if down {end} else {r.start};
        }
        if let Some(at)=self.layout.position(pos) {
            let x=self.column.unwrap_or(at.x);
            let step=self.layout.step_at(pos);
            let jump=if key.starts_with("page") {(self.layout.bounds.size.height-step).max(step)} else {step};
            let mut dest=self.layout.hit(point(x,at.y+step*0.5+if down {jump} else {-jump}));
            if self.author && ((down && dest<=pos) || (!down && dest>=pos)) {
                dest=if down {r.end} else {self.doc.step(r.start,false,false)};
            }
            self.column=Some(x);
            return dest;
        }
        if down {r.end} else {self.doc.step(r.start,false,false)}
    }

    pub(super) fn key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>) {
        if !self.focus.is_focused(w) { return; }
        let k=&e.keystroke;
        let m=k.modifiers;
        let cmd=m.platform || m.control;
        let key=k.key.as_str();
        if self.composing() {
            if crate::input::ime_command(e) {cx.stop_propagation();}
            return;
        }
        if self.author && self.handle_key(key, m.alt, cx) { cx.stop_propagation(); return; }
        if self.author || self.code.is_some() {
            let pass = std::mem::replace(&mut self.escape_tab, key == "escape");
            if cmd && m.alt && m.shift {return;}
            if (pass || self.code.is_some() && self.locked) && key == "tab" && !cmd && !m.alt {
                self.leave_text(m.shift, w, cx);
                cx.stop_propagation();
                return;
            }
        }
        let range=self.range();
        match (cmd,key) {
            (true,"a")=>{
                self.doc.select(0,self.text().len_bytes());
                let cleaner = self.text_style == TextStyle::Cleaner;
                self.moved(cleaner,w,cx);
                self.whole_chapter = self.sheet.is_some() && !self.range().is_empty();
                if cleaner || self.whole_chapter {
                    self.jump = Jump::None;
                    self.sync = false;
                }
            }
            (true,"c"|"x")=>{
                if !range.is_empty() {
                    let text=self.text().byte_slice(range.clone()).to_string();
                    let meta=self.page.as_ref().and_then(|p|p.copy(range.clone()));
                    let copy=if let Some(meta)=meta {ClipboardItem::new_string_with_metadata(text,meta)}
                        else {ClipboardItem::new_string(text)};
                    cx.write_to_clipboard(copy);
                    if key=="x" {self.replace(range,"",w,cx);}
                }
            }
            (true,"v")=>{
                if !self.locked && let Some(item)=cx.read_from_clipboard() && let Some(value)=item.text() {
                    let text=value.replace("\r\n","\n").replace('\r',"\n");
                    if !m.shift && self.page.as_ref().is_some_and(|p|p.styled(range.start))
                        && let Some(copy)=crate::writer::selection::Fragment::read(item.metadata(),&text) {
                        cx.emit(Signal::Paste(range,copy));
                    } else {self.replace(range,&text,w,cx);}
                }
            }
            (true,"z"|"y")=>self.history(m.shift || key=="y",w,cx),
            (true,"'"|"\""|"quote") if !m.alt && !self.locked=>{
                self.wrap(if m.shift || key=="\"" {('“','”')} else {('‘','’')},true,w,cx);
            }
            (_,"up"|"down") if self.author && m.alt=>return,
            (_,"up"|"down"|"left"|"right"|"home"|"end"|"pageup"|"pagedown")=>{
                let index=self.destination(key, m);
                let goal=self.column;
                let anchor=if m.shift {self.doc.selection().anchor} else {index};
                self.doc.select(anchor,index);
                self.moved(m.shift,w,cx);
                if matches!(key,"up"|"down"|"pageup"|"pagedown") {self.column=goal;}
            }
            (_,"backspace"|"delete")=>{
                let span=if range.is_empty() {
                    let pos=self.head();
                    let at=self.doc.step(pos,key=="delete",m.alt||cmd);
                    at.min(pos)..at.max(pos)
                } else {range};
                self.replace(span,"",w,cx);
            }
            (false,"tab") if self.author || self.text_style != TextStyle::Numbered => return,
            (false, "tab") if self.code.is_some() => {
                if self.locked || m.alt { return; }
                match self.doc.indent_code(m.shift) {
                    Ok(Some(edit)) => self.changed(edit, w, cx),
                    Ok(None) => {}
                    Err(()) => cx.emit(Signal::Limit),
                }
            }
            (false,"enter"|"tab")=>{self.replace(range,if key=="enter" {"\n"} else {"\t"},w,cx);}
            (false,"escape") if self.floating=>{self.floating=false;cx.notify();}
            (false,_) if !m.alt && !self.locked && !range.is_empty()=>{
                let input=k.key_char.as_deref().unwrap_or(key);
                if input.chars().count()!=1 {return;}
                let Some(pair)=input.chars().next().and_then(pair) else {return;};
                self.wrap(pair,false,w,cx);
            }
            _=>return,
        }
        cx.stop_propagation();
    }
}
