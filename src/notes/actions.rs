use crate::*;
use super::index::Feedback;

pub(super) const COPY_FAILED: &str = "복사하지 못했습니다. 문장을 선택해 복사해 주세요.";

pub(super) fn copy_label(copied: bool) -> &'static str {
    if !copied { "문장 복사" } else if interface::current() == 2 { "コピー済み" } else { "복사됨" }
}

fn note_excerpt(text: &str) -> String {
    // The confirmation dialog limits the excerpt to 160 UTF-16 units.
    let mut units = 0;
    for (at, letter) in text.char_indices() {
        units += letter.len_utf16();
        if units > 160 { return format!("{}…", &text[..at]); }
    }
    text.to_owned()
}

impl Desk {
    pub fn probe_notes(&mut self, op: &str, w: &mut Window, cx: &mut Context<Self>) {
        match op {
            "organize-notes" => self.go(Route::Notes,w,cx),
            "organize-notes-query" => {
                self.notebook.search.update(cx, |f,cx| f.set("그림자 간직한",w,cx));
            }
            "organize-notes-style" => {
                self.notebook.filter.style=Some(1);
                self.notebook.filter.color=Some(6);
                self.notebook.filter.by_book=true;
                self.notebook.change();
            }
            "organize-notes-books" => self.open_toolbar_menu(("notes-filter", super::Kind::Book as usize),
                Menu::NoteFilter(super::Kind::Book), &self.notebook.scroll.clone(), w, cx),
            "organize-notes-choose" => {
                let id=self.lib.notes[self.notebook.catalog.indices[0]].0;
                self.choose_note_book(Some(id),w,cx);
            }
            "organize-notes-export" => self.pop(Menu::NoteExport,w,cx),
            "organize-notes-ask" => {
                let index=self.notebook.catalog.indices[0];
                self.ask_delete_note(index,w,cx);
            }
            "organize-notes-cancel" => {
                self.menu=Menu::None;
                self.focus.focus(w,cx);
            }
            "organize-notes-remove" => {
                let Menu::DeleteNote(index)=self.menu else {panic!("missing confirmation")};
                assert_eq!(self.lib.notes[index].1.text,"그림자를 간직한 조약돌 · 주석 확인용");
                assert!(profile::root().canonicalize().unwrap().starts_with(std::env::temp_dir().canonicalize().unwrap()));
                self.delete_note(index,w,cx);
            }
            "organize-notes-reset" => self.reset_note_filters(w,cx),
            _ => unreachable!(),
        }
    }

    pub fn notes_count(&self) -> usize { self.notebook.catalog.indices.len() }

    #[cfg(feature="visual-checks")]
    pub(crate) fn probe_note_feedback(&mut self, op: &str, cx: &mut Context<Self>) {
        assert!(self.automated && self.menu == Menu::None && self.browser.route == Route::Notes);
        let value = if op == "note-copy-failed" { Feedback::CopyFailed } else { Feedback::DeleteFailed };
        self.note_feedback(value, cx);
    }

    fn note_feedback(&mut self, value: Feedback, cx: &mut Context<Self>) {
        let token = (value, std::time::Instant::now());
        self.notebook.feedback = Some(token);
        cx.notify();
        if self.browser.route == Route::Dashboard { return; }
        cx.spawn(async move |desk, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
            let _ = desk.update(cx, |s, cx| {
                if s.notebook.feedback == Some(token) {
                    s.notebook.feedback = None;
                    cx.notify();
                }
            });
        }).detach();
    }

    pub fn copy_note(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_,note)) = self.lib.notes.get(index) else { return };
        let value = note.text.clone();
        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
        if cx.read_from_clipboard().and_then(|item| item.text()).as_deref()==Some(value.as_str()) {
            if self.menu == Menu::Note(index) {
                self.notice(notice::Tone::Success, "문장을 복사했습니다.", cx);
                return;
            }
            self.note_feedback(Feedback::Copied(index), cx);
        } else if self.menu == Menu::None && matches!(self.browser.route, Route::Dashboard | Route::Notes) {
            self.note_feedback(Feedback::CopyFailed, cx);
        } else {
            self.menu = Menu::CopyNote;
            self.editor.update(cx, |field, cx| {
                field.max_length = None;
                field.replace_selection(&value, w, cx);
            });
            self.editor.focus_handle(cx).focus(w,cx);
        }
    }

    pub fn ask_delete_note(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog { return; }
        if self.opening_book || self.importing_notes {
            self.message("책 열기나 주석 가져오기가 끝나면 다시 시도하세요.",cx);
            return;
        }
        let Some((id, note)) = self.lib.notes.get(index) else { return; };
        self.notebook.failed = None;
        let origin = note.stored.clone();
        if !self.automated {
            let title = &self.lib.books[*id].title;
            let question = interface::tr("이 주석을 삭제할까요? 뷰어와 대시보드에서도 사라집니다.");
            let message = format!("{title}\n{}\n\n{question}", note_excerpt(&note.text));
            if let Some(reply) = popup::yes_no(w, interface::tr("주석 삭제"), &message, cx) {
                let menu = self.menu;
                cx.spawn_in(w, async move |desk, cx| {
                    if !reply.await { return; }
                    let _ = desk.update_in(cx, |s,w,cx| {
                        if s.menu != menu || s.pending || s.saving_catalog || !s.lib.local { return; }
                        s.notebook.deleting = origin;
                        s.menu = Menu::DeleteNote(index);
                        s.delete_note(index, w, cx);
                        if s.saving_catalog { s.menu = Menu::None; }
                    });
                }).detach();
                return;
            }
        }
        self.notebook.deleting = origin;
        self.pop(Menu::DeleteNote(index),w,cx);
    }

    pub fn delete_note(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu!=Menu::DeleteNote(index) || self.pending || self.saving_catalog || !self.lib.local { return; }
        let Some((_,note)) = self.lib.notes.get(index) else { return };
        if note.stored.is_none() || note.stored!=self.notebook.deleting || self.opening_book {
            self.notebook.failed = Some("주석이 바뀌었습니다. 다시 불러와 주세요.".into());
            cx.notify();
            return;
        }
        let note = note.clone();
        self.saving_catalog = true;
        let saved = reader::active().then(|| reader::delete_in_viewer(&note,cx));
        let task = cx.background_spawn(async move { saved.unwrap_or_else(|| reader::storage::remove(note)) });
        cx.spawn_in(w,async move |desk,cx| {
            let result = task.await;
            let _ = desk.update_in(cx,|s,w,cx| {
                s.saving_catalog = false;
                if let Err(error) = result {
                    if s.menu == Menu::None && s.browser.route == Route::Notes && s.notebook.feed {
                        s.note_feedback(Feedback::DeleteFailed, cx);
                    } else if s.menu == Menu::None {
                        s.message(error.to_string(), cx);
                    } else { s.notebook.failed = Some(error.to_string()); }
                } else {
                    s.menu = Menu::None;
                    s.focus.focus(w,cx);
                    s.notebook.invalidate();
                    s.browser.selection = Selection::default();
                    let loaded = reader::storage::apply(&mut s.lib).is_ok();
                    if s.browser.route==Route::Notes { s.refresh(w,cx); }
                    if !loaded { s.message("삭제했습니다. F5로 목록을 다시 불러오세요.", cx); }
                    else if s.browser.route != Route::Notes || !s.notebook.feed { s.message("주석을 삭제했습니다.", cx); }
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn deletion_confirmation(&self, index: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().w_full().flex_none().p(px(10.)).gap(px(10.));
        let Some((id,note)) = self.lib.notes.get(index) else { return body };
        let excerpt = note_excerpt(&note.text);
        body = body.child(line(self.lib.books[*id].title.clone(),15.,690.,c.ink))
            .child(div().text_size(px(interface::size(14.))).line_height(px(interface::size(22.))).child(excerpt))
            .child(hairline(c.line))
            .child(div().w_full().line_height(px(20.)).text_color(rgb(c.muted))
                .child(interface::tr("이 주석을 삭제할까요? 뷰어와 대시보드에서도 사라집니다.").to_owned()));
        if let Some(error) = &self.notebook.failed {
            body = body.child(div().text_color(rgb(0xd04158)).child(error.clone()));
        }
        body.child(row().w_full().justify_end().gap(px(7.))
            .child(button(outline(c).child(label("취소",13.,620.,c.ink)),"note-cancel",c,cx,|s,w,cx| {
                s.menu=Menu::None;
                s.focus.focus(w,cx);
            }))
            .child(button(outline(c).child(label("삭제",13.,660.,0xd04158)),"note-delete",c,cx,
                move |s,w,cx| s.delete_note(index,w,cx))))
    }

    pub(super) fn choose_note_book(&mut self, book: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if self.notebook.filter.book != book {
            self.notebook.filter.book = book;
            self.notebook.change();
        }
        self.menu=Menu::None;
        self.focus.focus(w,cx);
    }

    #[cfg(feature="visual-checks")]
    pub(crate) fn type_note_filter(&self, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        assert_eq!(self.menu, Menu::NoteFilter(super::Kind::Book));
        let field = &self.notebook.book_query;
        field.focus_handle(cx).focus(w, cx);
        field.update(cx, |f,cx| {
            use gpui::EntityInputHandler;
            f.highlight_all(w, cx);
            f.replace_text_in_range(None, value, w, cx);
        });
    }

    pub(crate) fn focus_note_query(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.notebook.book_query.update(cx, |field, cx| field.reset(w, cx));
        self.notebook.more_books = super::index::INITIAL_BOOKS;
        self.notebook.book_query.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(crate) fn note_book_input(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.notebook.book_query.focus_handle(cx).is_focused(w) { return false; }
        let field = self.notebook.book_query.read(cx);
        if field.marked_range.is_some() { return true; }
        if matches!(key, "escape" | "tab" | "up") { return false; }
        if matches!(key, "enter" | "down") {
            if field.content.trim().is_empty() { return key != "down"; }
            if let Some(&(id, _)) = self.notebook.matching_books(&self.lib, &field.content).first() {
                if key == "down" {
                    self.focus_popup_option(("note-book", id), w, cx);
                } else {
                    self.choose_note_book(Some(id), w, cx);
                    self.restore_control(true, w, cx);
                }
            } else if key == "down" {
                return false;
            }
        }
        true
    }

    pub fn note_key(&mut self, key: &str, mods: gpui::Modifiers, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let cmd = mods.control || mods.platform;
        let alt = mods.alt;
        if self.browser.route!=Route::Notes || !self.notebook.feed || !matches!(self.menu,Menu::None|Menu::Search) { return false; }
        if cmd && key=="f" {
            self.notebook.scroll.set_offset(Point::default());
            if !self.lib.searches.is_empty() {self.start_search(w,cx);}
            else {self.notebook.search.focus_handle(cx).focus(w,cx);}
        } else if self.notebook.search.focus_handle(cx).is_focused(w) {
            if self.notebook.search.read(cx).marked_range.is_some() { return true; }
            if key=="enter" {
                cx.stop_propagation();
                let query=self.notebook.search.read(cx).content.to_string();
                self.submit_query(query,w,cx);
            } else if matches!(key, "up" | "down") && !cmd && !alt {
                self.query_arrow(key == "down", mods.shift, w, cx);
            }
        } else if cmd && !alt && self.menu == Menu::None && key == "e" {
            self.pop(Menu::NoteExport, w, cx);
        } else if !cmd && !alt && !self.tree_focus.is_focused(w) {
            if matches!(key, "left" | "right" | "enter" | "space") { return true; }
            if !Self::scroll_area_key(&self.notebook.scroll, key, w, cx) { return false; }
            self.more_notes(cx);
        } else { return false; }
        cx.notify();
        true
    }

    pub fn passage_content(&mut self, width: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let narrow = self.width - self.left() <= 430.;
        let mut content = col().w_full().flex_grow(1.).min_h(px(128.));
        if self.annotation_warning() {
            content = content.child(row().gap(px(7.)).h(px(23.)).child(line("일부 문장을 읽지 못했습니다.", 12., 450., c.muted))
                .child(button(label("다시 읽기", 12., 560., c.accent), "retry-quotes", c, cx, Self::rescan)));
        }
        let Some(index) = self.notebook.choose_quote(&self.lib, false) else {
            return content.child(crate::dashboard::empty_section("Quote", 21.,
                "기억하고 싶은 문장을 남겨보세요.", "텍스트·EPUB 뷰어에서 하이라이트를 남기면 이곳에 표시됩니다.", c).flex_grow(1.));
        };
        let id = self.lib.notes[index].0;
        self.request_cover(id, w, cx);
        let b = &self.lib.books[id];
        let note = &self.lib.notes[index].1;
        let expanded = self.notebook.quote_open;
        let gap = if narrow { 6. } else { 14. };
        let size = px(interface::size(if narrow { 16. } else { 18. }));
        let line_height = size * 1.8;
        let text: SharedString = note.text.clone().into();
        let run = TextRun { len: text.len(), font: font(classic_family()), color: rgb(c.ink).into(),
            background_color: None, underline: None, strikethrough: None };
        let wrap = px((width - 21. - gap).max(1.));
        let more = expanded || w.text_system().shape_text(text.clone(), size, &[run], Some(wrap), Some(4))
            .unwrap_or_default().iter().map(|row| row.size(line_height).height.max(line_height)).sum::<Pixels>() > line_height * 3. + px(1.);
        let node = classic_title(div().w_full().text_size(size).line_height(line_height).font_weight(FontWeight(400.)))
            .when(!expanded, |node| node.line_clamp(3));
        let quote = self.selectable(node, Passage::Annotation(index), 0, text, cx);
        let passage = col().id("quote-scroll").w_full().flex_none().child(quote);
        let mut body = col().flex_1().min_w_0().items_start();
        body = if expanded {
            let scroll = &self.notebook.quote_scroll;
            let area = passage.max_h(px(self.height * 0.45)).overflow_y_scroll()
                .when(scroll.max_offset().y > px(0.), |n| n.pr(px(10.)));
            body.child(self.scroll_region(area, scroll, 99, cx).flex_none())
        } else {
            body.child(passage)
        };
        let link = |key| {
            let t = self.bar_hover.amount(key);
            (center().rounded(px(7.)).bg(rgba((c.soft << 8) | (t * 255.) as u32)), mix(c.muted, c.accent, t))
        };
        if more {
            let key = shell::BarButton::Dashboard("passage-expand", 0);
            let (button, color) = link(key);
            let toggle = button.mt(px(2.)).min_h(px(interface::row_height(30.))).px(px(7.))
                .child(label(if expanded { "접기" } else { "펼쳐 보기" }, 12., 560., color));
            let toggle = click(toggle, "passage-expand", cx, |s,_,_| {
                s.notebook.quote_open = !s.notebook.quote_open;
                s.notebook.quote_scroll.set_offset(Point::default());
            });
            body = body.child(self.bar_button(toggle, key, cx));
        }
        let words = row().w_full().flex_none().items_start().gap(px(gap)).mb(px(27.))
            .child(icon("Quote", 21., c.accent).mt(px(3.)).opacity(0.78)).child(body);
        let book = row().min_w_0().gap(px(if narrow { 6. } else { 10. })).rounded(px(6.)).group("passage-book")
            .child(self.dashboard_cover(id, 32.).flex_none())
            .child(col().min_w_0().gap(px(3.)).child(line(b.title.clone(), 13., 605., c.ink)
                .group_hover("passage-book", move |v| v.text_color(rgb(c.accent))))
                .child(line(b.author.clone(), 12., 420., c.muted)))
            .child(icon("ChevronRight", 14., c.muted));
        let action = |glyph, key| {
            let (button, color) = link(key);
            button.size(px(36.)).child(icon(glyph, 16., color))
        };
        let copied = self.notebook.feedback() == Some(Feedback::Copied(index));
        let copy_key = shell::BarButton::Dashboard("passage-copy", 0);
        let copy = click(action(if copied { "Check" } else { "Copy" }, copy_key), "passage-copy", cx,
            move |s,w,cx| s.copy_note(index,w,cx));
        let next_key = shell::BarButton::Dashboard("passage-next", 0);
        let shuffle = action("Shuffle", next_key);
        let shuffle = if self.lib.annotation_count > 1 {
            click(shuffle, "passage-next", cx, |s,_,_| {
                s.notebook.choose_quote(&s.lib, true);
            })
        } else {
            shuffle.id("passage-next-disabled").opacity(0.4)
        };
        let controls = row().flex_none().gap(px(if narrow { 0. } else { 4. }))
            .child(title_hint(self.bar_button(copy, copy_key, cx), copy_label(copied), c))
            .child(title_hint(self.bar_button(shuffle, next_key, cx), "다른 문장", c));
        let footer = row().w_full().flex_none().justify_between().gap(px(if narrow { 6. } else { 10. }))
            .child(click(book, "passage-open", cx, move |s,w,cx| s.read(id,w,cx)))
            .child(controls);
        content.child(grow()).child(words).child(footer)
            .when(self.notebook.feedback() == Some(Feedback::CopyFailed), |v| {
                let error = if interface::current() == 1 { "Could not copy. Select the text to copy it manually." } else { COPY_FAILED };
                v.child(label(error, 12., 450., c.danger).whitespace_normal())
            })
    }

    pub(super) fn annotation_warning(&self) -> bool {
        self.lib.annotations_deferred || self.lib.annotation_errors>0 || self.lib.note_read_errors>0
    }
}

#[cfg(test)]
mod tests {
    use super::note_excerpt;

    #[test]
    fn delete_prompt_limits_utf16_units_without_splitting_the_last_character() {
        let sentence = "길".repeat(158);
        let full = format!("{sentence}𠮷");
        assert_eq!(note_excerpt(&full), full);
        assert_eq!(note_excerpt(&format!("{full}끝")), format!("{full}…"));
        assert_eq!(note_excerpt(&format!("{sentence}끝𠮷")), format!("{sentence}끝…"));
    }
}
