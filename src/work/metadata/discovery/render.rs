use super::*;

impl Desk {
    pub(in crate::work::metadata) fn discovery_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata;
        let d=&state.explorer;
        match menu {
            Menu::MetaFilters=>return self.preference_dialog(cx),
            Menu::MetaSources=>return self.source_dialog(cx),
            Menu::MetaCover=>{
                let mut preview=center().w_full().h(px((self.height-150.).clamp(195.,627.)));
                if let Some((pic,_))=d.session.as_ref().and_then(|v|v.image.as_ref()) {
                    preview=preview.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain));
                }
                return col().w_full().child(button(preview,"back-detail",c,cx,|s,w,cx|{s.close_discovery(w,cx);}));
            }
            _=>(),
        }
        let media=self.metadata_active().map(Source::media).unwrap_or(Media::Comic);
        let source=self.provider_source(media);
        let heading=row().w_full().gap(px(7.)).flex_none()
            .child(button(outline(c).h(px(35.)).child(label(source.name(),13.,620.,c.ink)).child(icon("ChevronDown",14.,c.muted)),
                "api-source",c,cx,Self::choose_source))
            .child(outline(c).h(px(35.)).flex_1().min_w_0().child(state.query.clone()))
            .child(button(chip("Search","검색  S",c).h(px(35.)),"meta-query",c,cx,|s,w,cx|s.discover(1,false,w,cx)))
            .child(button(square("Settings",c),"meta-preferences",c,cx,Self::metadata_preferences));
        let mut height=(self.height-267.).min((self.height*0.9).max(780.)-212.).max(216.);
        let mut body=col().w_full().p(px(9.)).gap(px(10.)).child(heading);
        let session=d.session.as_ref();
        if let Some(v)=session {
            let (controls,extra)=self.assistance(v,cx);
            height=(height-extra).max(184.);
            body=body.child(controls);
        }
        let pending=state.lookup.pending && session.is_none_or(|v|!v.detail_pending && !v.assist.busy);
        let status=if pending {"검색 중…".into()} else if !state.lookup.error.is_empty() {state.lookup.error.clone()}
            else if let Some(v)=session {
                if v.results.items.is_empty() && v.results.received==0 && !v.results.errors.is_empty() {"검색원에 연결하지 못했습니다.".into()}
                else if v.results.items.is_empty() {"검색 결과가 없습니다.".into()}
                else if v.visible.is_empty() {"모든 결과가 제외되었습니다.".into()}
                else {String::new()}
            } else {"검색어를 입력하세요.".into()};
        let mut list=col().id("meta-results").w_full().flex_1().min_h_0().overflow_y_scroll();
        let mut left=col().h_full().w(px(((self.width-86.).min(1135.)*0.395).max(290.))).flex_none()
            .border_1().border_color(rgb(c.line)).rounded(px(9.)).overflow_hidden();
        let right=col().min_w_0().flex_1().h_full().rounded(px(9.)).border_1().border_color(rgb(c.line)).overflow_hidden();
        let mut preview=center().size_full().child(label("결과를 선택하세요.",13.,540.,c.muted));
        if let Some(v)=session {
            let total=v.results.items.len();
            let excluded=total-v.visible.len();
            let mut summary=crate::interface::translated!("검색 결과  {}",v.visible.len());
            if excluded>0 {summary+=&crate::interface::translated!("   ·   제외 {}", excluded);}
            if v.source==Provider::Unified {summary+=&crate::interface::translated!("   ·   {}곳 응답",v.results.received);}
            left=left.child(row().h(px(36.)).w_full().flex_none().bg(rgb(c.soft)).px(px(10.)).child(line(summary,12.,630.,c.muted)));
            list=list.track_scroll(&v.scroll).p(px(9.)).gap(px(8.)).bg(rgb(c.panel))
                .on_scroll(cx.listener(|s,_,w,cx|s.discover_images(w,cx)));
            for (j,&i) in v.visible.iter().enumerate() {
                let hit=&v.results.items[i];
                let selected=j==v.selected;
                let sub=["writer","publisher","_name"].into_iter().map(|k|get(&hit.fields,k))
                    .filter(|v|!v.is_empty()).collect::<Vec<_>>().join("  ·  ");
                let mut image=center().w(px(57.)).h(px(86.)).rounded(px(5.)).overflow_hidden().flex_none().bg(rgb(c.soft));
                let cover=if selected {v.image.as_ref().map(|(pic,_)|pic)} else {None}
                    .or_else(||v.thumbs.images.get(&i).and_then(Option::as_ref));
                if let Some(pic)=cover {image=image.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain));}
                else {image=image.child(icon("BookOpen",22.,c.muted));}
                let node=row().w_full().h(px(108.)).flex_none().rounded(px(10.)).gap(px(13.)).p(px(10.)).border_1()
                    .border_color(rgb(if selected {c.accent} else {c.line})).bg(rgb(if selected {c.tint} else {c.card}))
                    .child(image).child(col().flex_1().min_w_0().gap(px(6.))
                        .child(line(hit.title.clone(),14.,660.,if selected {c.accent} else {c.ink}))
                        .child(line(sub,12.,500.,c.muted))
                        .child(line(hit.provider.name(),11.5,610.,c.muted)));
                list=list.child(button(node,("api-hit",i),c,cx,move |s,w,cx|{
                    s.focus.focus(w,cx);
                    s.inspect_hit(j,w,cx);
                }));
            }
            if let Some(hit)=v.hit() {preview=self.hit_card(v,hit,cx);}
        }
        if !status.is_empty() {list=list.child(label(status,13.,540.,c.muted).whitespace_normal().p(px(12.)));}
        if let Some(v)=session {
            for (p,message) in &v.results.errors {
                list=list.child(label(format!("{} · {message}",p.name()),11.5,550.,c.muted).whitespace_normal().px(px(10.)).py(px(6.)));
            }
        }
        let mut pages=center().w_full().h(px(42.)).flex_none().gap(px(10.)).border_t_1().border_color(rgb(c.line));
        let page=session.map_or(1,|s|s.page);
        for j in 0usize..2 {
            if j==1 {pages=pages.child(label(crate::interface::translated!("{} 쪽", page),12.,590.,c.ink));}
            let node=square(if j==0 {"ChevronLeft"} else {"ChevronRight"},c);
            if !pending && (j==0 && page>1 || j==1 && session.is_some_and(|s|s.results.next)) {
                pages=pages.child(button(node,("api-page",j),c,cx,move |s,w,cx|s.hit_page(j==1,w,cx)));
            } else {pages=pages.child(node.opacity(0.32));}
        }
        body=body.child(row().w_full().h(px(height)).flex_none().gap(px(11.)).child(left.child(list).child(pages)).child(right.child(preview)));
        let mut footer=row().gap(px(8.)).w_full().child(icon("Keyboard",15.,c.muted))
            .child(line("↑ ↓  결과 이동     S  검색     C  일괄 편집란에 불러오기",12.,540.,c.muted).flex_1())
            .child(button(outline(c).child(label("닫기",12.,590.,c.muted)),"query-close",c,cx,|s,w,cx|{s.close_discovery(w,cx);}));
        if self.metadata_active().is_some_and(covers::editable) {
            let cover=outline(c).child(icon("Image",14.,c.accent)).child(label("표지 사용  X",12.,620.,c.accent));
            if self.can_pick_image() {
                footer=footer.child(button(cover,"query-image",c,cx,Self::pick_image));
            } else {footer=footer.child(cover.opacity(0.42));}
        }
        let pick=chip("Check","선택  C",c);
        if !state.lookup.pending && !d.saving && session.is_some_and(|v|v.hit().is_some()) {
            footer=footer.child(button(pick,"query-apply",c,cx,Self::select_hit));
        } else {footer=footer.child(pick.opacity(0.42));}
        body.child(footer)
    }

    fn hit_card(&self,v:&Session,hit:&Hit,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.metadata.explorer;
        let mut detail=col().w_full().p(px(15.)).gap(px(13.));
        let mut top=row().items_start().w_full().gap(px(15.));
        let local=v.current().and_then(|i|v.thumbs.images.get(&i)).and_then(Option::as_ref);
        if !hit.covers.is_empty() || local.is_some() {
            let cover=center().w(px(145.)).h(px(204.)).flex_none().bg(rgb(c.soft)).rounded(px(7.)).overflow_hidden();
            if let Some((picture,_))=&v.image {
                top=top.child(button(cover.child(img(picture.clone()).size_full().object_fit(ObjectFit::Contain)),
                    "preview-api-image",c,cx,|s,w,cx|s.pop(Menu::MetaCover,w,cx)));
            } else if let Some(pic)=local {
                top=top.child(cover.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain)));
            } else {top=top.child(cover.child(label(if v.image_pending {"표지 불러오는 중…"} else {"표지 없음"},12.,550.,c.muted)));}
        }
        let mut info=col().flex_1().min_w_0().gap(px(8.))
            .child(label(hit.title.clone(),17.,710.,c.ink).whitespace_normal())
            .child(row().w_full().gap(px(7.)).child(label(hit.provider.name(),12.,640.,c.accent))
                .when(!hit.score.is_empty(),|n|n.child(icon("Star",13.,c.gold)).child(label(hit.score.clone(),12.,590.,c.ink)))
                .when(v.detail_pending,|n|n.child(label("상세 정보 확인 중…",11.5,550.,c.muted))));
        if !v.notice.is_empty() {info=info.child(label(v.notice.clone(),12.,590.,c.muted).whitespace_normal());}
        for k in v.media.keys().filter(|k|!matches!(*k,"title"|"summary"|"genre"|"tags"|"web"|"rating")) {
            let value=get(&hit.fields,k);
            if !value.is_empty() {
                info=info.child(row().items_start().w_full().gap(px(7.))
                    .child(line(v.media.label(k),12.,590.,c.muted).w(px(96.)).flex_none())
                    .child(label(value.to_owned(),12.5,530.,c.ink).whitespace_normal().flex_1().min_w_0()));
            }
        }
        if !hit.link.is_empty() {
            let link=hit.link.clone();
            info=info.child(row().child(button(chip("BookOpen","원문 보기",c),"api-view",c,cx,move |_,_,cx|cx.open_url(&link))));
        }
        detail=detail.child(top.child(info));
        let tags=hit.tags();
        if !tags.is_empty() {
            let mut group=row().w_full().gap(px(5.)).flex_wrap();
            for (i,tag) in tags.into_iter().enumerate() {
                let excluded=d.policy.filter(v.media).excluded(2,&tag);
                let node=outline(c).gap(px(4.)).max_w(px(250.)).h(px(26.)).when(!excluded,|e|e.bg(rgb(c.tint)))
                    .child(icon(if excluded {"Minus"} else {"Check"},12.,if excluded {c.muted} else {c.accent}))
                    .child(line(tag.clone(),12.,580.,if excluded {c.muted} else {c.accent}));
                if v.source!=Provider::Library {
                    group=group.child(button(node,("api-tag",i),c,cx,move |s,w,cx|s.toggle_tag(&tag,w,cx)));
                } else {group=group.child(label(tag,12.,580.,c.accent));}
            }
            detail=detail.child(hairline(c.line)).child(row().gap(px(7.)).child(icon("Tags",15.,c.muted))
                .child(label("장르 · 태그",13.,650.,c.ink))
                .when(v.source!=Provider::Library,|n|n.child(line("적용할 태그를 선택하세요.",12.,530.,c.muted)))).child(group);
        }
        let text=get(&hit.fields,"summary");
        detail=detail.child(hairline(c.line)).child(row().gap(px(6.)).child(icon("BookOpenText",15.,c.muted))
            .child(label("줄거리",13.,650.,c.ink))).child(label(if text.is_empty() {"줄거리가 없습니다."} else {text}.to_owned(),
                13.,510.,if text.is_empty() {c.muted} else {c.ink}).line_height(px(22.)).whitespace_normal());
        col().size_full().child(col().id("api-preview").track_scroll(&v.card).size_full().overflow_y_scroll().child(detail))
    }
}
