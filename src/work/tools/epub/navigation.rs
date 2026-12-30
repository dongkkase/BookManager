use super::*;

impl Editor {
    pub(super) fn clear_query(&mut self, w: &mut Window, cx: &mut Context<Desk>) {
        self.filters.condition = 0;
        self.filters.books.update(cx, |v, cx| v.set("", w, cx));
        self.refilter(cx);
    }

    pub(super) fn compare_books(&mut self, compare: bool) {
        self.compare = compare && self.count() > 4;
        self.queue_button = None;
        self.queue_panel.set_offset(Point::default());
        self.compare_table.set_offset(Point::default());
        if let Some(pos) = self.visible.iter().position(|&i| Some(i) == self.active) {
            self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn queue_row_height(&self) -> f32 {
        if self.compare { (style::header_hit() + 6.).max(40.) }
        else { (interface::size(13.) * 1.35 + interface::size(11.) * 1.4 + 16.).ceil().max(47.) }
    }

    fn focus_row(&mut self, pos: usize, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(&index) = self.visible.get(pos) else { return; };
        self.queue_button = None;
        self.queue_focus.focus(w, cx);
        self.activate(index, w, cx);
        if self.count() > 4 {
            keyboard::reveal(&self.queue_panel, self.scroll.0.borrow().base_handle.bounds());
        } else {
            self.body.set_offset(Point::default());
        }
    }

    fn queue_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Desk>) {
        let key = event.keystroke.key.as_str();
        if self.compare && key == "escape" {
            self.compare_books(false);
            return;
        }
        if let Some((id, remove)) = self.queue_button {
            if !event.is_held && (key == "space" || remove && key == "enter") {
                if remove {
                    self.exclude(Some(id), w, cx);
                    self.queue_button = None;
                } else {
                    self.toggle(id, event.keystroke.modifiers.shift, cx);
                    if !self.visible.contains(&id) { self.queue_button = None; }
                }
            }
            return;
        }
        let Some(last) = self.visible.len().checked_sub(1) else { return; };
        let pos = self.visible.iter().position(|&i| Some(i) == self.active);
        let height = self.scroll.0.borrow().base_handle.bounds().size.height;
        let cards = self.count() <= 4;
        let jump = if cards { 1 } else { (f32::from(height) / self.queue_row_height()).max(1.) as usize };
        let next = match key {
            "home" => 0,
            "end" => last,
            "left" | "right" if !cards => return,
            "up" | "left" => pos.unwrap_or(0).saturating_sub(1),
            "down" | "right" => pos.map_or(0, |p| p + 1),
            "pageup" => pos.unwrap_or(0).saturating_sub(jump),
            "pagedown" => pos.map_or(jump - 1, |p| p + jump),
            "space" => {
                if let Some(p) = pos && !event.is_held { self.toggle(self.visible[p], event.keystroke.modifiers.shift, cx); }
                return;
            }
            "enter" if self.compare => { self.compare_books(false); return; }
            _ => return,
        };
        self.focus_row(next.min(last), w, cx);
    }

    pub(super) fn focused_number(&self, w: &Window, cx: &App) -> Option<(Entity<TextInput>, bool)> {
        self.numbers().find(|(f, _)| f.focus_handle(cx).is_focused(w)).map(|(f, q)| (f.clone(), q))
    }

    fn numbers(&self) -> impl Iterator<Item = (&Entity<TextInput>, bool)> {
        std::iter::once((&self.dimension, false)).chain(self.overrides.values()
            .flat_map(|f| [(&f[0], true), (&f[1], false)]))
    }
}

impl Desk {
    pub(crate) fn select_tabbed_epub_field(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.work.tools.current != Tool::Epub { return; }
        let t = &self.work.tools.epub;
        let field = t.focused_number(w, cx).map(|(f, _)| f).or_else(|| {
            [&t.filters.books, &t.filters.assets].into_iter().find(|f| f.focus_handle(cx).is_focused(w)).cloned()
        });
        if let Some(field) = field && field.read(cx).marked_range.is_none() {
            field.update(cx, |input, cx| input.highlight_all(w, cx));
        }
    }

    pub(super) fn step_epub_number(field: &Entity<TextInput>, quality: bool, up: bool, w: &mut Window, cx: &mut Context<Self>) {
        let value = field.read(cx).content.parse::<u32>().unwrap_or_default();
        let value = if up { value.saturating_add(1) } else { value.saturating_sub(1) };
        let value = if quality { value.clamp(40, 100) } else { value.min(8192) };
        field.update(cx, |v, cx| v.set(&value.to_string(), w, cx));
    }

    pub(in crate::work::tools) fn epub_composing(&self, cx: &App) -> bool {
        let t = &self.work.tools.epub;
        t.numbers().map(|(f, _)| f).chain([&t.filters.books, &t.filters.assets]).any(|f| f.read(cx).marked_range.is_some())
    }

    // The queue only mounts visible rows. Keep its tab position by book, so
    // a row leaving the viewport doesn't drop the keyboard target.
    pub(crate) fn skip_inactive_epub_mode(&self, reverse: bool, w: &mut Window, cx: &mut App) {
        if self.work.tools.current != Tool::Epub { return; }
        if let Some(ElementId::NamedInteger(name, index)) = self.keys.page_focus(w)
            && name == "epub-set-mode" && let Some(book) = self.work.tools.epub.selected()
            && (index == 1) != book.settings.general.manual {
            if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        }
    }

    pub(crate) fn epub_queue_tab(&mut self, reverse: bool, entering: bool, w: &Window) -> bool {
        if self.work.tools.current != Tool::Epub { return false; }
        let t = &mut self.work.tools.epub;
        if !t.queue_focus.is_focused(w) { return false; }
        let pos = t.queue_button.and_then(|(id, remove)| {
            t.visible.iter().position(|&i| i == id).map(|p| 1 + p * 2 + usize::from(remove))
        }).unwrap_or(0);
        let end = 2 * t.visible.len();
        let next = if entering { if reverse { end } else { 0 } }
            else if reverse { if pos == 0 { return false; } pos - 1 }
            else { if pos == end { return false; } pos + 1 };
        // Virtual rows share one focus handle. Tab still enters a new control
        // after the previous key dismissed its tooltip.
        self.keys.hints = Default::default();
        t.remove_bounds.set(None);
        t.queue_button = if next == 0 { None } else {
            let i = (next - 1) / 2;
            if t.count() > 4 { t.scroll.scroll_to_item(i, ScrollStrategy::Nearest); }
            else { t.cards.scroll_to_item(i); }
            Some((t.visible[i], next % 2 == 0))
        };
        true
    }

    pub(in crate::work::tools) fn epub_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.menu != Menu::None { return false; }
        let k = &event.keystroke;
        let cmd = k.modifiers.platform || k.modifiers.control;
        let key = k.key.as_str();
        if cmd && key == "k" { return false; }
        if self.epub_composing(cx) { return true; }
        if !cmd && matches!(key, "left" | "right" | "up" | "down")
            && let Some(ElementId::NamedInteger(name, index)) = self.keys.page_focus(w)
            && name == "epub-set-mode" {
            let manual = index == 0;
            self.work.tools.epub.mode(manual, cx);
            self.focus_tool_control(("epub-set-mode", usize::from(manual)).into(), w, cx);
            cx.stop_propagation();
            cx.notify();
            return true;
        }
        let t = &mut self.work.tools.epub;
        if let Some((field, quality)) = t.focused_number(w, cx) {
            match key {
                "up" | "down" => Self::step_epub_number(&field, quality, key == "up", w, cx),
                "enter" | "escape" => {}
                _ => return true,
            }
        } else if t.filters.books.focus_handle(cx).is_focused(w) {
            match key {
                "escape" => t.clear_query(w, cx),
                "down" | "enter" => t.focus_row(0, w, cx),
                _ => return true,
            }
        } else if t.filters.assets.focus_handle(cx).is_focused(w) {
            if key != "escape" { return true; }
            t.filters.assets.update(cx, |field, cx| field.set("", w, cx));
        } else if t.quality.is_focused(w) && !cmd {
            let Some(item) = t.selected_mut() else { return true; };
            let q = &mut item.settings.general.quality;
            *q = match key {
                "left" | "down" => q.saturating_sub(1),
                "right" | "up" => q.saturating_add(1),
                "home" => 40, "end" => 100,
                "pageup" => q.saturating_add(6),
                "pagedown" => q.saturating_sub(6),
                _ => return true,
            }.clamp(40, 100);
            t.changed(cx);
        } else if t.table_focus.is_focused(w) && !cmd {
            if matches!(key, "left" | "right") {
                let offset = t.table.offset();
                let dx = if key == "left" { px(36.) } else { px(-36.) };
                t.table.set_offset(point((offset.x + dx).clamp(-t.table.max_offset().x, px(0.)), offset.y));
            } else if !layout::scroll_key(&t.assets, key) {
                return true;
            }
        } else if t.queue_focus.is_focused(w) && !cmd {
            if matches!(key, "backspace" | "delete") && t.queue_button.is_none() && !event.is_held {
                t.exclude(None, w, cx);
            } else {
                t.queue_key(event, w, cx);
            }
        } else if !event.is_held {
            match key {
                "o" if cmd => self.choose_work_files(false, w, cx),
                "a" if cmd => t.check_all(false, false, cx),
                "f" if cmd && t.count() > 4 => t.filters.books.focus_handle(cx).focus(w, cx),
                "f5" => self.inspect_epub(w, cx),
                "escape" if t.compare => t.compare_books(false),
                "escape" => self.focus.focus(w, cx),
                _ => return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
