use super::*;

impl Desk {
    fn txt_home(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let recent=&t.prefs.recent;
        let head=row().w_full().gap(px(8.)).flex_wrap()
            .child(button(square("ArrowLeft",c),"txt-back",c,cx,Self::tool_back))
            .child(label("파일 도구",13.,560.,c.muted));
        let open=center().gap(px(8.)).h(px(38.)).px(px(18.)).rounded(px(9.)).bg(rgb(0x19704e))
            .child(icon("FolderOpen",16.,0xffffff)).child(label("TXT 파일 열기",13.5,630.,0xffffff));
        let content=col().w_full().max_w(px(960.)).p(px(28.)).gap(px(16.)).child(head)
            .child(col().w_full().gap(px(7.)).mt(px(8.)).child(label("텍본 정리기",29.,740.,c.ink))
                .child(hint("불필요한 공백과 개행을 정리하고, 원본과 결과를 나란히 보며 수정합니다.",c)))
            .child(card(c).w_full().gap(px(10.)).p(px(34.)).items_center()
                .child(center().size(px(54.)).rounded(px(15.)).bg(rgb(mix(c.good,c.card,0.89))).child(icon("FileText",25.,c.good)))
                .child(label("TXT 파일 한 개를 여기에 놓으세요",17.,650.,c.ink))
                .child(hint("최대 128 MiB · 자동 인코딩 판별 · 저장할 때 원본 백업",c))
                .child(click(open.mt(px(7.)),"txt-open",cx,Self::choose_txt).hover(|s|s.bg(rgb(0x115b3e)))))
            .child(row().w_full().gap(px(9.)).mt(px(9.)).child(label("작업 이어하기",17.,670.,c.ink))
                .child(label(number(recent.len()),13.,610.,c.good)));
        let mut list=card(c).w_full().p(px(8.));
        if recent.is_empty() {
            list=list.child(center().h(px(80.)).child(label("최근에 연 텍본이 없습니다.",13.,530.,c.muted)));
        }
        for (i,item) in recent.iter().enumerate() {
            let path=item.file_path.clone();
            let date=chrono::DateTime::from_timestamp_millis(item.updated_at).map(|d|
                d.with_timezone(&chrono::Local).format("%Y. %m. %d. %H:%M").to_string()).unwrap_or_default();
            let info=col().gap(px(4.)).flex_1().child(line(filename(&path),13.5,640.,c.ink).w_full())
                .child(line(format!("{date}   ·   {}",path.display()),12.,500.,c.muted).w_full());
            let entry=row().h(px(62.)).flex_1().gap(px(12.)).rounded(px(9.)).px(px(12.))
                .child(icon("FileText",17.,c.good)).child(info).child(icon("ChevronRight",14.,c.muted));
            list=list.child(row().w_full().gap(px(6.)).child(button(entry,("txt-recent",i),c,cx,move|s,w,cx|
                s.request_txt(Request::Open(path.clone()),w,cx)))
                .child(button(square("X",c),("txt-forget",i),c,cx,move|s,_,cx|{
                    if i<s.txt().prefs.recent.len() {s.txt_mut().prefs.recent.remove(i);s.store_txt_prefs(cx);}
                }).tooltip(move|_,cx|cx.new(|_|Tip("목록에서 제거".into(),c)).into())));
        }
        col().size_full().bg(rgb(c.bg)).child(div().id("txt-home").size_full().overflow_y_scroll()
            .child(row().w_full().justify_center().child(content.child(list))))
    }

    fn txt_rules(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let o=t.prefs.options;
        let mut rules=col().w_full().p(px(12.)).gap(px(7.))
            .child(label("자동 정리",14.,690.,c.ink).mb(px(6.)));
        for (i,(name,on)) in [
            ("행 앞 공백 제거",o.trim_leading_whitespace),("연속 공백 정리",o.collapse_repeated_spaces),
            ("문장 중간 개행 연결",o.join_broken_lines),("빈 줄 모두 삭제",o.remove_blank_lines),
            ("문단 첫 줄 들여쓰기",o.indent_paragraphs),("따옴표 문단 제외",o.indent_exclude_quotes),
        ].into_iter().enumerate() {
            let enabled=i!=5 || o.indent_paragraphs;
            let node=row().w_full().h(px(26.)).gap(px(7.)).pl(px(if i==5 {12.} else {1.})).rounded(px(6.))
                .child(check(usize::from(on),1,c)).child(label(name,12.,560.,if enabled {c.ink} else {c.muted}));
            rules=rules.child(button(node,("txt-option",i),c,cx,move|s,w,cx|{
                if !enabled {return;}
                let mut options=o;
                let field=match i {
                    0=>&mut options.trim_leading_whitespace,1=>&mut options.collapse_repeated_spaces,
                    2=>&mut options.join_broken_lines,3=>&mut options.remove_blank_lines,
                    4=>&mut options.indent_paragraphs,_=>&mut options.indent_exclude_quotes,
                };
                *field = !*field;
                s.txt_options(options,w,cx);
            }));
            if i==2 {
                let mut mode=row().gap(px(4.)).pl(px(10.)).flex_wrap().when(!on,|d|d.opacity(0.45));
                for (j,(value,title)) in [(txt::Join::Space,"한 칸 띄기"),(txt::Join::Word,"붙이기")].into_iter().enumerate() {
                    mode=mode.child(button(toggle(value==o.line_join_mode,title,c),("txt-mode",j),c,cx,move|s,w,cx|{
                        if on {s.txt_options(txt::Options{line_join_mode:value,..o},w,cx);}
                    }));
                }
                rules=rules.child(mode);
            }
            if i==4 {
                let mut size=row().gap(px(6.)).pl(px(10.)).when(!on,|d|d.opacity(0.45));
                for (j,delta) in [-1,1].into_iter().enumerate() {
                    if j==1 {size=size.child(label(crate::interface::translated!("공백 {}칸",o.paragraph_indent_size),12.,550.,c.ink));}
                    size=size.child(button(toggle(false,if j==0 {"−"} else {"＋"},c),("txt-size",j),c,cx,move|s,w,cx|{
                        let n=(i16::from(o.paragraph_indent_size)+delta).clamp(1,8) as u8;
                        if on {s.txt_options(txt::Options{paragraph_indent_size:n,..o},w,cx);}
                    }));
                }
                rules=rules.child(size);
            }
        }
        let preset=row().w_full().gap(px(5.)).flex_wrap()
            .child(button(toggle(true,"설정 묶음",c),"txt-presets",c,cx,|s,w,cx|{
                s.pop(Menu::TxtPresets,w,cx);
                s.txt().name.focus_handle(cx).focus(w,cx);
            }))
            .child(button(toggle(false,"기본값",c),"txt-default",c,cx,|s,w,cx|s.txt_options(Default::default(),w,cx)));
        rules=rules.child(hairline(c.line).my(px(4.))).child(preset)
            .child(hint("표와 코드, 구분선 등은 자동 정리에서 제외합니다.",c))
            .child(hairline(c.line).my(px(5.))).child(label("저장 방식",12.5,630.,c.ink))
            .child(hint(if t.backup {"원본 옆에 .bak.txt를 남기고 UTF-8 BOM으로 저장합니다."}
                else {"원본 백업 없이 UTF-8 BOM으로 덮어씁니다."},c));
        card(c).w(px(self.tool_width())).h_full().rounded(px(12.)).overflow_hidden()
            .child(div().id("txt-options").size_full().overflow_y_scroll().child(rules))
    }

    pub(super) fn txt_search_bar(&self,i:usize,big:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let f=&t.searches[i];
        let replace=i==1 && (big || t.replace);
        let mut top=row().w_full().gap(px(3.)).flex_none();
        if i==1 && !big {
            top=top.child(button(square(if replace {"ChevronDown"} else {"ChevronRight"},c).w(px(20.)).h(px(28.)),
                "txt-expand",c,cx,|s,_,_|s.txt_mut().replace = !s.txt().replace));
        }
        top=top.child(outline(c).flex_1().min_w(px(34.)).px(px(6.)).gap(px(4.)).h(px(if big {36.} else {28.}))
            .child(f.term.clone()).child(line(f.count(),11.,540.,c.muted).max_w(px(if big {154.} else {74.}))));
        for (j,(short,on,title)) in [("Aa",f.options.case_sensitive,"대소문자 구분"),("ab",f.options.whole_word,"단어 단위"),
            (".*",f.options.regex,"정규식")].into_iter().enumerate() {
            top=top.child(button(toggle(on,short,c).px(px(4.)),("txt-query",i*3+j),c,cx,move|s,_,_|s.txt_mut().searches[i].toggle(j))
                .tooltip(move|_,cx|cx.new(|_|Tip(title.into(),c)).into()));
        }
        for (j,icon) in ["ChevronUp","ChevronDown","X"].into_iter().enumerate() {
            top=top.child(button(square(icon,c).w(px(22.)).h(px(27.)),("txt-scan",i*3+j),c,cx,move|s,w,cx|{
                if j==2 {
                    let f=&mut s.txt_mut().searches[i];
                    f.term.update(cx,|v,cx|v.set("",w,cx));
                    f.invalidate();
                } else {s.txt_find_move(i,j==1,w,cx);}
            }));
        }
        let mut body=col().w_full().gap(px(5.)).flex_none().child(top);
        if replace {
            let active=f.total>0 && !f.busy() && f.error.is_empty();
            let lower=row().w_full().gap(px(4.))
                .child(outline(c).flex_1().px(px(7.)).min_w(px(32.)).h(px(if big {36.} else {28.})).child(f.fill.clone()))
                .child(button(toggle(f.options.preserve_case,"AB",c),"txt-ab",c,cx,|s,_,_|s.txt_mut().searches[1].toggle(3))
                    .tooltip(move|_,cx|cx.new(|_|Tip("대소문자 보존".into(),c)).into()))
                .child(button(toggle(false,"바꾸기",c).when(!active,|d|d.opacity(0.5)),"txt-replace",c,cx,|s,w,cx|s.replace_txt(false,w,cx)))
                .child(button(toggle(active,"모두 바꾸기",c).when(!active,|d|d.opacity(0.5)),"txt-all",c,cx,|s,w,cx|s.replace_txt(true,w,cx)));
            body=body.child(lower);
        }
        if i==0 && t.replace && !big && self.menu!=Menu::TxtFind {
            body=body.child(row().h(px(28.)).w_full().child(line("읽기 전용   ·   오른쪽에서 바꾸기를 적용합니다.",11.5,520.,c.muted).flex_1()));
        }
        if !f.error.is_empty() {body=body.child(line(f.error.clone(),11.5,560.,c.gold).w_full());}
        else if !big && !t.searches[1-i].error.is_empty() {body=body.child(div().h(px(17.)));}
        body
    }

    fn txt_page(&self,i:usize,doc:&Entity<Manuscript>,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let result=i==1;
        let d=doc.read(cx);
        let mut header=row().w_full().h(px(32.)).gap(px(5.))
            .child(label(if result {"정리 결과"} else {"원본"},13.5,665.,c.ink))
            .child(line(crate::interface::translated!("{}행",number(d.text().len_lines())),11.5,520.,c.muted).flex_1());
        if result {
            for (j,v) in ["↶","↷"].into_iter().enumerate() {
                header=header.child(button(toggle(false,v,c).h(px(24.)),("txt-history",j),c,cx,move|s,w,cx|s.txt_history(j==1,w,cx)));
            }
            header=header.child(button(toggle(false,"찾기 및 바꾸기",c).h(px(25.)).track_focus(&t.find_focus),
                "txt-find",c,cx,Self::txt_find_dialog));
        } else {
            header=header.child(button(toggle(t.sync,"스크롤 동기화",c).h(px(25.)),"txt-sync",c,cx,|s,_,_|s.txt_mut().sync = !s.txt().sync));
        }
        let mut tools=col().w_full().flex_none().gap(px(3.)).px(px(9.)).pb(px(6.)).child(header);
        if !result || self.menu!=Menu::TxtFind {tools=tools.child(self.txt_search_bar(i,false,cx));}
        let paper=div().min_h_0().w_full().flex_1().overflow_hidden().py(px(5.)).text_color(rgb(c.ink))
            .bg(rgb(if result {c.card} else {mix(c.card,c.soft,0.23)})).child(doc.clone());
        card(c).flex_1().h_full().min_h_0().min_w_0().rounded(px(12.)).overflow_hidden().child(tools)
            .child(hairline(c.line)).child(paper)
    }

    fn txt_insert_bar(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut bar=row().flex_none().gap(px(4.)).flex_wrap().w_full()
            .child(label("결과에 삽입",12.,610.,c.muted).mr(px(4.)));
        for (i,name) in ["특수문자","이모지"].into_iter().enumerate() {
            bar=bar.child(button(toggle(false,name,c),("txt-pick",i),c,cx,move|s,w,cx|s.show_symbols(i==1,w,cx)));
        }
        for (j,pair) in QUOTES.into_iter().enumerate() {
            let title=match pair.0 {'‘'=>"작은따옴표   Ctrl / ⌘ + '",'“'=>"큰따옴표   Ctrl / ⌘ + Shift + '",_=>"따옴표로 감싸기"};
            bar=bar.child(button(toggle(false,format!("{}{}",pair.0,pair.1),c),("txt-quote",j),c,cx,
                move|s,w,cx|s.txt_insert("",Some(pair),w,cx)).tooltip(move|_,cx|cx.new(|_|Tip(title.into(),c)).into()));
        }
        bar.child(button(toggle(false,"줄바꿈",c),"txt-newline",c,cx,|s,w,cx|s.txt_insert("\n",None,w,cx)))
    }

    pub(in crate::work::tools) fn cleaner_workspace(&self,cx:&Context<Self>)->Div {
        let t=self.txt();
        let c=self.c;
        let Some(session)=&t.session else {return self.txt_home(cx);};
        let dirty=t.dirty(cx);
        let bar=row().w_full().gap(px(9.)).flex_none().flex_wrap().px(px(12.)).py(px(9.)).bg(rgb(c.card))
            .border_b_1().border_color(rgb(c.line))
            .child(button(square("ArrowLeft",c),"txt-home",c,cx,|s,w,cx|s.request_txt(Request::Home,w,cx)))
            .child(label("텍본 정리기",14.,670.,c.ink)).child(rule(c.line,20.))
            .child(line(filename(&session.file.path),13.,610.,c.ink).flex_1())
            .child(label(session.file.encoding,11.,560.,c.muted))
            .child(button(toggle(false,"다른 파일 열기",c),"txt-open-more",c,cx,Self::choose_txt))
            .child(button(toggle(false,"다시 분석",c),"txt-again",c,cx,|s,w,cx|
                s.request_txt(Request::Reanalyze(s.txt().prefs.options),w,cx)))
            .child(button(row().gap(px(5.)).h(px(27.)).rounded(px(5.)).child(check(usize::from(t.backup),1,c))
                .child(label("원본 백업",12.,610.,if t.backup {c.ink} else {c.gold})),"txt-backup",c,cx,
                |s,_,_|s.txt_mut().backup = !s.txt().backup))
            .child(click(center().h(px(30.)).px(px(13.)).gap(px(6.)).rounded(px(7.)).bg(rgb(if dirty {0x19704e} else {c.soft}))
                .child(icon("Save",14.,if dirty {0xffffff} else {c.muted})).child(label("저장",12.,620.,if dirty {0xffffff} else {c.muted})),
                "txt-save",cx,Self::save_txt));
        let status=if t.status.is_empty() {
            crate::interface::translated!("{}   ·   보호 {}행   ·   원본 {}자   ·   결과 {}자",crate::interface::tr(if dirty {"저장 대기"} else {"저장됨"}),number(session.protected),
                number(session.docs[0].read(cx).text().len_chars()),number(session.docs[1].read(cx).text().len_chars()))
        } else {t.status.clone()};
        let pages=row().flex_1().min_h_0().w_full().gap(px(9.)).items_stretch()
            .child(self.txt_page(0,&session.docs[0],cx)).child(self.txt_page(1,&session.docs[1],cx));
        let right=col().flex_1().gap(px(7.)).h_full().child(pages).child(self.txt_insert_bar(cx))
            .child(self.txt_review(session,cx)).child(line(status,11.5,530.,c.muted).w_full().flex_none());
        col().size_full().bg(rgb(c.bg)).child(bar)
            .child(row().items_stretch().w_full().flex_1().min_h_0().p(px(11.))
                .child(self.txt_rules(cx)).child(self.tool_divider(cx)).child(right))
    }
}
