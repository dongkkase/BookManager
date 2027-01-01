use super::*;

// Match taskRows in the optimizer. The eight extra rows on each side are
// keyboard targets even though the native list only paints visible books.
fn mounted_rows(count: usize, top: f32, height: f32, unit: f32) -> std::ops::Range<usize> {
    if count <= 100 { return 0..count; }
    let size = ((height / unit).ceil() as usize + 16).min(count);
    let start = ((top / unit).floor() as usize).saturating_sub(8).min(count - size);
    start..start + size
}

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
        else { (3. * interface::size(12.) + 10.).max(47.) }
    }

    fn queue_viewport(&self, scroll: &ScrollHandle) -> Bounds<Pixels> {
        let mut viewport = scroll.bounds();
        if self.compare {
            let header = (viewport.top() - self.compare_table.bounds().top()).max(px(0.));
            viewport.origin.y -= header;
            viewport.size.height += header;
        }
        viewport
    }

    fn queue_rows(&self, scroll: &ScrollHandle) -> std::ops::Range<usize> {
        let height = self.queue_viewport(scroll).size.height;
        mounted_rows(self.visible.len(), f32::from(-scroll.offset().y), f32::from(height), self.queue_row_height())
    }

    pub(super) fn mounted_button(&self) -> Option<(usize, bool)> {
        let (id, remove) = self.queue_button?;
        let scroll = self.scroll.0.borrow().base_handle.clone();
        self.visible[self.queue_rows(&scroll)].contains(&id).then_some((id, remove))
    }

    fn focus_row(&mut self, pos: usize, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(&index) = self.visible.get(pos) else { return; };
        self.queue_button = None;
        self.queue_focus.focus(w, cx);
        self.activate(index, w, cx);
        let animate = crate::style::scroll::capture([&self.queue_panel, &self.body]);
        if self.count() > 4 {
            keyboard::reveal(&self.queue_panel, self.scroll.0.borrow().base_handle.bounds());
        } else {
            self.body.set_offset(Point::default());
        }
        animate(w, cx);
    }

    fn scroll_resources(&self, key: &str, w: &Window, cx: &mut App) -> bool {
        match key {
            "left" | "right" => crate::style::scroll::horizontal(&self.table, key, w, cx),
            "pageup" | "pagedown" => {
                // The sticky table header has 36px of scroll-padding-top.
                let page = keyboard::page_step(self.table.bounds().size.height - px(36.));
                crate::style::scroll::step(&self.assets, if key == "pageup" { page } else { -page }, w, cx);
            }
            _ => return Desk::scroll_area_key(&self.assets, key, w, cx),
        }
        true
    }

    fn queue_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Desk>) {
        let key = event.keystroke.key.as_str();
        if self.compare && key == "escape" && self.queue_button.is_none() {
            self.compare_books(false);
            return;
        }
        if self.queue_button.is_some() {
            let Some((id, remove)) = self.mounted_button() else { return; };
            if self.count() > 4 && !event.keystroke.modifiers.alt {
                let scroll = self.scroll.0.borrow().base_handle.clone();
                if Desk::scroll_area_key(&scroll, key, w, cx) { return; }
            }
            if !event.is_held && (key == "space" || remove && key == "enter") {
                if remove {
                    self.exclude(Some(id), w, cx);
                } else {
                    self.toggle_button(id, event.keystroke.modifiers.shift, w, cx);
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
        field.update(cx, |v, cx| v.set_step(&value.to_string(), w, cx));
    }

    pub(in crate::work::tools) fn epub_composing(&self, cx: &App) -> bool {
        let t = &self.work.tools.epub;
        t.numbers().map(|(f, _)| f).chain([&t.filters.books, &t.filters.assets]).any(|f| f.read(cx).marked_range.is_some())
    }

    pub(crate) fn skip_inactive_epub_mode(&self, reverse: bool, w: &mut Window, cx: &mut App) {
        if self.work.tools.current != Tool::Epub { return; }
        if let Some(ElementId::NamedInteger(name, index)) = self.keys.page_focus(w)
            && name == "epub-set-mode" && let Some(book) = self.work.tools.epub.selected()
            && (index == 1) != book.settings.general.manual {
            if reverse { w.focus_prev(cx); } else { w.focus_next(cx); }
        }
    }

    pub(crate) fn epub_queue_tab(&mut self, reverse: bool, entering: bool, w: &mut Window, cx: &mut App) -> bool {
        if self.work.tools.current != Tool::Epub { return false; }
        let t = &mut self.work.tools.epub;
        let gap = t.removed_row.filter(|_| !entering && t.removed_origin.is_focused(w));
        if gap.is_none() && !t.queue_focus.is_focused(w) { return false; }
        let scroll = t.scroll.0.borrow().base_handle.clone();
        let rows = t.queue_rows(&scroll);
        // Scrolling beyond the mounted rows drops the old button. Tab
        // resumes at the first checkbox and Shift+Tab at the list itself.
        let pos = t.queue_button.and_then(|(id, remove)| {
            t.visible[rows.clone()].iter().position(|&i| i == id)
                .map(|p| 1 + (rows.start + p) * 2 + usize::from(remove))
        }).unwrap_or(0);
        let first = 2 * rows.start + 1;
        let end = 2 * rows.end;
        let next = if let Some(slot) = gap {
            let boundary = slot.clamp(rows.start, rows.end);
            if !reverse && boundary == rows.end { return false; }
            t.queue_focus.focus(w, cx);
            if !reverse { boundary * 2 + 1 } else if boundary == rows.start { 0 } else { boundary * 2 }
        } else if entering {
            if reverse { end } else { 0 }
        } else if reverse {
            if pos == 0 && t.queue_button.is_none() { return false; }
            if pos <= first { 0 } else { pos - 1 }
        } else {
            if pos >= end { return false; }
            if pos == 0 { first } else { pos + 1 }
        };
        // Virtual rows share one focus handle. Tab still enters a new control
        // after the previous key dismissed its tooltip.
        self.keys.hints = Default::default();
        t.remove_bounds.set(None);
        t.queue_button = if next == 0 { None } else {
            let i = (next - 1) / 2;
            if t.count() > 4 {
                let side = px(if next % 2 == 0 { 27. } else { interface::size(15.) });
                let viewport = t.queue_viewport(&scroll);
                let unit = t.queue_row_height();
                let mut control = scroll.bounds();
                control.origin.y += scroll.offset().y + px(unit * i as f32) + (px(unit) - side) * 0.5;
                control.size.height = side;
                let before = scroll.offset();
                keyboard::reveal_navigation_in(&scroll, control, viewport, px(0.));
                crate::style::scroll::reveal(&scroll, before, w, cx);
            } else {
                crate::style::scroll::reveal_item(&t.cards, i, w, cx);
            }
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
        let control = self.toolbar_target(w).map(|(id, _)| id);
        let resource = control.is_some_and(|id| id.starts_with("epub-item-"));
        let settings = control.is_some_and(|id| id.starts_with("epub-set-"));
        let has_control = control.is_some();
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
                "down" | "enter" if !t.visible.is_empty() => t.focus_row(0, w, cx),
                "up" | "down" if !cmd && !k.modifiers.alt => {
                    t.filters.books.update(cx, |f, cx| f.vertical(key == "down", k.modifiers.shift, w, cx));
                }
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
        } else if (t.table_focus.is_focused(w) || resource) && !cmd && !k.modifiers.alt {
            let scroll = if !resource && key == "space" {
                if k.modifiers.shift { "pageup" } else { "pagedown" }
            } else { key };
            if !t.scroll_resources(scroll, w, cx) { return true; }
        } else if settings && !cmd && !k.modifiers.alt && matches!(key, "home" | "end" | "pageup" | "pagedown" | "up" | "down") {
            Self::scroll_area_key(&t.settings, key, w, cx);
        } else if t.queue_focus.is_focused(w) && !cmd {
            t.queue_key(event, w, cx);
        } else if !event.is_held {
            match key {
                "o" if cmd => self.choose_work_files(false, w, cx),
                "a" if cmd => t.check_all(false, false, cx),
                "f" if cmd && t.count() > 4 => t.filters.books.focus_handle(cx).focus(w, cx),
                "f5" => self.inspect_epub(w, cx),
                "escape" if t.compare && !has_control => t.compare_books(false),
                _ => return true,
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::mounted_rows;

    #[test]
    fn optimizer_queue_tabs_follow_the_mounted_books_at_each_scale() {
        assert_eq!(mounted_rows(0, 0., 365., 40.), 0..0);
        assert_eq!(mounted_rows(100, 3210., 365., 40.), 0..100);
        assert_eq!(mounted_rows(148, 5589., 365., 40.), 122..148);
        assert_eq!(mounted_rows(148, 9721., 194., 67.), 129..148);
        assert_eq!(mounted_rows(148, 7016., 278., 49.), 126..148);
        assert_eq!(mounted_rows(148, 912., 365., 40.), 14..40);
    }
}
