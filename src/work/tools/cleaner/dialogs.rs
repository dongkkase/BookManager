use super::*;

impl Desk {
    pub(super) fn txt_find_dialog(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu!=Menu::TxtFind {self.pop(Menu::TxtFind,w,cx);}
        self.txt().searches[1].term.focus_handle(cx).focus(w,cx);
    }
    pub(super) fn close_txt_dialog(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let menu=self.menu;
        if self.close_writer_window(w,cx) {return;}
        self.dismiss_tool_menu(w,cx);
        self.txt_mut().pending=None;
        if menu==Menu::TxtFind {self.txt().find_focus.focus(w,cx);}
        else if matches!(menu,Menu::TxtSymbols(_)) && let Some(doc)=self.txt().doc(1) {doc.focus_handle(cx).focus(w,cx);}
    }

    fn txt_preview(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let f=&t.searches[1];
        let body=col().gap(px(11.)).p(px(12.)).w_full().bg(rgb(c.soft)).rounded(px(9.));
        let Some(doc)=t.doc(1) else {return body;};
        let d=doc.read(cx);
        let text=d.text();
        let hit=f.current.and_then(|i|f.hits.get(i));
        let (start,end)=if let Some(hit)=hit {(hit.start,hit.end)} else {(d.head(),d.head())};
        let a=text.byte_to_char(start.min(text.len_bytes()));
        let b=text.byte_to_char(end.min(text.len_bytes()));
        let excerpt=|range:Range<usize>|text.slice(range).to_string().replace('\n'," ↵ ");
        let before=excerpt(a.saturating_sub(88)..a);
        let after=excerpt(b..(b+88).min(text.len_chars()));
        let mut matched=excerpt(a..b.min(a+120));
        if b>a+120 {matched.push('…');}
        if hit.is_some() && a==b {matched=crate::interface::tr("빈 일치").into();}
        body.child(label(crate::interface::translated!("{}행  ·  {}",number(text.char_to_line(a)+1),if hit.is_some() {"현재 일치"} else {"커서 주변"}),12.,580.,c.muted))
            .child(line(before,12.5,500.,c.muted).w_full().text_right())
            .child(line(matched,14.,630.,c.good).w_full().bg(rgb(mix(c.good,c.card,0.9))).px(px(6.)).py(px(3.)))
            .child(line(after,12.5,500.,c.muted).w_full())
    }

    pub(super) fn txt_save_preset(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let name=self.txt().name.read(cx).content.to_string();
        match self.txt_mut().prefs.save_preset(&name) {
            Ok(())=>{
                self.store_txt_prefs(cx);
                self.txt().name.update(cx,|t,cx|t.set("",w,cx));
            }
            Err(e)=>self.message(e.to_string(),cx),
        }
    }

    pub(crate) fn cleaner_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.txt();
        let body=col().w_full().gap(px(12.)).p(px(10.));
        let close=button(outline(c).child(label("닫기",12.5,590.,c.ink)),"txt-dismiss",c,cx,Self::close_txt_dialog);
        match menu {
            Menu::TxtConfirm=>{
                let title=match t.pending {
                    Some(Request::Close)=>"수정한 결과를 저장하지 않고 앱을 닫을까요?",
                    Some(Request::Reanalyze(_))=>"직접 수정한 내용을 버리고 원본부터 다시 분석할까요?",
                    _=>"저장하지 않은 정리 결과를 버릴까요?",
                };
                body.child(label(title,14.,640.,c.ink))
                    .child(hint("이 작업은 실행 취소할 수 없습니다. 결과를 남기려면 취소하고 먼저 저장하세요.",c))
                    .child(row().w_full().gap(px(6.)).child(grow())
                        .child(button(toggle(false,"취소",c),"txt-cancel",c,cx,Self::close_txt_dialog))
                        .child(button(toggle(true,"변경 버리기",c),"txt-discard",c,cx,Self::accept_txt)))
            }
            Menu::TxtFind=>{
                let info=if t.searches[1].options.regex {r"정규식 바꾸기에서 $1, $<이름>, $&, $$, \n, \t를 사용할 수 있습니다."}
                    else {"바꿀 내용을 비워 두면 일치한 부분을 삭제합니다. AB는 원래 대소문자를 유지합니다."};
                body.child(self.txt_search_bar(1,true,cx)).child(hint(info,c)).child(self.txt_preview(cx))
                    .child(row().w_full().child(hint("Enter 다음  ·  Shift + Enter 이전  ·  Esc 닫기",c)).child(grow()).child(close))
            }
            Menu::TxtPresets=>{
                let save=row().w_full().gap(px(7.)).child(outline(c).flex_1().child(t.name.clone()))
                    .child(button(toggle(true,"현재 설정 저장",c),"txt-preset-save",c,cx,Self::txt_save_preset));
                let mut list=col().w_full().gap(px(5.));
                if t.prefs.presets.is_empty() {list=list.child(hint("저장한 설정이 없습니다.",c));}
                for (i,item) in t.prefs.presets.iter().enumerate() {
                    let options=item.options;
                    let row=row().w_full().h(px(35.)).gap(px(6.)).child(line(item.name.clone(),13.,600.,c.ink).flex_1())
                        .child(button(toggle(options==t.prefs.options,"불러오기",c),("txt-apply",i),c,cx,move|s,w,cx|s.txt_options(options,w,cx)))
                        .child(button(toggle(false,"삭제",c),("txt-delete",i),c,cx,move|s,_,cx|{
                            if i<s.txt().prefs.presets.len() {s.txt_mut().prefs.presets.remove(i);s.store_txt_prefs(cx);}
                        }));
                    list=list.child(row);
                }
                body.child(save).child(hint("최대 20개까지 보관합니다. 같은 이름으로 저장하면 기존 설정을 갱신합니다.",c))
                    .child(div().id("txt-preset-list").max_h(px(284.)).overflow_y_scroll().child(list))
                    .child(row().w_full().child(grow()).child(close))
            }
            Menu::TxtSymbols(emoji)=>self.symbol_dialog(emoji,cx),
            _=>body,
        }
    }

    pub(in crate::work::tools) fn cleaner_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let key=k.key.as_str();
        let cmd=k.modifiers.platform || k.modifiers.control;
        let shift=k.modifiers.shift;
        let t=self.txt();
        let field=t.searches.iter().enumerate().find_map(|(i,f)| {
            [&f.term,&f.fill].into_iter().enumerate().find(|(_,input)|input.focus_handle(cx).is_focused(w))
                .map(|(j,input)|(i,j,input.read(cx).marked_range.is_some()))
        });
        match self.menu {
            Menu::TxtSymbols(_)=>return self.symbol_key(event,w,cx),
            Menu::TxtPresets|Menu::TxtConfirm=>{
                if key=="escape" {self.close_txt_dialog(w,cx);}
                else if self.menu==Menu::TxtPresets && key=="enter" && t.name.read(cx).marked_range.is_none() {self.txt_save_preset(w,cx);}
                else {return true;}
            }
            Menu::None|Menu::TxtFind=>{
                if key=="escape" && self.menu==Menu::TxtFind {self.close_txt_dialog(w,cx);}
                else if let Some((i,j,marked))=field {
                    if marked {return true;}
                    match key {
                        "enter" if j==1=>self.replace_txt(cmd,w,cx),
                        "enter"=>self.txt_find_move(i,!shift,w,cx),
                        "escape"=>{
                            self.txt_mut().searches[i].abort();
                            if let Some(doc)=self.txt().doc(i) {doc.focus_handle(cx).focus(w,cx);}
                        }
                        "tab" if i==1 && (t.replace || self.menu==Menu::TxtFind)=>{
                            let to=if j==0 {&t.searches[i].fill} else {&t.searches[i].term};
                            to.focus_handle(cx).focus(w,cx);
                        }
                        "h" if cmd=>self.txt_find_dialog(w,cx),
                        "s" if cmd && self.menu==Menu::None=>self.save_txt(w,cx),
                        _=>return true,
                    }
                } else if self.menu==Menu::None {
                    match key {
                        "k" if cmd=>return false,
                        "o" if cmd=>self.choose_txt(w,cx),
                        "s" if cmd=>self.save_txt(w,cx),
                        "h" if cmd && t.active()=>self.txt_find_dialog(w,cx),
                        "f" if cmd && t.active()=>{
                            let i=usize::from(!t.doc(0).is_some_and(|m|m.focus_handle(cx).is_focused(w)));
                            t.searches[i].term.focus_handle(cx).focus(w,cx);
                        }
                        "enter" if t.find_focus.is_focused(w)=>self.txt_find_dialog(w,cx),
                        _=>return true,
                    }
                } else {return true;}
            }
            _=>return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
