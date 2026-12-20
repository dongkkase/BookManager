use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn writer_find_bar(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let f=&t.find;
        let c=self.c;
        let mut bar=row().gap(px(5.)).flex_wrap().w_full()
            .child(outline(c).flex_1().min_w(px(145.)).child(icon("Search",14.,c.muted)).child(f.term.clone()))
            .child(button(toggle(f.case,"Aa",c),"find-writer-case",c,cx,|s,_,_|s.studio_mut().find.case = !s.studio().find.case))
            .child(button(toggle(f.regex,"정규식",c),"find-writer-pattern",c,cx,|s,_,_|s.studio_mut().find.regex = !s.studio().find.regex));
        for (j,name) in ["현재 장","책 전체"].into_iter().enumerate() {
            bar=bar.child(button(toggle(f.whole==(j==1),name,c),("writer-scope",j),c,cx,move|s,_,_|s.studio_mut().find.whole=j==1));
        }
        let summary=if f.pending {crate::interface::tr("검색 중…").into()} else if let Some(hits)=f.live() {
            let range=t.body.read(cx).range();
            let current=hits.at(&range).map(|n|hits.counts[..hits.index].iter().map(|v|v.count).sum::<usize>()+n+1);
            let suffix=if f.whole {crate::interface::translated!(" · {}개 장",number(hits.counts.iter().filter(|v|v.count>0).count()))} else {String::new()};
            format!("{} / {}{suffix}",current.map_or_else(||"–".into(),number),number(hits.total))
        } else {"".into()};
        let enable=f.live().is_some_and(|v|v.total!=0);
        bar=bar.child(muted(summary,c).mx(px(4.)))
            .child(button(square("ChevronUp",c).when(!enable,|d|d.opacity(0.4)),"write-previous",c,cx,
                |s,w,cx|s.writer_find_move(false,w,cx)))
            .child(button(square("ChevronDown",c).when(!enable,|d|d.opacity(0.4)),"write-follow",c,cx,
                |s,w,cx|s.writer_find_move(true,w,cx)))
            .child(button(toggle(f.replace,"바꾸기",c),"write-fill",c,cx,|s,_,_|s.studio_mut().find.replace = !s.studio().find.replace))
            .child(button(square("X",c),"write-find-x",c,cx,Self::writer_find_close));
        let mut content=col().w_full().flex_none().py(px(8.)).px(px(12.)).gap(px(7.)).bg(rgb(c.soft)).child(bar);
        if f.replace {
            let inputs=row().gap(px(6.)).flex_wrap().w_full()
                .child(outline(c).flex_1().min_w(px(168.)).child(f.fill.clone()))
                .child(button(toggle(false,"현재 항목 바꾸기",c).when(!enable,|d|d.opacity(0.45)),"write-replace-one",c,cx,
                    |s,w,cx|s.writer_replace(false,w,cx)))
                .child(button(toggle(false,if f.whole {"책 전체 모두 바꾸기"} else {"현재 장 모두 바꾸기"},c)
                    .when(!enable,|d|d.opacity(0.45)),"write-replace-all",c,cx,|s,w,cx|s.writer_replace(true,w,cx)));
            content=content.child(inputs);
        }
        if !f.error.is_empty() {content=content.child(muted(crate::interface::tr(&f.error).to_owned(),c).text_color(rgb(0xce5e3e)));}
        else if f.regex && f.replace {content=content.child(muted(r"원래 서식 유지   $1 · $<이름> · $&    /    줄바꿈 \n    탭 \t",c));}
        content
    }

    pub(in crate::work::tools::writer) fn writer_find_key(&mut self,event:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let k=&event.keystroke;
        let f=&self.studio().find;
        let key=k.key.as_str();
        let cmd=k.modifiers.platform || k.modifiers.control;
        let shift=k.modifiers.shift;
        let term=f.term.focus_handle(cx).is_focused(w);
        let fill=f.fill.focus_handle(cx).is_focused(w);
        if f.open && (term || fill) {
            if f.term.read(cx).marked_range.is_some() || f.fill.read(cx).marked_range.is_some() {return true;}
            match key {
                "escape"=>self.writer_find_close(w,cx),
                "f"|"h" if cmd=>self.writer_find_open(key=="h",w,cx),
                "enter" if fill=>self.writer_replace(cmd,w,cx),
                "enter"=>self.writer_find_move(!shift,w,cx),
                "tab" if f.replace=>{
                    let next=if term {&f.fill} else {&f.term};
                    next.focus_handle(cx).focus(w,cx);
                }
                "s" if cmd=>self.writer_save(shift,w,cx),
                _=>return true,
            }
        } else if key=="escape" && f.open {self.writer_find_close(w,cx);}
        else if key=="f3" && f.open {self.writer_find_move(!shift,w,cx);}
        else if cmd && !shift && !k.modifiers.alt && matches!(key,"f"|"h") {
            self.writer_find_open(key=="h",w,cx);
        } else {return false;}
        cx.stop_propagation();
        true
    }
}
