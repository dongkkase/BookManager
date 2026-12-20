use super::*;

pub(super) const CHOICES:[&[&str];5]=[
    &["모든 종류","이미지","폰트","음원","문서","기타"],
    &["전체 처리","변환 대상","삭제 예정","삭제 가능","ZIP 대상"],
    &["용량순","경로순","저장 순"],
    &["전체","체크함","미체크","확인 필요"],
    &["추가순","파일명순","원본 용량","예상 절감량","예상 절감률"],
];

impl Filters {
    fn choice(&self,i:usize)->usize {[self.kind,self.status,self.order,self.condition,self.sort][i]}
}

impl Desk {
    pub(super) fn epub_choices(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.epub;
        t.cursor=t.filters.choice(i);
        self.pop(Menu::EpubChoices(i),w,cx);
    }

    pub(super) fn choose_epub_filter(&mut self,i:usize,value:usize,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.epub;
        let f=&mut t.filters;
        match i {
            0=>f.kind=value,1=>f.status=value,2=>f.order=value,
            3=>f.condition=value,_=>f.sort=value,
        }
        if i<3 {t.list(true,cx);} else {t.filter(cx);}
        self.dismiss_tool_menu(w,cx);
    }

    pub(super) fn edit_epub_size(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let t=&self.work.tools.epub;
        let Some(b)=t.selected() else {return;};
        let Some(data)=&b.data else {return;};
        let Some(r)=data.resources.get(i) else {return;};
        let a=b.settings.action(r,data.fixed);
        if !b.settings.general.manual || a.remove || r.kind!=Kind::Image {return;}
        let [q,d]=t.exception.clone();
        self.pop(Menu::EpubSize(i),w,cx);
        q.update(cx,|v,cx|v.set(&a.quality.to_string(),w,cx));
        d.update(cx,|v,cx|v.set(&a.dimension.to_string(),w,cx));
        d.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn commit_epub_size(&mut self,i:usize,reset:bool,w:&mut Window,cx:&mut Context<Self>) {
        let t=&mut self.work.tools.epub;
        let value=state::numbers(&t.exception,cx);
        if !reset && value.is_none() {return;}
        t.change_one(i,cx,|v|{
            let set=value.filter(|_|!reset);
            v.quality=set.map(|(q,_)|q);
            v.dimension=set.map(|(_,d)|d);
        });
        self.dismiss_tool_menu(w,cx);
    }

    pub(crate) fn epub_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let t=&self.work.tools.epub;
        let c=self.c;
        let mut body=col().w_full().gap(px(12.)).p(px(10.));
        let close=button(toggle(false,"닫기",c),"compact-close",c,cx,Self::dismiss_tool_menu);
        match menu {
            Menu::EpubChoices(i)=>{
                let mut choices=col().w_full().gap(px(2.));
                for (n,&name) in CHOICES[i].iter().enumerate() {
                    let cell=row().w_full().h(px(31.)).rounded(px(6.)).px(px(9.))
                        .when(n==t.cursor,|v|v.bg(rgb(c.tint)))
                        .child(label(name,12.5,590.,c.ink)).child(grow())
                        .when(n==t.filters.choice(i),|v|v.child(icon("Check",14.,c.accent)));
                    choices=choices.child(button(cell,("compact-choice",n),c,cx,move|s,w,cx|s.choose_epub_filter(i,n,w,cx)));
                }
                return choices;
            }
            Menu::EpubSize(i)=>{
                let Some(r)=t.selected().and_then(|v|v.data.as_ref()).and_then(|a|a.resources.get(i)) else {return body;};
                let valid=state::numbers(&t.exception,cx).is_some();
                body=body.child(line(r.name.clone(),13.,620.,c.ink).w_full())
                    .child(settings::inputs(&t.exception,true,c,cx))
                    .child(text(if r.media=="image/png" {"PNG는 해상도만 조절합니다."}else{"이미지는 원래 비율을 유지하며 확대하지 않습니다."},c))
                    .child(row().w_full().gap(px(8.)).child(button(toggle(false,"공통값 사용",c),"compact-inherit",c,cx,
                        move|s,w,cx|s.commit_epub_size(i,true,w,cx))).child(grow()).child(close)
                        .child(button(chip("Check","적용",c),"compact-apply",c,cx,move|s,w,cx|s.commit_epub_size(i,false,w,cx))
                            .opacity(if valid {1.} else {0.5})));
                return body;
            }
            Menu::EpubReview=>{
                let Some(d)=t.selected().and_then(|b|b.data.as_ref()) else {return body;};
                for message in &d.warnings {body=body.child(text(message.clone(),c));}
                let list=uniform_list("compact-missing",d.missing.len(),cx.processor(|s,range:std::ops::Range<usize>,_,_|{
                    let Some(d)=s.work.tools.epub.selected().and_then(|b|b.data.as_ref()) else {return vec![];};
                    range.filter_map(|i|d.missing.get(i).map(|v|line(v.clone(),12.,540.,s.c.muted).h(px(27.)).w_full())).collect::<Vec<_>>()
                })).size_full();
                body=body.child(div().w_full().h(px((self.height-354.).clamp(90.,210.))).child(list));
            }
            Menu::EpubLog=>{
                let mut lines=Vec::new();
                for (i,log) in t.logs.iter().enumerate() {
                    lines.push((i,None));
                    lines.extend((0..log.detail.len()).map(|n|(i,Some(n))));
                }
                let list=uniform_list("compact-log",lines.len(),cx.processor(move|s,range:std::ops::Range<usize>,_,cx|{
                    let c=s.c;
                    range.filter_map(|n|{
                        let (i,detail)=*lines.get(n)?;
                        let log=s.work.tools.epub.logs.get(i)?;
                        let value=if let Some(j)=detail {log.detail.get(j)?.clone()}else{
                            format!("{}   ·   {}",engine::label(&log.path),log.summary)
                        };
                        let path=log.path.clone();
                        let info=format!("{}\n{value}",path.display());
                        let color=if detail.is_some() {c.muted} else if log.good {c.good} else {c.gold};
                        Some(button(row().w_full().h(px(30.)).px(px(7.)).rounded(px(5.))
                            .when(detail.is_none(),|r|r.bg(rgb(c.soft))).child(line(value,12.,570.,color).flex_1()),
                            ("compact-log-line",n),c,cx,move|_,_,cx|cx.reveal_path(&path))
                            .tooltip(move|_,cx|cx.new(|_|Tip(info.clone(),c)).into()))
                    }).collect::<Vec<_>>()
                })).size_full();
                body=body.child(line(t.message.clone(),13.5,650.,c.ink).w_full())
                    .child(div().w_full().h(px((self.height-270.).clamp(150.,354.))).child(list));
            }
            _=>{}
        }
        body.child(row().w_full().child(grow()).child(close))
    }
}
