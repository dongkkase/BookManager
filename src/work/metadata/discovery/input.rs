use super::*;

impl Desk {
    pub(crate) fn close_discovery(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool {
        match self.menu {
            Menu::MetaFilters=>self.discovery_back(false,w,cx),
            Menu::MetaSources=>self.close_metadata_dropdown(cx),
            Menu::MetaCover=>self.close_cover(w,cx),
            Menu::MetaSearch=>{
                if self.end_assist(w,cx) {return true;}
                if self.work.metadata.explorer.saving {return true;}
                self.work.metadata.lookup.cancel();
                self.work.metadata.explorer.discard(w,cx);
                self.return_from_results(w, cx);
            }
            _=>return false,
        }
        cx.notify();
        true
    }

    pub(crate) fn unselected_result_focused(&self, w: &Window) -> bool {
        let Some(index) = self.result_option_index("api-hit", w) else { return false; };
        self.work.metadata.explorer.session.as_ref().is_some_and(|session| session.selected != index)
    }

    pub(crate) fn select_tabbed_query(&self,w:&mut Window,cx:&mut Context<Self>) {
        let query = self.metadata_query();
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
        let query=state.dialog_query.focus_handle(cx).is_focused(w);
        if query && state.dialog_query.read(cx).marked_range.is_some() {return true;}
        if self.menu==Menu::MetaSearch && self.assist_key(key,w,cx) {cx.stop_propagation();return true;}
        if key=="escape" {
            if !event.is_held {self.close_discovery(w,cx);}
            cx.stop_propagation();
            return true;
        }
        if self.menu!=Menu::MetaSearch {return true;}
        let state=&self.work.metadata;
        let d=&state.explorer;
        if cmd && key=="f" && !mods.alt && !mods.shift && !event.is_held {
            state.dialog_query.focus_handle(cx).focus(w,cx);
        } else if !cmd && !mods.alt && self.result_button_focused("metadata-search-errors", w)
            && let Some(session) = &d.session
            && (Self::scroll_area_key(&session.notice_scroll, key, w, cx) || matches!(key, "up" | "down")) {
            cx.notify();
        } else if matches!(key,"up"|"down") && query {
            state.dialog_query.update(cx,|input,cx|input.vertical(key=="down",mods.shift,w,cx));
        } else if !event.is_held && matches!(key,"up"|"down") {
            if self.result_button_focused("metadata-search-errors", w) { return true; }
            if self.result_button_focused("api-source",w) {
                if !cmd { self.open_metadata_dropdown(dropdown::Trigger::ResultSource, w, cx); }
            } else if !state.lookup.pending && let Some(session)=d.session.as_ref() {
                let at=session.selected.saturating_add_signed(if key=="down" {1} else {-1});
                if at != session.selected && at < session.visible.len() {
                    self.inspect_hit(at,w,cx);
                }
            }
        } else if !cmd && !mods.alt && !event.is_held {
            match key {
                "enter" if query => self.discover(1,false,w,cx),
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
        let page=if session.choice != session.source || self.work.metadata.dialog_query.read(cx).content.trim()!=session.term {1}
            else if next {session.page+1} else {session.page-1};
        self.discover(page,false,w,cx);
    }
}
