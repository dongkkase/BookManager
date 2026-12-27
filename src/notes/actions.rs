use crate::*;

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
            "organize-notes-books" => self.show_note_books(w,cx),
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

    pub fn copy_note(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_,note)) = self.lib.notes.get(index) else { return };
        let value = note.text.clone();
        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
        if cx.read_from_clipboard().and_then(|item| item.text()).as_deref()==Some(value.as_str()) {
            self.notice(notice::Tone::Success, "문장을 복사했습니다.", cx);
        } else {
            self.menu = Menu::CopyNote;
            self.editor.update(cx,|field,cx| field.replace_selection(&value,w,cx));
            self.editor.focus_handle(cx).focus(w,cx);
        }
    }

    pub fn ask_delete_note(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.lib.local || self.pending || self.saving_catalog { return; }
        if self.opening_book || self.importing_notes {
            self.message("책 열기나 주석 가져오기가 끝나면 다시 시도하세요.",cx);
            return;
        }
        self.notebook.failed = None;
        self.notebook.deleting = self.lib.notes.get(index).and_then(|(_,n)|n.stored.clone());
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
                    s.notebook.failed = Some(error.to_string());
                } else {
                    s.menu = Menu::None;
                    s.focus.focus(w,cx);
                    s.notebook.invalidate();
                    s.browser.selection = Selection::default();
                    let loaded = reader::storage::apply(&mut s.lib).is_ok();
                    if s.browser.route==Route::Notes { s.refresh(w,cx); }
                    s.message(if loaded { "주석을 삭제했습니다." } else { "삭제했습니다. F5로 목록을 다시 불러오세요." },cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub fn deletion_confirmation(&self, index: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut body = col().w_full().flex_none().p(px(10.)).gap(px(10.));
        let Some((id,note)) = self.lib.notes.get(index) else { return body };
        body = body.child(line(self.lib.books[*id].title.clone(),15.,690.,c.ink))
            .child(div().line_clamp(3).text_size(px(14.)).line_height(px(22.)).child(note.text.clone()))
            .child(hairline(c.line))
            .child(div().w_full().line_height(px(20.)).text_color(rgb(c.muted))
                .child("Rust 뷰어와 대시보드에서 이 기록이 사라집니다. 기존 앱에 남은 원본은 유지됩니다."));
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
        self.notebook.filter.book = book;
        self.notebook.change();
        self.menu=Menu::None;
        self.focus.focus(w,cx);
    }

    pub(super) fn show_note_books(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.notebook.book_query.update(cx,|field,cx|field.reset(w,cx));
        self.notebook.more_books = 8;
        self.pop(Menu::NoteBooks,w,cx);
        self.notebook.book_query.focus_handle(cx).focus(w,cx);
    }

    pub fn note_key(&mut self, key: &str, cmd: bool, alt: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.menu==Menu::NoteBooks {
            let field = self.notebook.book_query.read(cx);
            if field.marked_range.is_some() { return true; }
            match key {
                "enter" => {
                    let list = self.notebook.matching_books(&self.lib,&field.content);
                    if let Some(&(id,_))=list.first() { self.choose_note_book(Some(id),w,cx); }
                }
                "escape" => { self.menu=Menu::None; self.focus.focus(w,cx); }
                _ => return true,
            }
            cx.notify();
            return true;
        }
        if self.browser.route!=Route::Notes || !self.notebook.feed || !matches!(self.menu,Menu::None|Menu::Search) { return false; }
        if cmd && key=="f" {
            if !self.lib.searches.is_empty() {self.start_search(w,cx);}
            else {self.notebook.search.focus_handle(cx).focus(w,cx);}
        } else if self.notebook.search.focus_handle(cx).is_focused(w) {
            if self.notebook.search.read(cx).marked_range.is_some() { return true; }
            if key=="escape" {
                self.notebook.search.update(cx,|f,cx|f.reset(w,cx));
                self.focus.focus(w,cx);
            } else if key=="enter" {
                let query=self.notebook.search.read(cx).content.to_string();
                self.apply_search(query,w,cx);
            } else if key=="down" && !cmd && !alt {
                self.begin_query_history(w,cx);
            }
        } else if !cmd && !alt && !self.tree_focus.is_focused(w) {
            let scroll = &self.notebook.scroll;
            let offset = scroll.offset().y;
            let step = (f32::from(scroll.bounds().size.height)-35.).max(96.);
            let target = match key {
                "up" => offset+px(65.), "down" => offset-px(65.),
                "pageup" => offset+px(step), "pagedown" => offset-px(step),
                "home" => px(0.), "end" => -scroll.max_offset().y,
                "left"|"right"|"enter"|"space" => return true,
                _ => return false,
            };
            scroll.set_offset(point(px(0.),target.min(px(0.)).max(-scroll.max_offset().y)));
        } else { return false; }
        cx.notify();
        true
    }

    pub fn passage_content(&mut self, width: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let mut content = col().w_full().flex_1().min_h_0();
        if self.annotation_warning() {
            content = content.child(row().gap(px(7.)).h(px(23.)).child(line("일부 주석을 읽지 못했습니다.",12.,550.,c.muted))
                .child(button(label("다시 읽기",12.,630.,c.accent),"retry-quotes",c,cx,Self::rescan)));
        }
        let Some(index) = self.notebook.choose_quote(&self.lib,false) else {
            return content.child(center().flex_1().flex_col().gap(px(9.))
                .child(icon("Quote",20.,c.muted))
                .child(label("기억하고 싶은 문장을 모아보세요",14.,630.,c.ink))
                .child(line("책에서 문장을 선택한 뒤 하이라이트나 밑줄을 남기세요.",12.,520.,c.muted)));
        };
        let id = self.lib.notes[index].0;
        self.request_cover(id,w,cx);
        let b = &self.lib.books[id];
        let note = &self.lib.notes[index].1;
        let expanded = self.notebook.quote_open;
        let more = note.text.chars().count() as f32 * 15. > (width-55.)*1.78 || note.text.lines().count()>2;
        let text = div().w_full().min_w_0().text_size(px(16.)).line_height(px(25.)).font_weight(FontWeight(560.))
            .when(!expanded,|node| node.line_clamp(2)).child(note.text.clone());
        let mut line1 = row().gap(px(8.)).w_full().child(icon("Quote",16.,c.accent)).child(grow());
        if more {
            line1 = line1.child(button(label(if expanded {"접기"} else {"펼치기"},12.,610.,c.accent),"passage-expand",c,cx,
                |s,_,_| s.notebook.quote_open = !s.notebook.quote_open));
        }
        let body = col().justify_center().w_full().flex_1().min_h_0().gap(px(4.)).child(line1)
            .child(col().id("quote-scroll").w_full().min_h_0().max_h(px(79.)).overflow_y_scroll()
                .child(click(text,"passage",cx,move |s,w,cx|s.pop(Menu::Note(index),w,cx))));
        let book = row().flex_1().min_w_0().gap(px(10.)).child(self.book_cover(id,28.,42.,3.))
            .child(col().flex_1().min_w_0().child(line(b.title.clone(),13.,660.,c.ink))
                .child(line(b.credit(),12.,500.,c.muted)));
        let actions = row().w_full().h(px(43.)).flex_none().gap(px(7.))
            .child(button(book,"passage-open",c,cx,move |s,w,cx|s.read_note(index,w,cx)))
            .child(button(square("Copy",c),"passage-copy",c,cx,move |s,w,cx|s.copy_note(index,w,cx)))
            .when(self.lib.notes.iter().filter(|(_,n)|!n.bookmark).nth(1).is_some(),|node|
                node.child(button(square("Shuffle",c),"passage-next",c,cx,|s,_,_| {
                    s.notebook.choose_quote(&s.lib,true);
                })));
        content.child(body).child(actions)
    }

    pub(super) fn annotation_warning(&self) -> bool {
        self.lib.annotations_deferred || self.lib.annotation_errors>0 || self.lib.note_read_errors>0
    }
}
