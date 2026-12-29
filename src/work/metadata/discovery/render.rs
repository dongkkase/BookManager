use super::*;
use crate::style::mix;
use super::super::layout::{action, Layout, Tone};

pub(super) fn score_star(size: f32, color: u32) -> Div {
    div().size(px(size)).flex_none().child(canvas(|_,_,_|(), move |bounds,_,w,_| {
        let mut shape = PathBuilder::fill();
        for i in 0..10 {
            let angle = (i as f32 * 0.2 - 0.5) * std::f32::consts::PI;
            let radius = size * if i % 2 == 0 { 0.5 } else { 0.266 };
            let p = bounds.center() + point(px(angle.cos() * radius),px(angle.sin() * radius));
            if i == 0 { shape.move_to(p); } else { shape.line_to(p); }
        }
        shape.close();
        if let Ok(path) = shape.build() { w.paint_path(path, rgb(color)); }
    }).size_full())
}

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub width: f32,
    pub height: f32,
    pub results: f32,
    pub narrow: bool,
    small: bool,
}

impl Geometry {
    fn new(width: f32, height: f32, size: Option<(f32,f32)>) -> Self {
        let max_width = (width - 20.).max(1.);
        let max_height = (height - 20.).max(1.);
        let (x, y) = size.unwrap_or((1200., height * 0.90));
        let width = x.max(1200.).min(max_width);
        let height = y.max(780.).min(max_height);
        let inner = (width - 2.).max(1.);
        let small = inner <= 690.;
        let results = if small { inner * 0.42 } else { (inner * 0.395).max(290.) };
        Self { width, height, results, narrow: inner <= 910., small }
    }
}

impl Desk {
    pub(crate) fn discovery_present(&self) -> bool {
        matches!(self.menu, Menu::MetaSearch | Menu::MetaCover)
            || matches!(self.menu, Menu::MetaSources | Menu::MetaFilters) && self.work.metadata.explorer.session.is_some()
    }

    pub(crate) fn metadata_results_scroll(&self, preview: bool) -> ScrollHandle {
        self.work.metadata.explorer.session.as_ref().map(|v| if preview { &v.card } else { &v.scroll })
            .cloned().unwrap_or_default()
    }

    pub(crate) fn resize_metadata_results(&mut self, width: f32, height: f32) {
        let size = Geometry::new(self.width, self.height, Some((width,height)));
        self.work.metadata.explorer.size = Some((size.width,size.height));
    }

    pub(crate) fn metadata_results_window(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let active = self.menu == Menu::MetaSearch;
        let geo = Geometry::new(self.width, self.height, self.work.metadata.explorer.size);
        let dialog = if active {
            let panel = self.controls(keyboard::Area::Options, |s| s.result_search_dialog(geo,w,cx));
            self.keys.wrap_dialog(panel)
        } else { keyboard::passive(|| self.result_search_dialog(geo,w,cx)) };
        let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
        let opacity = self.work.metadata.explorer.backdrop.ease_out(true, 240., reduced, w);
        let mut tint = c.scrim();
        tint.a *= opacity;
        let background = div().absolute().inset_0().size_full()
            .child(crate::style::backdrop(tint, 10. * opacity))
            .on_mouse_down(MouseButton::Left, cx.listener(|s,_,w,cx| {
                if s.menu == Menu::MetaSearch { s.close_discovery(w,cx); }
                cx.stop_propagation();
            }));
        let layer = center().absolute().inset_0().size_full().occlude()
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_drag))
            .child(background).child(dialog);
        match self.menu {
            Menu::MetaSources => layer.child(self.metadata_select_window(w,cx)),
            Menu::MetaFilters => layer.child(self.metadata_filter_window(cx)),
            _ => layer,
        }
    }

    fn result_search_dialog(&self, geo: Geometry, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let d = &state.explorer;
        let session = d.session.as_ref();
        let pending = state.lookup.pending && session.is_none_or(|v| !v.detail_pending && !v.assist.busy);
        let status = if pending { interface::tr("검색 중...").to_owned() }
            else if !state.lookup.error.is_empty() { search_error(&state.lookup.error) }
            else if let Some(v) = session {
                if v.results.items.is_empty() && v.results.received == 0 && !v.results.errors.is_empty() {
                    if let [(source,error)] = v.results.errors.as_slice() {
                        format!("{} · {}",source.display_name(),search_error(error))
                    } else { interface::tr("모든 API 검색에 실패했습니다.").to_owned() }
                } else if v.results.items.is_empty() { interface::tr("검색 결과가 없습니다.").to_owned() }
                else if v.visible.is_empty() { interface::tr("모든 결과가 제외되었습니다.").to_owned() }
                else { String::new() }
            } else { interface::tr("검색어를 입력하세요.").to_owned() };
        let mut dialog = col().relative().w(px(geo.width)).h(px(geo.height)).flex_none()
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).rounded(px(17.))
            .shadow(c.floating_shadow()).overflow_hidden().occlude()
            .child(self.result_search_header(geo, pending, w, cx));
        if let Some(v) = session {
            let (node, extra) = self.assistance(v,cx);
            if extra > 0. {
                dialog = dialog.child(col().w_full().flex_none().px(px(18.)).py(px(8.)).max_h(px(geo.height * 0.32))
                    .border_b_1().border_color(rgb(c.line)).id("api-assistance").overflow_y_scroll().child(node));
            }
        }
        let list = self.search_result_list(geo,pending,status,cx);
        let preview = if let Some(v) = session && let Some(hit) = v.hit() {
            self.hit_card(geo,v,hit,w,cx)
        } else { center().size_full().child(label("결과를 선택하세요.",13.,500.,c.muted)) };
        let content = row().w_full().flex_1().min_h_0().overflow_hidden().items_start()
            .child(list).child(col().flex_1().h_full().child(preview));
        let grip = center().absolute().right_0().bottom_0().size(px(15.)).cursor(CursorStyle::ResizeUpLeftDownRight)
            .child(icon("GripVertical",10.,c.muted))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s,e:&MouseDownEvent,_,cx| {
                s.drag = Some(Drag::SearchResultsSize(e.position.x.into(),e.position.y.into(),geo.width,geo.height));
                cx.stop_propagation();
            }));
        dialog.child(content).child(self.result_search_footer(geo,cx)).child(grip)
    }

    fn result_search_header(&self, geo: Geometry, pending: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = Layout::new(self);
        let state = &self.work.metadata;
        let session = state.explorer.session.as_ref();
        let source = session.map_or_else(|| self.provider_source(self.metadata_active().map_or(Media::Comic, Source::media)),|v|v.choice);
        let margin = if geo.narrow { 12. } else { 22. };
        let gap = if geo.small { 4. } else { 10. };
        let mut heading = row().w_full().gap(px(15.)).pl(px(margin)).pr(px(if geo.narrow { 12. } else { 20. }))
            .py(px(if geo.narrow { 8. } else { 15. })).border_b_1().border_color(rgb(c.line))
            .child(label("메타데이터 검색",16.,interface::list_weight(700.),c.ink).flex_none());
        if let Some(v) = session {
            let errors = v.results.errors.iter().filter(|_|v.results.received>0 || v.results.errors.len()>1)
                .map(|(source,error)| format!("{} · {}", source.display_name(),search_error(error))).collect::<Vec<_>>().join("\n");
            let message = if !v.assist.status.is_empty() { &v.assist.status } else { &errors };
            if !message.is_empty() {
                let note=line(message.lines().next().unwrap_or_default().to_owned(),12.,500.,c.danger).flex_1().min_w_0();
                heading = heading.child(explain(note.id("metadata-search-errors"),message.clone(),c));
            }
        }
        let close = center().size(px(34.)).flex_none().rounded(px(8.)).group("meta-close")
            .child(icon("X",17.,c.muted).group_hover("meta-close", move |n| n.text_color(rgb(c.accent))));
        heading = heading.child(grow()).child(click(close,"query-close-top",cx,|s,w,cx| {s.close_discovery(w,cx);}).hover(move |n|n.bg(rgb(c.tint))));
        let mut bar = row().w_full().gap(px(gap));
        if !geo.narrow { bar = bar.child(label("검색 소스",13.,interface::list_weight(640.),c.ink).flex_none().mr(px(3.))); }
        let width = if geo.small { ((geo.width - 26.) * 0.24).clamp(90.,130.) } else if geo.narrow { 130. } else { 146. };
        let selector = row().w(px(width)).flex_none().h(px(interface::row_height(32.))).gap(px(4.)).pl(px(11.)).pr(px(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(8.))
            .child(line(source.display_name(),13.,460.,c.ink).min_w_0().flex_1()).child(icon("ChevronDown",14.,c.ink));
        let input = &state.query;
        let settings = center().size(px(24.)).flex_none().rounded(px(6.)).group("result-settings")
            .child(icon("Settings",15.,c.muted).group_hover("result-settings",move |n|n.text_color(rgb(c.accent))));
        let field = row().relative().flex_1().min_w_0().h(px(interface::row_height(34.))).gap(px(12.)).pl(px(12.)).pr(px(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(8.))
            .when(input.focus_handle(cx).is_focused(w), |n| n.shadow(vec![
                crate::style::outline_ring(c.accent,4.), crate::style::outline_ring(c.soft,2.)
            ]))
            .child(icon("Search",16.,c.muted)).child(div().flex_1().min_w_0().child(input.clone()))
            .when_some(self.title_choices(cx), |field,options|field.child(gpui::deferred(options)))
            .child(explain(click(settings,"meta-preferences",cx,Self::metadata_preferences)
                .hover(move |n|n.bg(rgb(c.tint))),"메타데이터 검색 설정",c));
        let search = action(layout,c,Tone::Primary,"","검색","S").px(px(if geo.small {8.}else{10.}));
        let enabled = !pending && !input.read(cx).content.trim().is_empty();
        bar = bar.child(button(selector,"api-source",c,cx,Self::choose_source)).child(field)
            .child(if enabled { click(search,"meta-query",cx,|s,w,cx|s.discover(1,false,w,cx))
                .hover(move|n|n.bg(rgb(mix(c.accent,c.ink,0.14)))) }
                else { search.opacity(0.45).id("meta-query") });
        let target=shell::BarButton::Context(Menu::MetaSearch,"identify",0);
        let progress=self.bar_hover.amount(target);
        let ink=mix(c.ink,c.accent,progress);
        let identify = center().h(px(layout.action())).flex_none().gap(px(6.)).rounded(px(8.)).border_1()
            .px(px(if geo.small {8.}else{10.})).border_color(rgb(c.line)).bg(rgb(mix(c.card,c.tint,progress)))
            .child(icon("Sparkles",15.,ink)).child(label("AI 원제 찾기",12.5,560.,ink));
        let identify = if pending || self.metadata_active().is_none() || session.is_some_and(|v| v.assist.busy) { identify.opacity(0.45).id("identify-local") }
            else { explain(self.bar_button(click(identify,"identify-local",cx,Self::find_cover_title),target,cx),state.explorer.titles.tip(),c) };
        let mut controls = col().w_full().bg(rgb(c.soft)).px(px(margin)).gap(px(gap))
            .py(px(if geo.narrow { 9. } else { 14. })).border_b_1().border_color(rgb(c.line));
        controls = if geo.small { controls.child(bar).child(identify.w_full()) } else { controls.child(bar.child(identify)) };
        col().w_full().flex_none().child(heading).child(controls)
    }

    fn search_result_list(&self, geo: Geometry, pending: bool, status: String, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let session = state.explorer.session.as_ref();
        let count = session.map_or(0, |v| v.visible.len());
        let mut summary = row().w_full().flex_none().px(px(18.)).h(px(interface::row_height(44.)))
            .bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line)).gap(px(8.))
            .child(label("검색 결과",13.,interface::list_weight(670.),c.ink))
            .child(label(interface::translated!("{}건",number(count)),11.5,interface::list_weight(650.),c.accent)
                .rounded(px(5.)).bg(rgb(c.tint)).px(px(7.)).py(px(3.)));
        if let Some(v) = session {
            let hidden = v.results.items.len() - count;
            if hidden > 0 {
                summary = summary.child(line(interface::translated!("숨김 {}건", number(hidden)),11.5,520.,c.muted));
            }
            if !geo.small { summary = summary.child(grow()).child(line(v.source.display_name(),11.5,550.,c.muted).min_w_0()); }
        }
        let mut list = col().id("meta-results").size_full().overflow_y_scroll()
            .pl(px(9.)).pr(px(19.)).py(px(9.)).gap(px(8.)).bg(rgb(c.panel))
            .on_scroll(cx.listener(|s,_,w,cx|s.discover_images(w,cx)));
        if let Some(v) = session {
            for (j,&i) in v.visible.iter().enumerate() {
                let hit = &v.results.items[i];
                let selected = j == v.selected;
                let ink = if selected { c.accent } else { c.ink };
                let mut image = center().w(px(57.)).h(px(86.)).rounded(px(5.)).flex_none().overflow_hidden()
                    .bg(rgb(c.soft)).shadow(shadow(0x142a4520, 2., 7.));
                let cover = v.image.as_ref().filter(|_|selected).map(|p|&p.0)
                    .or_else(||v.thumbs.images.get(&i).and_then(Option::as_ref));
                image = if let Some(pic) = cover { image.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain)) }
                    else { image.child(self.file_art(57.,86.,false).bg(rgb(c.soft)).border_color(rgba(0))) };
                let source = label(hit.provider.display_name(),11.,interface::list_weight(600.),if selected { c.accent } else { c.muted })
                    .px(px(7.)).py(px(3.)).rounded(px(5.)).bg(rgb(if selected { c.tint } else { c.soft }));
                let score = if hit.score.is_empty() { "-" } else { &hit.score };
                let top = row().w_full().gap(px(4.)).child(source).child(grow())
                    .child(score_star(12.,c.gold)).child(label(score.to_owned(),12.,570.,c.gold));
                let author=get(&hit.fields,"writer");
                let artist=get(&hit.fields,"penciller");
                let creators=match (author,artist) {
                    ("",_)=>artist.to_owned(),
                    (_,"")=>author.to_owned(),
                    _ if artist==author=>author.to_owned(),
                    _=>format!("{author}, {artist}"),
                };
                let sub = [creators.as_str(),get(&hit.fields,"publisher")].into_iter()
                    .map(|value| if value.is_empty() { "-" } else { value }).collect::<Vec<_>>().join("   ·   ");
                let text = col().flex_1().min_w_0().gap(px(5.)).child(top)
                    .child(line(hit.title.clone(),13.,interface::list_weight(680.),ink)).child(line(sub,11.5,480.,c.muted));
                let node = row().w_full().h(px(interface::row_height(108.))).flex_none().gap(px(13.)).p(px(10.))
                    .rounded(px(10.)).border_1().border_color(rgb(if selected { c.accent } else { c.line }))
                    .bg(rgb(if selected { mix(c.card,c.tint,0.56) } else { c.card }))
                    .when(!selected,|n|n.shadow(c.card_shadow())).child(image).child(text);
                let id = ("api-hit",i);
                if selected {
                    list = list.child(click(node,id,cx,move |s,w,cx| s.inspect_hit(j,w,cx)));
                } else {
                    list = list.child(node.id(id).cursor_pointer().hover(move |n| n.border_color(rgb(c.edge)))
                        .on_click(cx.listener(move |s,_,w,cx| {
                            s.inspect_hit(j,w,cx);
                            cx.on_next_frame(w,move|s,w,cx| {
                                if s.menu == Menu::MetaSearch { s.focus_popup_option(id,w,cx); }
                            });
                        })));
                }
            }
        }
        if !status.is_empty() {
            let failed=session.is_some_and(|v|v.results.received==0 && !v.results.errors.is_empty());
            let error = !state.lookup.error.is_empty() || failed;
            let ink = if error { c.danger } else { c.muted };
            let empty = !error && !pending && session.is_some_and(|v| v.visible.is_empty());
            let message = col().w_full().flex_1().items_center().justify_center().gap(px(13.)).p(px(16.))
                .when(empty, |node| node.child(icon("SearchX", 33., ink)))
                .child(label(status,12.,500.,ink).w_full().whitespace_normal().text_center());
            list = list.child(message);
            if failed && let Some(v)=session
                && let Some(url)=api::search_url(v.source,&v.term,v.page,&state.explorer.policy) {
                let site=action(Layout::new(self),c,Tone::Neutral,"ArrowUpRight","사이트에서 검색","");
                list=list.child(center().w_full().child(button(site,"api-open-search",c,cx,move |_,_,cx|cx.open_url(&url))));
            }
        }
        let scroll = self.metadata_results_scroll(false);
        let panel = self.scroll_region(list,&scroll,17,cx);
        let mut pages = row().w_full().h(px(interface::row_height(47.))).flex_none().gap(px(8.))
            .border_t_1().border_color(rgb(c.line)).px(px(if geo.small { 5. } else { 14. }));
        let page = session.map_or(1,|v|v.page);
        for (index, next) in [false,true].into_iter().enumerate() {
            if next {
                pages = pages.child(grow()).child(line(interface::translated!("{} 페이지",number(page)),12.,570.,c.ink).min_w_0()).child(grow());
            }
            let node = center().h(px(interface::row_height(30.))).flex_none().px(px(if geo.narrow { 6. } else { 12. }))
                .gap(px(6.)).rounded(px(8.)).border_1().border_color(rgb(c.line))
                .when(!next,|n|n.child(icon("ChevronLeft",14.,c.muted))).child(label(if next { "다음" } else { "이전" },12.,520.,c.ink))
                .when(next,|n|n.child(icon("ChevronRight",14.,c.muted)));
            if !pending && if next { session.is_some_and(|v| v.results.next) } else { page > 1 } {
                pages = pages.child(click(node,("api-page",index),cx,move |s,w,cx|s.hit_page(next,w,cx))
                    .hover(move|n|n.bg(rgb(mix(c.card,0,0.07)))));
            } else { pages = pages.child(node.opacity(0.48)); }
        }
        col().w(px(geo.results)).flex_none().h_full().border_r_1().border_color(rgb(c.line))
            .child(summary).child(panel).child(pages)
    }

    fn result_search_footer(&self, geo: Geometry, cx: &Context<Self>) -> Div {
        let c = self.c;
        let layout = Layout::new(self);
        let state = &self.work.metadata;
        let d = &state.explorer;
        let mut footer = row().w_full().flex_none().gap(px(8.)).border_t_1().border_color(rgb(c.line)).px(px(20.)).py(px(12.));
        if !geo.small {
            let hint = row().gap(px(8.)).min_w_0().child(icon("Keyboard",15.,c.muted))
                .child(line("↑ ↓ 결과 이동 · 선택한 정보는 일괄 편집에만 채웁니다.",12.,500.,c.muted).min_w_0());
            footer = footer.child(explain(hint.id("api-cache"),"검색 결과와 표지는 앱 실행 중 최대 1시간 동안 캐시에 보관합니다.",c));
        }
        footer = footer.child(grow()).child(click(action(layout,c,Tone::Neutral,"","닫기",""),"query-close",cx,
            |s,w,cx| { s.close_discovery(w,cx); }).hover(move|n|n.bg(rgb(mix(c.card,0,0.07)))));
        if self.metadata_active().is_some_and(covers::editable) {
            let cover = action(layout,c,Tone::Neutral,"Image","표지 사용","X");
            if self.can_pick_image() { footer = footer.child(click(cover,"query-image",cx,Self::pick_image)
                .hover(move|n|n.bg(rgb(mix(c.card,0,0.07))))); }
            else { footer = footer.child(cover.opacity(0.48)); }
        }
        let pick = action(layout,c,Tone::Primary,"Check","선택","C").min_w(px(102.));
        if self.metadata_active().is_some() && !state.lookup.pending && !d.saving && d.session.as_ref().is_some_and(|v|v.hit().is_some()) {
            footer.child(click(pick,"query-apply",cx,Self::select_hit)
                .hover(move|n|n.bg(rgb(mix(c.accent,0,0.07)))))
        } else { footer.child(pick.opacity(0.48)) }
    }
}
