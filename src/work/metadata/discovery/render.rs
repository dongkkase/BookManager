use super::*;
use crate::style::{mix, text_style, Passage};
use super::super::layout::{button_line, button_size, dialog_caption, shortcut, shortcut_line, Layout};

pub(super) fn fit_cover(picture: &Picture, width: f32, height: f32) -> (f32, f32) {
    let size = picture.size(0);
    let aspect = size.width.0.max(1) as f32 / size.height.0.max(1) as f32;
    (width.min(height * aspect), height.min(width / aspect))
}

pub(super) fn action_height() -> f32 { (2. * interface::size(14.)).max(34.) }

fn action(c: Colors, primary: bool, symbol: &'static str, title: &'static str, key: &str, weight: f32, w: &Window) -> Div {
    let (ink, bg, edge) = if primary { (c.button, c.accent, c.accent) } else { (c.ink, c.card, c.line) };
    center().h(px(action_height())).flex_none().gap(px(6.)).rounded(px(8.)).border_1()
        .px(px(12.)).border_color(rgb(edge)).bg(rgb(bg))
        .when(!symbol.is_empty(), |n| n.child(icon(symbol, 15., ink)))
        .child(style::shaped_caption(button_line(title, weight, ink, w), (button_size() * 1.28).max(14.)))
        .when(!key.is_empty(), |n| n.child(shortcut(shortcut_line(key, weight, ink, w), ink, bg, true)))
}

fn source_height() -> f32 { (interface::size(11.) + 10.).max(21.) }

fn result_count(count: usize) -> String {
    match (interface::current(), count) {
        (1, 1) => "1 item".to_owned(),
        (1, _) => format!("{} items", number(count)),
        _ => interface::translated!("{}건", number(count)),
    }
}

pub(super) fn result_status(session: Option<&Session>, pending: bool, error: &str) -> String {
    if pending { return interface::tr("검색 중...").to_owned(); }
    if !error.is_empty() {
        return if error.ends_with("에 필요한 API 키를 설정하세요.") {
            interface::tr("환경설정에서 API 키를 입력해주세요.").to_owned()
        } else if error == "사용 가능한 검색원이 없습니다. 설정에서 검색원과 인증 정보를 확인하세요." {
            interface::tr("사용 가능한 검색 API가 없습니다. 설정에서 소스 활성화 상태와 필요한 API 키를 확인하세요.").to_owned()
        } else { search_error(error) };
    }
    let Some(v) = session else { return interface::tr("검색어를 입력하세요.").to_owned(); };
    if !v.visible.is_empty() { return String::new(); }
    if !v.results.items.is_empty() {
        return interface::tr("설정한 조건으로 이 페이지의 결과가 모두 숨겨졌습니다.").to_owned();
    }
    if v.results.received == 0 && let Some((_, reason)) = v.results.errors.first() {
        // Unified search can have just one enabled provider.
        if v.source == Provider::Unified { return interface::tr("모든 API 검색에 실패했습니다.").to_owned(); }
        return search_error(reason);
    }
    ["검색 결과가 없습니다.", "No search results.", "検索結果がありません。"][interface::current()].to_owned()
}

impl Session {
    fn failure_details(&self) -> String {
        self.results.errors.iter().map(|(source, error)| {
            format!("{}: {}", interface::tr(source.display_name()), search_error(error))
        }).collect::<Vec<_>>().join("\n")
    }
}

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
        let active = matches!(self.menu, Menu::MetaSearch | Menu::MetaSources);
        let mut geo = Geometry::new(self.width, self.height, self.work.metadata.explorer.size);
        let reduced = cx.global::<crate::settings::Motion>().reduced(cx);
        let entrance = self.work.metadata.explorer.entrance.metadata_search(reduced, w);
        let scale = 0.985 + 0.015 * entrance;
        geo.width *= scale;
        geo.height *= scale;
        geo.results *= scale;
        self.work.metadata.explorer.titles.highlight(reduced, w);
        if let Some(session) = &mut self.work.metadata.explorer.session {
            let selected = session.current();
            session.highlights.resize_with(session.results.items.len(), style::SelectionHighlight::default);
            for (i, item) in session.highlights.iter_mut().enumerate() {
                item.update(selected == Some(i), reduced, w);
            }
        }
        let dialog = if active {
            let focused = self.result_option_index("api-hit", w);
            let panel = self.controls(keyboard::Area::Options, |s| s.result_search_dialog(geo,focused,w,cx));
            self.keys.wrap_dialog(panel)
        } else { keyboard::passive(|| self.result_search_dialog(geo,None,w,cx)) };
        let dialog = dialog.top(px(14. * (1. - entrance))).opacity(entrance);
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
            Menu::MetaSources | Menu::MetaSearch => layer.children(self.metadata_dropdown_view(w, cx)),
            Menu::MetaFilters => layer.child(self.metadata_filter_window(w, cx)),
            _ => layer,
        }
    }

    fn result_search_dialog(&self, geo: Geometry, focused: Option<usize>, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let d = &state.explorer;
        let session = d.session.as_ref();
        let pending = state.lookup.pending && session.is_none_or(|v| !v.detail_pending && v.assist.running.is_none());
        let status = result_status(session, pending, &state.lookup.error);
        let mut shadows = c.floating_shadow();
        if self.menu == Menu::MetaSearch && self.keys.dialog_focused(w) && w.last_input_was_keyboard() {
            shadows.push(crate::style::outline_ring(c.accent, 2.));
        }
        let mut dialog = col().relative().w(px(geo.width)).h(px(geo.height)).flex_none()
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).rounded(px(17.))
            .shadow(shadows).overflow_hidden().occlude()
            .child(self.result_search_header(geo, pending, w, cx));
        if let Some(v) = session && v.assist.running.is_some() {
            dialog = dialog.child(col().w_full().flex_none().px(px(18.)).py(px(8.))
                .border_b_1().border_color(rgb(c.line)).child(self.assistance(v,cx)));
        }
        let list = self.search_result_list(geo,focused,pending,status,w,cx);
        let preview = if let Some(v) = session && let Some(hit) = v.hit() {
            self.hit_card(geo,v,hit,w,cx)
        } else {
            let caption = Lettering::workspace(12., 400., c.muted)
                .centered_lines(interface::tr("결과를 선택하세요."), geo.width - geo.results - 80., w);
            center().size_full().child(caption)
        };
        let content = row().w_full().flex_1().min_h_0().overflow_hidden().items_start()
            .child(list).child(col().flex_1().h_full().child(preview));
        let grip = center().absolute().right_0().bottom_0().size(px(15.)).cursor(CursorStyle::ResizeUpLeftDownRight)
            .child(icon("GripVertical",10.,c.muted))
            .on_mouse_down(MouseButton::Left, cx.listener(move |s,e:&MouseDownEvent,_,cx| {
                s.drag = Some(Drag::SearchResultsSize(e.position.x.into(),e.position.y.into(),geo.width,geo.height));
                cx.stop_propagation();
            }));
        dialog.child(content).child(self.result_search_footer(geo,w,cx)).child(grip)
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
            .child(label(super::super::panel::search_heading().to_owned(),17.,interface::list_weight(700.),c.ink)
                .line_height(px((interface::size(12.) * 2.7).max(34.))).flex_none());
        heading = heading.child(grow());
        if let Some(v) = session {
            let mut message = if v.assist.running.is_none() { v.assist.status.clone() } else { String::new() };
            if !state.explorer.cache_error.is_empty() {
                if !message.is_empty() { message.push('\n'); }
                message.push_str(&state.explorer.cache_error);
            }
            let failures = v.failure_details();
            if v.results.received > 0 && !failures.is_empty() {
                let sources = v.results.errors.iter().map(|(source, _)| interface::tr(source.display_name()))
                    .collect::<Vec<_>>().join(", ");
                if !message.is_empty() { message.push('\n'); }
                message.push_str(&interface::format("일부 API 검색에 실패했습니다: {}", &[&sources]));
            }
            if !message.is_empty() {
                let body = text_style(12., 550., c.danger).whitespace_normal().w_full()
                    .line_height(px(interface::size(12.) * 1.35));
                let note = div().min_w_0().max_h(px((interface::size(12.) * 2.7).max(34.)))
                    .child(self.selectable(body, Passage::SearchNotice, 0, message, cx));
                let content = keyboard::focusable(note, "metadata-search-errors", cx)
                    .overflow_y_scroll().smooth_scroll(&v.notice_scroll);
                let alert = row().min_w_0().min_h(px(30.)).px(px(10.)).gap(px(7.)).rounded(px(8.))
                    .bg(rgb(mix(c.card, c.danger, 0.11))).child(icon("AlertCircle", 15., c.danger))
                    .child(content).id("metadata-search-failure-note");
                heading = heading.child(if failures.is_empty() { alert } else { title_hint(alert, failures, c) });
            }
        }
        let close_key = shell::BarButton::Context(Menu::MetaSearch, "query-close-top", 0);
        let over = self.bar_hover.amount(close_key);
        let close = center().w(px(34.)).h(px(interface::size(24.).max(34.))).flex_none().rounded(px(8.))
            .bg(rgb(mix(c.card, c.tint, over))).child(icon("X", 17., mix(c.muted, c.accent, over)));
        heading = heading.child(self.bar_button(click(close, "query-close-top", cx, |s, w, cx| {
            s.close_discovery(w, cx);
        }), close_key, cx));
        let mut bar = row().w_full().gap(px(gap));
        if !geo.narrow {
            let title = dropdown::heading(interface::tr("검색 소스"), 13., 640., c, w).mr(px(3.));
            bar = bar.child(dropdown::Trigger::ResultSource.label(title, "meta-result-label", cx));
        }
        let width = if geo.small { ((geo.width - 26.) * 0.24).clamp(90.,130.) } else if geo.narrow { 130. } else { (interface::size(13.) * 10.).max(146.) };
        let selector = row().w(px(width)).flex_none().h(px(layout.control.max(32.))).gap(px(4.)).pl(px(14.)).pr(px(1.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(8.))
            .when(keyboard::was_focused("api-source", w), |n| n.shadow(vec![
                crate::style::outline_ring(c.accent, 4.), crate::style::outline_ring(c.soft, 2.),
            ]))
            .child(line(source.display_name(),13.,450.,c.ink).min_w_0().flex_1()).child(dropdown::arrow(c.ink));
        let input = &state.dialog_query;
        let settings_key = shell::BarButton::Context(Menu::MetaSearch, "meta-preferences", 0);
        let over = self.bar_hover.amount(settings_key);
        let settings = center().size(px(action_height() - 10.)).flex_none().rounded(px(8.))
            .bg(rgb(mix(c.card, c.tint, over))).child(icon("Settings", 15., mix(c.muted, c.accent, over)));
        let field = row().relative().flex_1().min_w_0().h(px(action_height())).gap(px(12.)).pl(px(12.)).pr(px(4.))
            .border_1().border_color(rgb(c.line)).bg(rgb(c.card)).rounded(px(8.))
            .when(input.focus_handle(cx).is_focused(w), |n| n.shadow(vec![
                crate::style::outline_ring(c.accent,4.), crate::style::outline_ring(c.soft,2.)
            ]))
            .child(icon("Search",16.,c.muted))
            .child(TextInput::padded(input, row().flex_1().min_w_0().h_full()))
            .when_some(self.title_choices(cx), |field,options|field.child(gpui::deferred(options)))
            .child(explain(self.bar_button(click(settings, "meta-preferences", cx, Self::metadata_preferences),
                settings_key, cx), "메타데이터 검색 설정", c));
        let search_key = shell::BarButton::Context(Menu::MetaSearch, "meta-query", 0);
        let enabled = !pending && !input.read(cx).content.trim().is_empty();
        let over = if enabled { self.bar_hover.amount(search_key) } else { 0. };
        let search = action(c, true, "", "검색", "S", 560., w).px(px(10.))
            .bg(rgb(mix(c.accent, c.ink, 0.14 * over)));
        let exact = || self.exact_title_control(true, !state.explorer.saving && session.is_none_or(|v| v.assist.running.is_none()), cx);
        bar = bar.child(dropdown::Trigger::ResultSource.control(selector, cx)).child(field)
            .when(!geo.small, |node| node.child(exact()))
            .child(if enabled {
                self.bar_button(click(search, "meta-query", cx, |s, w, cx| s.discover(1, false, w, cx)), search_key, cx)
            } else { search.opacity(0.45).id("meta-query") });
        let target = shell::BarButton::Context(Menu::MetaSearch, "identify", 0);
        let task = session.and_then(|v| v.assist.running);
        let enabled = !state.lookup.pending && self.metadata_active().is_some() && task.is_none()
            && session.is_some_and(|v| !v.image_pending);
        let over = if enabled { self.bar_hover.amount(target) } else { 0. };
        let ink = mix(c.ink, c.accent, over);
        let size = super::super::layout::button_size();
        let face = Lettering::workspace_at_size(size, 560., ink);
        let label = face.shape(interface::tr("AI 원제 찾기"), w);
        let width = label.width;
        let label = if task == Some(api::ai::Task::Identify) { face.shape(interface::tr("찾는 중..."), w) } else { label };
        let identify = center().h(px(action_height())).flex_none().gap(px(6.)).rounded(px(8.)).border_1()
            .px(px(10.)).border_color(rgb(c.line)).bg(rgb(mix(c.card, c.tint, over)))
            .child(icon("Sparkles", 15., ink)).child(center().min_w(width).child(style::shaped_caption(label, size * 1.28)));
        let identify = if enabled {
            explain(self.bar_button(click(identify, "identify-local", cx, Self::find_cover_title), target, cx), state.explorer.titles.tip(state.explorer.policy.ai), c)
        } else { identify.opacity(0.45).id("identify-local") };
        let mut controls = col().w_full().bg(rgb(c.soft)).px(px(margin)).gap(px(gap))
            .py(px(if geo.narrow { 9. } else { 14. })).border_b_1().border_color(rgb(c.line));
        controls = if geo.small { controls.child(bar).child(row().w_full().gap(px(gap)).child(exact()).child(identify.flex_1())) } else { controls.child(bar.child(identify)) };
        col().w_full().flex_none().child(heading).child(controls)
    }

    fn search_result_list(&self, geo: Geometry, focused: Option<usize>, pending: bool, status: String, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let session = state.explorer.session.as_ref();
        let count = session.map_or(0, |v| v.visible.len());
        let mut summary = row().w_full().flex_none().px(px(18.)).py(px(11.))
            .bg(rgb(c.panel)).border_b_1().border_color(rgb(c.line)).gap(px(8.))
            .child(dropdown::heading(interface::tr("검색 결과"), 13., 670., c, w))
            .child(center().h(px(source_height())).rounded(px(6.)).bg(rgb(c.tint)).px(px(7.))
                .child(style::shaped_caption(Lettering::listing(11., 630., c.accent).shape(&result_count(count), w), source_height())));
        if let Some(v) = session {
            let hidden = v.results.items.len() - count;
            if hidden > 0 {
                summary = summary.child(line(interface::translated!("숨김 {}건", number(hidden)),11.5,520.,c.muted));
            }
            if !geo.small {
                let label = interface::tr(v.source.display_name()).to_owned();
                summary = summary.child(Lettering::workspace(11., 400., c.muted)
                    .aligned(label, source_height(), TextAlign::Right).flex_1());
            }
        }
        let mut list = col().id("meta-results").size_full().overflow_y_scroll()
            .p(px(9.)).when(count > 0, |n| n.pr(px(19.)).pb(px(17.))).gap(px(8.)).bg(rgb(c.panel))
            .on_scroll(cx.listener(|s,_,w,cx|s.discover_images(w,cx)));
        if let Some(v) = session {
            for (j,&i) in v.visible.iter().enumerate() {
                let hit = &v.results.items[i];
                let selected = j == v.selected;
                let amount = v.highlights[i].amount;
                let ink = mix(c.ink, c.accent, amount);
                let cover = v.image.as_ref().filter(|_|selected).map(|p|&p.0)
                    .or_else(||v.thumbs.images.get(&i).and_then(Option::as_ref));
                let artwork = if let Some(pic) = cover {
                    let (width, height) = fit_cover(pic, 57., 86.);
                    center().w(px(width)).h(px(height))
                        .child(img(pic.clone()).size_full().rounded(px(5.)).object_fit(ObjectFit::Contain))
                } else {
                    self.file_art(57., 86., false).bg(rgb(c.soft)).border_color(rgba(0))
                };
                let image = center().w(px(57.)).h(px(86.)).flex_none()
                    .child(artwork.rounded(px(5.)).shadow(style::css_shadow(0x0e23321a, 2., 6.)));
                let source = line(hit.provider.display_name(), 11., interface::list_weight(630.), mix(c.muted, c.accent, amount))
                    .px(px(7.)).line_height(px(source_height())).rounded(px(6.)).bg(rgb(mix(c.soft, c.tint, amount)));
                let score = if hit.score.is_empty() { "-" } else { &hit.score };
                let top = row().w_full().gap(px(4.)).mb(px(8.)).child(source).child(grow())
                    .child(score_star(12.,c.gold)).child(label(score.to_owned(),13.,400.,c.gold)
                        .text_size(px(13.333)).line_height(px(16.667)).flex_none());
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
                let title = line(hit.title.clone(), 13., interface::list_weight(700.), ink)
                    .line_height(px(interface::size(13.) * 1.28)).id(("api-title", i));
                let text = col().flex_1().min_w_0().child(top)
                    .child(title_hint(title, hit.title.clone(), c))
                    .child(line(sub,11.,460.,c.muted).mt(px(4.)).line_height(px(interface::size(11.) * 1.25)));
                let key = shell::BarButton::Context(Menu::MetaSearch, "api-hit", i);
                let edge = mix(c.line, c.edge, self.bar_hover.amount(key));
                let node = row().w_full().min_h(px(108.)).flex_none().gap(px(13.)).p(px(10.))
                    .rounded(px(10.)).border_1().border_color(rgb(mix(edge, c.accent, amount)))
                    .bg(rgb(mix(c.card, c.tint, 0.56 * amount)))
                    .shadow(if selected { vec![BoxShadow {
                        color: rgba((c.accent << 8) | 31).into(), inset: true, offset: Default::default(),
                        blur_radius: px(0.), spread_radius: px(1.),
                    }] } else { c.card_shadow() })
                    .child(image).child(text);
                let id = ("api-hit",i);
                // Arrow keys change the active result. The original button keeps
                // focus until Tab, Enter or a pointer click moves it elsewhere.
                let button = if selected || focused == Some(i) {
                    click(node,id,cx,move |s,w,cx| {
                        if !selected { s.inspect_hit(j,w,cx); }
                    })
                } else {
                    node.id(id).cursor_pointer()
                        .on_click(cx.listener(move |s,_,w,cx| {
                            s.inspect_hit(j,w,cx);
                            cx.on_next_frame(w,move|s,w,cx| {
                                if s.menu == Menu::MetaSearch { s.focus_popup_option(id,w,cx); }
                            });
                        }))
                };
                list = list.child(self.bar_button(button, key, cx));
            }
        }
        if !status.is_empty() {
            let failed = session.filter(|v| !pending && state.lookup.error.is_empty()
                && v.results.received == 0 && v.results.items.is_empty() && !v.results.errors.is_empty());
            let error = !state.lookup.error.is_empty() || failed.is_some();
            let ink = if error { c.danger } else { c.muted };
            let empty = !error && !pending && session.is_some_and(|v| v.visible.is_empty());
            let message = col().w_full().flex_1().items_center().justify_center().gap(px(13.)).p(px(16.))
                .when(empty, |node| node.child(icon("SearchX", 33., ink)))
                .child(Lettering::workspace(12., 400., ink).centered_lines(&status, geo.results - 51., w));
            if let Some(v) = failed.filter(|s| s.source == Provider::Unified) {
                list = list.child(title_hint(message.id("metadata-failures"), v.failure_details(), c));
            } else { list = list.child(message); }
            if let Some(v) = failed
                && let Some(url) = api::search_url(v.source, &v.term, v.page, &state.explorer.policy) {
                let site = action(c, false, "ArrowUpRight", "사이트에서 검색", "", 560., w);
                list = list.child(center().w_full().child(button(site, "api-open-search", c, cx,
                    move |_, _, cx| cx.open_url(&url))));
            }
        }
        let scroll = self.metadata_results_scroll(false);
        let panel = self.scroll_region(list,&scroll,17,cx);
        let page_height = (2. * interface::size(14.)).max(30.);
        let mut pages = row().w_full().h(px(page_height + 17.)).flex_none().gap(px(8.))
            .border_t_1().border_color(rgb(c.line)).px(px(if geo.small { 5. } else { 14. }));
        let page = session.map_or(1,|v|v.page);
        for (index, next) in [false,true].into_iter().enumerate() {
            if next {
                pages = pages.child(grow()).child(line(interface::translated!("{} 페이지",number(page)),11.,400.,c.ink).min_w_0()).child(grow());
            }
            let key = shell::BarButton::Context(Menu::MetaSearch, "api-page", index);
            let enabled = !pending && if next { session.is_some_and(|v| v.results.next) } else { page > 1 };
            let colors = self.result_button_colors(key, enabled);
            let node = center().h(px(page_height)).flex_none().px(px(if geo.narrow { 6. } else { 12. }))
                .gap(px(6.)).rounded(px(8.)).border_1().border_color(rgb(colors.line)).bg(rgb(colors.card))
                .when(!next, |n| n.child(icon("ChevronLeft", 13., colors.ink)))
                .child(dialog_caption(if next { "다음" } else if interface::current() == 1 { "Prev" } else { "이전" }, 580., colors.ink))
                .when(next, |n| n.child(icon("ChevronRight", 13., colors.ink)));
            if enabled {
                let button = click(node, ("api-page", index), cx, move |s, w, cx| s.hit_page(next, w, cx));
                pages = pages.child(self.bar_button(button, key, cx));
            } else { pages = pages.child(node.opacity(0.48)); }
        }
        col().w(px(geo.results)).flex_none().h_full().border_r_1().border_color(rgb(c.line))
            .child(summary).child(panel).child(pages)
    }

    fn result_button_colors(&self, key: shell::BarButton, enabled: bool) -> Colors {
        // Legacy applies brightness(.93) to the whole button, including its icon and keycap.
        let mut c = self.c;
        if enabled {
            let dim = 0.07 * self.bar_hover.amount(key);
            for color in [&mut c.ink, &mut c.card, &mut c.line, &mut c.accent, &mut c.button] {
                *color = mix(*color, 0, dim);
            }
        }
        c
    }

    fn result_search_footer(&self, geo: Geometry, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let state = &self.work.metadata;
        let d = &state.explorer;
        let mut footer = row().w_full().flex_none().gap(px(8.)).border_t_1().border_color(rgb(c.line)).px(px(20.)).py(px(12.));
        if !geo.small {
            let hint = row().gap(px(7.)).min_w_0().child(icon("Keyboard",15.,c.muted))
                .child(line("↑ ↓ 결과 이동 · 선택한 정보는 일괄 편집에만 채웁니다.",12.,500.,c.muted).min_w_0());
            footer = footer.child(explain(keyboard::focusable(hint,"api-cache",cx),"빠른 표시를 위해 검색 결과는 7일간 캐싱됩니다.",c));
        }
        let close_key = shell::BarButton::Context(Menu::MetaSearch, "query-close", 0);
        let close = action(self.result_button_colors(close_key, true), false, "", "닫기", "", 580., w);
        footer = footer.child(grow()).child(self.bar_button(click(close, "query-close", cx,
            |s, w, cx| { s.close_discovery(w, cx); }), close_key, cx));
        if self.metadata_active().is_some_and(covers::editable) {
            let key = shell::BarButton::Context(Menu::MetaSearch, "query-image", 0);
            let enabled = self.can_pick_image();
            let cover = action(self.result_button_colors(key, enabled), false, "Image", "표지 사용", "X", 580., w);
            if enabled {
                footer = footer.child(self.bar_button(click(cover, "query-image", cx, Self::pick_image), key, cx));
            } else { footer = footer.child(cover.opacity(0.48)); }
        }
        let key = shell::BarButton::Context(Menu::MetaSearch, "query-apply", 0);
        let enabled = self.metadata_active().is_some() && !state.lookup.pending && !d.saving
            && d.session.as_ref().is_some_and(|v| v.hit().is_some());
        let pick = action(self.result_button_colors(key, enabled), true, "Check", "선택", "C", 580., w).min_w(px(102.));
        if enabled {
            footer.child(self.bar_button(click(pick, "query-apply", cx, Self::select_hit), key, cx))
        } else { footer.child(pick.opacity(0.48)) }
    }
}
