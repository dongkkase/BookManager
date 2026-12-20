use super::*;
use panel::{text,toggle,PathTip};
use crate::work::panel::check;

fn reference(name:&str,c:Colors,on:bool)->Div {
    row().h(px(28.)).max_w(px(320.)).rounded(px(6.)).border_1().px(px(9.)).gap(px(5.))
        .bg(rgb(if on {c.tint} else {c.soft})).border_color(rgb(if on {c.accent} else {c.line}))
        .child(line(name.to_owned(),12.5,570.,if on {c.accent} else {c.ink}))
}

impl Desk {
    fn cbz_header(&self,cx:&Context<Self>)->Div {
        let t=&self.work.tools.tags;
        let c=self.c;
        let mut bar=col().flex_none().w_full().px(px(14.)).py(px(11.)).gap(px(9.))
            .border_b_1().border_color(rgb(c.line));
        let mut status=row().gap(px(7.)).w_full().flex_wrap().child(icon("Tags",18.,c.accent))
            .child(label(if t.add {"장르/태그 일괄 추가"} else {"장르/태그 일괄 제거"},15.,660.,c.ink));
        if let Some(scan)=&t.scan {
            status=status.child(label(crate::interface::translated!("CBZ {}개  ·  대상 {}개",number(scan.found),number(scan.count())),12.,580.,c.muted));
            if scan.missing>0 {status=status.child(label(crate::interface::translated!("XML 없음 {}개",number(scan.missing)),12.,540.,c.muted));}
            if !scan.errors.is_empty() {
                status=status.child(button(toggle(false,&crate::interface::translated!("제외 {}개",number(scan.errors.len())),c),"cbz-errors",c,cx,
                    |s,w,cx|s.pop(Menu::CbzLog(true),w,cx)));
            }
        }
        status=status.child(grow()).child(button(square("Info",c),"cbz-more",c,cx,|s,_,_|{
            let t=&mut s.work.tools.tags;t.details= !t.details;
        }));
        bar=bar.child(status);
        if t.scan.is_some() {
            let mut actions=row().w_full().gap(px(6.)).flex_wrap()
                .child(outline(c).h(px(31.)).w(px(198.)).child(icon("Search",14.,c.muted)).child(t.query.clone()));
            for (i,name) in ["전체","장르","태그"].into_iter().enumerate() {
                actions=actions.child(button(toggle(t.filter==i,name,c),("cbz-scope",i),c,cx,move |s,_,_|s.work.tools.tags.filter=i));
            }
            if !t.add {
                actions=actions.child(grow()).child(label(crate::interface::translated!("{}개 선택",number(t.selected())),12.,620.,c.accent))
                    .child(button(toggle(false,"선택 해제",c),"cbz-uncheck",c,cx,|s,_,_|{
                        let t=&mut s.work.tools.tags;t.selection=Default::default();t.plan=None;
                    }));
            }
            bar=bar.child(actions);
        }
        bar
    }

    fn cbz_inputs(&self,cx:&Context<Self>)->Div {
        let t=&self.work.tools.tags;
        let c=self.c;
        let mut pane=col().w_full().flex_none().gap(px(9.));
        let auto=row().gap(px(6.)).rounded(px(5.)).p(px(4.)).child(check(usize::from(t.auto),1,c))
            .child(label("권/화/전체 권수 자동 수정",13.,610.,c.ink));
        pane=pane.child(row().w_full().gap(px(6.)).flex_wrap()
            .child(button(auto,"cbz-auto",c,cx,|s,_,_|{let t=&mut s.work.tools.tags;t.auto= !t.auto;t.plan=None;}))
            .child(grow()).child(button(toggle(t.examples,"Kavita · Komga 예시",c),"cbz-examples",c,cx,|s,_,_|{
                let t=&mut s.work.tools.tags;t.examples= !t.examples;
            })));
        if t.auto {pane=pane.child(text("시리즈별 최대 번호를 전체 권수로 사용합니다. Kavita에서 완결로 판단할 수 있으니 대상 범위를 확인하세요.",c));}
        if t.examples {pane=pane.child(text("Kavita 스마트 필터와 OPDS, Komga 태그 검색에 활용할 수 있습니다. 시리즈 묶음은 Komga 컬렉션에서 관리합니다. ‘완결’ 태그 자체는 출판 상태를 바꾸지 않습니다.",c));}
        for (i,field_title) in KEYS.into_iter().enumerate() {
            let field=t.values[i].clone();
            let mut inputs=row().w_full().gap(px(12.))
                .child(label(field_title,13.,620.,c.muted))
                .child(outline(c).flex_1().min_w_0().h(px(36.)).child(field.clone()));
            if !field.read(cx).content.is_empty() {
                inputs=inputs.child(button(square("X",c),("cbz-empty",i),c,cx,move|_,w,cx|field.update(cx,|v,cx|v.set("",w,cx))));
            }
            pane=pane.child(inputs);
            let content=t.values[i].read(cx);
            if content.marked_range.is_none() && !content.content.trim().is_empty() {
                let values=batch::merge("",&content.content);
                let mut tags=row().ml(px(36.)).gap(px(5.)).flex_wrap();
                for (j,name) in values.split(", ").filter(|s|!s.is_empty()).take(200).enumerate() {
                    let term=key(name);
                    tags=tags.child(button(reference(name,c,true).child(icon("X",12.,c.accent)),("cbz-input-token",i*200+j),c,cx,move|s,w,cx|{
                        s.work.tools.tags.values[i].update(cx,|input,cx|{
                            let rest=batch::merge("",&input.content).split(", ").filter(|s|key(s)!=term).collect::<Vec<_>>().join(", ");
                            input.set(&rest,w,cx);
                        });
                    }));
                }
                pane=pane.child(tags);
            }
            if t.examples {
                let mut row=row().ml(px(36.)).gap(px(5.)).flex_wrap();
                let examples=if i==0 {["액션","판타지","일상","로맨스"]} else {["완결","연재 중","추천","소장"]};
                for (j,name) in examples.into_iter().enumerate() {
                    row=row.child(button(reference(name,c,false),("cbz-example",i*4+j),c,cx,move|s,w,cx|s.choose_label(i,name,w,cx)));
                }
                pane=pane.child(row);
            }
        }
        pane.child(text("기존 값을 유지하며, 이미 있는 값은 중복해서 추가하지 않습니다.",c))
    }

    fn cbz_preview(&self,plan:&batch::Plan)->Div {
        let c=self.c;
        let mut panel=col().flex_none().w_full().rounded(px(10.)).border_1().border_color(rgb(c.accent)).p(px(13.)).gap(px(8.))
            .child(label(crate::interface::translated!("변경 미리보기  ·  {}개 파일",number(plan.len())),15.,660.,c.accent))
            .child(text(crate::interface::translated!("원본 백업 {}   ·   파일 증가량 {}   ·   임시 공간 최대 {}",
                library::bytes(plan.copies),library::bytes(plan.growth),library::bytes(plan.temporary)),c));
        if plan.skipped>0 {
            panel=panel.child(text(crate::interface::translated!("범위·번호·단위를 확정할 수 없는 {}개는 전체 권수를 유지합니다.",number(plan.skipped)),c));
        }
        if plan.len()==0 {panel=panel.child(text("바뀌는 값이 없습니다.",c));}
        if plan.len()>20 {panel=panel.child(text("앞의 20개 파일을 예시로 표시합니다.",c));}
        for (path,before,edits) in plan.samples() {
            let mut file=col().flex_none().gap(px(4.)).border_t_1().border_color(rgb(c.line)).pt(px(8.)).w_full()
                .child(line(engine::label(path),13.,640.,c.ink));
            for (&field,after) in edits {
                let old=get(before,field);
                let show=|value:&str|if value.is_empty() {crate::interface::tr("없음").to_string()} else {value.replace(['\n','\r'],", ")};
                let name=match field {"genre"=>"장르","tags"=>"태그","volume"=>"권","number"=>"화",_=>"전체 권수"};
                file=file.child(text(format!("{name}    {}   →   {}",show(old),show(after)),c));
            }
            panel=panel.child(file);
        }
        panel
    }

    pub(super) fn cbz_body(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.tags;
        let mut list=col().id("cbz-data").w_full().flex_1().min_h_0().p(px(15.)).gap(px(13.)).track_scroll(&t.body).overflow_y_scroll();
        if t.details {
            list=list.child(text("하위 CBZ의 ComicInfo.xml을 읽습니다. 숨김, bak, 링크는 검사하지 않습니다. 값은 쉼표나 줄바꿈으로 나누며 슬래시는 유지합니다. 저장하면 새 XML과 ZIP 목록이 파일 끝에 추가됩니다.",c)
                .p(px(10.)).bg(rgb(c.soft)).rounded(px(7.)).flex_none());
        }
        if let Some(plan)=&t.plan {list=list.child(self.cbz_preview(plan));}
        if t.add {list=list.child(self.cbz_inputs(cx));}
        if let Some(scan)=&t.scan {
            let term=key(&t.query.read(cx).content);
            for (i,title) in KEYS.into_iter().enumerate() {
                if t.filter!=0 && t.filter!=i+1 {continue;}
                let mut chips=row().w_full().gap(px(6.)).flex_wrap();
                let mut n=0;
                let selected=if t.add {key(&t.values[i].read(cx).content).split([',','\r','\n'])
                    .map(|v|v.trim().to_string()).collect::<HashSet<_>>()} else {HashSet::new()};
                for (j,v) in scan.labels[i].iter().enumerate() {
                    if !term.is_empty() && !key(&v.text).contains(&term) {continue;}
                    n+=1;
                    let on=if t.add {selected.contains(&key(&v.text))} else {t.selection[i].contains(&v.text)};
                    let name=v.text.clone();
                    let caption=crate::interface::translated!("{} · {}개 파일",v.text,number(v.count));
                    let chip=reference(&v.text,c,on).child(label(number(v.count),11.5,530.,c.muted));
                    chips=chips.child(button(chip,("cbz-label",j*2+i),c,cx,move|s,w,cx|s.choose_label(i,&name,w,cx))
                        .tooltip(move|_,cx|cx.new(|_|PathTip(caption.clone(),c)).into()));
                }
                let mut group=col().flex_none().w_full().p(px(13.)).gap(px(10.)).rounded(px(9.)).border_1().border_color(rgb(c.line))
                    .child(row().gap(px(8.)).child(label(title,13.5,640.,c.ink)).child(label(number(n),12.,560.,c.muted)));
                group=if n==0 {group.child(text("표시할 항목이 없습니다.",c))} else {group.child(chips)};
                list=list.child(group);
            }
        } else {
            let hint=if t.checked()==0 {"폴더나 CBZ를 끌어 놓거나 라이브러리를 선택하세요."} else {"대상을 검사하면 장르와 태그를 선택할 수 있습니다."};
            list=list.child(col().flex_none().w_full().justify_center().items_center().gap(px(12.)).p(px(34.))
                .rounded(px(10.)).bg(rgb(c.soft)).child(icon("FolderPlus",32.,c.muted)).child(text(hint,c)));
        }
        card(c).flex_1().h_full().min_w_0().overflow_hidden().child(self.cbz_header(cx)).child(list)
    }
}
