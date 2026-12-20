use super::*;
use crate::work::panel::check;

pub(super) fn text(s:impl crate::interface::Caption,c:Colors)->Div {
    div().text_color(rgb(c.muted)).text_size(px(12.)).line_height(px(18.)).child(s.caption())
}

pub(super) struct PathTip(pub String,pub Colors);
impl Render for PathTip {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        card(self.1).max_w(px(485.)).p(px(10.)).child(text(self.0.clone(),self.1))
    }
}

pub(super) fn toggle(on:bool,title:&str,c:Colors)->Div {
    outline(c).h(px(29.)).px(px(9.)).when(on,|v|v.bg(rgb(c.tint)).border_color(rgb(c.accent)))
        .child(label(crate::interface::tr(title).to_owned(),12.5,590.,if on {c.accent} else {c.muted}))
}

impl Desk {
    fn cbz_toolbar(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.tags;
        let narrow=self.width<865.;
        let mut bar=row().w_full().flex_none().flex_wrap().py(px(10.)).px(px(14.)).gap(px(6.))
            .bg(rgb(c.card)).border_b_1().border_color(rgb(c.line))
            .child(button(square("ArrowLeft",c),"cbz-back",c,cx,Self::tool_back))
            .child(label(if narrow {"장르/태그"} else {self.work.tools.current.title()},13.5,660.,c.ink));
        let switch=if t.add {Tool::RemoveTags} else {Tool::AddTags};
        bar=bar.child(button(toggle(false,if t.add {"제거로 전환"} else {"추가로 전환"},c),"cbz-swap",c,cx,
                move|s,w,cx|s.open_tool(switch,vec![],w,cx))).child(rule(c.line,21.))
            .child(button(chip("FolderPlus","폴더 추가",c),"cbz-folder-add",c,cx,|s,w,cx|s.choose_work_files(true,w,cx)))
            .child(button(outline(c).child(icon("FilePlus2",15.,c.muted)).child(label("파일 추가",12.,580.,c.ink)),"cbz-file-add",c,cx,
                |s,w,cx|s.choose_work_files(false,w,cx)));
        if !t.rows().is_empty() {
            let all=t.checked()==t.rows().len();
            bar=bar.child(button(toggle(false,if all {"전체 해제"}else{"전체 선택"},c),"cbz-all",c,cx,|s,_,_|s.work.tools.tags.select(None,false)));
            if !t.library {
                bar=bar.child(button(toggle(false,"선택 제외",c),"cbz-exclude",c,cx,|s,_,_|s.work.tools.tags.select(None,true)))
                    .child(button(toggle(false,"전체 비우기",c),"cbz-clear",c,cx,|s,_,_|s.work.tools.tags.update_targets(vec![],true)));
            }
        }
        bar
    }

    fn cbz_path(&self,i:usize,cx:&Context<Self>)->Div {
        let t=&self.work.tools.tags;
        let item=&t.rows()[i];
        let c=self.c;
        let path=item.path.to_string_lossy().nfc().collect::<String>();
        let info=col().flex_1().min_w_0().overflow_hidden().gap(px(2.))
            .child(line(item.name.clone(),12.5,610.,c.ink).w_full())
            .child(line(path.clone(),11.5,500.,c.muted).w_full());
        let cell=row().h(px(51.)).px(px(5.)).gap(px(5.)).rounded(px(6.)).flex_1().min_w_0()
            .child(check(usize::from(item.checked),1,c)).child(info);
        let open=button(cell,("cbz-path",i),c,cx,move|s,_,_|s.work.tools.tags.select(Some(i),false))
            .tooltip(move|_,cx|cx.new(|_|PathTip(path.clone(),c)).into());
        row().flex_none().w_full().border_b_1().border_color(rgb(c.line)).child(open)
            .when(!t.library,|r|r.child(button(square("X",c),("cbz-forget",i),c,cx,move|s,_,_|s.work.tools.tags.select(Some(i),true))))
    }

    fn cbz_scope(&self,narrow:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.tags;
        let count=t.rows().len();
        let checked=t.checked();
        let scope=row().w_full().gap(px(4.))
            .child(button(toggle(!t.library,"추가한 폴더·파일",c).px(px(6.)),"cbz-given",c,cx,|s,_,_|{
                if s.work.tools.tags.library {s.work.tools.tags.use_libraries(false);}
            }))
            .child(button(toggle(t.library,"라이브러리",c).px(px(6.)),"cbz-registered",c,cx,|s,_,_|{
                if !s.work.tools.tags.library {s.work.tools.tags.use_libraries(true);}
            }));
        let fold=row().gap(px(6.)).w_full().h(px(27.)).flex_none()
            .child(icon(if t.folded {"ChevronRight"} else {"ChevronDown"},14.,c.muted))
            .child(label("검사 대상",13.,660.,c.ink)).child(grow())
            .child(label(crate::interface::translated!("{} / {}개",number(checked),number(count)),12.,570.,c.muted));
        let mut panel=card(c).overflow_hidden().flex_none().p(px(11.)).gap(px(7.))
            .when(!narrow,|r|r.h_full().w(px(self.tool_width().max(238.))))
            .when(narrow,|r|r.w_full().h(px(180.)))
            .child(scope).child(button(fold,"cbz-fold",c,cx,|s,_,_|s.work.tools.tags.folded = !s.work.tools.tags.folded));
        if !t.folded {
            if count>0 {
                panel=panel.child(outline(c).w_full().h(px(31.)).child(icon("Search",14.,c.muted)).child(t.search.clone()));
            }
            let mut targets=col().id("cbz-targets").flex_1().w_full().min_h_0().overflow_y_scroll().track_scroll(&t.targets);
            for &i in t.visible.iter().skip(t.page*PAGE).take(PAGE) {targets=targets.child(self.cbz_path(i,cx));}
            if t.visible.is_empty() {
                let hint=if count==0 {
                    if t.library {"등록된 라이브러리가 없습니다."} else {"검사할 폴더나 CBZ 파일을 추가하세요."}
                } else {"검색 결과가 없습니다."};
                targets=targets.child(text(hint,c).p(px(9.)));
            }
            panel=panel.child(targets);
            if t.pages()>1 {
                let n=t.page;
                panel=panel.child(row().h(px(30.)).flex_none().justify_center().gap(px(10.))
                    .child(button(square("ChevronLeft",c),"cbz-prev",c,cx,move|s,_,_|{
                        let t=&mut s.work.tools.tags;t.page=n.saturating_sub(1);t.targets.set_offset(Point::default());
                    })).child(label(format!("{} / {}",number(n+1),number(t.pages())),12.,600.,c.ink))
                    .child(button(square("ChevronRight",c),"cbz-next",c,cx,move|s,_,_|{
                        let t=&mut s.work.tools.tags;t.page=(n+1).min(t.pages()-1);t.targets.set_offset(Point::default());
                    })));
            }
        } else {panel=panel.child(grow());}
        if !narrow {
            panel=panel.child(button(chip("Search",if t.scan.is_some() {"다시 검사"} else {"체크한 대상 검사"},c).w_full(),
                    "cbz-scan",c,cx,Self::scan_cbz).opacity(if checked==0 {0.5}else{1.}))
                .child(button(toggle(false,"중단된 작업 확인",c).w_full(),"cbz-pending",c,cx,Self::cbz_pending));
        }
        panel
    }

    fn cbz_footer(&self,narrow:bool,cx:&Context<Self>)->Div {
        let t=&self.work.tools.tags;
        let c=self.c;
        let mut body=row().w_full().flex_none().flex_wrap().gap(px(7.)).bg(rgb(c.card))
            .border_t_1().border_color(rgb(c.line)).py(px(10.)).px(px(14.));
        if narrow {
            body=body.child(button(chip("Search","검사",c),"cbz-scan",c,cx,Self::scan_cbz))
                .child(button(toggle(false,"중단된 작업 확인",c),"cbz-pending",c,cx,Self::cbz_pending));
        }
        if t.result.is_some() {
            body=body.child(button(toggle(false,"최근 결과",c),"cbz-result",c,cx,|s,w,cx|s.pop(Menu::CbzLog(false),w,cx)));
        }
        body=body.child(button(row().gap(px(5.)).rounded(px(6.)).p(px(5.)).child(check(usize::from(t.backup),1,c))
            .child(label("원본 백업 보관",12.,600.,c.ink)),"cbz-backup",c,cx,|s,_,_|{
                let t=&mut s.work.tools.tags;
                t.backup= !t.backup;
                t.plan=None;
            }));
        if !t.backup {
            body=body.child(label("백업 없이 저장하면 원본을 복원할 수 없습니다.",12.,580.,c.gold));
        }
        body=body.child(grow());
        if let Some(plan)=&t.plan {
            let title=crate::interface::translated!("백업 {} 일괄 {}",crate::interface::tr(if plan.backup {"후"} else {"없이"}),crate::interface::tr(if t.add {"추가"} else {"제거"}));
            body=body.child(button(toggle(false,"미리보기 닫기",c),"cbz-preview-close",c,cx,|s,_,_|s.work.tools.tags.plan=None))
                .child(button(chip("Check",&title,c),"cbz-save",c,cx,Self::apply_cbz).opacity(if plan.len()>0 {1.} else {0.45}));
        } else {
            let enabled=t.scan.is_some() && (t.add || t.selected()>0);
            body=body.child(button(chip("Eye","변경 미리보기",c),"cbz-preview",c,cx,Self::preview_cbz)
                .opacity(if enabled {1.}else{0.45}));
        }
        body
    }

    pub(in crate::work::tools) fn tag_workspace(&self,cx:&Context<Self>)->Div {
        let narrow=self.width<=640.;
        let center=if narrow {col().gap(px(8.))} else {row()};
        col().size_full().child(self.cbz_toolbar(cx)).child(center.w_full().flex_1().min_h_0().p(px(12.))
            .child(self.cbz_scope(narrow,cx)).when(!narrow,|r|r.child(self.tool_divider(cx))).child(self.cbz_body(cx)))
            .child(self.cbz_footer(narrow,cx))
    }
}
