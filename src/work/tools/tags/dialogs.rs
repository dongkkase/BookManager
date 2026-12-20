use super::*;
use panel::{text,toggle,PathTip};

impl Desk {
    pub(crate) fn cbz_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.tags;
        let mut body=col().w_full().gap(px(11.)).p(px(9.));
        let close=button(toggle(false,"닫기",c),"cbz-cancel",c,cx,Self::dismiss_tool_menu);
        let location=button(toggle(false,"기록 폴더 열기",c),"cbz-reveal-log",c,cx,|_,_,cx|{
            cx.reveal_path(&batch::location(&profile::root()));
        });
        match menu {
            Menu::CbzLog(scan_errors)=>{
                let count=if scan_errors {
                    let count=t.scan.as_ref().map_or(0,|s|s.errors.len());
                    body=body.child(label(crate::interface::translated!("제외한 경로 {}개",number(count)),14.,650.,c.ink));
                    count
                } else if let Some(result)=&t.result {
                    body=body.child(label(crate::interface::translated!("완료 {}개   ·   오류 {}개   ·   확인 필요 {}건   ·   중단 {}개",
                        number(result.saved),number(result.errors),number(result.warnings),number(result.skipped)),13.,640.,c.ink));
                    if result.blocked {body=body.child(text("완료 여부가 확인되지 않은 저장이 있습니다. 중단된 작업을 먼저 확인하세요.",c));}
                    result.lines.len()
                } else {return body;};
                let view=uniform_list("cbz-logs",count,cx.processor(move|s,range:std::ops::Range<usize>,_,cx|{
                    let t=&s.work.tools.tags;
                    range.filter_map(|i|{
                        let (path,note,backup,ok)=if scan_errors {
                            let (path,error)=t.scan.as_ref()?.errors.get(i)?;
                            (path,error,None,false)
                        } else {
                            let entry=t.result.as_ref()?.lines.get(i)?;
                            (&entry.path,&entry.note,entry.backup.as_ref(),entry.ok)
                        };
                        let target=path.clone();
                        let data=format!("{}\n{}\n{}",path.display(),note,backup.map_or(String::new(),|v|v.display().to_string()));
                        let tip=data.clone();
                        let mut row=row().w_full().h(px(61.)).gap(px(6.)).border_b_1().border_color(rgb(c.line))
                            .child(col().id(("cbz-log-item",i)).flex_1().min_w_0().gap(px(4.))
                                .child(line(note.clone(),12.5,610.,if ok {c.ink}else{c.gold}))
                                .child(line(path.to_string_lossy().into_owned(),11.5,520.,c.muted))
                                .tooltip(move|_,cx|cx.new(|_|PathTip(tip.clone(),c)).into()));
                        if let Some(b)=backup.cloned() {
                            row=row.child(button(toggle(false,"백업 위치",c),("cbz-copy-loc",i),c,cx,move|_,_,cx|cx.reveal_path(&b)));
                        }
                        Some(row.child(button(square("Copy",c),("cbz-copy-log",i),c,cx,
                                move|_,_,cx|cx.write_to_clipboard(ClipboardItem::new_string(data.clone()))))
                            .child(button(square("FolderOpen",c),("cbz-reveal",i),c,cx,move |_,_,cx|cx.reveal_path(&target))))
                    }).collect::<Vec<_>>()
                })).w_full().h(px((61.*count as f32).min((self.height-260.).clamp(90.,330.))));
                let mut foot=row().gap(px(7.));
                if !scan_errors {foot=foot.child(location).child(button(toggle(false,"중단된 작업 확인",c),"cbz-recover-open",c,cx,Self::cbz_pending));}
                body=body.child(view).child(foot.child(grow()).child(close));
            }
            Menu::CbzRecovery=>{
                let page=t.recovery_page;
                let pages=t.recovery.len().div_ceil(100).max(1);
                let mut list=col().id("cbz-pending-list").max_h(px((self.height-260.).clamp(90.,314.))).overflow_y_scroll().w_full().gap(px(7.));
                for (i,pending) in t.recovery.iter().enumerate().skip(page*100).take(100) {
                    let target=pending.log.clone();
                    let hint=if pending.backup.is_some() {"백업 사용"} else {"백업 없음"};
                    list=list.child(row().w_full().h(px(58.)).flex_none().gap(px(6.)).border_b_1().border_color(rgb(c.line))
                        .child(col().flex_1().min_w_0().gap(px(3.))
                            .child(line(format!("{}  ·  {hint}",engine::label(&pending.path)),13.,610.,c.ink))
                            .child(line(pending.path.display().to_string(),11.5,510.,c.muted)))
                        .child(button(square("FolderOpen",c),("cbz-open-log",i),c,cx,move|_,_,cx|cx.reveal_path(&target)))
                        .child(button(toggle(false,"상태 확인·복구",c),("cbz-recover-item",i),c,cx,move|s,w,cx|s.pop(Menu::CbzResolve(i),w,cx))));
                }
                if t.recovery.is_empty() {list=list.child(text("중단된 태그 작업이 없습니다.",c));}
                let mut foot=row().gap(px(7.)).child(location);
                if pages>1 {
                    foot=foot.child(button(square("ChevronLeft",c),"cbz-log-prev",c,cx,move|s,_,_|s.work.tools.tags.recovery_page=page.saturating_sub(1)))
                        .child(label(format!("{} / {}",page+1,pages),12.,570.,c.ink))
                        .child(button(square("ChevronRight",c),"cbz-log-next",c,cx,move|s,_,_|s.work.tools.tags.recovery_page=(page+1).min(pages-1)));
                }
                body=body.child(list).child(foot.child(grow()).child(close));
            }
            Menu::CbzResolve(i)=>{
                let Some(task)=t.recovery.get(i) else {return body;};
                body=body.child(line(task.path.display().to_string(),13.,630.,c.ink))
                    .child(text("원본과 백업을 검증하고 완료 여부를 확인합니다. 준비한 내용과 일치하는 미완성 부분만 지워 원래 길이로 복구합니다. 다른 변경이 있으면 중단합니다.",c))
                    .child(row().gap(px(8.)).child(grow()).child(close).child(button(chip("History","상태 확인·복구",c),"cbz-resolve",c,cx,move|s,w,cx|s.resolve_cbz(i,w,cx))));
            }
            _=>{}
        }
        body
    }
}
