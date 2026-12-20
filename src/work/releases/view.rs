use super::*;
use markup::{Block,Rich,Style};

fn inline(content:&Rich,i:usize,size:f32,weight:f32,c:Colors,cx:&Context<Desk>)->Div{
    let mut targets=Vec::new();
    let mut links=Vec::new();
    let runs=content.marks.iter().map(|(range,kind)|{
        let mut style=HighlightStyle::default();
        match kind {
            Style::Strong=>style.font_weight=Some(FontWeight(720.)),
            Style::Code=>{style.color=Some(rgb(c.accent).into());style.background_color=Some(rgb(c.tint).into());}
            Style::Link(link)=>{
                style.color=Some(rgb(c.accent).into());
                style.underline=Some(UnderlineStyle{thickness:px(1.),color:None,wavy:false});
                targets.push(range.clone());
                links.push(link.clone());
            }
        }
        (range.clone(),style)
    }).collect::<Vec<_>>();
    let text=StyledText::new(content.text.clone()).with_highlights(runs);
    let font=interface::size(size);
    let node=div().min_w_0().flex_1().font(interface::ui_font(weight))
        .text_color(rgb(c.ink)).text_size(px(font)).line_height(px(font*1.62));
    if links.is_empty(){return node.child(text);}
    let view=cx.weak_entity();
    let ranges=targets.clone();
    let hints=links.clone();
    node.child(InteractiveText::new(("release-link",i),text).on_click(targets,move|n,_,cx|{
        let _=view.update(cx,|s,cx|s.open_help_link(&links[n],cx));
    }).tooltip(move|pos,_,cx|{
        let n=ranges.iter().position(|r|r.contains(&pos))?;
        Some(crate::style::explanation(hints[n].clone(),c,cx))
    }))
}

impl Desk {
    fn release_card(&self,i:usize,note:&feed::Note,max:f32,cx:&Context<Self>)->Div{
        let c=self.c;
        let fresh=note.key().is_some_and(|key|self.work.releases.feed.highlight.contains(&key));
        let title=row().w_full().flex_wrap().gap(px(8.)).pb(px(10.))
            .child(line(note.name.clone(),17.,720.,c.ink).max_w_full())
            .when(fresh,|r|r.child(label("NEW",10.,760.,c.accent).px(px(6.)).rounded(px(4.)).bg(rgb(c.tint))))
            .when(note.preview,|r|r.child(label("사전 공개",11.,640.,c.muted)))
            .when(!note.date.is_empty(),|r|r.child(label(note.date.clone(),12.,510.,c.muted)));
        let mut body=card(c).w_full().min_w_0().p(px(22.)).gap(px(6.))
            .when(fresh,|n|n.border_color(rgb(c.accent))).child(title);
        if note.article.blocks.is_empty(){
            body=body.child(label("등록된 릴리스 내용이 없습니다.",13.,510.,c.muted));
        }
        for (j,block) in note.article.blocks.iter().enumerate(){
            let id=i*1024+j;
            let child=match block {
                Block::Heading(level,text)=>row().w_full().mt(px(if j==0 {0.}else{10.}))
                    .child(inline(text,id,[20.,17.,15.][level-1],720.,c,cx)),
                Block::Text(text)=>row().w_full().child(inline(text,id,13.5,510.,c,cx)),
                Block::Item(level,bullet,text)=>row().items_start().w_full().gap(px(6.)).pl(px(*level as f32*16.))
                    .child(line(bullet.clone(),13.,630.,c.muted).min_w(px(14.)).max_w(px(52.)).text_right())
                    .child(inline(text,id,13.5,510.,c,cx)),
                Block::Code(text)=>div().w_full().bg(rgb(c.soft)).p(px(12.)).rounded(px(7.)).text_color(rgb(c.ink))
                    .font_family(if cfg!(target_os="macos"){"Menlo"}else{"Consolas"}).text_size(px(interface::size(12.5)))
                    .line_height(px(interface::size(19.))).child(text.clone()),
                Block::Image(photo)=>row().w_full().py(px(4.)).child(self.release_photo(id,photo,max,cx)),
            };
            body=body.child(child.flex_none().overflow_hidden());
        }
        if note.article.clipped {body=body.child(label("나머지 내용은 원문에서 확인하세요.",12.,520.,c.muted));}
        let mut actions=row().w_full().mt(px(9.)).flex_wrap().gap(px(7.));
        for &tab in &note.article.destinations {
            let name=interface::translated!("{} 열기",interface::tr(tab.name()));
            let id=i*16+ORDER.iter().position(|t|t==&tab).unwrap_or_default();
            let go=chip(tab.icon(),&name,c);
            actions=actions.child(button(go,("release-destination",id),c,cx,move|s,w,cx|{
                if s.menu==Menu::None && !s.transfer_locked() {s.select_tab(tab,w,cx);}
            }));
        }
        if let Some(link)=&note.source {
            let url=link.clone();
            let entry=outline(c).child(icon("ArrowUpRight",14.,c.accent)).child(label("GitHub에서 원문 보기",12.,620.,c.accent));
            actions=actions.child(explain(button(entry,("release-source",i),c,cx,move|s,_,cx|s.open_help_link(&url,cx)),link.clone(),c));
        }
        if !note.article.destinations.is_empty() || note.source.is_some() {body=body.child(actions);}
        body
    }

    fn release_list(&self,width:f32,cx:&Context<Self>)->Div{
        let c=self.c;
        let r=&self.work.releases;
        let mut list=col().id("versions").gap(px(4.)).track_scroll(&r.scroll.index).overflow_y_scroll().min_h_0();
        for (i,item) in r.feed.notes.iter().enumerate(){
            let selected=i==r.scroll.selected;
            let ink=if selected {c.accent}else{c.muted};
            let fresh=item.key().is_some_and(|key|r.feed.highlight.contains(&key));
            let line=row().justify_between().w_full().h(px(interface::row_height(37.))).gap(px(5.))
                .flex_none().rounded(px(7.)).px(px(10.)).when(selected,|n|n.bg(rgb(c.tint)))
                .child(line(item.title().to_owned(),13.,if selected {710.}else{560.},ink))
                .when(fresh,|n|n.child(dot(6.,c.accent)));
            list=list.child(explain(button(line,("version",i),c,cx,move|s,w,cx|{
                s.focus.focus(w,cx);
                s.work.releases.scroll.jump(i,w,cx);
            }),item.name.clone(),c));
        }
        card(c).w(px(width)).max_h_full().p(px(12.)).gap(px(10.)).rounded(px(12.))
            .child(line("버전 목록",13.,710.,c.ink).px(px(8.)).pt(px(5.))).child(list)
    }

    fn release_reload(&self,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let r=&self.work.releases;
        let inactive=r.feed.busy || !r.initialized || !r.enabled;
        let icon=square("RefreshCw",c).when(inactive,|n|n.opacity(0.4));
        explain(button(icon,"refresh-releases",c,cx,move|s,_,cx|{
            if !inactive {s.refresh_releases(cx);}
        }),"업데이트 목록 새로고침",c)
    }

    pub(in crate::work) fn releases_view(&self,cx:&Context<Self>)->Div{
        let c=self.c;
        let r=&self.work.releases;
        let feed=&r.feed;
        let w=(self.width-48.).min(1220.);
        let aside=(w*0.20).max(184.);
        let mut header=row().w_full().flex_none().gap(px(8.)).py(px(17.))
            .child(line("업데이트",23.,740.,c.ink)).child(grow());
        for (i,(title,name)) in [("릴리스 노트","History"),("단축키","Keyboard"),("도움말","CircleHelp")].into_iter().enumerate(){
            header=if i==0 {header.child(chip(name,title,c))}else{
                header.child(button(outline(c).child(icon(name,14.,c.muted)).child(label(title,12.,620.,c.ink)),
                    ("hub-page",i),c,cx,move|s,w,cx|s.pop(if i==1{Menu::Help}else{Menu::About},w,cx)))
            };
        }
        let summary=row().w_full().flex_none().px(px(16.)).py(px(12.)).gap(px(9.)).bg(rgb(c.card)).rounded(px(12.))
            .border_1().border_color(rgb(c.line))
            .child(center().size(px(36.)).rounded(px(9.)).bg(rgb(c.tint)).child(icon("BookOpen",20.,c.accent)))
            .child(line("BookManager",16.,720.,c.ink)).child(label(env!("CARGO_PKG_VERSION"),13.,610.,c.muted))
            .child(grow()).when(feed.cached,|n|n.child(line("저장된 목록",12.,530.,c.muted)))
            .when(feed.busy,|n|n.child(line("확인 중…",12.,530.,c.muted)))
            .child(self.release_reload(cx))
            .child(button(chip("ArrowUpRight","GitHub에서 보기",c),"releases-page",c,cx,|s,_,cx|s.open_help_link(feed::ROOT,cx)));
        let mut panel=col().w(px(w)).h_full().pb(px(19.)).child(header).child(summary);
        if let Some(problem)=feed.error{
            panel=panel.child(line(problem.message(),13.,560.,c.muted).mt(px(10.)).flex_none());
        }
        if r.temporary {
            panel=panel.child(line("읽음 기록을 저장할 수 없어 이번 실행 동안만 유지합니다.",12.,520.,c.muted).mt(px(6.)).flex_none());
        }
        if feed.notes.is_empty() {
            let waiting=!r.initialized || feed.busy;
            let message=if waiting {"업데이트 목록을 불러오고 있습니다…"}
                else if feed.error.is_some() {"업데이트 목록을 표시할 수 없습니다."}
                else {"아직 공개된 릴리스가 없습니다."};
            panel=panel.child(col().flex_1().items_center().justify_center().gap(px(14.))
                .child(icon("CloudDownload",32.,c.muted)).child(line(message,15.,640.,c.ink))
                .when(!waiting && r.enabled,|n|n.child(button(chip("RefreshCw","다시 불러오기",c),"retry-releases",c,cx,
                    |s,_,cx|s.refresh_releases(cx)))));
        } else {
            let scroll=&r.scroll.body;
            let content=col().size_full().min_w_0().flex_1().gap(px(16.)).pr(px(12.)).pb(px(6.))
                .id("releases").track_scroll(scroll).overflow_y_scroll()
                .on_scroll(cx.listener(|s,_,_,cx|{s.interrupt_release_scroll();cx.notify();}))
                .children(feed.notes.iter().enumerate().map(|(i,n)|self.release_card(i,n,w-aside-78.,cx)));
            let viewport=div().relative().h_full().flex_1().min_w_0().child(content)
                .child(self.scroll_thumb(scroll,f32::from(scroll.bounds().size.height),3,cx));
            panel=panel.child(row().mt(px(15.)).w_full().flex_1().min_h_0().items_start().gap(px(14.))
                .child(viewport).child(self.release_list(aside,cx)));
        }
        center().size_full().items_start().bg(rgb(c.bg)).child(panel)
    }
}
