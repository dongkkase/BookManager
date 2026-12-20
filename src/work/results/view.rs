use super::*;

impl Desk{
    fn result_control(&self,kind:Control,node:Div,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let item=node.flex_none().border_1().when(self.work.results.focus==kind,|row|row.border_color(rgb(c.accent)).bg(rgb(c.tint)));
        button(item,("log-control",kind as usize),c,cx,move|s,w,cx|s.activate_result(kind,w,cx))
    }

    fn result_overview(&self,r:&Report,compact:bool)->Div{
        let c=self.c;
        let [saved,skipped,errors]=r.counts();
        let (glyph,text,color)=if r.cancelled{("Square","중단됨",c.gold)}
            else if r.entries.is_empty(){("Info","작업 결과",c.muted)}
            else if errors>0{("Info","일부 파일을 처리하지 못했습니다.",c.gold)}
            else if skipped>0{("Info","건너뛴 파일이 있습니다.",c.accent)}
            else{("CircleCheck","작업을 완료했습니다.",c.good)};
        let counts=interface::translated!("완료 {}개 · 건너뜀 {}개 · 오류 {}개",number(saved),number(skipped),number(errors));
        let specific=matches!(self.menu,Menu::MetaDone|Menu::ArtDone|Menu::EpubLog) && !r.summary.is_empty();
        let mut overview=col().flex_1().gap(px(3.))
            .child(line(text,14.,690.,c.ink))
            .when(!specific,|n|n.child(line(counts,12.,550.,c.muted)));
        if !r.summary.is_empty(){
            overview=overview.child(line(r.summary.clone(),12.,540.,c.muted));
        }
        for warning in &r.warnings{
            overview=overview.child(line(warning.clone(),12.,600.,c.gold));
        }
        row().w_full().flex_none().rounded(px(10.)).bg(rgb(c.soft)).gap(px(13.)).px(px(16.))
            .py(px(if compact{7.}else{13.})).child(icon(glyph,25.,color)).child(overview)
    }

    fn result_tools(&self,r:&Report,width:f32,cx:&Context<Self>)->Div{
        let c=self.c;
        let p=&self.work.results;
        let compact=width<538.*interface::scale();
        let field=row().min_w_0().flex_1().gap(px(7.)).rounded(px(7.)).bg(rgb(c.card))
            .border_1().border_color(rgb(if p.focus==Control::Search{c.accent}else{c.line}))
            .h(px(interface::row_height(35.))).px(px(9.))
            .on_mouse_down(MouseButton::Left,cx.listener(|s,_,w,cx|s.focus_result(Control::Search,w,cx)))
            .child(icon("Search",15.,c.muted)).child(div().flex_1().min_w_0().child(p.input.clone()))
            .when(!p.query.trim().is_empty(),|n|n.child(label(format!("{} / {}",number(p.filtered.rows.len()),number(r.entries.len())),11.,660.,c.muted).flex_none()));
        let mut tools=row().flex_none().w_full().gap(px(7.)).child(field);
        if !r.entries.is_empty(){
            for (action,glyph,title) in [
                (Control::Format,if p.plain{"List"}else{"FileText"},if p.plain{"목록 보기"}else{"텍스트 보기"}),
                (Control::Copy,"Copy","전체 로그 복사")
            ]{
                let node=outline(c).child(icon(glyph,15.,c.muted)).when(!compact,|n|n.child(label(title,12.,580.,c.ink)));
                tools=tools.child(explain(self.result_control(action,node,cx),title,c));
            }
        }
        tools
    }

    fn log_entry_row(&self,index:usize,cx:&Context<Self>)->Option<Div>{
        let c=self.c;
        let p=&self.work.results;
        if p.plain{
            let text=p.filtered.lines.get(index)?.clone();
            let heading=matches!(text.as_str(),"[SUCCESS]"|"[SKIPPED]"|"[ERRORS]");
            let item=line(text.clone(),12.,if heading{680.}else{530.},if heading{c.accent}else{c.ink})
                .w_full().id(("log-line",index)).tooltip(move|_,cx|explanation(text.clone(),c,cx));
            return Some(row().w_full().h(px(interface::row_height(26.))).px(px(10.)).child(item));
        }
        let r=p.report.as_ref()?;
        let entry=r.entries.get(*p.filtered.rows.get(index)?)?;
        let color=match entry.kind{Outcome::Saved=>c.good,Outcome::Skipped=>c.muted,Outcome::Error=>c.gold};
        let badge=center().rounded(px(5.)).px(px(7.)).py(px(4.)).flex_none()
            .bg(rgb(mix(c.card,color,0.12))).child(label(entry.kind.name(),11.5,640.,color));
        let path=entry.path.to_string_lossy();
        let text=if entry.detail.is_empty(){path.into_owned()}else{format!("{}\n{}",path,entry.detail)};
        let description=if entry.detail.is_empty(){text.clone()}else{entry.detail.replace('\n'," · ")};
        let tip=text.clone();
        let filename=entry.name();
        let target=entry.path.clone();
        let details=col().gap(px(3.)).flex_1().min_w_0()
            .child(line(filename,13.,650.,c.ink).w_full())
            .child(line(description,11.5,530.,c.muted).w_full())
            .id(("log-item",index)).tooltip(move|_,cx|explanation(tip.clone(),c,cx));
        let contents=row().w_full().h(px(interface::row_height(61.))).px(px(10.)).gap(px(9.))
            .border_b_1().border_color(rgb(c.line));
        let contents=if self.menu==Menu::MetaDone{
            let format=intake::ext(&target).to_uppercase();
            contents.child(line(format,11.,670.,c.accent).w(px(interface::size(43.)))).child(details).child(badge)
        }else{contents.child(badge).child(details)};
        let copy=button(square("Copy",c),("log-copy",index),c,cx,move|s,_,cx|s.copy_log(text.clone(),cx));
        let show=button(square("FolderOpen",c),("log-show",index),c,cx,move|s,_,cx|{
            if !s.automated{cx.reveal_path(&target);}
        });
        Some(contents.child(explain(copy,"경로와 처리 기록 복사",c)).child(explain(show,"파일 위치 열기",c)))
    }

    pub(crate) fn result_scroll(&self)->ScrollHandle{
        self.work.results.scroll.0.borrow().base_handle.clone()
    }

    fn result_list(&self,cx:&Context<Self>)->Div{
        let p=&self.work.results;
        let c=self.c;
        let len=p.filtered.size(p.plain);
        let mut panel=col().w_full().min_h_0().flex_1().relative().rounded(px(9.)).overflow_hidden()
            .border_1().border_color(rgb(if p.focus==Control::Rows{c.accent}else{c.line}));
        if len==0{
            let text=if p.pending{"검색 중…"}else if p.query.trim().is_empty(){"표시할 기록이 없습니다."}else{"일치하는 기록이 없습니다."};
            return panel.child(center().size_full().child(label(text,13.,540.,c.muted)));
        }
        let scroll=self.result_scroll();
        let before=(scroll.bounds().size.height,scroll.max_offset().y);
        let id=cx.entity_id();
        let bar=self.scroll_thumb(&scroll,f32::from(before.0),5,cx);
        let body=uniform_list(if p.plain{"plain-results"}else{"row-results"},len,
            cx.processor(|s,range:std::ops::Range<usize>,_,cx|range.filter_map(|i|s.log_entry_row(i,cx)).collect::<Vec<_>>()))
            .track_scroll(&p.scroll).size_full().pr(px(8.)).on_scroll(cx.listener(|_,_,_,cx|cx.notify()));
        panel=panel.on_children_prepainted(move|_,w,_|{
            if before!=(scroll.bounds().size.height,scroll.max_offset().y){w.on_next_frame(move|_,cx|cx.notify(id));}
        });
        panel.child(body).child(bar)
    }

    fn result_footer(&self,cx:&Context<Self>)->Div{
        let c=self.c;
        let p=&self.work.results;
        let message=if p.checking.is_some(){Some("이어갈 파일을 확인하고 있습니다.")}else{p.notice};
        let mut footer=row().w_full().flex_none().gap(px(8.));
        if let Some(text)=message{
            footer=footer.child(line(text,12.,570.,c.accent).flex_1());
        }else{footer=footer.child(grow());}
        let close=if self.menu==Menu::MetaDone{chip("Check","확인",c)}else{outline(c).child(label("닫기",12.,640.,c.ink))};
        footer=footer.child(self.result_control(Control::Close,close,cx));
        if p.has_next() && p.checking.is_none() && !self.transfer_locked()
            && let Some((tab,paths))=p.report.as_ref().and_then(|r|r.next.as_ref()){
            let title=if *tab==Tab::Renamer{"이름 변경 이어서 하기 ({})"}else{"메타데이터로 보내기 ({})"};
            let name=interface::format(title,&[&number(paths.len())]);
            footer=footer.child(self.result_control(Control::Continue,chip("ArrowRight",&name,c),cx));
        }
        footer
    }

    pub(crate) fn result_window(&self,cx:&Context<Self>)->Div{
        let c=self.c;
        let panel=&self.work.results;
        let Some(report)=&panel.report else{return div();};
        let narrow=self.menu==Menu::MetaDone;
        let compact=self.height<680. || interface::scale()>1.25;
        let inset=if compact{13.}else{21.};
        let width=((if narrow{590.}else{650.})*interface::scale().max(1.)).min(self.width-32.);
        // A short report fits its rows. Keep the search bar in place while
        // filtering a long one, even for zero matches.
        let rows=report.entries.len().clamp(1,6) as f32;
        let list=if panel.plain && rows<6.{320.}else{rows*interface::row_height(61.)};
        let extra=usize::from(!report.summary.is_empty() && !matches!(self.menu,Menu::MetaDone|Menu::ArtDone|Menu::EpubLog));
        let overview=interface::size(14.)*1.44+(1+report.warnings.len()+extra) as f32*(interface::size(12.)*1.44+3.);
        let height=(interface::row_height(49.)+interface::row_height(35.)+inset*2.+overview+list
            +if compact{81.}else{105.}).min(self.height-32.);
        let header=row().w_full().flex_none().gap(px(8.)).px(px(inset)).h(px(interface::row_height(49.)))
            .child(icon("FileText",16.,c.accent)).child(line(report.title,15.,700.,c.ink).flex_1())
            .child(explain(self.result_control(Control::Dismiss,square("X",c),cx),"닫기",c));
        let content=col().w_full().flex_1().min_h_0().gap(px(if compact{9.}else{13.})).p(px(inset))
            .child(self.result_overview(report,compact)).child(self.result_tools(report,width,cx))
            .child(self.result_list(cx)).child(self.result_footer(cx));
        let pane=card(c).w(px(width)).h(px(height)).rounded(px(13.)).overflow_hidden().occlude()
            .shadow(shadow(0x0d203b32,10.,34.)).child(header).child(hairline(c.line)).child(content);
        center().absolute().top_0().left_0().size_full().occlude().bg(rgba(0x0a162849)).child(pane)
    }
}
