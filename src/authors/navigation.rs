use super::*;
use crate::keyboard::{reveal, reveal_column};

pub(super) const TABS: [(Tab, &str, &str); 4] = [
    (Tab::Edit, "프로필 편집", "ToolPen"),
    (Tab::Find, "프로필 찾기", "ToolUser"),
    (Tab::Pictures, "프로필 사진 찾기", "ToolMagnifyingGlass"),
    (Tab::Upload, "프로필 사진 업로드", "ToolImage"),
];

impl Editor {
    pub(super) fn sources(&self) -> &'static [(&'static str, &'static str)] {
        let count = search::SOURCES.len() - usize::from(self.tab == Tab::Find);
        &search::SOURCES[..count]
    }

    fn composing(&self, cx: &App) -> bool {
        self.inputs.iter().chain([&self.query]).any(|f| f.read(cx).marked_range.is_some())
    }
}

impl Desk {
    pub(crate) fn portrait_scroll(&self, index: usize) -> ScrollHandle {
        self.portraits.editor.as_ref().map(|e| if index == 65 { e.scroll.clone() }
            else { e.preview_scroll.clone() }).unwrap_or_default()
    }

    pub(crate) fn reveal_author_focus(&self, active: Option<(&str, Bounds<Pixels>)>, w: &Window, cx: &mut App) {
        let Some(edit) = self.portraits.editor.as_ref() else { return; };
        let animate = crate::style::scroll::capture([&edit.tab_scroll, &edit.scroll, &edit.preview_scroll]);
        if let Some((name, bounds)) = active {
            match name {
                "author-tab" => { reveal_column(&edit.tab_scroll, bounds); }
                "author-result" | "profile-more" | "author-source-link" => { reveal(&edit.scroll, bounds); }
                "author-edit-photo" | "profile-credit" | "profile-link" => { reveal(&edit.preview_scroll, bounds); }
                _ => {}
            }
        } else if edit.tab == Tab::Edit
            && let Some(i) = edit.inputs.iter().position(|field| field.focus_handle(cx).is_focused(w)) {
            let mut bounds = edit.positions[i].get();
            if i == 4 {
                // Keep the first caret visible without pulling the entire textarea into view.
                let face = Lettering::workspace(13., 400., self.c.ink);
                let line = face.shape("M", w);
                let caret = line.ascent.round() + line.descent.round();
                bounds.origin.y = bounds.bottom() - px(edit.biography_height) + px(11.);
                bounds.size.height = (px(leading(face.size, 1.7)) + caret) * 0.5;
            }
            crate::keyboard::reveal_navigation(&edit.scroll, bounds);
        }
        animate(w, cx);
    }

    pub(super) fn author_source(&mut self, pick: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        if edit.busy { return; }
        if let Some(slot) = pick.or(edit.source_picker) {
            let Some(&(source, _)) = edit.sources().get(slot) else { return; };
            edit.source_picker = None;
            if edit.source != source {
                edit.reset_results();
                edit.source = source;
                edit.photo_edit = None;
                edit.photo_source = None;
                if edit.tab == Tab::Pictures { edit.photo_provider = source; }
                else { edit.profile_provider = source; }
            }
        } else {
            edit.source_picker = edit.sources().iter().position(|&(source, _)| source == edit.source);
        }
        self.focus_popup_option("author-source", w, cx);
        cx.notify();
    }

    pub(crate) fn author_navigation(&mut self, e: &KeyDownEvent, tab: bool, source: bool,
        w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.portraits.editor.as_mut() else { return false; };
        if edit.composing(cx) { return false; }
        let key = e.keystroke.key.as_str();
        if let Some(cursor) = edit.source_picker {
            let count = edit.sources().len();
            let next = match key {
                "up" => cursor.saturating_sub(1),
                "down" => (cursor + 1).min(count - 1),
                "home" => 0,
                "end" => count - 1,
                "escape" => { edit.source_picker = None; return true; }
                "tab" => { self.author_source(Some(cursor), w, cx); return false; }
                "enter" | "space" => { self.author_source(Some(cursor), w, cx); return true; }
                _ => return true,
            };
            edit.source_picker = Some(next);
            return true;
        }
        if source && matches!(key, "up" | "down") {
            self.author_source(None, w, cx);
            return true;
        }
        if tab {
            let index = TABS.iter().position(|item| item.0 == edit.tab).unwrap();
            let next = match key {
                "left" => (index + TABS.len() - 1) % TABS.len(),
                "right" => (index + 1) % TABS.len(),
                "home" => 0,
                "end" => TABS.len() - 1,
                _ => return false,
            };
            self.author_tab(TABS[next].0, w, cx);
            return true;
        }
        false
    }

    pub(super) fn cancel_author_choice(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_mut() else { return; };
        edit.pending_profile = None;
        cx.on_next_frame(w, |s, w, cx| {
            if matches!(s.menu, Menu::AuthorEdit(_)) { s.focus_popup_option("author-use", w, cx); }
        });
        cx.notify();
    }

    pub(super) fn close_author(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving_catalog { return; }
        self.portraits.editor = None;
        self.menu = Menu::None;
        self.restore_control(true, w, cx);
        cx.notify();
    }

    pub(crate) fn author_key(&mut self, key: &str, shift: bool, cmd: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.portraits.editor.as_ref() else { return; };
        if edit.composing(cx) { return; }
        let query = edit.query.focus_handle(cx).is_focused(w);
        let description = edit.inputs[4].focus_handle(cx).is_focused(w);
        match key {
            "escape" if edit.pending_profile.is_some() => self.cancel_author_choice(w, cx),
            "escape" => self.close_author(w, cx),
            _ if edit.pending_profile.is_some() => return,
            "enter" if query && !edit.busy => self.author_search(cx),
            "enter" if description && !cmd => edit.inputs[4].update(cx, |f, cx| f.newline(w, cx)),
            "up" | "down" if description => edit.inputs[4].update(cx, |f, cx| f.vertical(key == "down", shift, w, cx)),
            "enter" if edit.tab == Tab::Edit && (cmd || edit.inputs.iter().any(|f| f.focus_handle(cx).is_focused(w))) =>
                self.author_save(w, cx),
            "v" if cmd && edit.accepts_drop() && !query => self.author_paste(cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Desk {
    pub(crate) fn author_web_picture(&self, index: usize, cx: &App) -> Option<crate::work::WebPicture> {
        let edit = self.portraits.editor.as_ref()?;
        if !matches!(self.menu, Menu::AuthorEdit(_)) || !edit.google() || !edit.accepts_drop() { return None; }
        let item = edit.current(cx)?.items.get(index)?;
        Some(crate::work::WebPicture {
            guard: edit.task.clone(), back: !edit.photo_history.is_empty(),
            address: (!item.photo_url.is_empty()).then(|| item.photo_url.clone()),
            picture: self.portraits.thumbnails.get(&item.photo_url).cloned().flatten(),
        })
    }

    pub(crate) fn author_picture_action(&mut self, index: usize, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        match row {
            0 => self.use_candidate(index, w, cx),
            3 => {
                let Some(e) = self.portraits.editor.as_mut() else { return; };
                let Some(report) = e.photo_history.pop_back() else { return; };
                e.stop();
                e.selected = None;
                e.query.update(cx, |f, cx| f.set(&report.query, w, cx));
                e.report = Some(report);
                e.shown = 24;
                e.scroll = ScrollHandle::new();
                e.report_notice();
            }
            4 => self.author_search(cx),
            _ => {}
        }
    }
}

