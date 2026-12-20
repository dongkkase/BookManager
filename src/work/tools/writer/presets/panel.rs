use super::*;
use super::super::format::{self,Style};
use super::draft::Edit;
use crate::writer::table::Action as Cell;

impl Desk {
    pub(in crate::work::tools::writer) fn paragraph_choices(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut list=col().w_full().gap(px(6.));
        if let Some(l)=&self.studio().presets.formats && !l.records.is_empty() {
            let mut items=row().id("own-formats").w_full().max_h(px(85.)).flex_wrap().gap(px(5.)).overflow_y_scroll();
            for (i,f) in l.records.iter().enumerate() {
                let style=f.clone();
                items=items.child(button(toggle(false,f.name().chars().take(24).collect::<String>(),c),("apply-pf",i),c,cx,
                    move|d,w,cx|d.apply_paragraph(style.clone(),w,cx)));
            }
            list=list.child(items);
        }
        list.child(row().w_full().gap(px(5.))
            .child(button(toggle(false,"현재 문단에서 형식 만들기",c),"format-seed",c,cx,|d,w,cx|d.open_presets(Page::Formats,true,w,cx)))
            .child(button(toggle(false,"문단 형식 관리",c),"format-manage",c,cx,|d,w,cx|d.open_presets(Page::Formats,false,w,cx))))
    }

    fn preset_sidebar(&self,cx:&Context<Self>)->Div {
        let m=&self.studio().presets;
        let c=self.c;
        let mut side=col().h_full().flex_none().w(px(if self.width>925. {234.} else {183.}))
            .border_r_1().border_color(rgb(c.line)).pr(px(12.)).gap(px(8.))
            .child(outline(c).w_full().child(m.query.clone()));
        let mut filter=row().w_full().gap(px(4.));
        if m.body_mode() {
            for (i,name) in ["전체","기본","사용자"].iter().enumerate() {
                filter=filter.child(button(toggle(m.filter==i,*name,c),("preset-filter",i),c,cx,move|d,_,_|d.studio_mut().presets.filter=i));
            }
            side=side.child(filter);
        }
        let mut list=col().id("preset-list").flex_1().min_h_0().overflow_y_scroll().gap(px(4.));
        let term=m.query.read(cx).content.trim().to_lowercase();
        let mut items:Vec<(Choice,&str,&str)>=vec![];
        if m.body_mode() {
            if m.filter!=2 {for (i,b) in m.builtins.iter().enumerate() {items.push((Choice::BuiltIn(i),b.name(),b.description()));}}
            if m.filter!=1 && let Some(lib)=&m.templates {
                for (i,b) in lib.records.iter().enumerate() {items.push((Choice::User(i),b.name(),b.description()));}
            }
        } else if let Some(lib)=&m.formats {
            for (i,b) in lib.records.iter().enumerate() {items.push((Choice::User(i),b.name(),b.description()));}
        }
        let mut found=false;
        let mut group=None;
        for (i,(pick,title,detail)) in items.into_iter().enumerate() {
            let built_in=matches!(pick,Choice::BuiltIn(_));
            if !title.to_lowercase().contains(&term) && !detail.to_lowercase().contains(&term) {continue;}
            if m.body_mode() && group!=Some(built_in) {
                list=list.child(label(if built_in {"기본 템플릿"} else {"사용자 템플릿"},12.,640.,c.muted).mt(px(4.)));
                group=Some(built_in);
            }
            found=true;
            let active=pick==m.pick;
            let tile=col().w_full().flex_none().rounded(px(7.)).gap(px(3.)).p(px(8.))
                .when(active,|d|d.bg(rgb(c.tint)))
                .child(line(title.to_owned(),13.,610.,if active {c.good} else {c.ink}).w_full())
                .when(!detail.is_empty(),|d|d.child(line(detail.to_owned(),11.5,490.,c.muted).w_full()));
            list=list.child(button(tile,("preset-pick",i),c,cx,move|s,w,cx|s.preset_request(Action::Show(pick),w,cx)));
        }
        if !found {list=list.child(muted(if term.is_empty() {"저장한 항목이 없습니다."} else {"검색 결과가 없습니다."},c));}
        let mut bar=row().w_full().flex_wrap().gap(px(5.))
            .child(button(toggle(false,"새로 만들기",c),"preset-new",c,cx,|d,w,cx|d.preset_request(Action::Show(Choice::Fresh),w,cx)))
            .child(button(toggle(false,"복제",c),"preset-duplicate",c,cx,|d,w,cx|d.preset_request(Action::Duplicate,w,cx)));
        if m.body_mode() {
            bar=bar.child(button(toggle(false,"현재 장",c),"preset-chapter",c,cx,|d,w,cx|d.preset_request(Action::Capture(false),w,cx)))
                .child(button(toggle(false,"선택 영역",c),"preset-selection",c,cx,|d,w,cx|d.preset_request(Action::Capture(true),w,cx)));
        } else {
            bar=bar.child(button(toggle(false,"현재 문단에서 만들기",c),"preset-block",c,cx,|d,w,cx|d.preset_request(Action::Capture(false),w,cx)));
        }
        side.child(list).child(bar)
    }

    fn format_options(&self,cx:&Context<Self>)->Div {
        let m=&self.studio().presets;
        let c=self.c;
        let mut form=col().gap(px(10.)).w_full().pt(px(2.));
        let choices=|key:&'static str,name:&'static str,data:&[(&'static str,&'static str)]|{
            let mut strip=row().w_full().gap(px(5.)).flex_wrap().child(label(name,12.5,600.,c.ink).w(px(65.)));
            for (i,&(raw,title)) in data.iter().enumerate() {
                let value=match raw {"true"=>json!(true),"false"=>json!(false),""=>Value::Null,_=>json!(raw)};
                let on=m.format.0[key]==value;
                strip=strip.child(button(toggle(on,title,c),(key,i),c,cx,move|d,_,_|{
                    d.studio_mut().presets.format.0[key]=value.clone();
                }));
            }
            strip
        };
        form=form.child(choices("base","기본 문단",&[("paragraph","본문"),("heading1","제목 1"),("heading2","제목 2"),
            ("heading3","제목 3"),("heading4","제목 4"),("heading5","제목 5"),("heading6","제목 6")]))
            .child(choices("font","글꼴",&[("inherit","책 스타일"),("serif","명조"),("sans-serif","고딕"),("monospace","고정폭")]))
            .child(choices("alignment","정렬",&[("","책 스타일"),("left","왼쪽"),("center","가운데"),("right","오른쪽"),("justify","양쪽")]))
            .child(choices("bold","굵게",&[("","책 스타일"),("true","켜기"),("false","끄기")]))
            .child(choices("italic","기울임",&[("","책 스타일"),("true","켜기"),("false","끄기")]));
        let mut fields=row().w_full().gap(px(10.)).flex_wrap();
        for (i,(_,title,hint)) in INPUTS.iter().enumerate() {
            fields=fields.child(col().gap(px(3.)).w(px(((self.width.min(1066.)-340.)/4.).clamp(132.,162.)))
                .child(label(format!("{title} · {hint}"),11.5,560.,c.muted))
                .child(outline(c).w_full().child(m.inputs[i].clone())));
        }
        form.child(fields).child(muted("비워 둔 값은 책 스타일을 따릅니다. 글자에 직접 지정한 서식과 링크는 유지됩니다.",c))
    }

    fn template_controls(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.studio().presets;
        let Some(s)=m.session.as_ref() else {return div();};
        let range=m.body.read(cx).range();
        let mut bar=row().gap(px(4.)).flex_wrap().w_full();
        let mut index=0;
        let mut add=|name:&str,on:bool,edit:Edit|{
            index+=1;
            button(toggle(on,name.to_owned(),c),("tmpl-tool",index as usize),c,cx,move|s,w,cx|s.draft_edit(edit.clone(),w,cx))
        };
        for (index,redo) in [false,true].into_iter().enumerate() {bar=bar.child(add(["⤴","⤵"][index],false,Edit::History(redo)));}
        for &(style,name) in format::TOOLS {
            bar=bar.child(add(name,s.on(style,range.start),Edit::Text(style)));
        }
        bar=bar.child(add("부제",false,Edit::Text(Style::Paragraph(Block::Style("subtitle")))))
            .child(add("강조",false,Edit::Preset("inlineStyle","emphasis")))
            .child(add("하이라이트",false,Edit::Preset("highlight","yellowMarker")));
        if s.flow.table(&s.current().content,&range).is_ok() {
            for (label,op) in [("행 추가",Cell::Insert{column:false,after:true}),("열 추가",Cell::Insert{column:true,after:true}),
                ("행 삭제",Cell::Delete{column:false}),("열 삭제",Cell::Delete{column:true}),("병합",Cell::Merge),("분할",Cell::Split)] {
                bar=bar.child(add(label,false,Edit::Change(op)));
            }
        } else {bar=bar.child(add("표 삽입",false,Edit::Insert));}
        if let Some(formats)=&m.formats {
            for (i,f) in formats.records.iter().enumerate() {bar=bar.child(add(&f.name().chars().take(15).collect::<String>(),false,Edit::Custom(i)));}
        }
        bar
    }

    pub(in crate::work::tools::writer) fn preset_panel(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let m=&self.studio().presets;
        let h=(self.height-240.).clamp(345.,528.);
        let mut content=col().flex_1().min_w_0().h_full().gap(px(10.));
        if m.locked() {
            content=content.child(row().w_full().gap(px(10.)).child(label(m.template.name.clone(),17.,660.,c.ink))
                .child(muted("기본 템플릿 · 복제해서 편집할 수 있습니다.",c)))
                .child(muted(m.template.description.clone(),c));
        } else {
            content=content.child(row().w_full().gap(px(7.)).child(label("이름",12.,600.,c.muted))
                .child(outline(c).w(px((self.width*0.23).min(250.))).child(m.name.clone()))
                .child(label("설명",12.,600.,c.muted)).child(outline(c).flex_1().min_w_0().child(m.description.clone())));
        }
        if m.body_mode() {
            if !m.locked() {
                content=content.child(col().id("template-tools").max_h(px(h*0.37)).overflow_y_scroll().child(self.template_controls(cx)));
            }
            let files=m.template.assets.iter().take(5).map(|a|a.name.as_str()).collect::<Vec<_>>().join(", ");
            let size=m.template.assets.iter().map(|a|a.size).sum::<usize>().div_ceil(1024);
            content=content.child(card(c).w_full().flex_1().min_h_0().overflow_hidden().child(m.body.clone()))
                .child(line(crate::interface::translated!("포함 자료 {}개 · {} KiB   {}",m.template.assets.len(),size,files),12.,530.,c.muted).w_full());
        } else {
            content=content.child(col().id("format-fields").flex_1().min_h_0().overflow_y_scroll().child(self.format_options(cx)))
                .child(card(c).h(px((h*0.2).max(80.))).w_full().overflow_hidden().child(m.body.clone()));
        }
        let mut footer=row().w_full().gap(px(6.));
        if let Some(pending)=m.confirm {
            let removing=pending==Action::Delete;
            footer=footer.child(label(if removing {"삭제해도 이미 삽입한 책에는 영향이 없습니다. 삭제할까요?"}
                else {"저장하지 않은 변경을 버릴까요?"},13.,610.,c.ink)).child(grow())
                .child(button(toggle(false,"취소",c),"preset-cancel",c,cx,|d,_,_|d.studio_mut().presets.confirm=None))
                .child(button(toggle(true,if removing {"삭제"} else {"변경 버리기"},c),"preset-confirm",c,cx,
                    move|d,w,cx|d.choose_preset(pending,w,cx)));
        } else {
            if matches!(m.pick,Choice::User(_)) {
                footer=footer.child(button(outline(c).px(px(10.)).child(label("삭제",12.,600.,0xca4242)),"preset-delete",c,cx,
                    |d,w,cx|d.preset_request(Action::Delete,w,cx)));
            }
            let text=if !m.error.is_empty() {&m.error} else if !m.info.is_empty() {&m.info}
                else if m.dirty(cx) {"저장하지 않은 변경"} else {"보관함의 변경은 이미 작성한 책에 영향을 주지 않습니다."};
            footer=footer.child(line(text.to_owned(),12.,530.,if m.error.is_empty() {c.muted} else {0xcd4b3c}).flex_1().min_w_0())
                .child(button(toggle(false,"닫기",c),"preset-close",c,cx,Self::close_writer_prompt));
            if !m.locked() {
                footer=footer.child(button(toggle(false,"저장",c),"preset-save",c,cx,|d,w,cx|d.write_preset(false,w,cx)));
            }
            footer=footer.child(button(toggle(true,if m.body_mode() {"본문에 삽입"} else {"적용"},c),"preset-apply",c,cx,Self::apply_preset));
        }
        col().w_full().p(px(14.)).gap(px(14.)).child(row().h(px(h)).w_full().gap(px(14.)).child(self.preset_sidebar(cx)).child(content)).child(footer)
    }
}
