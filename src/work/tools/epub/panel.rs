use super::*;

impl Desk {
    pub(super) fn epub_backup(&self,cx:&Context<Self>)->impl IntoElement {
        let c=self.c;
        let enabled=self.work.tools.epub.backup;
        button(row().h(px(28.)).gap(px(4.)).rounded(px(6.)).child(check(usize::from(enabled),1,c))
            .child(label("원본 파일 백업",12.,600.,if enabled {c.ink}else{c.gold})),
            "compact-backup",c,cx,|s,_,_|s.work.tools.epub.backup = !s.work.tools.epub.backup)
            .tooltip(move|_,cx|cx.new(|_|Tip("실제로 줄어드는 경우에만 원본 옆 bak 폴더에 복사합니다. 체크한 모든 책에 적용됩니다.".into(),c)).into())
    }

    fn epub_summary(&self,item:&Book,book:&Analysis,tabs:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let mut title=row().w_full().gap(px(8.)).flex_none().h(px(26.)).child(line(item.name.clone(),14.,660.,c.ink).flex_1())
            .child(label(format!("EPUB {}{}",book.version,if book.fixed {format!(" {}",crate::interface::tr("· 고정"))}else{String::new()}),11.5,550.,c.muted));
        if item.review() {
            title=title.child(button(toggle(false,"확인 필요",c).child(icon("CircleHelp",13.,c.gold)),
                "compact-warnings",c,cx,|s,w,cx|s.pop(Menu::EpubReview,w,cx)));
        }
        title=title.child(button(square("RefreshCw",c),"compact-again",c,cx,Self::inspect_epub));
        let e=item.estimate;
        let size=item.size();
        let hint=crate::interface::translated!("원본 {}    →    예상 {} ~ {}    ·    최대 {} 절감",
            bytes(size),bytes(size-e.maximum),bytes(size),percent(size,e.maximum));
        let mut summary=card(c).w_full().px(px(14.)).py(px(10.)).gap(px(6.)).child(title)
            .child(line(hint,12.5,610.,c.good).w_full());
        let mut volumes=row().w_full().gap(px(5.)).flex_wrap();
        for kind in Kind::ALL {
            let i=kind as usize;
            let size=e.total[i];
            if size==0 {continue;}
            let title=format!("{}  {}",kind.title(),bytes(size));
            volumes=volumes.child(button(toggle(t.filters.kind==i+1,&title,c).h(px(25.)),("compact-total",i),c,cx,
                move|s,_,cx|{
                    let t=&mut s.work.tools.epub;
                    t.filters.kind=if t.filters.kind==i+1 {0}else{i+1};
                    t.show_resources=true;
                    t.list(true,cx);
                }));
        }
        summary=summary.child(volumes);
        if !item.outcome.is_empty() {summary=summary.child(line(item.outcome.clone(),11.5,550.,c.accent).w_full());}
        if tabs {
            let mut mode=row().w_full().gap(px(5.)).flex_none();
            for (i,name) in ["최적화 설정","내부 자료"].into_iter().enumerate() {
                mode=mode.child(button(toggle(t.show_resources==(i==1),name,c).flex_1(),("compact-view",i),c,cx,
                    move|s,_,_|s.work.tools.epub.show_resources=i==1));
            }
            summary=summary.child(mode);
        }
        summary
    }

    fn epub_selection(&self,available:f32,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let mut area=col().gap(px(10.)).h_full().flex_1().min_w_0().min_h_0();
        let Some(item)=t.selected() else {return area;};
        let Some(data)=&item.data else {
            return area.child(card(c).p(px(20.)).gap(px(12.)).child(line(item.name.clone(),14.,640.,c.ink))
                .child(text(item.error.clone(),c)).child(button(chip("RefreshCw","다시 검사",c),"compact-retry",c,cx,Self::inspect_epub)));
        };
        let tabs=available<812.;
        area=area.child(self.epub_summary(item,data,tabs,cx));
        let mut both=row().w_full().flex_1().min_h_0().gap(px(10.));
        if !tabs || !t.show_resources {
            let settings=self.epub_settings(item,data,cx);
            both=both.child(if tabs {settings.w_full()} else {settings.w(px(290.))});
        }
        if !tabs || t.show_resources {both=both.child(self.epub_resources(item,data,cx));}
        area.child(both)
    }

    pub(in crate::work::tools) fn epub_workspace(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let t=&self.work.tools.epub;
        let mut bar=row().w_full().flex_none().flex_wrap().gap(px(7.)).py(px(10.)).px(px(14.)).bg(rgb(c.card))
            .border_b_1().border_color(rgb(c.line))
            .child(button(square("ArrowLeft",c),"compact-back",c,cx,Self::tool_back))
            .child(label("EPUB 용량 최적화",13.5,660.,c.ink)).child(rule(c.line,22.))
            .child(button(chip("FolderPlus","폴더 추가",c),"compact-folder",c,cx,|s,w,cx|s.choose_work_files(true,w,cx)))
            .child(button(outline(c).child(icon("FilePlus2",15.,c.muted)).child(label("파일 추가",12.,580.,c.ink)),
                "compact-add",c,cx,|s,w,cx|s.choose_work_files(false,w,cx)));
        let full=col().size_full().min_h_0().bg(rgb(c.bg));
        if t.books.is_empty() {
            return full.child(bar).child(center().w_full().flex_1()
                .child(col().gap(px(12.)).items_center()
                    .child(center().size(px(61.)).rounded(px(17.)).bg(rgb(c.tint)).child(icon("FileArchive",29.,c.accent)))
                    .child(label("EPUB 용량 최적화",20.,680.,c.ink))
                    .child(label("파일이나 폴더를 여기에 놓으면 예상 절감량과 내부 자료를 확인할 수 있습니다.",13.,530.,c.muted))
                    .child(button(chip("FilePlus2","EPUB 추가",c),"compact-browse",c,cx,|s,w,cx|s.choose_work_files(false,w,cx)))));
        }
        bar=bar.child(button(toggle(false,if t.checked==t.count() {"전체 해제"}else{"전체 체크"},c),
                "compact-all",c,cx,|s,_,cx|s.work.tools.epub.check_all(false,false,cx)))
            .child(button(toggle(false,"선택 제외",c),"compact-exclude",c,cx,|s,w,cx|s.work.tools.epub.exclude(None,w,cx)))
            .child(button(toggle(false,"목록 비우기",c),"compact-empty",c,cx,|s,w,cx|s.work.tools.epub.clear(w,cx)));
        let mut body=col().w_full().flex_1().min_h_0().p(px(12.)).gap(px(10.));
        if t.count()<=4 {
            body=body.child(self.epub_books(cx))
                .child(div().flex_1().w_full().min_h_0().child(self.epub_selection(self.width-24.,cx)));
        } else {
            let mut panels=row().size_full().min_h_0().child(self.epub_books(cx));
            if !t.compare {
                panels=panels.child(self.tool_divider(cx)).child(self.epub_selection(self.width-self.tool_width().max(267.)-33.,cx));
            }
            body=body.child(panels);
        }
        let mut foot=row().w_full().flex_none().px(px(14.)).gap(px(9.)).h(px(53.)).bg(rgb(c.card)).border_t_1().border_color(rgb(c.line));
        if t.count()>4 {foot=foot.child(self.epub_backup(cx));}
        if !t.logs.is_empty() {foot=foot.child(button(toggle(false,"최근 결과",c),"compact-report",c,cx,|s,w,cx|s.pop(Menu::EpubLog,w,cx)));}
        let (size,maximum,ready)=t.estimates;
        let eligible=ready>0 && t.valid(cx);
        let note=if !t.valid(cx) {crate::interface::tr("품질·크기 입력을 확인하세요.").into()}
            else {crate::interface::translated!("체크 {}권  ·  실행 {}권  ·  {}  ·  최대 {} 절감",number(t.checked),number(ready),bytes(size),bytes(maximum))};
        foot=foot.child(grow()).child(line(note,12.,570.,c.muted))
            .child(button(chip("Check","최적화 실행",c),"compact-save",c,cx,Self::save_epubs).opacity(if eligible {1.} else {0.48}));
        full.child(bar).child(body).child(foot)
    }
}
