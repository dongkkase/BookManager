use super::*;
use crate::work::panel::archive_check;

#[derive(Clone,Copy)]
pub(super) enum Change {
    Add,
    Copy,
    Remove,
    Move(usize,usize),
    Merge(usize),
    Split,
    Toc,
}

impl Desk {
    pub(super) fn writer_chapter(&mut self,change:Change,w:&mut Window,cx:&mut Context<Self>) {
        let t=self.studio_mut();
        let Some(s)=&mut t.session else {return;};
        let range=t.body.read(cx).range();
        let title=t.input.read(cx).content.to_string();
        let headings=t.headings;
        let content = matches!(change, Change::Merge(_) | Change::Split);
        let result=s.structure(range.clone(),content,move|p,i,flow|match change {
            Change::Add => p.add_chapter(p.chapters.len(), &format!("{} {}", interface::tr("장"), p.chapters.len() + 1)),
            Change::Copy=>p.duplicate_chapter(i),
            Change::Remove=>p.remove_chapter(i),
            Change::Move(from,to)=>{
                let id=p.chapters[i].id.clone();
                p.relocate(from,to)?;
                p.chapter(&id).context("이동한 장을 확인하세요.")
            }
            Change::Merge(last)=>p.merge_chapters(i,last,&title,headings),
            Change::Split=>{
                ensure!(range.is_empty(),"나눌 위치에 커서를 놓으세요.");
                p.split_chapter(i,&flow.position(range.start))
            }
            Change::Toc=>{
                let ch=Arc::make_mut(&mut p.chapters[i]);
                ch.in_toc = !ch.in_toc;
                Ok(i)
            }
        });
        match result {
            Err(e)=>{self.message(e.to_string(),cx);return;}
            Ok(())=>t.changed(),
        }
        if matches!(change,Change::Add|Change::Copy|Change::Split|Change::Merge(..)) {
            t.filter.update(cx,|f,cx|f.set("",w,cx));
        }
        if self.width<980. {self.studio_mut().left=None;}
        self.dismiss_tool_menu(w,cx);
        self.writer_sync(w,cx);
        let t=self.studio();
        if matches!(change,Change::Add) {
            t.paper_title.update(cx, |f, cx| f.highlight_all(w, cx));
            t.paper_title.focus_handle(cx).focus(w, cx);
        } else {t.body.focus_handle(cx).focus(w,cx);}
        cx.notify();
    }

    pub(crate) fn drag_chapter(&mut self,from:usize,at:f32,y:f32) {
        let t=self.studio();
        let n=t.visible.len();
        if n==0 {return;}
        let next=(from as isize+((y-at)/chapter_height()).round() as isize).clamp(0,n as isize-1) as usize;
        t.scroll.scroll_to_item(next,ScrollStrategy::Nearest);
        self.drag=Some(Drag::Chapter(from,at,next));
    }
    pub(crate) fn drop_chapter(&mut self,from:usize,to:usize,w:&mut Window,cx:&mut Context<Self>) {
        if from==to || self.work.tools.current!=Tool::Writer || self.menu!=Menu::None || !self.studio().filter.read(cx).content.is_empty() {return;}
        self.writer_chapter(Change::Move(from,to),w,cx);
    }

    pub(super) fn chapter_panel(&self, s: &Session, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let count = s.project().chapters.len();
        let i = s.i;
        let filter = !t.filter.read(cx).content.trim().is_empty();
        let height = interface::row_height(32.);
        let icon_button = |glyph, color| center().size(px(interface::row_height(29.))).rounded(px(6.))
            .flex_none().child(icon(glyph, 14., color));
        let add = button(icon_button("ToolPlus", c.ink).bg(rgb(c.tint)), "write-add", c, cx, |d, w, cx| d.writer_chapter(Change::Add, w, cx));
        let heading = row().w_full().gap(px(13.)).px(px(5.)).flex_none().child(label("책 구성", 11., 620., c.muted))
            .child(label(number(count), 11., 510., c.muted)).child(grow()).child(explain(add, "장 추가", c));
        let mut actions = col().w_full().gap(px(6.)).flex_none().px(px(5.));
        for (j, (title, glyph, enabled, cmd)) in [
            ("TXT 파일 불러오기", "ToolFileImport", true, shortcuts::Command::ImportText),
            ("커서 위치에서 장 나누기", "ToolScissors", t.mode() == header::View::Edit, shortcuts::Command::SplitChapter),
            ("장 합치기", "ToolLayerGroup", i + 1 < count, shortcuts::Command::MergeChapters),
        ].into_iter().enumerate() {
            let node = row().w_full().h(px(height)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .px(px(10.)).gap(px(6.)).child(icon(glyph, 14., c.ink)).child(line(title, 12., 500., c.ink).min_w_0());
            actions = if enabled {
                let button = button(node, ("write-chapter-action", j), c, cx, move |d, w, cx| match j {
                    0 => d.begin_writer_text(None, w, cx),
                    1 => d.writer_chapter(Change::Split, w, cx),
                    _ => d.writer_prompt(Dialog::Merge, w, cx),
                });
                actions.child(explain(button, shortcuts::hint(cmd, title), c))
            } else { actions.child(node.opacity(0.36)) };
        }
        let search = row().w_full().flex_none().gap(px(4.)).px(px(5.)).my(px(6.))
            .child(row().flex_1().min_w_0().h(px(height)).px(px(9.)).bg(rgb(c.soft))
                .rounded(px(6.)).border_1().border_color(rgb(c.line)).child(t.filter.clone())
                .when(filter, |n| n.child(explain(button(center().size(px(19.)).child(icon("X", 12., c.muted)),
                    "write-clear-filter", c, cx, |s, w, cx| {
                        let input = &s.studio().filter;
                        input.update(cx, |t, cx| t.set("", w, cx));
                        input.focus_handle(cx).focus(w, cx);
                    }), "검색어 지우기", c))))
            .child(label(format!("{} / {}", number(t.visible.len()), number(count)), 11., 490., c.muted));
        let mut chapters = col().w_full().flex_1().min_h(px(82.)).relative();
        if t.visible.is_empty() {
            chapters = chapters.child(label("일치하는 장이 없습니다. 검색어를 변경하거나 지워주세요.", 11., 430., c.muted)
                .whitespace_normal().px(px(6.)).py(px(10.)));
        } else {
            let list = uniform_list("write-chapters", t.visible.len(), cx.processor(|s, range: Range<usize>, _, cx| {
                let t = s.studio();
                range.filter_map(|n| t.visible.get(n).map(|&i| s.chapter_item(i, cx))).collect::<Vec<_>>()
            })).size_full().track_scroll(&t.scroll);
            let measured = self.writer_panel_scroll(54);
            chapters = chapters.child(list).child(self.scroll_thumb(&measured, f32::from(measured.bounds().size.height), 54, cx));
        }
        let mut shift = center().w_full().gap(px(7.)).flex_none();
        let mut history = center().w_full().gap(px(7.)).flex_none();
        for (j, (title, glyph, enabled)) in [
            ("장 복제", "ToolCopy", true),
            ("위로 이동", "ToolArrowUp", !filter && i > 0),
            ("아래로 이동", "ToolArrowDown", !filter && i + 1 < count),
            ("장 삭제", "ToolTrash", count > 1),
            ("책 구성 되돌리기", "ToolRotateLeft", s.history.available(&Scope::Structure, false)),
            ("책 구성 다시 실행", "ToolRotateRight", s.history.available(&Scope::Structure, true)),
        ].into_iter().enumerate() {
            let item = icon_button(glyph, c.ink);
            let item = if !enabled { item.opacity(0.36) } else {
                div().child(explain(button(item, ("write-structure", j), c, cx, move |s, w, cx| match j {
                    0 => s.writer_chapter(Change::Copy, w, cx),
                    1 => s.writer_chapter(Change::Move(i, i.saturating_sub(1)), w, cx),
                    2 => s.writer_chapter(Change::Move(i, i + 1), w, cx),
                    3 => s.writer_prompt(Dialog::Delete, w, cx),
                    _ => s.writer_history(j == 5, true, w, cx),
                }), title, c))
            };
            if j <= 3 { shift = shift.child(item); } else { history = history.child(item); }
        }
        let content = col().w_full().h_full().min_h(px(397. + 7. * (height - 32.))).px(px(8.)).py(px(16.)).gap(px(10.))
            .child(heading).child(actions).child(search).child(chapters).child(shift).child(history);
        let body = div().id("write-structure-contents").size_full().overflow_y_scroll().child(content);
        self.scroll_region(body, &self.writer_panel_scroll(53), 53, cx)
    }

    fn chapter_item(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let Some(s) = &t.session else { return div(); };
        let chapter = &s.project().chapters[i];
        let active = i == s.i;
        let filtered = !t.filter.read(cx).content.trim().is_empty();
        let moving = matches!(self.drag, Some(Drag::Chapter(from, _, to)) if to == i && from != i);
        let color = if active { c.accent } else { c.ink };
        let handle = center().w(px(15.)).h_full().flex_none().child(icon("ToolGripVertical", 10., color))
            .id(("chapter-drag", i)).when(!filtered, |d| d.cursor_grab()
                .on_mouse_down(MouseButton::Left, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    s.drag = Some(Drag::Chapter(i, e.position.y.into(), i));
                    cx.stop_propagation();
                })));
        let details = col().flex_1().min_w_0().gap(px(4.))
            .child(line(chapter.name().to_owned(), 12., 560., color))
            .child(line(format!("{} {}", number(t.panels.count(chapter)), interface::tr("자")), 10., 450., c.muted));
        let item = row().w_full().h(px(chapter_height() - 5.)).gap(px(10.)).rounded(px(7.)).px(px(8.))
            .when(active, |n| n.bg(rgb(c.tint))).when(moving, |n| n.border_t_2().border_color(rgb(c.accent)))
            .child(label(format!("{:02}", i + 1), 10., 500., color)).child(details).child(handle);
        let item = button(item, ("chapter", i), c, cx, move |d, w, cx| {
            if d.studio().device.open { d.device_choose(i, None, w, cx); }
            else { d.writer_choose(i, w, cx); }
            if d.width < 980. { d.studio_mut().left = None; }
        });
        div().w_full().pr(px(10.)).h(px(chapter_height())).child(explain(item, chapter.name().to_owned(), c))
    }

    pub(super) fn chapter_details(&self, s: &Session, cx: &Context<Self>) -> Div {
        let t = self.studio();
        let c = self.c;
        let ch = s.current();
        let mut panel = col().w_full().px(px(13.)).py(px(16.)).gap(px(13.))
            .when(self.writer_panel_scroll(55).max_offset().y > px(0.), |v| v.pr(px(23.)));
        if let Some(section) = self.selection_details(s, cx) { panel = panel.child(section); }
        else if t.mode() == header::View::Edit {
            let go = center().px(px(11.)).h(px(interface::row_height(32.))).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .child(label("글자 서식으로 이동", 12., 490., c.ink));
            let guide = col().w_full().p(px(13.)).gap(px(9.)).items_start().bg(rgb(c.tint)).rounded(px(6.))
                .border_1().border_color(rgb(c.line))
                .child(label("글자·문단 서식은 상단 툴바에서 편집합니다. 이미지·오디오·표를 선택하면 이곳에 상세 설정이 표시됩니다.", 12., 470., c.ink)
                    .w_full().whitespace_normal().line_height(px(interface::size(20.5))))
                .child(button(go, "write-to-format", c, cx, |d, w, cx| d.author_command(shortcuts::Command::Toolbar, w, cx)));
            panel = panel.child(guide);
        }
        let field = |name: &'static str, text: &Entity<TextInput>| col().w_full().gap(px(6.)).flex_none()
            .child(label(name, 11., 470., c.muted))
            .child(row().w_full().px(px(9.)).h(px(interface::row_height(32.))).bg(rgb(c.soft)).border_1()
                .border_color(rgb(c.line)).rounded(px(6.)).child(text.clone()));
        let toc = row().gap(px(7.)).w_full().rounded(px(4.)).child(archive_check(usize::from(ch.in_toc), 1, c))
            .child(label("목차에 포함", 12., 490., c.ink));
        panel = panel.child(hairline(c.line).my(px(8.)))
            .child(label("현재 장 설정", 11., 610., c.muted))
            .child(field("장 제목", &t.title))
            .child(button(toc, "write-toc", c, cx, |s, w, cx| s.writer_chapter(Change::Toc, w, cx)));
        if ch.in_toc { panel = panel.child(field("목차 표시 이름", &t.toc)); }
        panel.child(row().child(button(center().h(px(interface::row_height(32.))).px(px(11.))
            .rounded(px(6.)).border_1().border_color(rgb(c.line)).child(label("현재 장 CSS", 12., 490., c.ink)),
            "write-local", c, cx, |d, w, cx| d.writer_prompt(Dialog::Css(true), w, cx))))
    }
}
