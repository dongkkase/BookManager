use super::*;

fn rack_height(height:f32,search:bool)->f32 {
    height*if search {0.36} else if height<=790. {0.20} else {0.26}
}

impl Desk {
    fn writer_top(&self,s:&Session,cx:&Context<Self>)->Div {
        let t=self.studio();
        let c=self.c;
        let title=s.project().meta("title");
        let dirty=s.work.dirty();
        let state=if !t.error.is_empty() {"자동 복구 실패"}
            else if t.writing {"기록 중…"}
            else if s.work.pending() {"편집 중"}
            else if dirty {"자동 복구 기록됨"}
            else {"저장 완료"};
        row().w_full().min_h(px(46.)).py(px(6.)).flex_wrap().flex_none().px(px(9.)).gap(px(7.)).bg(rgb(c.card))
            .child(button(square("ArrowLeft",c),"write-home",c,cx,|s,w,cx|s.writer_leave(Exit::Home,w,cx)))
            .when(self.width>1010.*crate::interface::scale().max(1.),|d|d.child(label("EPUB 제작",13.,670.,c.muted)).child(rule(c.line,18.)))
            .child(line(format!("{}{}",if dirty {"●  "} else {""},if title.is_empty() {crate::interface::tr("제목 없는 책")} else {title}),14.,680.,c.ink).min_w(px(100.)).flex_1())
            .when(t.report.is_some() && self.width>1050.,|d|d.child(button(toggle(false,"가져오기 결과",c),"write-report",c,cx,|s,w,cx|s.writer_prompt(Dialog::Imported,w,cx))))
            .child(label(state,11.5,570.,if t.error.is_empty() {c.muted} else {0xde6838}))
            .child(button(toggle(false,"뷰어로 열기",c),"writer-viewer",c,cx,Self::proof_reader))
            .child(button(toggle(false,"검사",c),"writer-inspect",c,cx,|s,w,cx|s.check_publication(false,w,cx)))
            .child(button(toggle(false,"내보내기",c),"writer-export",c,cx,|s,w,cx|s.check_publication(true,w,cx)))
            .child(button(toggle(t.focus,"집중",c),"write-focus",c,cx,|s,_,_|s.studio_mut().focus = !s.studio().focus))
            .child(button(toggle(false,"단축키",c),"write-keys",c,cx,|s,w,cx|s.writer_prompt(Dialog::Shortcuts,w,cx)))
            .child(button(toggle(false,"다른 이름으로",c),"write-save-as",c,cx,|s,w,cx|s.writer_save(true,w,cx)))
            .child(click(center().gap(px(5.)).bg(rgb(0x19704e)).rounded(px(7.)).h(px(29.)).px(px(13.))
                .child(icon("Save",14.,0xffffff)).child(label("저장",12.5,650.,0xffffff)),"write-save",cx,|s,w,cx|s.writer_save(false,w,cx))
                .hover(|d|d.bg(rgb(0x145c41))))
    }

    fn writer_tools(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        t.toolbar.start();
        let at=t.body.read(cx).range().start;
        let mut commands=row().w_full().gap(px(4.)).flex_wrap().py(px(3.)).flex_none().px(px(10.));
        for (j,(panel,name)) in [(Panel::Chapters,"책 구성"),(Panel::Elements,"요소"),(Panel::Assets,"자료"),(Panel::Properties,"속성")].into_iter().enumerate() {
            let on = !t.focus && (t.left==Some(panel) || panel==Panel::Properties && t.right.is_some());
            commands=commands.child(t.toolbar.button(toggle(on,name,c),("write-panel",j),c,cx,move|s,_,cx|s.writer_panel(panel,cx)));
        }
        commands=commands.child(rule(c.line,18.).mx(px(3.)))
            .child(t.toolbar.button(toggle(false,"↶",c),"write-undo",c,cx,|s,w,cx|s.writer_history(false,false,w,cx)))
            .child(t.toolbar.button(toggle(false,"↷",c),"write-redo",c,cx,|s,w,cx|s.writer_history(true,false,w,cx)))
            .child(t.toolbar.button(toggle(false,"TXT 불러오기",c),"write-plain",c,cx,|s,w,cx|s.begin_writer_text(None,w,cx)))
            .child(t.toolbar.button(toggle(false,"템플릿",c),"write-templates",c,cx,|s,w,cx|s.open_presets(presets::Page::Templates,false,w,cx)))
            .child(t.toolbar.button(toggle(false,"미리보기",c),"write-device",c,cx,Self::writer_device))
            .child(t.toolbar.button(toggle(false,"XHTML",c),"write-source",c,cx,Self::writer_source))
            .child(t.toolbar.button(toggle(false,"공통 CSS",c),"write-css",c,cx,|s,w,cx|s.writer_prompt(Dialog::Css(false),w,cx)))
            .child(t.toolbar.button(toggle(false,"장 CSS",c),"write-local",c,cx,|s,w,cx|s.writer_prompt(Dialog::Css(true),w,cx)));
        commands=commands.child(rule(c.line,18.).mx(px(3.)));
        for (j,label) in ["특수문자","이모지"].into_iter().enumerate() {
            commands=commands.child(t.toolbar.button(toggle(false,label,c),("write-symbols",j),c,cx,move|s,w,cx|s.show_symbols(j==1,w,cx)));
        }
        for (j,pair) in crate::manuscript::QUOTES.into_iter().enumerate() {
            commands=commands.child(t.toolbar.button(toggle(false,format!("{}{}",pair.0,pair.1),c),("write-quote",j),c,cx,move|s,w,cx|{
                let body=&s.studio().body;
                body.focus_handle(cx).focus(w,cx);
                body.update(cx,|m,cx|m.wrap(pair,false,w,cx));
            }));
        }
        commands=commands.child(t.toolbar.button(toggle(t.find.open,"찾기·바꾸기",c),"write-find",c,cx,|s,w,cx|s.writer_find_open(true,w,cx)))
            .child(t.toolbar.button(toggle(false,"TTS 교정",c),"write-voice",c,cx,Self::writer_voice))
            .child(t.toolbar.button(toggle(false,"오디오",c),"write-audio",c,cx,|s,w,cx|s.author_media(false,false,w,cx)))
            .child(t.toolbar.button(toggle(false,"오디오 연결",c),"write-attach",c,cx,|s,w,cx|s.author_media(false,true,w,cx)))
            .child(t.toolbar.button(toggle(false,"미디어",c),"write-media",c,cx,|s,w,cx|s.author_media(true,false,w,cx)))
            .child(t.toolbar.button(toggle(false,"표 삽입",c),"write-table",c,cx,|s,w,cx|s.writer_table(false,w,cx)))
            .child(t.toolbar.button(toggle(false,"링크",c),"write-link",c,cx,Self::author_link))
            .child(t.toolbar.button(toggle(false,"각주",c),"write-footnote",c,cx,Self::author_note))
            .child(t.toolbar.button(toggle(false,"구분선",c),"write-divider",c,cx,|s,w,cx|s.writer_prompt(Dialog::Divider,w,cx)))
            .child(t.toolbar.button(toggle(false,"2단",c),"write-columns-2",c,cx,|s,w,cx|s.editor_columns(2,w,cx)))
            .child(t.toolbar.button(toggle(false,"3단",c),"write-columns-3",c,cx,|s,w,cx|s.editor_columns(3,w,cx)))
            .child(t.toolbar.button(toggle(false,"빈 줄 삭제",c),"write-blank",c,cx,|s,w,cx|s.inspect_blank(false,w,cx)));
        let mut tools=row().w_full().gap(px(4.)).flex_wrap().py(px(3.)).flex_none().px(px(10.));
        for (j,(page,label)) in [(typography::Page::Paragraph,"문단 ▾"),(typography::Page::Font,"글꼴 ▾"),
            (typography::Page::Style,"스타일 ▾"),(typography::Page::Text,"글자색"),(typography::Page::Background,"배경색"),(typography::Page::Marker,"하이라이트")].into_iter().enumerate() {
            let name=s.flow.row(at).node.attrs["paragraphFormat"]["name"].as_str();
            let title=if j==0 && let Some(name)=name {format!("{} ▾",name.chars().take(12).collect::<String>())} else {crate::interface::tr(label).to_owned()};
            tools=tools.child(t.toolbar.button(toggle(j==0 && name.is_some(),title,c),("writer-typeface",j),c,cx,move|s,w,cx|s.typeface(page,w,cx)));
        }
        for (j,&(style,title)) in format::TOOLS.iter().enumerate() {
            if matches!(j,4|9|13) {tools=tools.child(rule(c.line,18.).mx(px(2.)));}
            tools=tools.child(t.toolbar.button(toggle(s.on(style,at),title,c),("writer-format",j),c,cx,
                move|s,w,cx|s.writer_format(style,w,cx)));
        }
        col().w_full().flex_none().bg(rgb(c.card)).pb(px(4.))
            .child(commands)
            .child(tools)
    }

    fn writer_body(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let i=s.i;
        let n=s.project().chapters.len();
        let range=t.body.read(cx).range();
        let len=s.flow.text.len_bytes();
        let selected=if range.is_empty() || range.end>len {String::new()} else {
            crate::interface::translated!("  ·  {}자 선택",number(s.flow.text.byte_slice(range.clone()).len_chars()))
        };
        let info=row().h(px(35.)).w_full().gap(px(6.)).px(px(10.)).flex_none()
            .child(button(square("ChevronLeft",c).when(i==0,|v|v.opacity(0.4)),"write-prev",c,cx,
                move|s,w,cx|s.writer_choose(i.saturating_sub(1),w,cx)))
            .child(label(format!("{} / {}",i+1,n),12.,600.,c.muted))
            .child(button(square("ChevronRight",c).when(i+1>=n,|v|v.opacity(0.4)),"write-next",c,cx,
                move|s,w,cx|s.writer_choose(i+1,w,cx)))
            .child(line(s.current().name().to_owned(),13.,620.,c.ink).flex_1().min_w_0())
            .child(label(crate::interface::translated!("{}자{}",number(s.flow.text.len_chars()),selected),12.,530.,c.muted))
            .child(self.chapter_zoom_bar(cx));
        col().flex_1().h_full().min_w_0().items_center().px(px(12.)).pb(px(12.))
            .child(info)
            .children(self.zoom_options(cx))
            .children(self.element_bar(s,&range,cx))
            .child(card(c).w_full().max_w(px(980.)).flex_1().min_h_0().p(px(13.)).overflow_hidden().child(self.writer_drop(cx)))
            .children(self.edge_buttons(s,cx))
    }

    pub(crate) fn writer_toolbar_scroll(&self)->ScrollHandle {self.studio().toolbar.rack.clone()}

    fn writer_rack(&self,s:&Session,cx:&Context<Self>)->Div {
        let t=self.studio();
        let scroll=&t.toolbar.rack;
        let geometry=|s:&ScrollHandle|(s.bounds().size.height,s.max_offset().y,s.offset().y);
        let measured=geometry(scroll);
        let check=scroll.clone();
        let entity=cx.entity_id();
        let rack=col().w_full().max_h(px(rack_height(self.height,t.find.open)))
            .when(!t.focus,|r|r.child(self.writer_tools(s,cx)))
            .when(t.find.open,|r|r.child(self.writer_find_bar(cx)))
            .id("writer-tool-rack").track_scroll(scroll).overflow_y_scroll()
            .on_scroll(cx.listener(|_,_,_,cx|cx.notify()));
        col().w_full().relative().flex_none().bg(rgb(self.c.card))
            .on_children_prepainted(move|_,w,_|{
                if geometry(&check)!=measured{w.on_next_frame(move|_,cx|cx.notify(entity));}
            })
            .child(rack)
            .child(self.scroll_thumb(scroll,f32::from(measured.0),7,cx))
    }

    pub(in crate::work::tools) fn writer_workspace(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let Some(s)=&t.session else {return self.writer_home(cx);};
        let c=self.c;
        if t.device.open {
            return col().size_full().bg(rgb(c.bg)).child(self.writer_top(s,cx)).child(hairline(c.line)).child(self.device_area(s,cx));
        }
        if t.press.source.is_some() {
            return col().size_full().bg(rgb(c.bg)).child(self.writer_top(s,cx)).child(hairline(c.line)).child(self.source_area(s,cx));
        }
        let narrow=self.width<980.;
        let mut main=row().w_full().flex_1().min_h_0().overflow_hidden();
        if !t.focus && let Some(panel)=t.left {
            let list=match panel {
                Panel::Elements=>self.element_list(s,cx),
                Panel::Assets=>self.writer_assets(s,cx),
                _=>self.chapter_panel(s,cx),
            };
            main=main.child(col().w(px(215.)).h_full().flex_none().bg(rgb(c.card)).border_r_1().border_color(rgb(c.line)).child(list));
        }
        main=main.child(self.writer_body(s,cx));
        if !t.focus && t.right.is_some() && (!narrow || t.left.is_none()) {
            main=main.child(self.writer_inspector(s,cx));
        }
        let mut layout=col().size_full().bg(rgb(c.bg)).child(self.writer_top(s,cx)).child(hairline(c.line));
        if !t.focus || t.find.open {layout=layout.child(self.writer_rack(s,cx)).child(hairline(c.line));}
        if !t.error.is_empty() {layout=layout.child(muted(crate::interface::tr(&t.error).to_owned(),c).px(px(12.)));}
        else if !t.status.is_empty() {layout=layout.child(muted(crate::interface::tr(&t.status).to_owned(),c).px(px(12.)));}
        layout.children(self.rejected_files(cx)).child(main)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rack_reserves_space_for_the_manuscript_at_both_breakpoints() {
        for (height,normal,search) in [(600.,120.,216.),(790.,158.,284.4),(800.,208.,288.)] {
            assert!((super::rack_height(height,false)-normal).abs()<0.01);
            assert!((super::rack_height(height,true)-search).abs()<0.01);
        }
    }
}
