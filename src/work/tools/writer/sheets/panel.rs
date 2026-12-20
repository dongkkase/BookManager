use super::*;

impl Desk {
    fn css_feedback(&self,pane:&Entity<Manuscript>,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=pane.read(cx);
        let count=m.text().len_utf16_cu();
        let Some(problem)=m.css_error() else {
            return row().w_full().child(muted(crate::interface::translated!("CSS 검사 통과  ·  {} / 100,000", count),c));
        };
        let message=if count>100000 {crate::interface::tr("100,000자까지 입력하세요.").into()} else {problem.message(&m.text().to_string())};
        let pane=pane.clone();
        row().gap(px(6.)).w_full()
            .child(line(message,12.,570.,0xb34736).flex_1().min_w_0())
            .child(button(toggle(false,"위치로",c),"css-location",c,cx,move|_,w,cx|{
                pane.update(cx,|m,cx|{
                    let at=problem.offset.min(m.text().len_bytes());
                    m.show(at..at,true,w,cx);
                });
                pane.focus_handle(cx).focus(w,cx);
            }))
    }

    pub(in crate::work::tools::writer) fn sheet_panel(&self,local:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let v=&t.sheets;
        let target=crate::interface::tr(if local {"현재 장 CSS"} else {"책 공통 CSS"});
        let mut pane=col().w_full().p(px(14.)).gap(px(10.));
        if let Some(library)=v.library.as_ref() {
            let mut choices=row().w_full().gap(px(4.));
            for (i,text) in ["전체","기본","사용자"].into_iter().enumerate() {
                choices=choices.child(button(toggle(v.filter==i,text,c),("css-cat",i),c,cx,move|s,_,_|s.studio_mut().sheets.filter=i));
            }
            let filter=v.query.read(cx).content.trim().to_lowercase();
            let mut list=col().id("css-choices").w_full().gap(px(4.)).h(px(344.)).overflow_y_scroll();
            for (group,items) in [Sheet::defaults(),library.records.as_slice()].into_iter().enumerate() {
                if v.filter!=0 && v.filter!=group+1 {continue;}
                list=list.child(muted(if group==0 {"기본"} else {"사용자"},c));
                for (i,item) in items.iter().enumerate() {
                    if !filter.is_empty() && !item.name.to_lowercase().contains(&filter) && !item.description.to_lowercase().contains(&filter) {continue;}
                    let pick=if group==0 {Pick::Default(i)} else {Pick::User(i)};
                    let choice=row().w_full().flex_none().h(px(31.)).px(px(7.)).rounded(px(6.))
                        .when(v.selected==pick,|a|a.bg(rgb(c.tint))).child(line(item.name.clone(),12.,590.,c.ink).w_full());
                    list=list.child(button(choice,("css-pick",group*101+i),c,cx,move|d,w,cx|d.request_sheet(Action::Select(pick),w,cx)));
                }
            }
            let sidebar=col().gap(px(7.)).flex_none().w(px(222.)).child(outline(c).w_full().child(v.query.clone()))
                .child(choices).child(list)
                .child(row().w_full().gap(px(5.))
                    .child(button(toggle(false,"새 프리셋",c),"css-new-item",c,cx,|d,w,cx|d.request_sheet(Action::Select(Pick::New),w,cx)))
                    .child(button(toggle(false,"새로고침",c),"css-reload",c,cx,|d,w,cx|d.request_sheet(Action::Reload,w,cx))));
            let mut draft=col().flex_1().min_w_0().gap(px(7.));
            if let Some(item)=v.original.as_ref().filter(|_|v.locked()) {
                draft=draft.child(label(item.name.clone(),15.,650.,c.ink))
                    .child(muted(item.description.clone(),c)).child(muted("기본 프리셋은 복제 후 수정할 수 있습니다.",c));
            } else {
                draft=draft.child(outline(c).w_full().child(v.name.clone())).child(outline(c).w_full().child(v.description.clone()));
            }
            let mut actions=row().w_full().gap(px(5.)).child(muted(format!("{} / 100",library.records.len()),c)).child(grow());
            if matches!(v.selected,Pick::User(_)) {
                actions=actions.child(button(toggle(false,"삭제",c),"css-delete",c,cx,|d,w,cx|d.request_sheet(Action::Delete,w,cx)));
            }
            if !matches!(v.selected,Pick::New) {
                actions=actions.child(button(toggle(false,"복제",c),"css-copy",c,cx,Self::clone_sheet));
            }
            if !v.locked() {
                actions=actions.child(button(toggle(false,"저장",c),"css-store",c,cx,|d,w,cx|d.store_sheet(false,w,cx)));
            }
            draft=draft.child(card(c).w_full().h(px(285.)).overflow_hidden().child(v.pane.clone()))
                .child(self.css_feedback(&v.pane,cx)).child(actions);
            pane=pane.child(row().items_start().w_full().gap(px(16.)).child(sidebar).child(draft));
            if !v.warning.is_empty() {pane=pane.child(label(v.warning.clone(),12.,560.,0xb3493c));}
        } else {
            pane=pane.child(row().w_full().gap(px(5.))
                .child(line("CSS는 본문과 별도로 실행 취소할 수 있습니다.",12.,530.,c.muted).min_w_0().flex_1())
                .child(button(toggle(false,"CSS 프리셋",c),"css-browse",c,cx,|d,w,cx|d.sheet_library(false,w,cx)))
                .child(button(toggle(false,"프리셋으로 저장",c),"css-seed",c,cx,|d,w,cx|d.sheet_library(true,w,cx))))
                .child(card(c).w_full().h(px((self.height-240.).clamp(190.,392.))).overflow_hidden().child(t.css.clone()))
                .child(self.css_feedback(&t.css,cx));
        }
        let mut footer=row().w_full().gap(px(6.));
        if let Some(action)=v.confirm {
            let (question,verb)=match action {
                Action::Replace=>(crate::interface::translated!("{} 전체를 프리셋으로 교체할까요?", target),"교체"),
                Action::Delete=>("저장한 프리셋을 삭제할까요?".into(),"삭제"),
                _=>("저장하지 않은 변경을 버릴까요?".into(),"버리기"),
            };
            footer=footer.child(label(question,13.,600.,c.ink)).child(grow())
                .child(button(toggle(true,"취소",c),"css-no",c,cx,Self::exit_sheet))
                .child(button(toggle(false,verb,c),"css-confirm",c,cx,move|d,w,cx|d.sheet_action(action,w,cx)));
        } else if v.open() {
            footer=footer.child(muted(crate::interface::translated!("{}에 적용", target),c)).child(grow())
                .child(button(toggle(false,"닫기",c),"css-close",c,cx,Self::exit_sheet))
                .child(button(toggle(false,"전체 교체",c),"css-reset",c,cx,|d,w,cx|d.request_sheet(Action::Replace,w,cx)))
                .child(button(toggle(true,"뒤에 추가",c),"css-append",c,cx,|d,w,cx|d.use_sheet(false,w,cx)));
        } else {
            if t.css.read(cx).css_error().is_some() {footer=footer.child(muted("오류가 있으면 내보낼 수 없습니다.",c));}
            footer=footer.child(grow())
                .child(button(toggle(false,"취소",c),"css-abort",c,cx,Self::exit_sheet))
                .child(button(toggle(true,"원고에 적용",c),"css-accept",c,cx,move|d,w,cx|d.writer_css(local,w,cx)));
        }
        pane.child(footer)
    }
}
