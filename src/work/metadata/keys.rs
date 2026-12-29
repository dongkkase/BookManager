use super::*;
use tree::Row;

fn reveal_horizontal(scroll: &ScrollHandle, target: Bounds<Pixels>) {
    let viewport = scroll.bounds();
    if viewport.size.width <= px(0.) { return; }
    let offset = scroll.offset();
    let delta = (viewport.left() - target.left()).max(px(0.)) + (viewport.right() - target.right()).min(px(0.));
    let x = (offset.x + delta).clamp(-scroll.max_offset().x, px(0.));
    if x != offset.x { scroll.set_offset(point(x, offset.y)); }
}

impl Desk {
    pub(crate) fn metadata_can_tab(&self, cx: &App) -> bool {
        let state = &self.work.metadata;
        state.field.read(cx).marked_range.is_none() && state.query.read(cx).marked_range.is_none()
    }

    // The tree uses one GPUI focus handle even for very large queues. Tab
    // visits the group buttons and file checkboxes without selecting a book.
    pub(crate) fn metadata_tree_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.work.metadata;
        let tree = &mut state.tree;
        if state.tree_focus.is_focused(w)
            && let Some(next) = tree.cursor.checked_add_signed(if reverse { -1 } else { 1 })
            && next < tree.rows.len() {
            tree.focus(next);
            return;
        }
        if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        if state.tree_focus.is_focused(w) {
            tree.focus(if reverse { tree.rows.len().saturating_sub(1) } else { 0 });
        }
    }

    // Tab visits the same buttons as the pointer, including both copy
    // directions, numeric steppers and every checkbox in visual order.
    pub(crate) fn metadata_tab(&mut self, target: Option<(ElementId, Option<Bounds<Pixels>>)>,
        w: &mut Window, cx: &mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        self.select_tabbed_query(w, cx);
        let Some((id, bounds)) = target else { return; };
        let (name, index) = match &id {
            ElementId::Name(name) => (name.as_ref(), 0),
            ElementId::NamedInteger(name, index) => (name.as_ref(), *index as usize),
            _ => return,
        };
        let state = &mut self.work.metadata;
        if let Some(bounds) = bounds {
            match name {
                "meta-action" => reveal_horizontal(&state.action_scroll, bounds),
                "meta-tab" => reveal_horizontal(&state.tab_scroll, bounds),
                "meta-save" | "meta-auto" => reveal_horizontal(&state.bottom_scroll, bounds),
                "meta-edit" | "meta-copy" | "meta-choice" | "meta-chip" | "meta-number" | "meta-pick" | "meta-all" => {
                    state.travel = None;
                    keyboard::reveal(&state.scroll, bounds);
                }
                name if name.starts_with("meta-art-") => {
                    state.travel = None;
                    keyboard::reveal(&state.scroll, bounds);
                }
                _ => {}
            }
        }
        if matches!(name, "meta-edit" | "meta-pick") && let Some(file) = self.metadata_active()
            && let Some((_, fields)) = file.media().sections().get(index / 200)
            && let Some(&key) = fields.get((index / 2) % 100) {
            let bulk = !index.is_multiple_of(2);
            if name == "meta-pick" {
                if lookup::searchable(key) { self.metadata_picker(key,bulk,w,cx); }
                return;
            }
            let lines = fields::input_lines(key);
            self.edit_metadata(key, bulk, lines, w, cx);
            if lines == 1 {
                self.work.metadata.field.update(cx,|input,cx|input.highlight_all(w,cx));
            }
        }
    }

    pub(crate) fn metadata_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.discovery_key(event,w,cx) || self.artwork_key(event,w,cx) {return true;}
        if self.work.tab!=Tab::Metadata {return false;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        if self.work.queues[2].files.is_empty() {
            // Only the drop target is mounted until the first book is added.
            if cmd && !mods.alt && matches!(key, "f" | "s") {
                cx.stop_propagation();
                return true;
            }
            return false;
        }
        let state=&self.work.metadata;
        if self.menu == Menu::MetaPick { return self.metadata_option_key(event, w, cx); }
        if matches!(self.menu,Menu::MetaReset|Menu::MetaRemove(_)) {
            if !event.is_held && matches!(key, "escape" | "enter" | "space") { self.cancel_metadata_question(w,cx); }
            cx.stop_propagation();
            return true;
        }
        if self.menu!=Menu::None {return false;}
        let query=state.query.focus_handle(cx).is_focused(w);
        let editing=state.field.focus_handle(cx).is_focused(w);
        if query && state.query.read(cx).marked_range.is_some() || editing && state.field.read(cx).marked_range.is_some() {return true;}
        if cmd && !mods.alt && matches!(key,"f"|"s") {
            if event.is_held {return true;}
            if key == "f" {
                state.query.focus_handle(cx).focus(w,cx);
            } else if (mods.shift && self.work.queues[2].checked > 0) || (!mods.shift && self.metadata_active().is_some()) {
                self.metadata_save(mods.shift,w,cx);
            }
            cx.stop_propagation();
            return true;
        }
        if query {
            if matches!(key,"up"|"down") {
                state.query.update(cx,|f,cx|f.vertical(key=="down",mods.shift,w,cx));
                cx.stop_propagation();
            }
            if key=="enter" && !mods.shift && !event.is_held && !state.query.read(cx).content.trim().is_empty() {
                self.metadata_lookup(false,w,cx);
            }
            if key=="escape" {self.focus.focus(w,cx);}
            return true;
        }
        if editing {
            let Some(edit)=state.editing.clone() else {return true;};
            if keywords::is_tag(edit.key) {
                let remove = key == "backspace" && state.field.read(cx).content.is_empty();
                if remove || matches!(key, "enter" | "," | "comma") {
                    self.update_draft(remove, w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                } else if key == "escape" {
                    self.work.metadata.editing = None;
                    self.focus.focus(w, cx);
                    cx.notify();
                    cx.stop_propagation();
                }
                return true;
            }
            match key {
                "enter" if edit.rows>1 && !cmd=>state.field.update(cx,|f,cx|f.newline(w,cx)),
                "pageup"|"pagedown" if edit.rows>1=>state.field.update(cx,|f,cx|f.paragraph_page(key=="pagedown",mods.shift,w,cx)),
                "up"|"down"=>state.field.update(cx,|f,cx|f.vertical(key=="down",mods.shift,w,cx)),
                "escape"|"enter"=>{
                    let q=&mut self.work.queues[2];
                    if key=="escape" {
                        if let Some(file)=q.active.and_then(|i|q.files.get_mut(i)) {
                            file.values_mut(edit.bulk).insert(edit.key,edit.start);
                        }
                    } else {self.flush_metadata(cx);}
                    self.work.metadata.editing=None;
                    self.focus.focus(w,cx);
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
        if !mods.shift && matches!(key,"s"|"d"|"x"|"c") {
            if key == "s" && state.query.read(cx).content.trim().is_empty() {return false;}
            if key != "s" && self.metadata_active().is_none() {return false;}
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
        if key == "delete" {
            if !event.is_held {
                if let Some(g) = state.tree.selected { self.ask_metadata(Menu::MetaRemove(g), w, cx); }
                else if let Some(i) = self.work.queues[2].active { self.metadata_remove(Row::File(i), w, cx); }
            }
            cx.stop_propagation();
            return true;
        }
        // Keep the generic work queue from removing checked books with
        // Backspace or moving the selection while the form is active.
        let container = state.tree_panel.is_focused(w);
        if mods.shift || !(container || state.tree_focus.is_focused(w)) {
            return matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
                | "backspace" | "escape" | "space" | "enter");
        }
        if event.is_held { return true; }
        let state=&mut self.work.metadata;
        let q=&mut self.work.queues[2];
        match key {
            "up" | "down" => state.tree.step(q, if key == "up" { -1 } else { 1 }),
            "home" | "end" | "pageup" | "pagedown" => state.tree.page(key),
            "left" => {
                if let Some(g) = state.tree.selected.or_else(|| q.active.map(|i| state.tree.parent(i))) {
                    let expanded = !state.tree.closed(g);
                    state.tree.select(q, Row::Group(g), expanded);
                }
            }
            "right" => {
                if let Some(g) = state.tree.selected && state.tree.closed(g) {
                    state.tree.select(q, Row::Group(g), true);
                }
            }
            "space" if container => state.tree.page("pagedown"),
            "enter" if container => (),
            "enter" | "space" => match state.tree.rows.get(state.tree.cursor).copied() {
                Some(row @ Row::Group(_)) => state.tree.select(q, row, true),
                Some(Row::File(i)) if key == "space" => q.toggle(i),
                _ => (),
            },
            _=>return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
