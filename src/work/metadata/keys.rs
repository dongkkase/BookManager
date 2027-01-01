use super::*;
use tree::Row;

fn reveal_horizontal(scroll: &ScrollHandle, target: Bounds<Pixels>, w: &Window, cx: &mut App) {
    let viewport = scroll.bounds();
    if viewport.size.width <= px(0.) { return; }
    let offset = scroll.offset();
    let delta = (viewport.left() - target.left()).max(px(0.)) + (viewport.right() - target.right()).min(px(0.));
    let x = (offset.x + delta).clamp(-scroll.max_offset().x, px(0.));
    scroll.set_offset(point(x, offset.y));
    crate::style::scroll::reveal(scroll, offset, w, cx);
}

impl Desk {
    pub(crate) fn focus_metadata_volume(&self, next: bool, button: &FocusHandle, w: &mut Window, cx: &mut Context<Self>) {
        let state = &self.work.metadata;
        let sibling = self.work.queues[2].active.and_then(|i| state.tree.sibling(i, if next { 1 } else { -1 }));
        // At either end the navigation button disappears from the Tab order.
        // The newly revealed file is then the starting point in the tree.
        if sibling.is_some() { button.focus(w, cx); } else { state.volume_anchor.focus(w, cx); }
    }

    pub(crate) fn metadata_can_tab(&self, cx: &App) -> bool {
        let state = &self.work.metadata;
        state.field.read(cx).marked_range.is_none() && state.query.read(cx).marked_range.is_none()
            && state.filter.read(cx).marked_range.is_none()
    }

    // The tree uses one GPUI focus handle even for very large queues. Tab
    // visits the group buttons and file checkboxes without selecting a book.
    pub(crate) fn metadata_tree_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((index, position)) = self.work.metadata.picks.after_options.take()
            && position.is_focused(w) {
            self.focus_metadata_select(index, None, w, cx);
        }
        let state = &mut self.work.metadata;
        let tree = &mut state.tree;
        if (state.volume_anchor.is_focused(w) || state.remove_anchor.is_focused(w) && state.resume_file)
            && let Some(i) = self.work.queues[2].active.filter(|&i| i < tree.len) {
            tree.focus(tree.position(Row::File(i)).saturating_sub(usize::from(reverse)), w, cx);
            state.tree_focus.focus(w, cx);
            return;
        }
        if state.tree_focus.is_focused(w)
            && let Some(next) = tree.cursor.checked_add_signed(if reverse { -1 } else { 1 })
            && next < tree.rows.len() {
            tree.focus(next, w, cx);
            return;
        }
        if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        if state.tree_focus.is_focused(w) {
            tree.focus(if reverse { tree.rows.len().saturating_sub(1) } else { 0 }, w, cx);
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
        let field = if matches!(name, "meta-edit" | "meta-pick") {
            self.metadata_active().and_then(|file| file.media().sections().get(index / 200))
                .and_then(|(_, fields)| fields.get((index / 2) % 100)).copied()
        } else {
            None
        };
        let state = &mut self.work.metadata;
        if let Some(bounds) = bounds {
            let before = state.scroll.offset();
            match name {
                "meta-action" => reveal_horizontal(&state.action_scroll, bounds, w, cx),
                "meta-tab" => reveal_horizontal(&state.tab_scroll, bounds, w, cx),
                "meta-save" | "meta-auto" => reveal_horizontal(&state.bottom_scroll, bounds, w, cx),
                "meta-edit" | "meta-copy" | "meta-choice" | "meta-chip" | "meta-number" | "meta-pick" | "meta-all" => {
                    state.travel = None;
                    // A textarea reveals the caret once its wrapped lines are laid out.
                    if !field.is_some_and(fields::long) {
                        let mut target = bounds;
                        if name == "meta-choice" {
                            // The label is clickable, but focus belongs to the checkbox.
                            target.size.height = px(interface::size(15.));
                            target.origin.y = bounds.center().y - target.size.height * 0.5;
                        }
                        keyboard::reveal_navigation(&state.scroll, target);
                    }
                }
                name if name.starts_with("meta-art-") => {
                    state.travel = None;
                    keyboard::reveal_navigation(&state.scroll, bounds);
                }
                _ => {}
            }
            if before != state.scroll.offset() {
                crate::style::scroll::reveal(&state.scroll, before, w, cx);
            }
        }
        if let Some(key) = field {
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
        if self.discovery_key(event,w,cx) {return true;}
        if self.work.tab!=Tab::Metadata {return false;}
        let key=event.keystroke.key.as_str();
        let mods=event.keystroke.modifiers;
        let cmd=mods.platform || mods.control;
        let shortcut = matches!(key, "f" | "s") && !mods.alt && mods.platform != mods.control && mods.secondary(cx);
        if self.work.queues[2].files.is_empty() {
            // Only the drop target is mounted until the first book is added.
            if shortcut {
                cx.stop_propagation();
                return true;
            }
            return false;
        }
        if self.menu == Menu::MetaPick {
            let state = &self.work.metadata;
            if !shortcut || !state.picking.is_some_and(|(key, _)| lookup::searchable(key))
                || state.filter.read(cx).marked_range.is_some() {
                return self.metadata_option_key(event, w, cx);
            }
            if event.is_held { return true; }
            self.dismiss_metadata_picker(true, w, cx);
        }
        let state=&self.work.metadata;
        if matches!(self.menu,Menu::MetaReset|Menu::MetaRemove(_)) {
            if !event.is_held && matches!(key, "escape" | "enter" | "space") { self.cancel_metadata_question(w,cx); }
            cx.stop_propagation();
            return true;
        }
        if self.menu!=Menu::None {return false;}
        let query=state.query.focus_handle(cx).is_focused(w);
        let editing=state.field.focus_handle(cx).is_focused(w);
        if query && state.query.read(cx).marked_range.is_some() || editing && state.field.read(cx).marked_range.is_some() {return true;}
        let filter = state.picks.collapsed.is_some() && state.filter.focus_handle(cx).is_focused(w);
        if filter && state.filter.read(cx).marked_range.is_some() { return true; }
        if shortcut {
            if event.is_held {return true;}
            if key == "f" {
                state.query.focus_handle(cx).focus(w,cx);
            } else if (mods.shift && self.work.queues[2].checked > 0) || (!mods.shift && self.metadata_active().is_some()) {
                self.metadata_save(mods.shift,w,cx);
            }
            cx.stop_propagation();
            return true;
        }
        if filter {
            let state = &mut self.work.metadata;
            match key {
                "down" => {
                    state.picks.collapsed = None;
                    state.picks.navigate(state.picks.cursor + 1, true, w, cx);
                    self.menu = Menu::MetaPick;
                }
                "up" => state.picks.navigate(state.picks.cursor.saturating_sub(1), true, w, cx),
                "escape" | "enter" => (),
                _ => return true,
            }
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        if query {
            if matches!(key,"up"|"down") {
                state.query.update(cx,|f,cx|f.vertical(key=="down",mods.shift,w,cx));
                cx.stop_propagation();
            }
            if key == "enter" {
                w.prevent_default();
                cx.stop_propagation();
                if !mods.shift && !event.is_held && !state.query.read(cx).content.trim().is_empty() {
                    self.metadata_lookup(false, w, cx);
                }
            }
            if key=="escape" {cx.stop_propagation();}
            return true;
        }
        if editing {
            let Some(edit)=state.editing.as_ref() else {return true;};
            if keywords::is_tag(edit.key) {
                let remove = key == "backspace" && state.field.read(cx).content.is_empty();
                if remove || matches!(key, "enter" | "," | "comma") {
                    self.update_draft(remove, w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                } else if key == "escape" {
                    cx.stop_propagation();
                }
                return true;
            }
            match key {
                "enter" if edit.rows>1 && !cmd=>state.field.update(cx,|f,cx|f.newline(w,cx)),
                "pageup"|"pagedown" if edit.rows>1=>state.field.update(cx,|f,cx|f.paragraph_page(key=="pagedown",mods.shift,w,cx)),
                "up"|"down"=>state.field.update(cx,|f,cx|f.vertical(key=="down",mods.shift,w,cx)),
                // Single-line fields keep their value and caret until the user moves focus.
                "escape" | "enter" => (),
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
        // A file checkbox is an input. It keeps focus while the list scrolls
        // and never forwards Delete or an unmodified letter to the editor.
        let target = state.tree_focus.is_focused(w)
            .then(|| state.tree.rows.get(state.tree.cursor).copied()).flatten();
        let file_check = matches!(target, Some(Row::File(_)));
        if file_check || self.keys.metadata_input_focused(w) {
            if matches!(key, "delete" | "s" | "d" | "x" | "c") {
                cx.stop_propagation();
                return true;
            }
            if file_check && matches!(key, "up" | "down" | "left" | "right") {
                if Self::scroll_area_key(&state.tree.scroll, key, w, cx) { cx.notify(); }
                cx.stop_propagation();
                return true;
            }
        }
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
        let header_arrow = matches!(key, "up" | "down" | "left" | "right") && self.keys.metadata_header_focused(w);
        if mods.shift || !(container || target.is_some() || header_arrow) {
            return matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
                | "backspace" | "escape" | "space" | "enter");
        }
        if event.is_held { return true; }
        let state=&mut self.work.metadata;
        let q=&mut self.work.queues[2];
        let before = state.tree.scroll.offset();
        match key {
            "up" | "down" => state.tree.step(q, if key == "up" { -1 } else { 1 }),
            "home" | "end" | "pageup" | "pagedown" => state.tree.page(key, w, cx),
            "left" => {
                if let Some(g) = state.tree.selected.or_else(|| q.active.map(|i| state.tree.parent(i))) {
                    let expanded = !state.tree.closed(g);
                    state.tree.select(q, Row::Group(g), expanded);
                }
            }
            "right" => {
                if let Some(g) = state.tree.selected && state.tree.closed(g) {
                    state.tree.select(q, Row::Group(g), true);
                } else if let Some(i) = q.active && state.tree.closed(state.tree.parent(i)) {
                    state.tree.show(i);
                }
            }
            "space" if container => state.tree.page("pagedown", w, cx),
            "enter" if container => (),
            "enter" | "space" => match target {
                Some(row @ Row::Group(_)) => {
                    state.tree.select(q, row, true);
                    state.tree_panel.focus(w, cx);
                }
                Some(Row::File(i)) if key == "space" => q.toggle(i),
                _ => (),
            },
            _=>return false,
        }
        if matches!(key, "up" | "down" | "left" | "right") || matches!(key, "enter" | "space") && !container {
            crate::style::scroll::reveal(&state.tree.scroll, before, w, cx);
        }
        // Collapsing a different group can shift the focused button's row.
        if let Some(Row::Group(g)) = target && matches!(key, "left" | "right") {
            state.tree.cursor = state.tree.groups[g].row;
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
