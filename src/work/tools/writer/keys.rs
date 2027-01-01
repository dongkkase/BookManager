use super::*;

impl Desk {
    fn focus_chapter_row(&self, index: usize, cx: &mut Context<Self>) {
        let t = self.studio();
        t.chapter_cursor.set(index);
        let list = self.writer_panel_scroll(54);
        let mut bounds = list.bounds();
        bounds.origin.y += list.offset().y + px(index as f32 * chapter_height());
        bounds.size.height = px(chapter_height() - 4.);
        bounds.origin.y += keyboard::reveal_navigation(&list, bounds);
        keyboard::reveal_navigation(&self.writer_panel_scroll(53), bounds);
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn writer_panel_tab(&self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.studio();
        let fields = [&t.title, &t.toc].into_iter().chain(t.inspector.fields.iter())
            .chain(t.inspector.details.fields.iter()).chain(t.illustration.fields.iter());
        if fields.clone().chain([&t.paper_title, &t.filter, &t.resources.query]).any(|f| f.read(cx).marked_range.is_some()) {
            return;
        }
        if t.inspector.fields[4].focus_handle(cx).is_focused(w) && t.inspector.publication.move_by(reverse) {
            return;
        }
        // Enter leaves a dimension field. The next Tab still starts at that field.
        if t.device.open && let Some(index) = t.device.committed.iter().position(|handle| handle.is_focused(w)) {
            t.device.fields[index].focus_handle(cx).focus(w, cx);
        }
        if t.device.open && self.focus.is_focused(w) && !reverse {
            t.device.frame.focus(w, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if t.chapter_focus.is_focused(w)
            && let Some(next) = t.chapter_cursor.get().checked_add_signed(if reverse { -1 } else { 1 })
            && next < t.visible.len() {
            self.focus_chapter_row(next, cx);
            return;
        }
        let title = t.paper_title.focus_handle(cx);
        let body = t.body.focus_handle(cx);
        let from_title = title.is_focused(w);
        if (reverse && t.illustration.fields[0].focus_handle(cx).is_focused(w)) || (from_title && !reverse) {
            body.focus(w, cx);
            if from_title && !reverse && t.body.read(cx).movie_selected()
                && let Some(row) = t.session.as_ref().and_then(|s| s.flow.rows.iter().find(|r| r.node.textblock())) {
                let at = row.start;
                t.body.update(cx, |m, cx| m.reveal_match(at..at, w, cx));
            }
        } else if reverse {
            w.focus_prev(cx);
            if from_title && body.is_focused(w) {
                w.focus_prev(cx);
            } else if title.is_focused(w) {
                body.focus(w, cx);
            }
        } else {
            w.focus_next(cx);
            // The title input is a child of the manuscript on the native sheet.
            // Tab reaches it before the contenteditable area in the editor.
            if body.is_focused(w) && t.session.as_ref().is_some_and(|s| crate::writer::output::body_title(s.current()).is_none()) {
                t.body.update(cx, |m, cx| m.scroll_to(0., cx));
                title.focus(w, cx);
                t.paper_title.update(cx, |field, cx| field.highlight_all(w, cx));
            }
        }
        if t.chapter_focus.is_focused(w) && !t.visible.is_empty() {
            self.focus_chapter_row(if reverse { t.visible.len() - 1 } else { 0 }, cx);
            return;
        }
        if let Some(forward) = t.body.read(cx).focused_boundary(w) {
            t.body.update(cx, |m, cx| m.scroll_to(if forward { 1. } else { 0. }, cx));
        }
        if let Some(index) = t.toolbar.active(w) { t.toolbar.focus(index, w, cx); }
        if t.device.open && let Some(input) = t.device.fields.iter().find(|field| field.focus_handle(cx).is_focused(w)) {
            input.update(cx, |field, cx| field.highlight_all(w, cx));
        }
        let active = |input: &Entity<TextInput>| input.focus_handle(cx).is_focused(w);
        let target = if t.css.focus_handle(cx).is_focused(w) {
            Some((92, t.css.read(cx).code_caret()))
        } else if t.press.pane.focus_handle(cx).is_focused(w) {
            Some((92, t.press.pane.read(cx).code_caret()))
        } else if active(&t.inspector.fields[4]) {
            t.inspector.publication.enter(reverse);
            self.toolbar_target(w).map(|(_, bounds)| (55, bounds))
        } else if let Some(f) = fields.into_iter().find(|f| active(f)) {
            if t.inspector.fields.iter().enumerate().any(|(i, field)| !matches!(i, 4 | 5) && field == f)
                || t.inspector.details.fields.contains(f)
                || [&t.title, &t.toc, &t.illustration.fields[2], &t.illustration.fields[3]].contains(&f) {
                f.update(cx, |input, cx| input.highlight_all(w, cx));
            }
            t.inspector.focus_bounds(f, f == &t.illustration.fields[1], self.writer_panel_scroll(55).bounds(), cx).map(|b| (55, b))
        } else if let Some(f) = [&t.filter, &t.resources.query].into_iter().find(|f| active(f)) {
            f.update(cx, |input, cx| input.highlight_all(w, cx));
            f.read(cx).rendered_bounds().map(|b| (53, b))
        } else {
            self.toolbar_target(w).and_then(|(name, bounds)| {
                let i = match name {
                    "writer-source" | "css-browse" | "css-seed" => 92,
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
        if let Some((i, bounds)) = target { keyboard::reveal_navigation(&self.writer_panel_scroll(i), bounds); }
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
            // Both sidebar searches remain mounted in source and preview modes.
            if key == "escape" && let Some(input) = [&t.filter, &t.resources.query].into_iter()
                .find(|f| f.focus_handle(cx).is_focused(w)) {
                if input.read(cx).marked_range.is_some() { return true; }
                if !input.read(cx).content.is_empty() { input.update(cx, |f, cx| f.set("", w, cx)); }
                cx.stop_propagation();
                return true;
            }
            if t.chapter_focus.is_focused(w) && !k.modifiers.modified() && matches!(key, "enter" | "space") {
                if !event.is_held { self.activate_chapter_row(t.chapter_cursor.get(), w, cx); }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if t.mode() == header::View::Edit {
                let video = t.body.read(cx).focused_video(w);
                if let Some((at, open)) = video && !k.modifiers.modified() && matches!(key, "enter" | "space") {
                    if !event.is_held { self.quick_format(crate::manuscript::Quick::Video { at, open }, w, cx); }
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
                if key == "tab" && !cmd && !alt && (video.is_some() || t.body.focus_handle(cx).is_focused(w)
                    || shift && t.body.read(cx).focused_boundary(w) == Some(true))
                    && t.body.update(cx, |body, cx| body.video_tab(shift, w, cx)) {
                    cx.stop_propagation();
                    cx.notify();
                    return true;
                }
            }
            if key == "tab" && !cmd && !alt && t.find.open && let Some(position) = t.find.tab_position(w)
                && !matches!((position, shift), (0, true) | (9, false)) {
                self.writer_search_tab(position, shift, w, cx);
                cx.stop_propagation();
                return true;
            }
            if key == "tab" && !cmd && !alt && t.body.focus_handle(cx).is_focused(w)
                && (t.illustration.active() || shift && t.body.read(cx).movie_selected()) && t.mode() == header::View::Edit {
                if shift && t.session.as_ref().is_some_and(|s| crate::writer::output::body_title(s.current()).is_none()) {
                    t.body.update(cx, |m, cx| m.scroll_to(0., cx));
                    t.paper_title.focus_handle(cx).focus(w, cx);
                    t.paper_title.update(cx, |input, cx| input.highlight_all(w, cx));
                } else if !shift && t.body.update(cx, |m, cx| m.reveal_caption(cx)) {
                    t.illustration.fields[0].focus_handle(cx).focus(w, cx);
                } else { return false; }
                cx.stop_propagation();
                cx.notify();
                return true;
            }
            if key == "tab" && !cmd && !alt && !t.body.focus_handle(cx).is_focused(w)
                && (t.press.source.is_none() || !t.css.focus_handle(cx).is_focused(w)) {
                self.writer_panel_tab(shift, w, cx);
                return true;
            }
            let device=self.studio().device.open;
            let source=self.studio().press.source.is_some() || device;
            if source && self.inspector_key(event, w, cx) { return true; }
            match key {
                "w" if cmd && alt && shift && !event.is_held=>self.proof_reader(w,cx),
                // The capture handler already dispatched commands that are valid at the current focus.
                "u" | "w" | "e" | "v" | "s" if cmd && alt => return true,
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
        if self.menu == Menu::Writer && self.image_attributes_key(event, w, cx) { return true; }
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
                "s" if cmd && !event.is_held=>self.writer_save(shift,w,cx),
                "o" if cmd && !event.is_held=>self.pick_project(w,cx),
                "escape" if field.is_some_and(|input| input == &t.title || input == &t.toc) =>
                    t.body.focus_handle(cx).focus(w, cx),
                _ if field.is_some()=>return true,
                "k" if cmd=>{}
                "enter" if cmd && !event.is_held=>self.writer_chapter(chapters::Change::Split,w,cx),
                "f" if cmd && shift=>self.studio_mut().focus = !t.focus,
                "b"|"i"|"u" if cmd && t.body.focus_handle(cx).is_focused(w) => {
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
            match key {
                "o" if cmd && !event.is_held => self.pick_project(w, cx),
                "k" if cmd => return false,
                _ => return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
