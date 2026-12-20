use super::*;
use crate::work::panel::check;

impl Desk {
    pub(crate) fn metadata_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata;
        let q=&self.work.queues[2];
        let mut body=col().w_full().p(px(9.)).gap(px(10.));
        let footer=|text:&'static str|row().w_full().gap(px(7.)).mt(px(5.)).child(grow())
            .child(button(outline(c).child(label(text,12.,590.,c.muted)),"meta-close",c,cx,|s,w,cx|{
                s.work.metadata.lookup.cancel();
                s.menu=Menu::None;
                s.focus.focus(w,cx);
            }));
        match menu {
            Menu::MetaRemove(g)=>{
                let Some(group)=state.tree.groups.get(g) else {return body.child(footer("닫기"));};
                body=body.child(line(format!("{} · {}개",group.name,number(group.files.len())),14.,650.,c.ink))
                    .child(line("목록에서 제외하면 저장하지 않은 편집 내용이 사라집니다.",12.,530.,c.muted))
                    .child(line("디스크에 있는 원본 파일은 유지합니다.",12.,530.,c.muted))
                    .child(footer("취소").child(button(chip("X","목록에서 제외",c),"meta-remove-ok",c,cx,move |s,w,cx|{
                        s.menu=Menu::None;
                        s.metadata_remove(tree::Row::Group(g),w,cx);
                    })));
            }
            Menu::MetaReset=>{
                let n=q.active.map(|i|state.tree.group(i).iter().filter(|&&j|q.files[j].media().kind()==q.files[i].media().kind()).count()).unwrap_or_default();
                body=body.child(line(format!("같은 그룹에서 같은 유형인 {}권을 초기화할까요?",number(n)),14.,650.,c.ink))
                    .child(line("체크와 관계없이 처음 불러온 값으로 되돌립니다.",12.5,520.,c.muted))
                    .child(line("기존 파일과 서재 데이터는 저장을 누를 때만 변경됩니다.",12.5,520.,c.muted))
                    .child(footer("취소").child(button(chip("RotateCcw","초기화",c),"meta-reset-ok",c,cx,
                        |s,w,cx|s.metadata_action(Action::Reset,w,cx))));
            }
            Menu::MetaSave(all)=>{
                let backup=self.work.rename.opts.backup;
                let mut text=0;
                let mut supported=0;
                let mut skipped=0;
                for (_,v) in save::targets(q,all) {
                    if tags::supported(&v.path,v.stamp.size).is_some() {skipped+=1;}
                    else if v.media()==Media::Text {text+=1;} else {supported+=1;}
                }
                body=body.child(line(if all {format!("체크한 {}권을 저장할까요?",number(q.checked))} else {"현재 책을 저장할까요?".into()},15.,680.,c.ink))
                    .child(line(format!("원본 파일과 서재 {}권 · TXT 서재 전용 {}권 · 건너뜀 {}권",number(supported),number(text),number(skipped)),
                        12.5,550.,c.muted))
                    .child(line("저장하면 압축 평탄화와 내부 파일명 변경 목록이 비워집니다.",12.,520.,c.muted))
                    .child(line("기존 앱에서도 변경한 정보를 볼 수 있습니다.",12.,520.,c.ink));
                if supported>0 {
                    body=body.child(button(outline(c).child(check(usize::from(backup),1,c)).child(label("원본 파일을 bak 폴더에 보관",12.5,600.,c.ink)),
                        "meta-backup",c,cx,|s,_,_|s.work.rename.opts.backup = !s.work.rename.opts.backup))
                        .when(!backup,|v|v.child(line("백업 없이 기존 파일을 바꿉니다.",12.,600.,c.gold)));
                }
                body=body.child(footer("취소").child(button(chip("Save","저장",c),"meta-confirm",c,cx,move |s,w,cx|s.metadata_save(all,w,cx))));
            }
            Menu::MetaDone=>{
                if let Some(report)=&state.result {
                    body=body.child(line(format!("저장 {}권 · 실패 {}권 · 건너뜀 {}권 · 취소 {}권",
                        number(report.saved),number(report.failed),number(report.skipped),number(report.cancelled)),14.,660.,c.ink));
                    if report.log_warning {body=body.child(line("작업 로그를 저장하지 못했습니다.",12.5,590.,c.gold));}
                    if !report.messages.is_empty() {
                        let mut list=col().id("meta-messages").overflow_y_scroll().max_h(px(260.)).gap(px(5.));
                        for (i,(name,reason)) in report.messages.iter().take(500).enumerate() {
                            list=list.child(col().flex_none().id(("meta-issue",i)).p(px(6.)).gap(px(3.)).bg(rgb(c.soft))
                                .child(line(name.clone(),12.,600.,c.ink))
                                .child(div().text_size(px(12.)).text_color(rgb(c.muted)).child(reason.clone())));
                        }
                        body=body.child(list);
                        if report.messages.len()>500 {body=body.child(label("앞의 500건까지 표시합니다.",11.,520.,c.muted));}
                    }
                }
                body=body.child(footer("확인"));
            }
            Menu::MetaPick=>{
                let Some((k,bulk))=state.picking else {return body.child(footer("닫기"));};
                let Some(file)=self.metadata_active() else {return body.child(footer("닫기"));};
                let values=if lookup::multi(k) {lookup::chips(file,k,bulk)} else {vec![get(file.values(bulk),k).to_owned()]};
                let query=state.filter.read(cx).content.trim().to_owned();
                let items=state.picks.filtered(&query);
                body=body.child(line(format!("{} · {}",if bulk {"일괄 편집"} else {"내 원본"},file.media().label(k)),13.,640.,c.ink))
                    .child(row().w_full().gap(px(6.)).child(outline(c).flex_1().min_w_0().child(state.filter.clone()))
                        .child(button(chip("Plus","입력",c),"meta-enter-tag",c,cx,|s,w,cx|{
                            let value=s.work.metadata.filter.read(cx).content.trim().to_owned();
                            if !value.is_empty() {s.metadata_pick(&value,w,cx);}
                        })));
                if !state.picks.error.is_empty() {body=body.child(line(state.picks.error.clone(),12.,560.,c.gold));}
                if items.is_empty() {
                    body=body.child(label(if state.lookup.pending {"불러오는 중…"} else {"일치하는 항목이 없습니다. 직접 입력할 수 있습니다."},12.,530.,c.muted));
                }
                let mut list=col().id("meta-options").max_h(px(303.)).overflow_y_scroll().track_scroll(&state.picks.scroll);
                for (i,text) in items.into_iter().enumerate() {
                    let selected=values.iter().any(|v|v.eq_ignore_ascii_case(&text));
                    let node=row().w_full().h(px(32.)).gap(px(6.)).px(px(6.)).rounded(px(5.)).flex_none()
                        .when(i==state.picks.cursor,|e|e.bg(rgb(c.tint)))
                        .child(check(usize::from(selected),1,c)).child(line(text.clone(),12.5,550.,c.ink));
                    list=list.child(button(node,("meta-option",i),c,cx,move |s,w,cx|s.metadata_pick(&text,w,cx)));
                }
                body=body.child(list).child(footer("완료"));
            }
            Menu::MetaSearch=>{
                let search=&state.lookup;
                body=body.child(row().gap(px(7.)).child(outline(c).flex_1().min_w_0().child(state.query.clone()))
                    .child(button(chip("Search","검색",c),"meta-query",c,cx,|s,w,cx|s.metadata_lookup(false,w,cx))))
                    .child(line("선택한 결과를 일괄 편집란에 불러옵니다.",12.,540.,c.muted));
                if search.results.is_empty() {
                    let note=if search.pending {"서재에서 찾고 있습니다…"} else if !search.error.is_empty() {&search.error}
                        else {"같은 책 유형에서 해당 제목을 찾지 못했습니다."};
                    body=body.child(line(note.to_string(),13.,560.,c.muted));
                }
                let mut list=col().id("meta-library").max_h(px(380.)).overflow_y_scroll();
                for (i,v) in search.results.iter().enumerate() {
                    let node=col().w_full().flex_none().gap(px(3.)).p(px(10.)).border_b_1().border_color(rgb(c.line))
                        .child(line(get(v,"title").to_owned(),13.,650.,c.ink))
                        .child(line(["writer","publisher","_name"].iter().map(|k|get(v,k)).filter(|v|!v.is_empty()).collect::<Vec<_>>().join("  ·  "),
                            12.,500.,c.muted));
                    list=list.child(button(node,("meta-library-item",i),c,cx,move |s,w,cx|{
                        if let Some(v)=s.work.metadata.lookup.results.get(i).cloned() {s.metadata_merge(&v);}
                        s.menu=Menu::None;
                        s.focus.focus(w,cx);
                    }));
                }
                body=body.child(list).child(footer("닫기"));
            }
            _=>(),
        }
        body
    }
}
