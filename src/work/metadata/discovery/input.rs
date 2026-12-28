use super::*;

impl Desk {
    pub(crate) fn close_discovery(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        match self.menu {
            Menu::MetaFilters|Menu::MetaSources=>self.discovery_back(false,w,cx),
            Menu::MetaCover=>self.close_cover(w,cx),
            Menu::MetaSearch=>{
                if self.end_assist(w,cx) {return true;}
                if self.work.metadata.explorer.saving {return true;}
                self.work.metadata.lookup.cancel();
                self.work.metadata.explorer.discard(w,cx);
                self.menu=Menu::None;
                self.restore_control(false,w,cx);
            }
            _=>return false,
        }
        cx.notify();
        true
    }

    pub(crate) fn select_tabbed_query(&self,w:&mut Window,cx:&mut Context<Self>) {
        let query=&self.work.metadata.query;
        if query.focus_handle(cx).is_focused(w) && query.read(cx).marked_range.is_none() {
            query.update(cx,|input,cx|input.highlight_all(w,cx));
        }
    }

    pub(in crate::work::metadata) fn discovery_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if !matches!(self.menu,Menu::MetaSources|Menu::MetaSearch|Menu::MetaFilters|Menu::MetaCover) {return false;}
        let state=&self.work.metadata;
        let d=&state.explorer;
        if d.saving {return true;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        if self.menu == Menu::MetaFilters {
            return self.metadata_filter_input(event, w, cx);
        }
        let query=state.query.focus_handle(cx).is_focused(w);
        if query && state.query.read(cx).marked_range.is_some() {return true;}
        if self.menu==Menu::MetaSearch && self.assist_key(key,w,cx) {cx.stop_propagation();return true;}
        if key=="escape" {
            if !event.is_held {self.close_discovery(w,cx);}
            cx.stop_propagation();
            return true;
        }
        if self.menu!=Menu::MetaSearch {return true;}
        let state=&self.work.metadata;
        let d=&state.explorer;
        if cmd && key=="f" && !mods.alt && !mods.shift {
            state.query.focus_handle(cx).focus(w,cx);
        } else if matches!(key,"up"|"down") && query {
            state.query.update(cx,|input,cx|input.vertical(key=="down",mods.shift,w,cx));
        } else if !cmd && !mods.alt && !event.is_held && matches!(key,"up"|"down") {
            if self.result_button_focused("api-source",w) {
                self.choose_source(w,cx);
            } else if let Some(session)=d.session.as_ref() {
                let at=session.selected.saturating_add_signed(if key=="down" {1} else {-1});
                if at!=session.selected && let Some(&index)=session.visible.get(at) {
                    let follow=self.result_button_focused("api-hit",w);
                    self.inspect_hit(at,w,cx);
                    if follow {
                        cx.on_next_frame(w,move|s,w,cx|{
                            if s.menu==Menu::MetaSearch {s.focus_popup_option(("api-hit",index),w,cx);}
                        });
                    }
                }
            }
        } else if !cmd && !mods.alt && !event.is_held {
            match key {
                "enter"=>self.discover(1,false,w,cx),
                _ if query || mods.shift=>return true,
                "s"=>self.discover(1,false,w,cx),
                "c"=>self.select_hit(w,cx),
                "x"=>self.pick_image(w,cx),
                _=>return true,
            }
        } else {return true;}
        cx.stop_propagation();
        true
    }

    pub(super) fn hit_page(&mut self,next:bool,w:&mut Window,cx:&mut Context<Self>) {
        let Some(session)=&self.work.metadata.explorer.session else {return;};
        if next && !session.results.next || !next && session.page<=1 {return;}
        let page=if session.choice != session.source || self.work.metadata.query.read(cx).content.trim()!=session.term {1}
            else if next {session.page+1} else {session.page-1};
        self.discover(page,false,w,cx);
    }
}
