use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn typeface_dialog(&self,page:Page,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=self.studio();
        let Some(s)=&t.session else {return div();};
        let f=&t.typography;
        let at=t.body.read(cx).range().start;
        let mut nav=row().gap(px(6.)).w_full().flex_wrap();
        for (i,(key,name)) in TABS.into_iter().enumerate() {
            nav=nav.child(button(toggle(page==key,name,c),("typeface-tab",i),c,cx,move|s,w,cx|s.typeface(key,w,cx)));
        }
        let mut form=col().gap(px(13.)).p(px(12.)).w_full().child(nav);
        let sub=|name:&str|label(name.to_owned(),13.,650.,c.ink);
        let mut apply=false;
        let options=|choices:&[(Style,&str)],id:&'static str|{
            let mut line=row().w_full().flex_wrap().gap(px(6.));
            for (i,&(style,name)) in choices.iter().enumerate() {
                line=line.child(button(toggle(s.on(style,at),name.to_owned(),c),(id,i),c,cx,move|s,w,cx|s.writer_format(style,w,cx)));
            }
            line
        };
        let presets=|choices:&[(&'static str,&str,u32)],kind:&'static str|{
            let mut line=row().w_full().flex_wrap().gap(px(6.));
            let marks=s.marks(at);
            for (i,&(preset,title,bg)) in choices.iter().enumerate() {
                let on=marks.iter().any(|m|m.kind==kind && m.attrs["preset"]==preset);
                let item=toggle(on,title.to_owned(),c).gap(px(5.)).when(bg!=0,|d|d.child(div().size(px(13.)).rounded(px(3.)).bg(rgb(bg))));
                line=line.child(button(item,(kind,i),c,cx,move|s,w,cx|s.writer_preset(kind,preset,w,cx)));
            }
            line
        };
        match page {
            Page::Paragraph=>{
                let mut headings=vec![];
                for (i,title) in ["본문","제목 1","제목 2","제목 3","제목 4","제목 5","제목 6"].into_iter().enumerate() {
                    headings.push((Style::Heading(i as u8),title));
                }
                form=form.child(sub("본문과 제목")).child(options(&headings,"type-head"))
                    .child(self.paragraph_choices(cx))
                    .child(options(&[(Style::Paragraph(Block::List(false)),"글머리 목록"),
                        (Style::Paragraph(Block::List(true)),"번호 목록"),(Style::Paragraph(Block::Quote),"인용"),
                        (Style::Paragraph(Block::Code),"코드 블록")],"type-list"))
                    .child(sub("문단 들여쓰기  ·  2em씩 최대 8단계"))
                    .child(options(&[(Style::Paragraph(Block::Indent(-1)),"줄이기  ["),(Style::Paragraph(Block::Indent(1)),"늘리기  ]")],"type-indent"))
                    .child(sub(if f.mixed {"첫 줄  ·  서로 다른 설정"} else {"첫 줄"}))
                    .child(options(&[(Style::Paragraph(Block::First(None)),"책 스타일 따르기"),
                        (Style::Paragraph(Block::First(Some(0))),"없음"),(Style::Paragraph(Block::First(Some(1))),"들여쓰기"),
                        (Style::Paragraph(Block::First(Some(-1))),"내어쓰기")],"type-first"))
                    .child(muted("Tab과 Shift+Tab으로 문단과 목록 단계를 바꿉니다. 코드 블록에서는 네 칸씩 이동합니다.",c));
            }
            Page::Style=>{
                form=form.child(sub("문단 스타일")).child(options(&[
                    (Style::Paragraph(Block::Style("lead")),"리드"),(Style::Paragraph(Block::Style("subtitle")),"부제"),
                    (Style::Paragraph(Block::Style("note")),"안내"),(Style::Paragraph(Block::Style("warning")),"주의"),
                    (Style::Paragraph(Block::Style("quotation")),"인용 강조"),(Style::Paragraph(Block::Style("signature")),"서명"),
                    (Style::Paragraph(Block::Style("")),"기본 문단")],"type-styles"))
                    .child(sub("글자 스타일")).child(presets(&[("emphasis","강조",0),("muted","보조",0),
                        ("keyboard","키보드 입력",0),("small","작은 글자",0),("","해제",0)],"inlineStyle"))
                    .child(sub("문자 위치")).child(options(&[(Style::Mark("superscript"),"상첨자  x²"),
                        (Style::Mark("subscript"),"하첨자  H₂O"),(Style::Clean,"직접 서식 지우기")],"type-scripts"));
            }
            Page::Marker=>{
                form=form.child(sub("형광펜과 펜")).child(presets(&[("yellowMarker","노랑",0xffed88),
                    ("greenMarker","초록",0xa9ecad),("pinkMarker","분홍",0xffbad6),("blueMarker","파랑",0x9ccdfa),
                    ("redPen","빨간 펜",0xf09e96),("greenPen","초록 펜",0x84d1b6),("","하이라이트 제거",0)],"highlight"))
                    .child(muted("하이라이트를 지워도 원래의 글자색과 배경색은 남습니다.",c));
            }
            Page::Font=>{
                apply=true;
                form=form.child(sub("글꼴"));
                let mut group=row().w_full().gap(px(6.)).flex_wrap();
                let fonts=[("","책 기본 글꼴"),("serif","명조"),("sans-serif","고딕"),("monospace","고정폭")].into_iter()
                    .map(|(v,n)|(v.to_owned(),n.to_owned())).chain(s.project().assets.iter().filter(|a|a.kind=="font")
                        .map(|a|(format!("font-{}",a.id),a.name.clone())));
                for (i,(name,title)) in fonts.enumerate() {
                    group=group.child(button(toggle(f.family==name,title,c).max_w(px(219.)).overflow_hidden(),("font-family",i),c,cx,
                        move|s,_,_|s.studio_mut().typography.family=name.clone()));
                }
                let mut sizes=row().w_full().gap(px(5.)).flex_wrap();
                for (i,size) in ["기본","12","14","16","18","20","22","24","28","32","36","48","60","72"].into_iter().enumerate() {
                    let value=if i==0 {""} else {size};
                    sizes=sizes.child(button(toggle(f.field.read(cx).content.as_ref()==value,size,c),("font-size",i),c,cx,
                        move|s,w,cx|s.studio().typography.field.update(cx,|v,cx|v.set(value,w,cx))));
                }
                form=form.child(div().max_h(px(111.)).id("writer-fonts").overflow_y_scroll().child(group))
                    .child(sub("글자 크기")).child(sizes)
                    .child(row().gap(px(8.)).child(outline(c).w(px(108.)).child(f.field.clone())).child(muted("px  ·  10~72 사이",c)));
            }
            Page::Text|Page::Background=>{
                apply=true;
                let selected=color::hex(&f.field.read(cx).content);
                let swatch=|i:usize,code:Option<String>,slot:Option<usize>|{
                    let highlight=if let Some(j)=slot {f.slot==Some(j)} else {code==selected};
                    let fill=code.as_ref().and_then(|v|u32::from_str_radix(&v[1..],16).ok()).unwrap_or(c.soft);
                    center().size(px(39.)).rounded(px(7.)).border_2().border_color(rgb(if highlight {c.good} else {c.card}))
                        .child(center().size(px(30.)).rounded(px(5.)).border_1().border_color(rgb(c.line)).bg(rgb(fill))
                            .when(code.is_none(),|d|d.child(label("+",15.,600.,c.muted))))
                        .id(("type-swatch",i)).cursor_pointer().hover(move|d|d.border_color(rgb(c.good)))
                        .on_click(cx.listener(move|s,e:&gpui::ClickEvent,w,cx|{
                            cx.stop_propagation();
                            let f=&mut s.studio_mut().typography;
                            f.slot=slot;
                            if let Some(code)=&code {
                                f.field.update(cx,|v,cx|v.set(code,w,cx));
                                if e.click_count()>=2 {s.apply_typeface(page,w,cx);}
                            }
                            cx.notify();
                        }))
                };
                form=form.child(sub("기본 색상  ·  두 번 클릭하면 바로 적용합니다"));
                for (i,group) in color::BASIC.chunks(10).enumerate() {
                    form=form.child(row().gap(px(8.)).children(group.iter().enumerate().map(|(j,c)|swatch(i*10+j,Some(format!("#{c:06x}")),None))));
                }
                form=form.child(sub("사용자 색상"));
                if let Some(items)=&f.palette {
                    form=form.child(row().gap(px(8.)).children(items.values.iter().cloned().enumerate().map(|(i,v)|swatch(i+20,v,Some(i)))));
                }
                let value=selected.and_then(|v|u32::from_str_radix(&v[1..],16).ok());
                form=form.child(row().gap(px(7.)).child(center().size(px(28.)).bg(rgb(value.unwrap_or(c.soft))).border_1().border_color(rgb(c.line)).rounded(px(6.)))
                    .child(outline(c).w(px(122.)).child(f.field.clone()))
                    .child(button(toggle(false,"색상 저장",c),"swatch-save",c,cx,|s,_,cx|s.save_swatch(false,cx)))
                    .child(button(toggle(false,"칸 비우기",c),"swatch-drop",c,cx,|s,_,cx|s.save_swatch(true,cx)))
                    .child(button(toggle(false,"기본으로",c),"swatch-default",c,cx,move|s,w,cx|{
                        s.studio().typography.field.update(cx,|v,cx|v.set("",w,cx));
                        s.apply_typeface(page,w,cx);
                    }))).child(muted("HEX 3자리 또는 6자리  ·  글자색과 배경색은 사용자 색상 10칸을 공유합니다.",c));
            }
        }
        form.child(row().gap(px(8.)).child(grow())
            .child(button(toggle(false,"닫기",c),"writer-font-cancel",c,cx,Self::close_writer_prompt))
            .when(apply,|d|d.child(button(toggle(true,"적용",c),"writer-font-accept",c,cx,move|s,w,cx|s.apply_typeface(page,w,cx)))))
    }
}
