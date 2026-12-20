use super::*;
use crate::{work::panel::check,popup::item};

impl Desk {
    pub(crate) fn organizer_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.organizer;
        let q=&self.work.queues[0];
        let opts=&self.work.rename.opts;
        let mut body=col().w_full().p(px(9.)).gap(px(11.));
        let footer=|title:&'static str|row().w_full().gap(px(8.)).mt(px(6.)).child(grow())
            .child(button(outline(c).child(label(title,12.,600.,c.muted)),"org-cancel",c,cx,
                |s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);}));
        match menu {
            Menu::OrgRules=>{
                body=body.p(px(2.)).gap(px(1.));
                for (i,title) in ["기본 경로","책 제목으로 폴더 만들기","파일명으로 폴더 만들기"]
                    .into_iter().chain(names::ACTIONS).enumerate() {
                    if i==3 {body=body.child(hairline(c.line).my(px(3.)));}
                    body=body.child(item(i,if i<3 {"Folder"} else {"FilePenLine"},title,false,c,cx,
                        move|s,_,cx|s.organizer_rule(i,cx)));
                }
            }
            Menu::OrgPath=>{
                body=body.child(line(format!("원본 {}개의 저장 폴더를 지정합니다.",number(state.files.len())),13.,610.,c.ink))
                    .child(row().gap(px(7.)).w_full().child(outline(c).flex_1().min_w_0().overflow_hidden().child(state.input.clone()))
                        .child(button(outline(c).child(icon("FolderOpen",16.,c.muted)).child(label("찾기",12.,570.,c.ink)),
                            "org-browse",c,cx,Self::organizer_browse)))
                    .child(footer("취소").child(button(chip("Check","적용",c),"org-dir-apply",c,cx,Self::apply_organizer_dir)));
            }
            Menu::OrgConfirm=>{
                let extra=q.files.iter().filter(|f|f.checked && f.org.extra).count();
                body=body.child(label(format!("원본 {}개를 {}개 파일로 정리할까요?",number(q.checked),number(state.outputs.len())),15.,700.,c.ink))
                    .child(line(format!("{}  ·  이름 중복 {}개  ·  {}",
                        if opts.format=="none" {"기존 압축 형식".into()} else {opts.format.to_uppercase()},number(state.conflicts),
                        if opts.flatten {"하위 폴더 제거"} else {"하위 폴더 유지"}),13.,560.,c.muted))
                    .child(line("완료하면 내부 파일명 변경과 메타데이터 작업 목록이 비워집니다.",12.,540.,c.muted))
                    .child(button(outline(c).child(check(usize::from(opts.backup),1,c)).child(label("원본을 bak 폴더에 보관",13.,600.,c.ink)),
                        "org-backup",c,cx,|s,_,_|s.work.rename.opts.backup = !s.work.rename.opts.backup))
                    .when(!opts.backup,|n|n.child(line("출력 파일을 저장하면 기존 원본은 남지 않습니다.",13.,620.,c.gold)))
                    .when(extra>0,|n|n.child(line(format!("권을 구분할 수 없는 부록이 든 원본 {}개는 항상 백업합니다.",number(extra)),12.,610.,c.gold)))
                    .child(footer("취소").child(button(chip("Play","시작",c),"org-save",c,cx,Self::run_organizer)));
            }
            Menu::OrgDone=>{
                let Some(result)=&state.result else {return body;};
                if !result.outputs.is_empty() {
                    let list=uniform_list("org-outputs",result.outputs.len(),cx.processor(|s,r:std::ops::Range<usize>,_,cx|{
                        let Some(report)=&s.work.organizer.result else {return vec![];};
                        r.filter_map(|i|report.outputs.get(i).map(|path|{
                            let c=s.c;
                            let target=path.clone();
                            button(row().w_full().h(px(29.)).gap(px(7.)).px(px(6.)).rounded(px(5.))
                                .child(icon("FileArchive",14.,c.accent)).child(line(filename(path),12.,580.,c.ink))
                                .child(grow()).child(icon("FolderOpen",14.,c.muted)),
                                ("org-show",i),c,cx,move|_,_,cx|cx.reveal_path(&target))
                        })).collect::<Vec<_>>()
                    })).w_full().h(px(29.*result.outputs.len().min(4) as f32));
                    body=body.child(list);
                }
                body=body.child(label(format!("저장 {}개  ·  원본 유지 {}개",number(result.outputs.len().saturating_sub(result.skipped)),number(result.skipped)),15.,700.,c.ink))
                    .when(result.preserved>0,|n|n.child(line(format!("부록이 든 원본 {}개를 추가 보관했습니다.",number(result.preserved)),12.,600.,c.muted)))
                    .when(result.log_warning,|n|n.child(line("정리는 끝났지만 작업 로그를 남기지 못했습니다.",12.,620.,c.gold)))
                    .when(result.warning,|n|n.child(line("서재를 새로 고쳐 표지와 메타데이터를 확인하세요.",12.,620.,c.gold)))
                    .when(result.map.cleanup_warning,|n|n.child(line("임시 파일과 outputs.pending.json을 확인하세요.",12.,610.,c.gold)))
                    .child(footer("닫기").when(!self.pending && !result.outputs.is_empty(),|n|n.child(button(
                        chip("FilePenLine","이름 변경 이어서 하기",c),"org-next",c,cx,Self::organizer_next))));
            }
            _=>{}
        }
        body
    }
}
