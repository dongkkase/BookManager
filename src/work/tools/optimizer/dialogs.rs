use super::*;

impl Desk {
    pub(crate) fn optimizer_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.optimizer;
        let mut body=col().w_full().p(px(10.)).gap(px(12.));
        let cancel=button(outline(c).child(label("취소",12.5,570.,c.muted)),"opt-cancel",c,cx,Self::dismiss_tool_menu);
        match menu {
            Menu::OptimizeEdit(i)=>{
                let Some(item)=t.list.rows.get(i) else {return body;};
                let name=t.edit.read(cx).content.as_ref();
                let valid=names::valid(&item.name,name);
                let hint=if valid {"확장자를 그대로 유지하고 같은 폴더에서 사용 가능한 이름인지 검사합니다."}
                    else {"사용할 수 없는 이름입니다. 확장자, 금지 문자와 길이를 확인하세요."};
                body=body.child(line(format!("기존 이름   {}",item.name),13.,610.,c.ink))
                    .child(outline(c).w_full().h(px(38.)).child(t.edit.clone()))
                    .child(label(hint,12.,530.,if valid {c.muted} else {c.gold}))
                    .child(row().gap(px(8.)).child(grow()).child(cancel)
                        .child(button(chip("Check","확인",c),"opt-edit-ok",c,cx,move |s,w,cx|s.optimizer_edit_ok(i,w,cx))
                            .opacity(if valid {1.} else {0.45})));
            }
            Menu::OptimizeConfirm(undo)=>{
                let title=if undo {"가장 최근에 적용한 파일명을 되돌릴까요?".into()}
                    else {format!("체크한 파일 {}개의 이름을 변경할까요?",number(t.checked))};
                let note=if undo {"원래 이름이 이미 사용 중이거나 파일이 바뀌면 해당 항목은 건너뜁니다."}
                    else {"실제 파일명과 연결된 서재 경로가 함께 변경됩니다. 중단하기 전까지 완료한 변경은 유지됩니다."};
                body=body.child(label(title,14.,660.,c.ink)).child(label(note,12.5,550.,c.muted));
                if !undo && let Some(first)=t.list.rows.iter().find(|v|v.checked) {
                    body=body.child(line(format!("{}  →  {}",first.name,first.next),12.5,590.,c.accent)
                        .bg(rgb(c.tint)).p(px(8.)).rounded(px(6.)));
                }
                body=body.child(row().gap(px(8.)).child(grow()).child(cancel)
                    .child(button(chip("Check",if undo {"되돌리기"} else {"변경"},c),"opt-confirm",c,cx,
                        move |s,w,cx|s.run_optimizer(undo,w,cx))));
            }
            Menu::OptimizeClear=>{
                body=body.child(label("검사할 경로와 파일명 변경 제안을 비울까요?",13.5,620.,c.ink))
                    .child(label("원본 파일은 그대로 유지됩니다.",12.,520.,c.muted))
                    .child(row().gap(px(8.)).child(grow()).child(cancel)
                        .child(button(chip("Check","비우기",c),"opt-clear-ok",c,cx,Self::clear_optimizer)));
            }
            Menu::OptimizeLog(errors)=>{
                let (title,count)=if errors {(format!("검사하지 못한 경로 {}개",number(t.list.errors.len())),t.list.errors.len())}
                    else if let Some(v)=&t.report {(format!("{}  ·  중단 {}개",v.title,number(v.stopped)),v.logs.len())} else {return body;};
                let rows=uniform_list("opt-logs",count,cx.processor(move |s,range:std::ops::Range<usize>,_,cx|{
                    let t=&s.work.tools.optimizer;
                    range.filter_map(|i|{
                        let (path,note,ok)=if errors {
                            let (p,n)=t.list.errors.get(i)?;
                            (p,n,false)
                        } else {
                            let (p,n,b)=t.report.as_ref()?.logs.get(i)?;
                            (p,n,*b)
                        };
                        let target=path.clone();
                        let data=format!("{}\n{}",target.display(),note);
                        Some(row().w_full().h(px(62.)).gap(px(6.)).border_b_1().border_color(rgb(c.line))
                            .child(col().flex_1().min_w_0().gap(px(4.))
                                .child(line(note.clone(),12.5,620.,if ok {c.ink} else {c.gold}))
                                .child(line(target.to_string_lossy().into_owned(),11.5,530.,c.muted)))
                            .child(button(square("Copy",c),("opt-copy",i),c,cx,move |_,_,cx|cx.write_to_clipboard(ClipboardItem::new_string(data.clone()))))
                            .child(button(square("FolderOpen",c),("opt-reveal",i),c,cx,move |_,_,cx|cx.reveal_path(&target))))
                    }).collect::<Vec<_>>()
                })).w_full().h(px((62.*count as f32).min((self.height-238.).clamp(96.,322.))));
                body=body.child(label(title,13.5,650.,c.ink)).child(rows)
                    .child(row().child(grow()).child(button(chip("Check","확인",c),"opt-result-ok",c,cx,Self::dismiss_tool_menu)));
            }
            _=>{}
        }
        body
    }
}
