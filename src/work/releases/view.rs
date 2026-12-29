use super::*;
use markup::{Block,Rich,Style};

fn inline(content:&Rich,id:(usize,usize),face:Lettering,height:f32,desk:&Desk,cx:&Context<Desk>)->Div{
    let (i,j)=id;
    let c=desk.c;
    let mut targets=Vec::new();
    let mut links=Vec::new();
    let mut faces = Vec::new();
    let runs=content.marks.iter().map(|(range,kind)|{
        let mut style=HighlightStyle::default();
        match kind {
            Style::Strong => {
                let bold = interface::ui_font(interface::list_weight(700.));
                style.font_weight = Some(bold.weight);
                faces.push((range.clone(), bold.family));
            }
            Style::Code => {
                let family = if cfg!(target_os = "macos") { "Monaco" } else { "Consolas" };
                faces.push((range.clone(), family.into()));
            }
            Style::Link(link)=>{
                style.color=Some(rgb(c.accent).into());
                style.underline=Some(UnderlineStyle{thickness:px(1.),color:None,wavy:false});
                targets.push(range.clone());
                links.push(link.clone());
            }
        }
        (range.clone(),style)
    }).collect::<Vec<_>>();
    let node=div().min_w_0().flex_1().font(interface::ui_font(face.weight))
        .text_color(rgb(face.ink)).text_size(px(face.size)).line_height(px(height));
    let (node,text)=desk.selectable_rich(node,Passage::Release(i),j,content.text.clone().into(),runs,cx);
    let text = if faces.is_empty() { text } else { text.with_font_family_overrides(faces) };
    if links.is_empty(){return node.child(text);}
    let view=cx.weak_entity();
    let layout = text.layout().clone();
    let block = i * 1024 + j;
    let mut paragraph = node.relative().child(InteractiveText::new(("release-link",block),text).on_click(targets,move|n,_,cx|{
        let _=view.update(cx,|s,cx|if !s.passages.has_text(){s.open_help_link(&links[n],cx);});
    }));
    for (range, url) in content.marks.iter().filter_map(|(range, mark)| {
        if let Style::Link(url) = mark { Some((range.clone(), url.clone())) } else { None }
    }) {
        let id = ElementId::NamedInteger("release-inline".into(), (block as u64) << 32 | range.start as u64);
        paragraph = paragraph.child(keyboard::inline_link(layout.clone(), range, id, cx,
            move |s, _, cx| s.open_help_link(&url, cx)));
    }
    paragraph
}

fn marker(level: usize, number: Option<usize>, face: Lettering, height: f32) -> Div {
    let holder = row().w(px(20.)).h(px(height)).flex_none().relative();
    if let Some(number) = number {
        return holder.child(label(format!("{number}."), 14., 400., face.ink)
            .absolute().right(px(face.size * 0.25)).line_height(px(height)));
    }
    let size = (face.size * 0.4).round();
    let mark = div().absolute().size(px(size)).right(px((face.size * 0.68 + 5. - size * 0.5).round()))
        .when(level % 3 == 1, |n| n.border_1().border_color(rgb(face.ink)))
        .when(level % 3 != 1, |n| n.bg(rgb(face.ink)))
        .when(level % 3 != 2, |n| n.rounded_full());
    holder.child(mark)
}

impl Desk {
    fn release_card(&self,i:usize,note:&feed::Note,max:f32,w:&Window,cx:&Context<Self>)->Div{
        let c=self.c;
        let fresh=note.key().is_some_and(|key|self.work.releases.feed.highlight.contains(&key));
        let face = Lettering::listing(18., 700., c.ink);
        let name = face.shape(&note.name, w);
        let title = row().w_full().flex_none().flex_wrap().gap(px(8.)).mb(px(15.))
            .child(icon("History", 18., c.ink))
            .child(if c.classic || name.width > px(max - 26.) {
                c.heading(note.name.clone(), 18., 700.).whitespace_normal().max_w_full()
            } else { shaped_caption(name, (face.size * 1.44).round()) })
            .when(fresh, |r| {
                let badge = Lettering { size: interface::size(10.), weight: 700., spacing: 0.03, ink: c.muted };
                r.child(row().px(px(6.)).py(px(2.)).rounded(px(4.)).bg(rgb(c.soft))
                    .child(shaped_caption(badge.shape("NEW", w), badge.size * 1.3)))
            })
            .when(!note.date.is_empty(), |r| {
                let date = Lettering::workspace(13., 400., c.muted);
                r.child(shaped_caption(date.shape(&format!("({})", note.date), w), (date.size * 1.44).round()))
            });
        let mut edge = 0.;
        let mut snap = |value| snapped_height(&mut edge, value, w.scale_factor());
        let pad = self.release_padding();
        let mut body=card(c).bg(rgb(c.card)).w_full().min_w_0().px(px(pad)).pt(px(snap(pad)))
            .rounded(c.card_radius_or(15.)).child(title);
        let blocks=&note.article.blocks;
        if blocks.is_empty(){
            body=body.child(label("등록된 릴리스 내용이 없습니다.",14.,400.,c.muted));
        }
        let heading = Lettering::listing(16., 700., c.ink);
        let regular = Lettering::workspace(14., 400., c.ink);
        for (j,block) in blocks.iter().enumerate(){
            let id=(i,j);
            let face = if matches!(block, Block::Heading(_)) { heading } else { regular };
            let height = snap(leading(face.size, 1.72));
            let child=match block {
                Block::Heading(text)=>row().w_full().mt(px(if j==0 {0.}else if matches!(blocks[j-1],Block::Heading(_)){8.}else{6.})).mb(px(10.))
                    .child(inline(text,id,face,height,self,cx)),
                Block::Text(text)=>row().w_full().mb(px(12.)).child(inline(text,id,face,height,self,cx)),
                Block::Item {level,number,text,..}=>{
                    let next=matches!(blocks.get(j+1),Some(Block::Item{first:false,..}));
                    row().items_start().w_full().pl(px(*level as f32*20.)).mb(px(if next {5.}else{12.}))
                        .child(marker(*level, *number, face, height))
                        .child(inline(text,id,face,height,self,cx))
                }
                Block::Code(text)=>{
                    let code = self.selectable(div().p(px(12.)).whitespace_nowrap().text_color(rgb(c.ink))
                        .font_family(if cfg!(target_os="macos"){"Monaco"}else{"Consolas"}).text_size(px(face.size))
                        .line_height(px(height)),Passage::Release(i),j,text.clone(),cx);
                    div().w_full().bg(rgb(c.card)).mb(px(12.)).border_1().border_color(rgb(c.line))
                        .rounded(px(6.)).child(code.id(("release-code",i*1024+j)).overflow_x_scroll())
                }
                Block::Image(photo)=>row().w_full().mb(px(12.)).child(self.release_photo(i*1024+j,photo,max,cx)),
            };
            body=body.child(child.flex_none().when(!matches!(block, Block::Item { .. }), |n| n.overflow_hidden()));
        }
        if note.article.clipped {body=body.child(label("나머지 내용은 원문에서 확인하세요.",12.,520.,c.muted));}
        let mut actions=row().w_full().mt(px(12.)).flex_wrap().gap(px(8.));
        for &tab in &note.article.destinations {
            let id=i*16+ORDER.iter().position(|t|t==&tab).unwrap_or_default();
            let key = shell::BarButton::Release("destination", id);
            let over = self.bar_hover.amount(key);
            let go=row().flex_none().px(px(12.)).py(px(9.)).rounded(c.round(8.)).gap(px(5.))
                .border_1().border_color(rgba((c.accent << 8) | (255. * over) as u32)).bg(rgb(c.tint))
                .child(shaped_caption(Lettering::workspace(12., 400., c.accent).shape(interface::tr(tab.caption()), w), interface::size(12.) * 1.25))
                .child(icon("ArrowRight",14.,c.accent));
            actions=actions.child(self.bar_button(click(go,("release-destination",id),cx,move|s,w,cx|{
                if s.menu==Menu::None && s.can_follow_guide(cx) {s.select_tab(tab,w,cx);}
            }), key, cx));
        }
        if !note.article.destinations.is_empty() {body=body.child(actions);}
        if let Some(link)=&note.source {
            let url=link.clone();
            let face = Lettering::workspace(13., 700., c.accent);
            let entry = center().min_h(px(interface::size(24.))).mt(px(14.))
                .child(shaped_caption(face.shape("GitHub", w), face.size * 1.25));
            body = body.child(row().child(click(entry, ("release-source", i), cx, move |s, _, cx| s.open_help_link(&url, cx))));
        }
        body.pb(px(snap(pad)))
    }

    fn release_padding(&self)->f32 {(self.width*0.02).clamp(16.,28.)}

    fn release_list(&self,width:f32,small:bool,cx:&Context<Self>)->Div{
        let c=self.c;
        let r=&self.work.releases;
        let mut list=if small {row()} else {col()}.gap(px(3.)).p(px(2.)).w_full().min_h_0();
        let h=version_height(small);
        for (i,item) in r.feed.notes.iter().enumerate(){
            let selected=i==r.scroll.selected;
            let key = shell::BarButton::Release("version", i);
            let over = self.bar_hover.amount(key);
            let ink=if selected {c.ink}else{mix(c.muted, c.ink, over)};
            let fresh=item.key().is_some_and(|key|r.feed.highlight.contains(&key));
            let title=line(item.title().to_owned(),13.,if selected {650.}else{400.},ink)
                .when(!small,|n|n.flex_1());
            let item_row=row().h(px(h)).gap(px(8.)).flex_none().rounded(px(7.)).px(px(10.))
                .when(small,|n|n.max_w(px(180.))).when(!small,|n|n.w_full())
                .bg(rgb(if selected { c.soft } else { mix(c.card, c.hover, over) })).child(title)
                .when(!small && !item.date.is_empty(),|n|n.child(label(item.date.clone(),11.,if selected {650.}else{400.},ink)))
                .when(fresh,|n|n.child(dot(6.,c.muted)));
            let mut tip=item.name.clone();
            if !item.date.is_empty() {tip.push('\n');tip.push_str(&item.date);}
            if item.preview {tip.push('\n');tip.push_str(interface::tr("사전 공개"));}
            let pick=click(item_row,("version",i),cx,move|s,w,cx|s.work.releases.scroll.jump(i,w,cx));
            list=list.child(title_hint(self.bar_button(pick, key, cx),tip,c));
        }
        let nav=card(c).w(px(width)).flex_none().bg(rgb(c.card)).rounded(c.card_radius_or(if small {6.}else{12.}))
            .when(small,|n|n.p(px(8.))).when(!small,|n|n.pt(px(13.)).pb(px(11.)).px(px(10.)))
            .child(label("버전",12.,600.,c.muted).line_height(px(interface::size(17.)))
                .when(small,|n|n.px(px(4.)).pb(px(6.))).when(!small,|n|n.px(px(10.)).pt(px(2.)).pb(px(10.))));
        let list=list.id("versions");
        if small {
            nav.child(self.horizontal_strip(shell::Strip::Versions,list,cx))
        } else {
            let viewport=f32::from(r.scroll.body.bounds().size.height);
            let available=if viewport>0. {viewport-30.}else{self.height-56.-35.-85.-30.};
            let natural=(h+3.)*r.feed.notes.len() as f32+1.;
            let outer=(available-40.-interface::size(17.)).max(h);
            let inner=list.h_full().overflow_y_scroll().when(natural>outer,|s|s.pr(px(10.)));
            nav.child(col().w_full().h(px(natural.min(outer))).child(self.scroll_region(inner,&r.scroll.index,15,cx)))
        }
    }

    fn release_reload(&self,cx:&Context<Self>)->Stateful<Div>{
        let c=self.c;
        let r=&self.work.releases;
        let inactive=r.feed.busy || !r.initialized || !r.enabled;
        let key = shell::BarButton::Release("refresh", 0);
        let reload = self.bar_icon("RefreshCw", key, false);
        let button = if inactive {
            reload.id("refresh-releases").opacity(0.4)
        } else {
            self.bar_button(click(reload, "refresh-releases", cx, |s, _, cx| s.refresh_releases(cx)), key, cx)
        };
        explain(button, "새 소식 확인", c)
    }

    pub(crate) fn release_news_visible(&self)->bool {
        self.work.tab==Tab::Releases && self.work.guide.page==guide::Page::News
    }

    fn release_summary(&self,w:&Window,cx:&Context<Self>)->Div {
        let c=self.c;
        let r=&self.work.releases;
        let feed=&r.feed;
        let compact=self.width<740.;
        let actions=row().gap(px(9.)).flex_wrap().justify_end()
            .when_some(feed.current_offer(),|n,offer|n.child(line(format!("{} {}",interface::tr("새 버전"),offer.version),
                12.,620.,c.ink)))
            .child(self.release_reload(cx)).child(self.version_button(w,cx));
        let summary=row().w_full().flex_none().gap(px(12.)).flex_wrap().bg(rgb(c.panel))
            .when(compact,|n|n.p(px(12.))).when(!compact,|n|n.px(px(20.)).py(px(16.)))
            .rounded(c.card_radius_or(14.)).border_1().border_color(rgb(c.line))
            .child(center().flex_none().size(px(if compact {36.}else{44.})).rounded(px(12.)).bg(rgb(0xfcf9f2))
                .child(self.art.logo(if compact {28.}else{34.},false)))
            .child(row().gap(px(10.))
                .child(shaped_caption(Lettering::listing(16., 700., c.ink).shape("BookManager", w), interface::size(16.) * 1.45))
                .child(shaped_caption(Lettering::workspace(12., 550., c.muted).shape(env!("CARGO_PKG_VERSION"), w), interface::size(12.) * 1.45)))
            .child(grow()).child(actions);
        col().w_full().flex_none().child(summary)
            .when(r.temporary,|n|n.child(line("읽음 기록을 저장할 수 없어 이번 실행 동안만 유지합니다.",12.,520.,c.muted).mt(px(6.))))
            .pb(px(if compact {12.}else{22.}))
    }

    pub(in crate::work) fn releases_view(&self,w:&Window,cx:&Context<Self>)->Div{
        let c=self.c;
        let r=&self.work.releases;
        let feed=&r.feed;
        let margin=(self.width*0.02).clamp(14.,32.);
        let header_width=(self.width-2.*margin).min(1220.);
        if !self.release_news_visible() {return self.guide_workspace(header_width,w,cx);}
        let header=col().w(px(header_width)).flex_none().child(self.guide_header(w,cx));
        let width=(self.width-2.*margin-10.).min(1220.);
        let inset=((self.width-width-10.)*0.5).round();
        let small=self.width<=680.;
        let scroll=&r.scroll;
        let mut content=col().size_full().min_w_0().pl(px(inset)).pr(px(inset+10.)).pb(px(22.))
            .id("releases").overflow_y_scroll()
            .on_scroll(cx.listener(|s,_,_,cx|{s.interrupt_release_scroll();cx.notify();}))
            .child(self.release_summary(w,cx));
        let mut navigation=None;
        if feed.notes.is_empty() {
            let waiting = !r.initialized || feed.busy && !feed.ready;
            if waiting {
                content = content.child(center().mt(px(50.))
                    .child(label("목록을 불러오는 중입니다...", 16., 400., c.muted)));
            } else {
                let restricted = feed.error == Some(Problem::Restricted);
                let text = match feed.error {
                    Some(Problem::Restricted) => Problem::Restricted.message(),
                    Some(_) => "릴리즈 노트를 불러올 수 없습니다.",
                    None => "표시할 릴리즈 노트가 없습니다.",
                };
                let face = Lettering::workspace(13., 400., c.muted);
                let line_height = face.size * 1.55;
                let mut state = col().w_full().flex_none().py(px((self.height*0.12).clamp(20.,150.))).items_center()
                    .child(center().h(px(line_height.max(25.))).child(icon(if feed.error.is_some() { "AlertCircle" } else { "History" }, 25., c.muted)))
                    .child(shaped_caption(face.shape(interface::tr(text), w), line_height));
                if !restricted {
                    let key = shell::BarButton::Release("retry", 0);
                    let t = self.bar_hover.amount(key);
                    let caption = interface::tr(if feed.busy { "목록을 불러오는 중입니다..." } else { "새 소식 확인" });
                    let face = Lettering::listing(12., 700., c.ink);
                    let retry = center().rounded(px(4.)).px(px(13.)).py(px(8.))
                        .bg(rgb(mix(c.card, c.hover, t)))
                        .child(shaped_caption(face.shape(caption, w), face.size * 1.25));
                    if feed.busy || !r.enabled {
                        state = state.child(retry.opacity(0.5));
                    } else {
                        state = state.child(self.bar_button(click(retry, "retry-releases", cx,
                            |s, _, cx| s.refresh_releases(cx)), key, cx));
                    }
                }
                content = content.child(state);
            }
        } else {
            let aside=if small {width}else{(width*0.20).max(194.)};
            let article=if small {width}else{width-aside-24.};
            let max=(article-self.release_padding()*2.-2.).max(1.);
            // Keep the status in its own slot so version links always target
            // the actual article, including while cached notes are visible.
            let notice = col().flex_none().w(px(article))
                .when(small, |n| n.pt(px(scroll.nav_height() + 15.)));
            let notice = if feed.error.is_some() || feed.busy {
                let status = if feed.busy { "목록을 불러오는 중입니다..." }
                    else { "새 소식을 확인하지 못했습니다. 마지막으로 불러온 내용을 표시합니다." };
                let message = center().w_full().px(px(12.)).py(px(10.)).border_1().border_color(rgb(c.line))
                    .rounded(px(4.)).bg(rgb(c.card)).child(label(status, 13., 400., c.gold).whitespace_normal().text_center());
                notice.child(message).pb(px(20.))
            } else { notice };
            content = content.child(notice);
            for (i,note) in feed.notes.iter().enumerate() {
                let card = self.release_card(i, note, max, w, cx).w(px(article));
                content = content.child(card.when(i > 0, |n| n.mt(px(20.))));
            }
            let top=scroll.nav_top(self.width<740.);
            navigation=Some(self.release_list(aside,small,cx).absolute().right(px(inset+10.)).top(px(top)));
        }
        let area=self.scroll_region(content,&scroll.body,3,cx).overflow_hidden().children(navigation);
        col().size_full().min_w_0().items_center().bg(rgb(c.bg)).child(header).child(area)
    }
}
