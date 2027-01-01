use super::*;

impl Desk {
    // Only a viewport of file controls is mounted. Keep one focus handle for
    // the table and a logical position for the current row and button.
    pub(crate) fn art_queue_tab(&mut self, reverse: bool, entering: bool, w: &Window) -> bool {
        if self.work.tools.current != Tool::Cover { return false; }
        let t = &mut self.work.tools.covers;
        if !t.queue_focus.is_focused(w) { return false; }
        let q = &self.work.queues[SLOT];
        let handle = q.scroll.0.borrow().base_handle.clone();
        let top = -f32::from(handle.offset().y);
        let height = f32::from(handle.bounds().size.height);
        let header = interface::row_height(34.);
        let geometry = t.groups.geometry();
        let count = t.groups.rows.len() * 3;
        let pos = t.queue_button.map_or(0, |(r, i)| r * 3 + i + 1);
        let mut target = if entering { if reverse { count } else { 0 } }
            else if reverse { if pos == 0 { return false; } pos - 1 } else { pos + 1 };
        while target > 0 {
            if target > count { return false; }
            let row = (target - 1) / 3;
            let Some(r) = geometry.tab_row(row, reverse, top, height + header) else {
                if reverse { break; }
                return false;
            };
            if r != row { target = r * 3 + if reverse { 3 } else { 1 }; }
            let col = (target - 1) % 3;
            let file = if let Row::File(i) = t.groups.rows[r] { Some(&q.files[i]) } else { None };
            if col == 1 && file.is_some_and(|f| !t.can_preview(f)) {
                target = if reverse { target - 1 } else { target + 1 };
                continue;
            }
            t.queue_button = Some((r, col));
            if height > 0. {
                let offset = geometry.reveal_control(r, col, top, height, header);
                handle.set_offset(point(px(0.), px(-offset)));
            }
            let right = col == 2 || col == 1 && file.is_some();
            t.table.set_offset(point(if right { -t.table.max_offset().x } else { px(0.) }, px(0.)));
            return true;
        }
        t.queue_button = None;
        true
    }

    pub(crate) fn select_tabbed_cover_query(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.tools.current != Tool::Cover { return; }
        let query = &self.work.tools.covers.picker;
        if query.focus_handle(cx).is_focused(w) && query.read(cx).marked_range.is_none() {
            query.update(cx, |input, cx| input.highlight_all(w, cx));
        }
    }

    pub(super) fn art_row_command(&mut self, r: usize, col: usize, double: bool, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.covers;
        let Some(row) = t.groups.rows.get(r).copied() else { return; };
        t.queue_focus.focus(w, cx);
        t.queue_button = Some((r, col));
        match (row, col) {
            (Row::Group(g), 0) => t.groups.fold(g),
            (Row::Group(g), 1) => {
                if double { t.groups.fold(g); }
                self.choose_cover_folder(g, w, cx);
            }
            (Row::Group(g), _) => self.remove_tool_group(g, w, cx),
            (Row::File(i), 0) => self.work.queues[SLOT].toggle(i),
            (Row::File(i), 1) => {
                if t.can_preview(&self.work.queues[SLOT].files[i]) {
                    t.help_scroll.set_offset(Point::default());
                    t.names_scroll.set_offset(Point::default());
                    self.pop(Menu::ArtNames(i), w, cx);
                }
            }
            (Row::File(i), _) => self.remove_art_file(i, w, cx),
        }
        cx.notify();
    }

    pub(in crate::work::tools) fn cover_tool_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let cmd = mods.platform || mods.control;
        if matches!(self.menu, Menu::ArtNames(_) | Menu::ArtHelp) {
            self.art_help_key(key, mods.shift, e.is_held, w, cx);
        } else if self.menu == Menu::ArtRemote {
            if key == "escape" && !e.is_held { self.dismiss_tool_menu(w, cx); }
            else if key == "enter" && !e.is_held { self.accept_remote_cover(w, cx); }
            else { return false; }
        } else if self.menu == Menu::None {
            let t = &self.work.tools.covers;
            let q = &self.work.queues[SLOT];
            if cmd && key == "k" { return false; }
            if key == "escape" { return true; }
            if t.picker.focus_handle(cx).is_focused(w) {
                if t.picker.read(cx).marked_range.is_some() { return true; }
                if key == "enter" && !e.is_held { self.begin_art_search(1, w, cx); }
                else { return true; }
            } else if cmd {
                if !e.is_held {
                    match key {
                        "v" if t.report.is_none() => self.tool_paste(w, cx),
                        "o" => self.choose_work_files(false, w, cx),
                        "a" => self.work.queues[SLOT].check_all(true),
                        _ => return true,
                    }
                }
            } else if t.drop_focus.is_focused(w) {
                let scroll = if key == "space" { if mods.shift { "pageup" } else { "pagedown" } } else { key };
                if !layout::scroll_key(&t.drop_scroll, scroll) { return false; }
            } else if t.split_focus.is_focused(w) {
                let l = panel::Layout::new(self);
                let height = match key {
                    "home" => l.minimum, "end" => l.maximum, "up" => l.files - 24., "down" => l.files + 24.,
                    _ => return true,
                };
                self.resize_tool_height(height);
            } else if t.queue_focus.is_focused(w) {
                if matches!(key, "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown") {
                    keyboard::reveal(&t.body, t.table.bounds());
                }
                match key {
                    "enter" if t.queue_button.is_some_and(|(r, col)| col == 0 && matches!(t.groups.rows.get(r), Some(Row::File(_)))) => {}
                    "space" | "enter" if !e.is_held && let Some((r, col)) = t.queue_button => self.art_row_command(r, col, false, w, cx),
                    "up" | "down" | "home" | "end" if t.queue_button.is_none() => {
                        if let Some(i) = t.groups.adjacent(q.active, key) {
                            if q.active != Some(i) || t.group_selected {
                                self.tool_select_file(i, false, w, cx);
                            } else {
                                self.work.tools.covers.groups.reveal(q, i, false);
                            }
                        }
                    }
                    "left" | "right" => {
                        let dx = px(if key == "left" { 40. } else { -40. });
                        let x = (t.table.offset().x + dx).clamp(-t.table.max_offset().x, px(0.));
                        t.table.set_offset(point(x, px(0.)));
                    }
                    "up" | "down" | "home" | "end" | "pageup" | "pagedown" => {
                        Self::scroll_area_key(&q.scroll.0.borrow().base_handle, key, w, cx);
                    }
                    _ => return true,
                }
            } else { return true; }
        } else { return false; }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
