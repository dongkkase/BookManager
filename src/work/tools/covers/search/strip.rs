use super::*;

const STEP:f32=106.;

impl Search {
    pub(super) fn range(&self,width:f32)->std::ops::Range<usize> {
        let start=((self.offset/STEP) as usize).saturating_sub(1);
        let end=(((self.offset+width)/STEP).ceil() as usize+1).min(self.results.entries.len());
        start..end
    }

    pub(super) fn limit(&self,width:f32)->f32 {(self.results.entries.len() as f32*STEP-width).max(0.)}

    pub(super) fn animate(&mut self,width:f32,w:&mut Window,cx:&mut Context<Desk>) {
        let limit=self.limit(width);
        self.target=self.target.clamp(0.,limit);
        self.offset=self.offset.clamp(0.,limit);
        let gap=self.target-self.offset;
        if gap.abs()<0.4 || cx.global::<settings::Motion>().reduced(cx) {
            self.offset=self.target;
            self.last=None;
            return;
        }
        let dt=self.last.map_or(1./60.,|t|t.elapsed().as_secs_f32().min(0.06));
        self.offset+=gap*(1.-(-18.*dt).exp());
        self.last=Some(Instant::now());
        cx.on_next_frame(w,|_,_,cx|cx.notify());
    }
}

impl Desk {
    pub(in crate::work::tools::covers) fn art_source_list(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let editor=&self.work.tools.covers;
        let media=editor.media();
        let mut list=col().id("art-sources").w_full().overflow_y_scroll().max_h(px((self.height-180.).clamp(142.,450.)));
        for (i,item) in editor.prefs.policy.list(media).into_iter().enumerate() {
            let on=item==editor.source();
            let available=item==Provider::Unified || editor.prefs.policy.targets(media,item).is_ok();
            let mut node=row().w_full().rounded(px(6.)).flex_none().h(px(36.)).px(px(12.)).gap(px(8.))
                .when(on,|n|n.bg(rgb(c.tint))).child(label(item.name(),13.,580.,if on {c.accent} else {c.ink})).child(grow());
            if !available {
                list=list.child(node.child(label("인증 정보 필요",11.,510.,c.muted)).opacity(0.6));
                continue;
            }
            if on {node=node.child(icon("Check",15.,c.accent));}
            list=list.child(button(node,("art-source",i),c,cx,move |s,w,cx|{
                let editor=&mut s.work.tools.covers;
                if editor.source()!=item {editor.search.reset(w,cx);}
                editor.prefs.selected=Some(item);
                s.dismiss_tool_menu(w,cx);
            }));
        }
        col().w_full().gap(px(10.)).p(px(8.)).child(label(crate::interface::translated!("{} 표지 · 검색원 설정을 따릅니다.",api::type_name(media)),12.,540.,c.muted)).child(list)
    }

    pub(in crate::work::tools::covers) fn split_web(&self)->bool {
        !self.work.tools.covers.search.catalog && self.width-self.tool_width()>812.
    }

    pub(super) fn art_strip_width(&self)->f32 {
        (self.width-self.tool_width()-124.-if self.split_web() {245.} else {0.}).max(160.)
    }

    fn scroll_art_hits(&mut self,dx:f32,cx:&mut Context<Self>) {
        let width=self.art_strip_width();
        let state=&mut self.work.tools.covers.search;
        state.target=(state.target+dx).clamp(0.,state.limit(width));
        cx.notify();
    }

    fn art_cards(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.tools.covers.search;
        let width=self.art_strip_width();
        let blank=if state.busy {"표지를 찾고 있습니다…"}
            else if !state.results.warning.is_empty() {&state.results.warning}
            else if state.page>0 && !state.catalog {"가져올 수 있는 이미지가 없습니다. 브라우저에서 열어 그림을 복사할 수 있습니다."}
            else if state.page>0 {"표지 검색 결과가 없습니다."}
            else if state.catalog {"검색 결과에서 원하는 표지를 선택하세요."}
            else {"웹 이미지 검색 · 검색어를 입력하고 검색을 누르세요."};
        if state.busy || state.results.entries.is_empty() {
            return center().w_full().min_h_0().flex_1().child(line(blank.to_string(),12.,530.,c.muted));
        }
        let range=state.range(width);
        let mut cards=row().ml(px(STEP*range.start as f32-state.offset)).h_full().gap(px(6.)).flex_none();
        for i in range {
            let mut preview=center().flex_1().min_h_0().w_full();
            match state.visible.get(&i) {
                Some(Some((pic,_)))=>preview=preview.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain)),
                Some(None)=>preview=preview.child(icon("FileImage",23.,c.muted)),
                None=>preview=preview.child(label("…",15.,550.,c.muted)),
            }
            let on=state.selected==Some(i);
            let card=col().p(px(4.)).h_full().w(px(STEP-6.)).flex_none().gap(px(3.)).rounded(px(7.))
                .bg(rgb(if on {c.tint} else {c.panel})).border_1().border_color(rgb(if on {c.accent} else {c.line}))
                .child(preview).child(line(state.results.entries[i].title().to_owned(),11.,530.,c.ink).text_center());
            cards=cards.child(button(card,("art-card",i),c,cx,move |s,w,cx|s.choose_art_hit(i,w,cx)));
        }
        let strip=row().flex_1().h_full().min_w_0().overflow_hidden().child(cards)
            .on_scroll(cx.listener(move |s,e:&gpui::ScrollEvent,_,cx|{
                let delta=e.delta.pixel_delta(px(48.));
                let (x,y)=(f32::from(delta.x),f32::from(delta.y));
                let distance=if x.abs()>y.abs() {x} else {y};
                s.scroll_art_hits(-distance,cx);
                cx.stop_propagation();
            }));
        let step=(width/STEP).floor().max(1.)*STEP;
        row().w_full().min_h_0().flex_1()
            .child(button(square("ChevronLeft",c),"art-previous-strip",c,cx,move |s,_,cx|s.scroll_art_hits(-step,cx)))
            .child(strip)
            .child(button(square("ChevronRight",c),"art-next-strip",c,cx,move |s,_,cx|s.scroll_art_hits(step,cx)))
    }

    fn art_search_bar(&self,cx:&Context<Self>)->Div {
        let editor=&self.work.tools.covers;
        let state=&editor.search;
        let c=self.c;
        let mut bar=row().w_full().gap(px(5.)).min_w_0().flex_none();
        if state.catalog {
            bar=bar.child(button(outline(c).child(label(editor.source().name(),12.,570.,c.ink)).child(icon("ChevronDown",13.,c.muted)),
                "art-change-source",c,cx,|s,w,cx|s.pop(Menu::ArtSources,w,cx)));
        } else {
            let tight=self.width-self.tool_width()<684.;
            for (i,engine) in [Engine::Google,Engine::Bing,Engine::Naver].into_iter().enumerate() {
                let name=if tight {["G","B","N"][i]} else {engine.name()};
                let on=engine==state.engine;
                let item=label(name,12.,610.,if on {c.accent} else {c.muted})
                    .px(px(if tight {5.} else {8.})).py(px(6.)).rounded(px(6.)).when(on,|d|d.bg(rgb(c.tint)));
                bar=bar.child(button(item,("art-engine",i),c,cx,move |s,w,cx|{
                    let state=&mut s.work.tools.covers.search;
                    if state.engine!=engine {state.reset(w,cx);state.engine=engine;}
                }));
            }
        }
        bar=bar.child(outline(c).flex_1().min_w_0().h(px(32.)).child(editor.picker.clone()))
            .child(button(chip("Search","검색",c),"art-search-start",c,cx,|s,w,cx|s.begin_art_search(1,w,cx)));
        if !state.catalog {
            bar=bar.child(button(outline(c).child(label("브라우저",12.,580.,c.muted)),"art-web",c,cx,|s,_,cx|{
                let editor=&s.work.tools.covers;
                if s.automated {return;}
                let Some(term)=web::query(&editor.picker.read(cx).content) else {
                    s.message("검색어는 1~300자로 입력하세요.",cx);
                    return;
                };
                let page=if term==editor.search.query {editor.search.page.max(1)} else {1};
                cx.open_url(editor.search.engine.link(&term,page).as_str());
            }));
        }
        bar
    }

    pub(in crate::work::tools::covers) fn art_inputs(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let editor=&self.work.tools.covers;
        let state=&editor.search;
        let gallery=editor.current.as_ref().is_some_and(|b|matches!(Media::of(&b.path),Media::Comic|Media::Book));
        let wide=self.split_web();
        let mut tabs=row().w_full().flex_none().gap(px(5.)).h(px(39.)).px(px(9.)).border_b_1().border_color(rgb(c.line));
        for (i,name) in ["로컬 · 웹 이미지","표지 검색"].into_iter().enumerate() {
            let on=state.catalog==(i==1);
            let tab=label(name,12.,630.,if on {c.accent} else {c.muted}).px(px(9.)).py(px(6.)).rounded(px(6.)).when(on,|n|n.bg(rgb(c.tint)));
            tabs=tabs.child(button(tab,("art-tabs",i),c,cx,move |s,w,cx|{
                s.work.tools.covers.switch_search(i==1,w,cx);
                s.focus.focus(w,cx);
            }));
        }
        if gallery {
            tabs=tabs.child(button(chip("Image","내부 이미지",c),"tool-gallery",c,cx,|s,w,cx|s.tool_gallery(0,w,cx)));
        }
        tabs=tabs.child(grow());
        if !wide && !state.catalog {
            tabs=tabs.child(button(square("FolderOpen",c),"tool-pick",c,cx,Self::choose_tool_image))
                .child(button(square("ClipboardList",c),"tool-paste",c,cx,Self::tool_paste));
        }
        if state.page>0 && !state.busy {
            let n=state.page;
            if self.width-self.tool_width()>730. && !state.results.entries.is_empty() {
                tabs=tabs.child(line(crate::interface::translated!("{}개  {}",state.results.entries.len(),state.results.warning),11.5,520.,c.muted));
            }
            if n>1 {tabs=tabs.child(button(square("ChevronLeft",c),"art-prev",c,cx,move |s,w,cx|s.begin_art_search(n-1,w,cx)));}
            tabs=tabs.child(label(crate::interface::translated!("{}쪽", n),11.5,570.,c.muted));
            if state.results.next {tabs=tabs.child(button(square("ChevronRight",c),"art-next",c,cx,move |s,w,cx|s.begin_art_search(n+1,w,cx)));}
        }
        if state.page>0 {
            tabs=tabs.child(button(square("X",c),"art-close-search",c,cx,|s,w,cx|{
                s.work.tools.covers.search.reset(w,cx);
                s.focus.focus(w,cx);
            }));
        }
        let mut body=row().min_h_0().w_full().flex_1().overflow_hidden();
        if wide {
            let short=self.height<730. || self.work.tools.height>self.height-490.;
            let mut local=col().w(px(245.)).h_full().flex_none().items_center().justify_center().gap(px(8.)).bg(rgb(c.panel)).border_r_1().border_color(rgb(c.line));
            if !short {local=local.child(icon("UploadCloud",28.,c.accent)).child(label("이미지를 여기에 놓으세요",12.5,610.,c.ink));}
            local=local.child(row().gap(px(4.))
                .child(button(chip("FileImage","이미지 선택",c),"tool-pick",c,cx,Self::choose_tool_image))
                .child(button(outline(c).child(label("붙여넣기",12.,570.,c.ink)),"tool-paste",c,cx,Self::tool_paste)))
                .child(label("JPEG · PNG · WebP · GIF · BMP",11.,530.,c.muted));
            if let Some(zone)=&editor.transfer.zone {local=local.relative().child(zone.layer());}
            body=body.child(local);
        }
        body=body.child(col().h_full().flex_1().min_w_0().px(px(11.)).py(px(7.)).gap(px(6.))
            .child(self.art_search_bar(cx)).child(self.art_cards(cx)));
        super::super::panel::box_panel(c).w_full().flex_1().min_h_0().child(tabs).child(body)
    }
}
