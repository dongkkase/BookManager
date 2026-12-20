use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn voice_panel(&self,cx:&Context<Self>)->Div {
        let v=&self.studio().voice;
        let Some(span)=v.span.as_ref() else {return div();};
        let c=self.c;
        let mut list=col().id("voice-words").w_full().h(px(292.)).gap(px(3.)).overflow_y_scroll();
        if v.entries.is_empty() {
            list=list.child(col().p(px(10.)).child(muted("이 책에서만 쓰는 고유명사나 기호의 발음을 등록하세요.",c)));
        }
        for (i,item) in v.entries.iter().enumerate() {
            let active=v.active==Some(i);
            let entry=row().w_full().flex_none().h(px(30.)).gap(px(5.)).px(px(6.)).rounded(px(5.))
                .when(active,|d|d.bg(rgb(c.tint)))
                .child(line(item.source.clone(),12.,580.,c.ink).flex_1().min_w_0())
                .child(muted("→",c))
                .child(line(item.replacement.clone(),12.,550.,if active {c.good} else {c.muted}).flex_1().min_w_0());
            list=list.child(button(entry,("voice-choose",i),c,cx,move|d,w,cx|d.voice_word(Some(i),false,w,cx)));
        }
        let words=col().gap(px(7.)).w(px(((self.width-100.)*0.35).clamp(214.,308.))).flex_none()
            .child(row().w_full().child(label("발음 사전",14.,650.,c.ink)).child(grow())
                .child(muted(format!("{} / 500",v.entries.len()),c)))
            .child(card(c).p(px(5.)).child(list))
            .child(outline(c).w_full().child(v.source.clone()))
            .child(outline(c).w_full().child(v.reading.clone()))
            .child(row().w_full().gap(px(6.))
                .child(button(toggle(false,if v.active.is_some() {"삭제"} else {"초기화"},c),"voice-remove",c,cx,|d,w,cx|d.voice_word(None,true,w,cx)))
                .child(grow())
                .child(button(toggle(false,if v.active.is_some() {"수정"} else {"등록"},c),"voice-add",c,cx,|d,w,cx|d.voice_word(None,false,w,cx))));
        let hint=if !span.allowed {"한 문단 안에서 교정할 글을 선택하세요."}
            else if span.expanded {"기존 교정 범위까지 포함해 선택했습니다."}
            else if span.mixed {"다른 설정이 섞여 있습니다. 방법을 고르면 선택한 범위에 적용됩니다."}
            else {"선택한 부분의 설정이 사전보다 우선합니다."};
        let mut options=row().w_full().gap(px(5.)).flex_wrap();
        for (mode,title) in [("auto","자동"),("read","그대로 읽기"),("replace","바꿔 읽기"),("skip","건너뛰기")] {
            let tab=toggle(span.allowed && v.mode==mode && (v.modified || !span.mixed),title,c);
            if span.allowed {options=options.child(button(tab,mode,c,cx,move|d,w,cx|d.voice_mode(mode,w,cx)));}
            else {options=options.child(tab.opacity(0.5));}
        }
        let mut scope=row().w_full().gap(px(5.)).child(label("미리보기",13.,640.,c.ink)).child(grow());
        if !span.range.is_empty() {
            for (key,label,full) in [("voice-sel","선택 영역",false),("voice-all","이 장 전체",true)] {
                scope=scope.child(button(toggle(v.full==full,label,c),key,c,cx,move|d,_,cx|{
                    let v=&mut d.studio_mut().voice;
                    v.full=full;
                    v.recalculate();
                    cx.notify();
                }));
            }
        }
        let listen=if v.speaking {"정지"} else if v.busy() {"준비 중"} else {"미리 듣기"};
        scope=scope.child(button(toggle(v.speaking,listen,c),"voice-listen",c,cx,|d,_,cx|d.listen_voice(cx)));
        let right=col().flex_1().min_w_0().gap(px(7.))
            .child(label("선택 영역 교정",14.,650.,c.ink)).child(options)
            .when(v.mode=="replace",|d|d.child(outline(c).w_full().child(v.replacement.clone())))
            .child(muted(hint,c)).child(scope)
            .child(muted("원문",c)).child(card(c).w_full().h(px(119.)).overflow_hidden().child(v.original.clone()))
            .child(muted(if v.limit {"낭독문  ·  앞 12,000자 표시 · 4,000자까지 재생"} else {"낭독문"},c))
            .child(card(c).w_full().h(px(119.)).overflow_hidden().child(v.spoken.clone()));
        let mut footer=row().w_full().gap(px(7.));
        if v.confirm {
            footer=footer.child(label("적용하지 않은 변경을 버릴까요?",13.,600.,c.ink)).child(grow())
                .child(button(toggle(true,"계속 편집",c),"voice-edit",c,cx,Self::close_writer_prompt))
                .child(button(toggle(false,"버리기",c),"voice-discard",c,cx,|d,w,cx|d.cancel_voice(true,w,cx)));
        } else {
            footer=footer.child(line(v.warning.clone(),12.,590.,0xb3493c).flex_1().min_w_0())
                .child(button(toggle(false,"취소",c),"voice-cancel",c,cx,Self::close_writer_prompt))
                .child(button(toggle(true,"적용",c),"voice-apply",c,cx,Self::apply_voice));
        }
        col().w_full().gap(px(13.)).p(px(14.))
            .child(row().items_start().w_full().gap(px(20.)).child(words).child(right)).child(footer)
    }
}
