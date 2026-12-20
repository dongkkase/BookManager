use super::*;
use crate::popup::item;
use panel::{PATTERNS,flag};

impl Desk {
    pub(in crate::work) fn renamer_report(&self)->Option<crate::work::results::Report>{
        use crate::work::results::{LogEntry,Outcome,Report};
        let r=self.work.rename.result.as_ref()?;
        let entries=r.outputs.iter().map(|(path,changed)|{
            if *changed{LogEntry::new(path,Outcome::Saved,"")}
            else{LogEntry::new(path,Outcome::Skipped,interface::tr("원본 유지"))}
        }).collect();
        let mut report=Report::new("내부 파일명 변경 완료",entries);
        report.summary=interface::translated!("이미지 변경 {}쪽 · WebP 변환 {}쪽",number(r.modified),number(r.webp));
        report.warn(r.log_warning,"파일은 저장했지만 작업 로그를 남기지 못했습니다.");
        report.warn(r.warning,"저장은 끝났습니다. 서재에서 표지와 기록을 새로 고쳐 주세요.");
        report.warn(r.map.cleanup_warning,"임시 파일과 outputs.pending.json을 확인하세요.");
        let include=self.pass_skipped();
        if r.forward_count(include)>0{report.forward(Tab::Metadata,r.metadata_paths(include));}
        Some(report)
    }

    pub(in crate::work) fn retire_renamer_result(&mut self){self.work.rename.result=None;}

    pub(crate) fn archive_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.rename;
        let opts=&state.opts;
        let q=&self.work.queues[1];
        let mut body=col().w_full().p(px(9.)).gap(px(10.));
        let close=|text:&'static str|button(outline(c).child(label(text,13.,600.,c.muted)),
            "archive-cancel",c,cx,|s,w,cx|{s.menu=Menu::None;s.focus.focus(w,cx);});
        match menu {
            Menu::ArchivePattern=>{
                body=body.p(px(1.)).gap(px(1.));
                for (i,label) in PATTERNS.iter().enumerate() {
                    body=body.child(item(i,"FilePenLine",*label,opts.pattern==i,c,cx,move|s,_,_|s.work.rename.opts.pattern=i));
                }
            }
            Menu::ArchiveSettings=>{
                let mut formats=row().w_full().gap(px(5.));
                for (i,name) in options::FORMATS.into_iter().enumerate() {
                    let on=name==opts.format;
                    formats=formats.child(button(outline(c).when(on,|n|n.border_color(rgb(c.accent)).bg(rgb(c.tint)))
                        .child(label(if i==0 {crate::interface::tr("기존 형식").into()} else {name.to_ascii_uppercase()},12.,650.,if on {c.accent} else {c.ink})),
                        ("archive-format",i),c,cx,move|s,_,_|s.work.rename.opts.format=name.into()));
                }
                body=body.child(label("저장할 압축 형식",13.,670.,c.ink)).child(formats);
                let mut modes=row().w_full().gap(px(6.));
                for (i,name) in ["자동","빠른 저장","최대 압축"].into_iter().enumerate() {
                    let mode=options::MODES[i];
                    let on=mode==opts.compression;
                    modes=modes.child(button(flag(name,on,c),("archive-mode",i),c,cx,move|s,_,_|s.work.rename.opts.compression=mode.into()));
                }
                body=body.child(label("재압축 방식",13.,670.,c.ink)).child(modes)
                    .child(row().w_full().gap(px(9.))
                        .child(button(flag("원본 백업",opts.backup,c),"archive-backup",c,cx,|s,_,_|s.work.rename.opts.backup = !s.work.rename.opts.backup))
                        .child(button(flag("하위 폴더 제거",opts.flatten,c),"archive-flatten",c,cx,|s,_,_|s.work.rename.opts.flatten = !s.work.rename.opts.flatten))
                        .child(button(flag("WebP 변환",opts.webp,c),"archive-webp",c,cx,|s,_,_|s.work.rename.opts.webp = !s.work.rename.opts.webp)));
                let mut quality=row().gap(px(8.)).child(label("JPEG · WebP 품질",13.,610.,c.ink));
                if matches!(state.editing,Some(Edit::Quality(_))) {
                    quality=quality.child(outline(c).w(px(70.)).child(state.input.clone()));
                } else {
                    quality=quality.child(button(outline(c).w(px(70.)).child(label(opts.quality.to_string(),13.,620.,c.accent)),
                        "archive-quality",c,cx,|s,w,cx|{
                            let n=s.work.rename.opts.quality;
                            s.start_edit(Edit::Quality(n),&n.to_string(),w,cx);
                        }));
                }
                body=body.child(quality.child(label("1 ~ 100",12.,540.,c.muted)))
                    .child(label("WebP는 품질 100에서 무손실로 저장합니다. 용량이 줄어야 적용합니다.",12.,530.,c.muted).whitespace_normal())
                    .child(label("CBR은 기본 RAR이며 저장 전에 ZIP을 선택할 수 있습니다. 7Z는 주석을 제외합니다.",12.,530.,c.muted).whitespace_normal())
                    .child(row().w_full().gap(px(7.))
                        .child(button(flag("로그 파일 남기기",opts.logging,c),"archive-logging",c,cx,
                            |s,_,_|s.work.rename.opts.logging = !s.work.rename.opts.logging))
                        .when_else(opts.logging,|n|n.child(button(flag("디테일한 기록",opts.detailed,c),"archive-detail",c,cx,
                            |s,_,_|s.work.rename.opts.detailed = !s.work.rename.opts.detailed)),
                            |n|n.child(flag("디테일한 기록",opts.detailed,c).opacity(0.4))))
                    .when(opts.logging,|n|n.child(line("결과 폴더의 BookManager.operations.bmlog에 기록합니다.",12.,540.,c.muted)))
                    .child(row().w_full().child(grow()).child(close("닫기")));
            }
            Menu::ArchiveSource=>{
                body=body.p(px(1.)).gap(px(1.))
                    .child(item(0,"FolderOpen","파일 위치 보기",false,c,cx,|s,w,cx|{
                        let q=&s.work.queues[1];
                        if let Some(f)=q.active.and_then(|i|q.files.get(i)) {s.reveal_book(f.path.clone(),w,cx);}
                    }))
                    .child(item(1,"FilePenLine","이름 변경",false,c,cx,|s,w,cx|s.edit_source(w,cx)))
                    .child(item(2,"RefreshCw","다시 불러오기",false,c,cx,|s,w,cx|s.reload_archive(w,cx)));
            }
            Menu::ArchiveName=>{
                body=body.child(label("원본 파일명은 바로 바뀝니다. 확장자는 유지하세요.",13.,560.,c.ink).whitespace_normal())
                    .child(label("압축 안의 파일명은 실행할 때 변경됩니다.",12.,510.,c.muted).whitespace_normal())
                    .child(row().w_full().h(px(34.)).px(px(9.)).bg(rgb(c.card)).rounded(px(6.)).border_1()
                        .border_color(rgb(c.accent)).child(state.input.clone()))
                    .child(row().gap(px(7.)).child(grow()).child(close("취소"))
                        .child(button(chip("Check","이름 변경",c),"archive-source-go",c,cx,|s,w,cx|s.rename_archive(w,cx))));
            }
            Menu::ArchiveConfirm=>{
                let selected=q.files.iter().filter(|f|f.checked);
                let removed=selected.clone().map(|f|f.pages.deleted).sum::<usize>();
                let invalid=if selected.clone().any(|f|f.pages.count()==0) {
                    Some("내부 이미지를 전부 삭제할 수 없습니다.".to_owned())
                } else if selected.clone().map(|f|f.pages.count()).sum::<usize>()<=4096 {
                    selected.clone().find_map(|f|engine::names(f,opts).err().map(|v|format!("{} · {v}",filename(&f.path))))
                } else {None};
                let size=selected.map(|f|f.pages.size).sum::<u64>();
                body=body.child(label(crate::interface::translated!("압축 파일 {}개를 변경할까요?",number(q.checked)),15.,700.,c.ink))
                    .child(line(crate::interface::translated!("내부 이미지 {} · 삭제 예정 {}쪽",bytes(size),number(removed)),13.,590.,c.muted))
                    .child(line("완료하면 평탄화와 메타데이터 작업 목록이 비워집니다.",12.,540.,c.muted))
                    .child(button(flag("원본을 bak 폴더에 보관",opts.backup,c),"archive-confirm-bak",c,cx,
                        |s,_,_|s.work.rename.opts.backup = !s.work.rename.opts.backup))
                    .when(!opts.backup,|n|n.child(line("저장이 끝나면 원본 파일은 남지 않습니다.",13.,650.,c.gold)))
                    .when(opts.format=="cbr",|n|n.child(button(flag("이번에만 CBR에 ZIP 사용 (기존 앱)",state.legacy_cbr,c),
                        "archive-confirm-cbr",c,cx,|s,_,_|s.work.rename.legacy_cbr = !s.work.rename.legacy_cbr))
                        .child(label(if state.legacy_cbr {"확장자는 .cbr, 내부 형식은 ZIP입니다."} else {"CBR은 RAR로 저장합니다."},
                            12.,550.,if state.legacy_cbr {c.gold} else {c.muted}).whitespace_normal()));
                let mut footer=row().gap(px(8.)).mt(px(7.)).child(grow()).child(close("취소"));
                if let Some(message)=invalid {body=body.child(line(message,12.,640.,c.gold));}
                else if q.checked>0 {footer=footer.child(button(chip("Play","변경 시작",c),"archive-run",c,cx,|s,w,cx|s.run_renamer(w,cx)));}
                body=body.child(footer);
            }
            _=>{}
        }
        body
    }
}
