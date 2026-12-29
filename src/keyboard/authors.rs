use super::*;

// A single tab stop per virtual list keeps the cursor alive when its row is unmounted.
pub(crate) struct AuthorFocus {
    pub(crate) directory: FocusHandle,
    pub(crate) shelf: FocusHandle,
    pub(crate) index: usize,
}

impl AuthorFocus {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            directory: cx.focus_handle().tab_stop(true),
            shelf: cx.focus_handle().tab_stop(true),
            index: 0,
        }
    }
}

impl Desk {
    fn author_cursor(&self, w: &Window) -> Option<bool> {
        if !self.work.folder() || self.menu != Menu::None { return None; }
        match self.browser.route {
            Route::Author(_) if self.author_focus.directory.is_focused(w) => Some(true),
            Route::Authors | Route::Author(_) if self.author_focus.shelf.is_focused(w) => Some(false),
            _ => None,
        }
    }

    fn author_cursor_count(&self, directory: bool) -> usize {
        if directory { self.author_directory_ids().len() } else { self.browser.entries.len() }
    }

    fn show_author_cursor(&mut self, directory: bool, index: usize) {
        self.author_focus.index = index;
        if directory { self.reveal_directory_author(index); }
        else { self.reveal(index, ScrollStrategy::Nearest); }
    }

    pub(super) fn author_cursor_key(&mut self, key: &str, held: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(directory) = self.author_cursor(w) else { return false; };
        let index = self.author_focus.index;
        if matches!(key, "enter" | "space") {
            if held { return true; }
            if directory {
                if let Some(&id) = self.author_directory_ids().get(index)
                    && self.browser.route != Route::Author(id) {
                    self.go(Route::Author(id), w, cx);
                }
            } else if let Some(&entry) = self.browser.entries.get(index) {
                self.choose(index, false, false, w, cx);
                if let Entry::Author(_) = entry { self.show_entry(entry, w, cx); }
                else { self.author_focus.shelf.focus(w, cx); }
            }
            return true;
        }
        if key == "escape" && directory { return true; }
        if !matches!(key, "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown") {
            return false;
        }
        let Some(last) = self.author_cursor_count(directory).checked_sub(1) else { return false; };
        let next = if directory {
            let page = self.author_directory_page();
            match key {
                "home" => 0,
                "end" => last,
                "up" => index.saturating_sub(1),
                "down" => index + 1,
                "pageup" => index.saturating_sub(page),
                "pagedown" => index + page,
                _ => return true,
            }.min(last)
        } else {
            self.shelf_rows().target(Some(index.min(last)), key, self.browser.shelf_view(), self.grid.height)
                .unwrap_or(index.min(last))
        };
        self.show_author_cursor(directory, next);
        true
    }

    pub(super) fn step_author(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.work.folder() || self.menu != Menu::None { return false; }
        // Opening a profile focuses its heading, between the portrait and its actions.
        if matches!(self.browser.route, Route::Author(_)) && self.focus.is_focused(w) {
            let name = if back { "author-avatar" } else { "edit-author" };
            if let Some(button) = self.keys.groups[Area::Toolbar as usize].entries.iter()
                .find(|b| b.name() == name && b.present()) {
                button.focus.focus(w, cx);
                return true;
            }
        }
        let Some(directory) = self.author_cursor(w) else { return false; };
        let next = self.author_focus.index.checked_add_signed(if back { -1 } else { 1 });
        let Some(index) = next.filter(|&i| i < self.author_cursor_count(directory)) else { return false; };
        self.show_author_cursor(directory, index);
        true
    }

    pub(super) fn enter_author_tab(&mut self, back: bool, w: &Window, cx: &App) {
        if let Some(directory) = self.author_cursor(w) {
            if let Some(last) = self.author_cursor_count(directory).checked_sub(1) {
                self.show_author_cursor(directory, if back { last } else { 0 });
            }
        } else if matches!(self.browser.route, Route::Author(_)) && self.work.folder() {
            let scroll = &self.grid_scroll.0.borrow().base_handle;
            if let Some((name, rect)) = self.toolbar_target(w) {
                if matches!(name, "edit-author" | "author-avatar" | "author-clear" | "author-restore"
                    | "author-reference" | "photo-reference" | "author-sort" | "author-grid" | "author-list" | "author-more") {
                    dialog::reveal(scroll, rect);
                }
            } else if self.author_book_search.focus_handle(cx).is_focused(w)
                && let Some(rect) = self.keys.groups[Area::Toolbar as usize].entries.iter()
                    .find(|b| b.name() == "author-sort").and_then(|b| b.bounds.get()) {
                dialog::reveal(scroll, rect);
            }
        }
    }
}
