use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn writer_inline_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let t=self.studio();
        let k=&e.keystroke;
        let key=k.key.as_str();
        let m=k.modifiers;
        let cmd=m.platform || m.control;
        if self.menu==Menu::Writer && matches!(t.dialog,Dialog::Link|Dialog::Footnote) {
            let f=&t.inline;
            if [&f.note,&f.display,&f.lookup,&f.address].iter().any(|v|v.read(cx).marked_range.is_some()) {return true;}
            if key=="enter" && t.dialog==Dialog::Footnote && !cmd {
                f.note.update(cx,|v,cx|v.newline(w,cx));
            } else if key=="tab" && t.dialog==Dialog::Link {
                let inputs=[&f.address,&f.display,&f.lookup];
                let i=inputs.iter().position(|v|v.focus_handle(cx).is_focused(w)).unwrap_or(0);
                inputs[(i+if m.shift {2} else {1})%3].focus_handle(cx).focus(w,cx);
            } else {return false;}
        } else if self.menu==Menu::None && cmd && !e.is_held && t.session.is_some() && t.body.focus_handle(cx).is_focused(w) && !t.body.read(cx).composing() {
            match (m.alt,m.shift,key) {
                (true,false,"h")=>self.writer_prompt(Dialog::Divider,w,cx),
                (false,false,"k")=>self.author_link(w,cx),
                (true,false,"n")=>self.author_note(w,cx),
                _=>return false,
            }
        } else {return false;}
        cx.stop_propagation();
        true
    }

    pub(in crate::work::tools::writer) fn element_bar(&self,s:&Session,r:&Range<usize>,cx:&Context<Self>)->Option<Div> {
        let c=self.c;
        let row_data=s.flow.row(r.start);
        let mut line=row().w_full().flex_wrap().pb(px(4.)).gap(px(5.));
        let mut has=false;
        let root=&s.current().content;
        if let Some(path)=s.flow.element(root,r.start) {
            let n=root.at(&path)?;
            let kind=match n.kind.as_str() {
                "image"=>"이미지","table"=>"표","columns"=>"다단","audio"=>"오디오","media"=>"미디어",_=>"구분선",
            };
            line=line.child(label(kind,12.5,640.,c.good));
            if matches!(n.kind.as_str(),"media"|"audio") {
                let video=n.kind=="media";
                line=line.child(button(toggle(true,if video {"미디어 수정"} else {"오디오 설정"},c),"write-clip",c,cx,
                    move|s,w,cx|s.author_media(video,false,w,cx)));
                if video && let Some(url)=crate::writer::video(n.attr("url")) {
                    line=line.child(button(toggle(false,"원본 열기",c),"write-media-open",c,cx,
                        move|s,_,cx|if !s.automated {cx.open_url(&url);}));
                }
            }
            if n.kind=="image" {line=line.child(self.picture_controls(n,true,cx));}
            if n.kind=="table" {
                line=line.child(button(toggle(true,"표와 셀 편집",c),"write-edit-table",c,cx,|s,w,cx|s.writer_table(true,w,cx)));
            }
            if n.kind=="columns" {
                line=line.child(button(toggle(true,"단 해제",c),"write-flatten",c,cx,|s,w,cx|s.element_action(Change::Expand,w,cx)));
            }
            if n.kind=="horizontalRule" {
                line=line.child(button(toggle(true,"디자인 변경",c),"write-redesign",c,cx,|s,w,cx|s.writer_prompt(Dialog::Divider,w,cx)));
            }
            for (i,(op,title)) in [(Change::Move(false),"↑"),(Change::Move(true),"↓"),(Change::AddLine(false),"앞 문단"),
                (Change::AddLine(true),"뒤 문단"),(Change::Remove,"삭제")].into_iter().enumerate() {
                line=line.child(button(toggle(false,title,c),("move-block",i),c,cx,move|s,w,cx|s.element_action(op,w,cx)));
            }
            has=true;
        }
        if row_data.node.textblock() && s.flow.marked(r.start,"tts").is_some() {
            line=line.child(button(toggle(true,"TTS 교정",c),"inline-tts",c,cx,Self::writer_voice));
            has=true;
        }
        if row_data.node.textblock() && s.flow.marked(r.start,"audioRange").is_some() {
            line=line.child(button(toggle(true,"오디오 연결 편집",c),"inline-audio",c,cx,|s,w,cx|s.author_media(false,true,w,cx)));
            has=true;
        }
        if row_data.node.textblock() && let Some((mark,_))=s.flow.marked(r.start,"link") {
            line=line.child(button(toggle(true,"링크 편집",c),"inline-edit",c,cx,Self::author_link));
            if mark.attrs["href"].as_str().is_some_and(|link|link.starts_with("epub:")) {
                line=line.child(button(toggle(false,"연결한 위치로",c),"inline-go",c,cx,Self::follow_link));
            }
            has=true;
        }
        if let Some((note,_))=s.flow.note(r.start) {
            line=line.child(button(toggle(true,"각주 편집",c),"edit-note",c,cx,Self::author_note))
                .child(label(note.attr("text").chars().take(36).collect::<String>(),12.,520.,c.muted).text_ellipsis().overflow_hidden());
            has=true;
        }
        has.then_some(line)
    }

    pub(in crate::work::tools::writer) fn element_dialog(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let Some(s)=&t.session else {return div();};
        let c=self.c;
        let mut form=col().w_full().gap(px(12.)).p(px(12.));
        let r=t.body.read(cx).range();
        let mut footer=row().w_full().gap(px(6.));
        let f=&t.inline;
        match t.dialog {
            Dialog::Footnote=>{
                form=form.child(muted("각주 번호는 장 안에서 본문 순서에 따라 붙습니다.",c))
                    .child(outline(c).w_full().h(px(153.)).child(f.note.clone()));
                if s.flow.note(r.start).is_some() {
                    footer=footer.child(button(toggle(false,"각주 삭제",c),"inline-remove-footnote",c,cx,|s,w,cx|s.save_note(true,w,cx)));
                }
            }
            Dialog::Link=>{
                let key=f.lookup.read(cx).content.to_lowercase();
                let mut chapters=col().w_full().gap(px(4.));
                for (i,ch) in s.project().chapters.iter().enumerate().filter(|(_,n)|n.name().to_lowercase().contains(&key)) {
                    let active=f.chapter==Some(i);
                    let tile=row().w_full().h(px(26.)).flex_none().px(px(7.)).rounded(px(5.)).when(active,|v|v.bg(rgb(c.tint)))
                        .child(line(format!("{}  {}",i+1,ch.name()),12.,600.,if active {c.accent} else {c.ink}).flex_1().min_w_0());
                    chapters=chapters.child(button(tile,("internal-chapter",i),c,cx,move|s,_,cx|s.select_link_chapter(Some(i),cx)));
                }
                let mut positions=col().gap(px(5.)).w_full();
                if f.chapter.is_some() {
                    positions=positions.child(button(toggle(f.path.is_empty(),"장 처음",c).w_full(),"link-at-start",c,cx,|s,_,_|s.studio_mut().inline.path.clear()));
                } else {positions=positions.child(muted("장을 고르면 제목 위치가 표시됩니다.",c));}
                for (i,(text,path)) in f.choices.iter().enumerate() {
                    let dest=path.clone();
                    positions=positions.child(button(toggle(f.path==dest,text.to_owned(),c).w_full().overflow_hidden(),("link-heading",i),c,cx,
                        move|s,_,_|s.studio_mut().inline.path=dest.clone()));
                }
                form=form.child(row().gap(px(7.)).child(button(toggle(f.chapter.is_none(),"웹·이메일",c),"link-external",c,cx,|s,w,cx|{
                    s.select_link_chapter(None,cx);s.studio().inline.address.focus_handle(cx).focus(w,cx);
                })).child(outline(c).flex_1().child(f.address.clone())))
                    .when(r.is_empty(),|d|d.child(outline(c).w_full().child(f.display.clone())))
                    .child(label("장 또는 본문 제목으로 연결",13.,650.,c.ink))
                    .child(outline(c).w_full().child(f.lookup.clone()))
                    .child(row().gap(px(10.)).w_full()
                        .child(div().id("link-chapters").h(px(155.)).flex_1().overflow_y_scroll().child(chapters))
                        .child(div().id("link-headings").h(px(155.)).flex_1().overflow_y_scroll().child(positions)));
                if s.flow.marked(r.start,"link").is_some() {
                    footer=footer.child(button(toggle(false,"링크 제거",c),"inline-remove-url",c,cx,|s,w,cx|s.save_link(true,w,cx)));
                }
            }
            Dialog::Divider=>{
                let n=&s.flow.row(r.start).node;
                let mut choices=row().w_full().flex_wrap().gap(px(7.));
                for (i,name) in elements::DIVIDERS.into_iter().enumerate() {
                    let glyph=match i {
                        0=>"─────────",1=>"━━━━━━━━",2=>"════════",3=>"┅┅┅┅┅┅",4=>"·············",
                        5=>"━━━",6=>"═══",_=>elements::decoration(name),
                    };
                    let item=col().w(px(150.)).h(px(63.)).justify_center().items_center().gap(px(5.)).rounded(px(8.))
                        .border_1().border_color(rgb(if n.attr("dividerStyle")==name {c.good} else {c.line}))
                        .child(label(glyph,15.,600.,c.ink)).child(muted(elements::SEPARATORS[i],c));
                    choices=choices.child(button(item,("separator",i),c,cx,move|s,w,cx|s.element_action(Change::Separator(i),w,cx)));
                }
                form=form.child(choices);
            }
            _=>return div(),
        }
        form.child(footer.child(grow()).child(button(toggle(false,"취소",c),"inline-x",c,cx,Self::close_writer_prompt))
            .when(t.dialog!=Dialog::Divider,|d|d.child(button(toggle(true,"적용",c),"inline-apply",c,cx,Self::apply_writer_prompt))))
    }
}
