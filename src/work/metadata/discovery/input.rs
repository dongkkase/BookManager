use super::*;

impl Desk {
    pub(crate) fn close_discovery(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        match self.menu {
            Menu::MetaFilters|Menu::MetaSources=>self.discovery_back(false,w,cx),
            Menu::MetaCover=>{self.menu=Menu::MetaSearch;self.focus.focus(w,cx);}
            Menu::MetaSearch=>{
                if self.end_assist(w,cx) {return true;}
                if self.work.metadata.explorer.saving {return true;}
                self.work.metadata.lookup.cancel();
                self.work.metadata.explorer.discard(w,cx);
                self.menu=Menu::None;
                self.focus.focus(w,cx);
            }
            _=>return false,
        }
        cx.notify();
        true
    }

    pub(in crate::work::metadata) fn discovery_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if !matches!(self.menu,Menu::MetaSources|Menu::MetaSearch|Menu::MetaFilters|Menu::MetaCover) {return false;}
        let state=&self.work.metadata;
        let d=&state.explorer;
        if d.saving {return true;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        if self.menu==Menu::MetaFilters && let Some(form)=d.form.as_ref() {
            for entry in form.entries.iter().chain([&form.rules]) {
                if !entry.focus_handle(cx).is_focused(w) {continue;}
                if entry.read(cx).marked_range.is_some() {return true;}
                match key {
                    "enter" if !cmd=>entry.update(cx,|f,cx|f.newline(w,cx)),
                    "up"|"down"=>entry.update(cx,|f,cx|f.vertical(key=="down",mods.shift,w,cx)),
                    _=>break,
                }
                cx.stop_propagation();
                return true;
            }
            if cmd && !event.is_held && matches!(key,"s"|"enter") {
                self.save_filter_form(w,cx);
                cx.stop_propagation();
                return true;
            }
        }
        let query=state.query.focus_handle(cx).is_focused(w);
        if query && state.query.read(cx).marked_range.is_some() {return true;}
        if key=="escape" {
            if !event.is_held {self.close_discovery(w,cx);}
            cx.stop_propagation();
            return true;
        }
        if self.menu!=Menu::MetaSearch {return true;}
        if self.assist_key(key,w,cx) {cx.stop_propagation();return true;}
        let state=&self.work.metadata;
        let d=&state.explorer;
        if cmd && key=="f" {
            let value=state.query.read(cx).content.clone();
            state.query.update(cx,|f,cx|f.replace_selection(&value,w,cx));
            state.query.focus_handle(cx).focus(w,cx);
        } else if !cmd && !mods.alt && matches!(key,"up"|"down") {
            if let Some(session)=d.session.as_ref() {
                let at=session.selected.saturating_add_signed(if key=="down" {1} else {-1});
                if at!=session.selected && at<session.visible.len() {
                    self.focus.focus(w,cx);
                    self.inspect_hit(at,w,cx);
                }
            }
        } else if !cmd && !mods.alt && !event.is_held {
            match key {
                "enter"=>self.discover(1,false,w,cx),
                _ if query=>return true,
                "s"=>self.discover(1,false,w,cx),
                "c"=>self.select_hit(w,cx),
                "x"=>self.pick_image(w,cx),
                "pageup"|"pagedown"=>self.hit_page(key=="pagedown",w,cx),
                _=>return true,
            }
        } else {return true;}
        cx.stop_propagation();
        true
    }

    pub(super) fn hit_page(&mut self,next:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(session)=&self.work.metadata.explorer.session else {return;};
        if next && !session.results.next || !next && session.page<=1 {return;}
        let page=if self.work.metadata.query.read(cx).content.trim()!=session.term {1}
            else if next {session.page+1} else {session.page-1};
        self.discover(page,false,w,cx);
    }
}
