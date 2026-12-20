use super::*;
use tree::Row;

impl Desk {
    pub(crate) fn metadata_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.discovery_key(event,w,cx) || self.artwork_key(event,w,cx) {return true;}
        if self.work.tab!=Tab::Metadata || self.work.queues[2].files.is_empty() {return false;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        let state=&self.work.metadata;
        if matches!(self.menu,Menu::MetaPick|Menu::MetaReset|Menu::MetaSave(_)|Menu::MetaDone|Menu::MetaRemove(_)) {
            if state.filter.read(cx).marked_range.is_some() && self.menu==Menu::MetaPick {return true;}
            if self.menu==Menu::MetaPick && matches!(key,"up"|"down") {
                let total=state.picks.filtered(&state.filter.read(cx).content).len();
                let options=&mut self.work.metadata.picks;
                options.cursor=options.cursor.saturating_add_signed(if key=="up" {-1} else {1}).min(total.saturating_sub(1));
                options.scroll.scroll_to_item(options.cursor);
                cx.notify();
                cx.stop_propagation();
            } else if key=="escape" || key=="enter" && self.menu==Menu::MetaDone {
                self.menu=Menu::None;
                self.work.metadata.lookup.cancel();
                self.focus.focus(w,cx);
                cx.notify();
            } else if key=="enter" && !event.is_held {
                match self.menu {
                    Menu::MetaSave(all)=>self.metadata_save(all,w,cx),
                    Menu::MetaPick=>{
                        let query=state.filter.read(cx).content.trim();
                        let value=state.picks.filtered(query).get(state.picks.cursor).cloned().unwrap_or_else(||query.to_owned());
                        if !value.is_empty() {self.metadata_pick(&value,w,cx);}
                    }
                    Menu::MetaReset=>self.metadata_action(Action::Reset,w,cx),
                    _=>(),
                }
            }
            return true;
        }
        if self.menu!=Menu::None {return false;}
        let query=state.query.focus_handle(cx).is_focused(w);
        let editing=state.field.focus_handle(cx).is_focused(w);
        if query && state.query.read(cx).marked_range.is_some() || editing && state.field.read(cx).marked_range.is_some() {return true;}
        if cmd && !mods.alt && matches!(key,"f"|"s") {
            if event.is_held {return true;}
            if key=="s" {self.metadata_confirm(mods.shift,w,cx);}
            else if self.metadata_active().is_some() {
                let query=state.query.clone();
                let value=query.read(cx).content.clone();
                query.update(cx,|input,cx|input.replace_selection(&value,w,cx));
                query.focus_handle(cx).focus(w,cx);
            }
            cx.stop_propagation();
            return true;
        }
        if query {
            if key=="enter" && !event.is_held {self.metadata_lookup(false,w,cx);}
            if key=="escape" {self.focus.focus(w,cx);}
            return true;
        }
        if editing {
            let Some(edit)=state.editing.clone() else {return true;};
            match key {
                "enter" if edit.rows>1 && !cmd=>state.field.update(cx,|f,cx|f.newline(w,cx)),
                "up"|"down" if edit.rows>1=>state.field.update(cx,|f,cx|f.vertical(key=="down",mods.shift,w,cx)),
                "escape"|"enter"|"tab"=>{
                    let q=&mut self.work.queues[2];
                    if key=="escape" {
                        if let Some(file)=q.active.and_then(|i|q.files.get_mut(i)) {
                            file.values_mut(edit.bulk).insert(edit.key,edit.start);
                        }
                    } else {self.flush_metadata(cx);}
                    self.work.metadata.editing=None;
                    self.focus.focus(w,cx);
                    if key=="tab" {
                        let keys=self.metadata_active().map(|f|f.media().keys().filter(|&k|!lookup::multi(k))
                            .flat_map(|k|[(k,false),(k,true)]).collect::<Vec<_>>()).unwrap_or_default();
                        if let Some(i)=keys.iter().position(|v|*v==(edit.key,edit.bulk))
                            && let Some(&(k,b))=i.checked_add_signed(if mods.shift {-1} else {1}).and_then(|i|keys.get(i)) {
                            self.edit_metadata(k,b,if fields::long(k) {4} else {1},w,cx);
                        }
                    }
                    cx.notify();
                }
                _=>return true,
            }
            cx.stop_propagation();
            return true;
        }
        if cmd && !mods.alt && key=="v" && self.metadata_active().is_some_and(covers::editable) {
            if !event.is_held {self.paste_artwork(w,cx);}
            cx.stop_propagation();
            return true;
        }
        if cmd || mods.alt {return false;}
        if !mods.shift && state.key_mode && matches!(key,"s"|"d"|"x"|"c") {
            if !event.is_held {
                match key {
                    "s"|"d"=>self.metadata_lookup(key=="d",w,cx),
                    "x"=>self.metadata_action(Action::ApplyCurrent,w,cx),
                    _=>self.metadata_action(Action::ApplySeries,w,cx),
                }
            }
            cx.stop_propagation();
            return true;
        }
        let state=&mut self.work.metadata;
        let q=&mut self.work.queues[2];
        match key {
            "delete"|"backspace"=>{
                if !event.is_held {
                    if let Some(g)=state.tree.selected {self.pop(Menu::MetaRemove(g),w,cx);}
                    else if let Some(i)=q.active {self.metadata_remove(Row::File(i),w,cx);}
                }
            }
            "up"|"down"|"home"|"end"|"pageup"|"pagedown"=>{
                let page=((self.height-218.)/45.).max(1.) as isize;
                let direction=match key {"home"=>isize::MIN,"end"=>isize::MAX,"pageup"=>-page,"pagedown"=>page,"up"=>-1,_=>1};
                state.tree.step(q,direction);
            }
            "left"|"right"|"enter"|"space" if state.tree.selected.is_some()=>{
                let g=state.tree.selected.unwrap();
                let change=key=="enter" || key=="space" || (key=="right")==state.tree.closed(g);
                if change {state.tree.select(q,Row::Group(g),true);}
            }
            "left"|"right"=>{
                if let Some(i)=q.active.and_then(|i|state.tree.sibling(i,if key=="left" {-1} else {1})) {
                    state.tree.select(q,Row::File(i),false);
                }
            }
            _=>return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
