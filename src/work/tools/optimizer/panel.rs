use super::*;
use crate::work::panel::check;

impl Desk {
    fn optimizer_options(&self,cx:&Context<Self>)->Div {
        let t=&self.work.tools.optimizer;
        let r=&t.rules;
        let c=self.c;
        let mut opts=col().p(px(16.)).gap(px(9.)).w_full().child(label("검사 설정",15.,670.,c.ink))
            .child(label("검사 대상",12.,620.,c.muted).mt(px(9.)));
        for (i,(scope,title)) in [(Scope::All,"모든 파일"),(Scope::Books,"북매니저 지원 파일"),(Scope::Custom,"확장자 직접 입력")].into_iter().enumerate() {
            let on=r.scope==scope;
            let radio=center().size(px(15.)).rounded_full().border_1().border_color(rgb(if on {c.accent}else{c.edge}))
                .when(on,|n|n.child(div().size(px(9.)).bg(rgb(c.accent)).rounded_full()));
            opts=opts.child(button(row().w_full().gap(px(9.)).h(px(29.)).px(px(5.)).rounded(px(6.))
                .child(radio).child(label(title,12.5,580.,if on {c.accent} else {c.ink})),("name-scope",i),c,cx,move |s,w,cx|{
                    let tool=&mut s.work.tools.optimizer;
                    tool.rules.scope=scope;
                    if scope==Scope::Custom {tool.custom.focus_handle(cx).focus(w,cx);} else {s.focus.focus(w,cx);}
                }));
        }
        if r.scope==Scope::Custom {opts=opts.child(outline(c).h(px(32.)).w_full().child(t.custom.clone()));}
        for (i,(title,enabled)) in [("하위 폴더 포함",r.recursive),("숨김 항목 포함",r.hidden),("백업 포함",r.backup),
            ("분해된 한글 합치기",r.modern),("호환 자모 조합",r.compat)].into_iter().enumerate() {
            if i==0 || i==3 {opts=opts.child(hairline(c.line).my(px(4.))).child(label(if i==0 {"범위"} else {"변경 규칙"},12.,610.,c.muted));}
            let node=row().h(px(26.)).px(px(5.)).rounded(px(6.)).gap(px(6.)).child(check(usize::from(enabled),1,c))
                .child(label(title,12.5,560.,c.ink));
            opts=opts.child(button(node,("name-options",i),c,cx,move |s,w,cx|{
                let rule=&mut s.work.tools.optimizer.rules;
                match i {
                    0=>rule.recursive = !rule.recursive,1=>rule.hidden = !rule.hidden,2=>rule.backup = !rule.backup,
                    3=>rule.modern = !rule.modern,_=>rule.compat = !rule.compat,
                }
                s.focus.focus(w,cx);
            }));
        }
        let message=r.validate().err().map(|e|e.to_string()).unwrap_or_else(||
            crate::interface::tr("파일명만 검사합니다. 폴더명과 확장자는 유지합니다. 조합이 모호한 이름은 직접 확인하세요.").into());
        opts=opts.child(div().text_size(px(12.)).line_height(px(19.)).text_color(rgb(if r.validate().is_ok(){c.muted}else{c.gold}))
            .bg(rgb(c.soft)).rounded(px(8.)).p(px(11.)).child(message));
        card(c).w(px(self.tool_width())).h_full().overflow_hidden().child(div().id("name-options-pane").size_full().overflow_y_scroll().child(opts))
    }

    fn optimizer_line(&self,line:Line,cx:&Context<Self>)->Div {
        let c=self.c;
        let tool=&self.work.tools.optimizer;
        let base=row().w_full().gap(px(7.)).h(px(40.)).px(px(10.)).border_b_1().border_color(rgb(c.line));
        let (g,count,total)=match line {
            Line::Folder(i)=>{
                let g=&tool.groups[i];
                (i,g.checked,g.ready)
            }
            Line::Item(i)=>{
                let r=&tool.list.rows[i];
                (tool.groups.len()+i,usize::from(r.checked),usize::from(r.valid()))
            }
        };
        let mut node=base.child(button(check(count,total.max(1),c),("opt-check",g),c,cx,move |s,_,_|s.work.tools.optimizer.select(Some(line)))
            .opacity(if total==0 {0.4} else {1.}));
        let remove=button(square("X",c),("opt-drop",g),c,cx,move |s,_,_|s.work.tools.optimizer.exclude(Some(line)));
        match line {
            Line::Folder(i)=>{
                let group=&tool.groups[i];
                let folded=tool.folded.contains(&group.folder);
                node=node.bg(rgb(c.panel)).child(icon(if folded {"ChevronRight"} else {"ChevronDown"},14.,c.muted))
                    .child(icon("Folder",16.,c.accent))
                    .child(crate::style::line(filename(&group.folder),13.,640.,c.ink))
                    .child(label(crate::interface::translated!("{}개",number(group.files.len())),11.,600.,c.muted))
                    .child(crate::style::line(group.folder.to_string_lossy().into_owned(),11.5,530.,c.muted).flex_1()).child(remove);
                div().child(button(node,("opt-folder",i),c,cx,move |s,_,_|{
                    let t=&mut s.work.tools.optimizer;
                    let path=t.groups[i].folder.clone();
                    if !t.folded.remove(&path) {t.folded.insert(path);}
                    t.layout();
                }))
            }
            Line::Item(i)=>{
                let file=&tool.list.rows[i];
                let ink=if !file.valid() || file.review && file.next==file.suggested {c.gold} else {c.good};
                node=node.bg(rgb(if tool.active==Some(i){c.tint}else{c.card})).child(icon("File",14.,c.muted))
                    .child(crate::style::line(file.name.clone(),12.5,540.,c.ink).flex_1());
                if self.width>1060. {
                    let reason=match file.reason {names::Reason::Both=>"두 규칙",names::Reason::Jamo=>"호환 자모",names::Reason::Modern=>"분해 한글"};
                    node=node.child(label(reason,11.5,540.,c.muted).w(px(72.)).text_center());
                }
                node=node.child(icon("ArrowRight",14.,c.muted)).child(button(outline(c).h(px(30.)).flex_1().min_w_0()
                    .child(crate::style::line(file.next.clone(),12.5,590.,c.accent).flex_1())
                    .child(icon("Pencil",12.,c.muted)),("opt-name",i),c,cx,move |s,w,cx|s.rename_one(i,w,cx)))
                    .child(label(file.status(),11.5,600.,ink).w(px(83.)).text_center()).child(remove);
                div().child(button(node,("opt-row",i),c,cx,move |s,w,cx|{
                    s.work.tools.optimizer.active=Some(i);
                    s.focus.focus(w,cx);
                }))
            }
        }
    }

    fn optimizer_rows(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.optimizer;
        let disabled=t.modified() || t.rules.validate().is_err();
        let mut bar=row().w_full().gap(px(8.)).h(px(51.)).flex_none().px(px(12.)).border_b_1().border_color(rgb(c.line))
            .child(label("파일명 변경 제안",14.,670.,c.ink));
        if !t.paths.is_empty() {
            let title=if t.paths.len()==1 {t.paths[0].to_string_lossy().into_owned()} else {crate::interface::translated!("경로 {}개",number(t.paths.len()))};
            bar=bar.child(line(title,11.5,550.,c.muted).flex_1());
            if !t.list.errors.is_empty() {
                bar=bar.child(button(label(crate::interface::translated!("오류 {}개",t.list.errors.len()),12.,590.,c.gold).p(px(6.)),"name-errors",c,cx,
                    |s,w,cx|s.pop(Menu::OptimizeLog(true),w,cx)));
            }
            bar=bar.child(button(chip("RefreshCw","다시 검사",c),"name-rescan",c,cx,|s,w,cx|s.start_name_scan(vec![],false,w,cx)));
        }
        let mut pane=col().flex_1().min_w_0().h_full().rounded(px(12.)).overflow_hidden().bg(rgb(c.card)).border_1().border_color(rgb(c.line)).child(bar);
        if t.paths.is_empty() || disabled || t.list.rows.is_empty() {
            let sentence=if t.paths.is_empty() {"파일이나 폴더를 끌어 놓으세요."}
                else if disabled {"검사 설정을 확인한 뒤 다시 검사하세요."}
                else {"변경할 파일명이 없습니다."};
            return pane.child(center().size_full().child(col().items_center().gap(px(14.)).child(icon("FilePenLine",34.,c.accent))
                .child(label(sentence,15.,630.,c.muted))
                .when(t.paths.is_empty(),|n|n.child(button(chip("FolderPlus","폴더 추가",c),"opt-empty",c,cx,|s,w,cx|s.choose_work_files(true,w,cx))))));
        }
        let header=row().w_full().gap(px(7.)).flex_none().h(px(37.)).px(px(10.)).bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line))
            .child(button(check(t.checked,t.ready.max(1),c),"opt-check-all",c,cx,|s,_,_|s.work.tools.optimizer.select(None)))
            .child(div().w(px(14.))).child(label("기존 이름",12.,600.,c.muted).flex_1())
            .when(self.width>1060.,|d|d.child(label("변경 사유",12.,600.,c.muted).w(px(72.)).text_center()))
            .child(div().w(px(14.))).child(label("새 이름",12.,600.,c.muted).flex_1())
            .child(label("상태",12.,600.,c.muted).w(px(83.)).text_center()).child(div().w(px(30.)));
        let count=(t.lines.len()-PAGE*t.page).min(PAGE);
        let list=uniform_list("name-list",count,cx.processor(move |s,range:std::ops::Range<usize>,_,cx|{
            let t=&s.work.tools.optimizer;
            range.filter_map(|i|t.lines.get(PAGE*t.page+i).map(|&entry|s.optimizer_line(entry,cx))).collect::<Vec<_>>()
        })).track_scroll(&t.scroll).size_full();
        let mut foot=row().w_full().flex_none().h(px(40.)).gap(px(7.)).px(px(11.)).border_t_1().border_color(rgb(c.line))
            .child(label(crate::interface::translated!("{}개 폴더   ·   변경 가능 {}개",number(t.groups.len()),number(t.ready)),11.5,550.,c.muted)).child(grow());
        if t.pages()>1 {
            let n=t.page;
            foot=foot.child(button(square("ChevronLeft",c),"opt-prev",c,cx,move |s,_,_|s.work.tools.optimizer.show(n.saturating_sub(1))))
                .child(label(format!("{} / {}",number(n+1),number(t.pages())),12.,590.,c.ink))
                .child(button(square("ChevronRight",c),"opt-next",c,cx,move |s,_,_|s.work.tools.optimizer.show(n+1)));
        }
        pane=pane.child(header).child(div().flex_1().min_h_0().child(list));
        pane.child(foot)
    }

    pub(in crate::work::tools) fn optimizer_workspace(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.optimizer;
        let enabled=t.checked>0 && !t.modified();
        let mut bar=row().w_full().h(px(54.)).flex_none().px(px(15.)).gap(px(7.)).bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .child(button(square("ArrowLeft",c),"opt-return",c,cx,Self::tool_back))
            .child(label("파일명 최적화",13.5,660.,c.ink)).child(rule(c.line,23.))
            .child(button(chip("FolderPlus","폴더 추가",c),"opt-folder-add",c,cx,|s,w,cx|s.choose_work_files(true,w,cx)))
            .child(button(outline(c).child(icon("FilePlus2",15.,c.muted)).child(label("파일 추가",12.,590.,c.ink)),"opt-add",c,cx,
                |s,w,cx|s.choose_work_files(false,w,cx)));
        if !t.paths.is_empty() {
            bar=bar.child(button(outline(c).child(label("선택 제외",12.,570.,c.muted)),"opt-remove",c,cx,|s,_,_|{
                if !s.work.tools.optimizer.modified() {s.work.tools.optimizer.exclude(None);}
            }).opacity(if enabled {1.}else{0.5}))
                .child(button(outline(c).child(label("목록 비우기",12.,570.,c.muted)),"opt-clear",c,cx,
                    |s,w,cx|s.pop(Menu::OptimizeClear,w,cx)));
        }
        bar=bar.child(grow());
        if t.undo.is_some() {bar=bar.child(button(chip("History","실행 취소",c),"opt-undo",c,cx,|s,w,cx|s.confirm_optimize(true,w,cx)));}
        let mut foot=row().w_full().flex_none().h(px(53.)).px(px(16.)).gap(px(11.)).bg(rgb(c.card)).border_t_1().border_color(rgb(c.line));
        if t.report.is_some() {
            foot=foot.child(button(chip("History","최근 결과",c),"opt-report",c,cx,|s,w,cx|s.pop(Menu::OptimizeLog(false),w,cx)));
        }
        let hint=if t.modified() {crate::interface::tr("설정 또는 경로가 변경되었습니다. 다시 검사하세요.").into()}
            else {crate::interface::translated!("검사 {}개    ·    제안 {}개    ·    체크 {}개",number(t.list.scanned),number(t.list.rows.len()),number(t.checked))};
        foot=foot.child(grow()).child(line(hint,12.,580.,c.muted))
            .child(button(chip("Check","파일명 변경",c),"opt-save",c,cx,|s,w,cx|s.confirm_optimize(false,w,cx))
                .opacity(if enabled {1.} else {0.45}));
        col().size_full().child(bar).child(row().w_full().flex_1().min_h_0().p(px(12.))
            .child(self.optimizer_options(cx)).child(self.tool_divider(cx)).child(self.optimizer_rows(cx))).child(foot)
    }
}
