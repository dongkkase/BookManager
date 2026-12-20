use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn publication_dialog(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let Some(s)=&t.session else {return div();};
        let c=self.c;
        let mut body=col().w_full().gap(px(11.)).p(px(14.));
        let mut footer=row().w_full().gap(px(7.)).child(grow())
            .child(button(toggle(false,"닫기",c),"writer-export-close",c,cx,Self::close_writer_prompt));
        if t.dialog==Dialog::OverwriteEpub {
            if let Some(target)=&t.target {
                body=body.child(label("같은 이름의 EPUB이 있습니다. 교체할까요?",14.,630.,c.ink))
                    .child(muted(target.path.to_string_lossy().to_string(),c))
                    .child(muted("교체하면 원래 파일의 내용이 사라집니다. 편집 중인 프로젝트는 그대로 유지됩니다.",c));
                footer=footer.child(button(toggle(true,"교체",c),"writer-export-replace",c,cx,Self::apply_writer_prompt));
            }
            return body.child(footer);
        }
        let check=&t.press.report;
        let p=s.project();
        let filename=persistence::safe_name(p.meta("title"));
        let count=p.chapters.len();
        let assets=p.assets.len();
        let issues=check.issues.len();
        body=body.child(row().w_full().gap(px(7.))
                .child(line(format!("{filename}.epub"),15.,640.,c.ink).min_w_0().flex_1())
                .child(muted(crate::interface::translated!("{}장  ·  자료 {}개", count, assets),c)))
            .child(row().w_full().gap(px(15.))
                .child(label(crate::interface::translated!("오류 {}",check.errors),13.,630.,if check.errors==0 {c.good} else {0xc45641}))
                .child(label(crate::interface::translated!("경고 {}",check.warnings),13.,630.,if check.warnings==0 {c.good} else {0xb77a24}))
                .child(grow()).child(muted("기본 검사  ·  EPUBCheck 미실행",c)));
        if issues==0 {
            body=body.child(card(c).w_full().h(px(135.)).items_center().justify_center()
                .child(label("내보낼 준비가 됐습니다.",14.,620.,c.good)));
        } else {
            let list=uniform_list("writer-issues",issues,cx.processor(|s,range:Range<usize>,_,cx|{
                let c=s.c;
                let t=s.studio();
                let Some(session)=&t.session else {return vec![];};
                range.filter_map(|i|t.press.report.issues.get(i).map(|item|{
                    let chapter=item.spot.chapter().and_then(|k|session.project().chapters.get(k).map(|ch|crate::interface::translated!("{}장  ·  {}",k+1,ch.name())))
                        .unwrap_or_else(||match item.spot {Spot::Css(..)=>"공통 CSS",Spot::Style=>"책 스타일",Spot::Assets=>"자료",Spot::Cover=>"표지",_=>"책 정보"}.into());
                    let entry=row().w_full().h(px(54.)).px(px(8.)).gap(px(9.)).rounded(px(6.))
                        .child(label(if item.error {"오류"} else {"경고"},12.,650.,if item.error {0xc45641} else {0xb77a24}))
                        .child(col().gap(px(3.)).flex_1().min_w_0()
                            .child(line(format!("{chapter}  ·  {}",item.code),11.,510.,c.muted).w_full())
                            .child(line(item.message.clone(),13.,590.,c.ink).w_full()))
                        .child(icon("ChevronRight",15.,c.muted));
                    button(entry,("publication-issue",i),c,cx,move|d,w,cx|d.visit_issue(i,w,cx))
                })).collect::<Vec<_>>()
            })).size_full();
            body=body.child(card(c).w_full().h(px((54.*issues as f32+10.).clamp(126.,296.))).overflow_hidden().child(list));
            body=body.child(muted(if issues<check.errors+check.warnings {"앞 1,000건을 표시합니다. 항목을 누르면 편집 위치로 이동합니다."}
                else {"항목을 눌러 편집 위치로 이동할 수 있습니다."},c));
        }
        if t.press.ready(s) {
            footer=footer.child(button(toggle(true,"EPUB 내보내기",c),"writer-publish-next",c,cx,Self::pick_publication));
            body=body.child(muted("EPUB 3  ·  가변 레이아웃  ·  현재 원고의 사본으로 내보냅니다.",c));
        } else {body=body.child(muted("오류를 모두 고친 다음 다시 검사하세요.",c));}
        body.child(footer)
    }

    pub(in crate::work::tools::writer) fn source_area(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let i=s.i;
        let t=self.studio();
        let n=s.project().chapters.len();
        let header=row().w_full().gap(px(6.)).flex_wrap().flex_none()
            .child(button(toggle(false,"본문",c),"source-back",c,cx,Self::writer_source))
            .child(button(toggle(false,"미리보기",c),"source-preview",c,cx,Self::writer_device))
            .child(toggle(true,"XHTML",c))
            .child(button(toggle(false,"공통 CSS",c),"source-common",c,cx,|s,w,cx|s.writer_prompt(Dialog::Css(false),w,cx)))
            .child(button(toggle(false,"현재 장 CSS",c),"source-current",c,cx,|s,w,cx|s.writer_prompt(Dialog::Css(true),w,cx)))
            .child(grow()).child(label("읽기 전용",12.,600.,c.muted))
            .child(button(square("ChevronLeft",c).when(i==0,|d|d.opacity(0.4)),"source-prev",c,cx,
                move|s,w,cx|s.writer_choose(i.saturating_sub(1),w,cx)))
            .child(label(format!("{} / {n}",i+1),12.,590.,c.muted))
            .child(button(square("ChevronRight",c).when(i+1>=n,|d|d.opacity(0.4)),"source-next",c,cx,
                move|s,w,cx|s.writer_choose(i+1,w,cx)));
        let list=uniform_list("source-chapters",n,cx.processor(|d,range:Range<usize>,_,cx|{
            let Some(s)=&d.studio().session else {return vec![];};
            let c=d.c;
            range.filter_map(|i|s.project().chapters.get(i).map(|ch|{
                let line=row().h(px(34.)).w_full().px(px(7.)).rounded(px(5.)).when(i==s.i,|e|e.bg(rgb(c.tint)))
                    .child(line(format!("{}.  {}",i+1,ch.name()),12.,570.,if i==s.i {c.good} else {c.ink}).w_full());
                button(line,("source-jump",i),c,cx,move|d,w,cx|d.writer_choose(i,w,cx))
            })).collect::<Vec<_>>()
        })).size_full().track_scroll(&t.scroll);
        col().w_full().min_h_0().flex_1().gap(px(10.)).p(px(12.))
            .child(header)
            .child(row().flex_1().w_full().min_h_0().gap(px(10.))
                .when(self.width>875.,|d|d.child(card(c).h_full().w(px(195.)).p(px(5.)).child(list)))
                .child(card(c).h_full().flex_1().min_w_0().overflow_hidden().child(t.press.pane.clone())))
    }
}
