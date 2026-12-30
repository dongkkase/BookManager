use super::*;
use gallery::Grid;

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
    pub(in crate::work::tools::covers) fn split_web(&self) -> bool {
        let t = &self.work.tools.covers;
        !t.archive && !t.search.catalog
    }

    pub(super) fn art_strip_width(&self) -> f32 {
        let l = panel::Layout::new(self);
        let visible = if l.stacked { l.main - 24. } else { (l.main - 44.) / 2. };
        (visible - 62.).max(130.)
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
        if state.busy || state.results.entries.is_empty() {
            let text = if state.busy { interface::tr("검색 화면을 불러오는 중입니다.") }
                else if !state.results.warning.is_empty() { &state.results.warning }
                else if state.page > 0 { interface::tr("검색 화면을 불러오지 못했습니다. 연결을 확인한 뒤 다시 검색하세요.") }
                else { interface::tr("검색어를 입력해 이미지를 검색하세요. 결과 이미지를 왼쪽으로 끌거나 우클릭해 표지로 선택할 수 있습니다.") };
            return center().w_full().min_h_0().flex_1().px(px(18.))
                .child(label(text.to_owned(), 11., 450., c.muted).w_full().whitespace_normal().text_center());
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
            let drag = DragHit { index: i, stop: state.stop.clone(), title: state.results.entries[i].title().to_owned(), c };
            let card = button(card, ("art-card", i), c, cx, move |s, w, cx| s.choose_art_hit(i, w, cx))
                .on_mouse_down(MouseButton::Right, cx.listener(move |s, event: &MouseDownEvent, w, cx| {
                    if !s.web_picture_context(false, i, event.position, cx) { s.choose_art_hit(i, w, cx); }
                    cx.stop_propagation();
                })).on_drag(drag, |hit, _, _, cx| cx.new(|_| hit.clone()));
            cards = cards.child(card);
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

    fn art_search_bar(&self, cx: &Context<Self>) -> Div {
        let t = &self.work.tools.covers;
        let catalog = t.search.catalog;
        let c = self.c;
        let enabled = t.report.is_none();
        let height = px(interface::size(34.).max(34.));
        let slot = if catalog { 3 } else { 2 };
        let kind = ToolChoice::Cover(slot);
        let width: f32 = if catalog { 150. } else { 94. };
        let mut query = row().relative().flex_1().min_w_0().h(height).pl(px(10.)).pr(px(4.)).gap(px(4.))
            .border_1().border_color(rgb(if t.query_ring { c.accent } else { c.line })).rounded(px(8.)).bg(rgb(c.card))
            .when(t.query_ring, |n| n.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                w.paint_quad(gpui::outline(bounds.inset(px(-4.)), rgb(c.accent), BorderStyle::default())
                    .corner_radii(px(11.)).border_widths(px(2.)));
            }).absolute().inset_0()));
        let valid = !t.picker.read(cx).content.trim().is_empty();
        if enabled {
            query = query.child(div().min_w_0().flex_1().text_size(px(interface::size(12.))).font_weight(FontWeight(450.)).child(t.picker.clone()));
            if !t.picker.read(cx).content.is_empty() || !t.search.query.is_empty() || t.search.busy {
                let key = shell::BarButton::ToolAction("art-source-clear", 0);
                let over = self.bar_hover.amount(key);
                let clear = center().size(px(24.)).rounded_full().child(icon("X", 14., mix(c.muted, c.ink, over)));
                let control = click(clear, "art-source-clear", cx, |s, w, cx| {
                    let editor = &mut s.work.tools.covers;
                    editor.picker.update(cx, |v, cx| v.set("", w, cx));
                    editor.search.reset(w, cx);
                    editor.picker.focus_handle(cx).focus(w, cx);
                });
                query = query.child(style::title_hint(self.bar_button(control, key, cx), "검색 초기화", c));
            }
        } else { query = query.child(line(t.picker.read(cx).content.to_string(), 12., 500., c.muted)); }
        let search = shell::BarButton::ToolAction("art-source-search", 0);
        let amount = self.bar_hover.amount(search);
        let trigger = center().flex_none().px(px(11.)).gap(px(6.)).h(height).rounded(px(8.))
            .bg(rgb(mix(c.accent, c.ink, amount * 0.12)))
            .child(icon("Search", 15., c.button)).child(label("검색", 12., 580., c.button));
        let main = panel::Layout::new(self).main;
        let tight = !catalog && main > interface::size(540.) && main < interface::size(710.);
        let bar = row().w_full().flex_none().min_w_0().gap(px(6.))
            .child(self.tool_select(kind, self.cover_choice(slot), slot + 6, enabled, cx).w(px(if tight { width.min(interface::size(78.)) } else { width })))
            .child(query);
        if !enabled || !valid || t.search.busy { bar.child(trigger.opacity(0.48)) }
        else {
            let node = click(trigger, "art-source-search", cx, |s, w, cx| s.begin_art_search(1, w, cx))
                .active(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.22))));
            bar.child(self.bar_button(node, search, cx))
        }
    }

    fn art_pagination(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let state = &t.search;
        let mut pager = row().gap(px(5.)).flex_none();
        for next in [false, true] {
            if next && state.page > 0 && !state.results.failed {
                pager = pager.child(label(interface::translated!("{} 페이지", number(state.page)), 11., 540., c.muted));
            }
            let item = center().size(px(28.)).rounded(px(6.)).child(icon(if next { "ChevronRight" } else { "ChevronLeft" }, 15., c.muted));
            if t.report.is_none() && !state.busy && !state.results.failed && if next { state.results.next } else { state.page > 1 } {
                let page = if next { state.page + 1 } else { state.page - 1 };
                pager = pager.child(button(item, ("art-source-page", usize::from(next)), c, cx, move |s, w, cx| s.begin_art_search(page, w, cx)));
            } else { pager = pager.child(item.opacity(0.46)); }
        }
        pager
    }

    fn art_local_input(&self, l: panel::Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let editor = &self.work.tools.covers;
        let split = !l.stacked;
        let height = if split { (l.height - l.files - l.tab_height() - if l.compact { 26. } else { 38. }).max(85.) } else { 176. };
        let small = height < 158.;
        let caption = format!("{} · {}", interface::tr("이미지 또는 주소 붙여넣기"),
            if cfg!(target_os = "macos") { "⌘ V" } else { "Ctrl+V" });
        let key = shell::BarButton::ToolAction("art-source-pick", 0);
        let amount = self.bar_hover.amount(key);
        let picker = center().gap(px(6.)).border_1().border_color(rgb(mix(c.line, c.accent, amount)))
            .bg(rgb(mix(c.card, c.tint, amount))).px(px(12.))
            .h(px(interface::size(34.).max(34.))).flex_none().rounded(px(8.)).child(icon("FileImage", 15., c.ink))
            .child(label("이미지 파일 선택", 12., 550., c.ink));
        let mut local = col().items_center().justify_center().min_h_full().w_full().flex_none()
            .gap(px(if height < 208. { 5. } else { 10. })).py(px(if height < 208. { 5. } else { 10. }))
            .when(!small, |n| n.child(icon("UploadCloud", 28., c.accent)))
            .child(label("여기에 이미지를 놓으세요", 13., 630., c.ink))
            .child(line(caption, if small { 11. } else { 12. }, 460., c.muted));
        local = if editor.report.is_none() {
            local.child(self.bar_button(click(picker, "art-source-pick", cx, Self::choose_tool_image), key, cx))
        } else { local.child(picker.opacity(0.45)) };
        local = local.child(line("JPEG · PNG · WebP · GIF · BMP · 16 MiB", if small { 11. } else { 12. }, 450., c.muted));
        local = col().relative().rounded(px(10.)).bg(rgb(c.panel)).border_1().border_dashed().border_color(rgb(c.line))
            .flex_none().when_else(split, |n| n.flex_1().h_full(), |n| n.w_full().h(px(176.)))
            .track_focus(&editor.drop_focus)
            .child(self.scroll_region(col().size_full().id("art-picker-scroll").overflow_y_scroll().child(local),
                &editor.drop_scroll, 88, cx))
            .when(editor.drop_ring, |n| n.child(div().absolute().inset_0().rounded(px(10.)).border_2().border_color(rgb(c.accent))))
            .child(arrival::measure(&editor.anchors.picker));
        if let Some(zone) = &editor.transfer.zone { local = local.child(zone.layer()); }
        let local = local.id("cover-drop-area").on_drop(cx.listener(|s, hit: &DragHit, w, cx| {
            let t = &s.work.tools.covers;
            if !hit.stop.load(Ordering::Acquire) && Arc::ptr_eq(&hit.stop, &t.search.stop) && s.menu == Menu::None {
                s.choose_art_hit(hit.index, w, cx);
            }
        }));
        let mut web = col().gap(px(8.)).min_w_0().when_else(split, |n| n.flex_1().h_full(), |n| n.w_full().h(px(260.)).flex_none())
            .child(self.art_search_bar(cx));
        let area = col().w_full().flex_1().min_h_0().border_1().border_color(rgb(c.line)).bg(rgb(c.panel))
            .child(self.art_cards(cx));
        web = web.child(area);
        if editor.search.page > 0 { web = web.child(self.art_pagination(cx)); }
        let body = if split { row().w_full().h(px(height)).flex_none() } else { col().w_full().flex_none() };
        let content = body.gap(px(14.)).child(local).child(web);
        let scroll = col().min_w_0().size_full().id("art-source-local").overflow_y_scroll().p(px(if l.compact { 8. } else { 14. })).child(content);
        self.scroll_region(scroll, &editor.sources, 49, cx)
    }

    pub(in crate::work::tools::covers) fn art_inputs(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let l = panel::Layout::new(self);
        let tab = if t.archive { 2 } else { usize::from(t.search.catalog) };
        let mut tabs = row().w_full().flex_none().gap(px(if l.stacked { 2. } else { 16. }))
            .h(px(l.tab_height())).px(px(if l.stacked { 6. } else { 15. }))
            .border_b_1().border_color(rgb(c.line));
        for (i, (name, glyph)) in [("이미지 파일", "ImageOutline"), ("표지 검색", "Search"), ("책 내부 이미지", "FileArchive")].into_iter().enumerate() {
            let button = crate::shell::BarButton::CoverSource(i);
            let amount = self.bar_hover.amount(button);
            let color = if tab == i { c.accent } else { mix(c.muted, c.ink, amount) };
            let base = if tab == i { c.tint } else { c.card };
            let item = center().h_full().gap(px(6.)).px(px(4.)).min_w_0()
                .rounded_t(px(3.)).bg(rgb(mix(base, c.hover, amount)))
                .border_b(px(3.)).border_color(if tab == i { rgb(c.accent) } else { rgba(0) })
                .child(icon(glyph, 15., color)).child(line(name, if l.compact { 12. } else { 13. }, 560., color));
            tabs = if t.report.is_some() { tabs.child(item.opacity(0.48)) } else {
                let node = click(item, ("art-tabs", i), cx, move |s, w, cx| {
                    s.art_tab(i, w, cx);
                    s.focus_tool_control(("art-tabs", i).into(), w, cx);
                }).active(move |n| n.bg(rgb(c.tint)));
                tabs.child(self.bar_button(node, button, cx))
            };
        }
        if let Some(scope) = &t.scope && l.main > interface::size(512.) {
            let (title, path) = match scope { Scope::Group(p) => ("폴더별", p), Scope::File(p) => ("파일별", p) };
            let text = format!("{} · {}", interface::tr(title), filename(path));
            let info = line(text, 12., 550., c.muted).max_w(px(l.main * 0.33)).id("art-select-scope");
            tabs = tabs.child(grow()).child(style::title_hint(info, path.to_string_lossy().into_owned(), c));
        }
        let body = match tab {
            1 => self.catalog_art_results(l, cx),
            2 => self.gallery_panel(l, cx),
            _ => self.art_local_input(l, cx),
        };
        panel::box_panel(c).w_full().flex_1().min_h_0().child(tabs).child(body)
    }
}

#[derive(Clone)]
struct DragHit {
    index: usize,
    stop: Arc<AtomicBool>,
    title: String,
    c: Colors,
}

impl Render for DragHit {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        outline(self.c).shadow_sm().max_w(px(276.)).child(icon("ImageOutline", 15., self.c.accent))
            .child(line(self.title.clone(), 12., 540., self.c.ink))
    }
}

impl Grid {
    fn visible(&self, handle: &ScrollHandle, len: usize) -> std::ops::Range<usize> {
        let y = -f32::from(handle.offset().y);
        let height = f32::from(handle.bounds().size.height).max(100.);
        // The card adds the border and padding, three gaps, artwork margin and three text lines.
        let stride = self.height + 28. + 1.4 * (interface::size(12.) + 2. * interface::size(11.)) + self.gap;
        let bottom = self.inset + 8. + self.height;
        let start = ((y - bottom) / stride).ceil() as usize;
        let end = ((y + height - self.inset - 8.) / stride).ceil() as usize;
        start.saturating_mul(self.columns).min(len)..(end.max(start + 1) * self.columns).min(len)
    }
}

impl Desk {
    pub(in crate::work::tools::covers) fn art_search_range(&self) -> std::ops::Range<usize> {
        let t = &self.work.tools.covers;
        if t.search.catalog {
            Grid::new(panel::Layout::new(self), &t.sources).visible(&t.sources, t.search.results.entries.len())
        } else { t.search.range(self.art_strip_width()) }
    }

    fn catalog_art_results(&self, l: panel::Layout, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let state = &t.search;
        let panel = col().w_full().flex_1().min_h_0().child(row().w_full().flex_none()
            .h(px((interface::size(34.) + 16.).max(51.))).px(px(15.)).gap(px(8.)).justify_between().border_b_1().border_color(rgb(c.line))
            .child(div().flex_1().min_w_0().max_w(px(640.)).child(self.art_search_bar(cx)))
            .child(self.art_pagination(cx)));
        if state.results.failed { return panel; }
        if state.busy || state.results.entries.is_empty() {
            let message = if state.busy { interface::tr("표지를 찾는 중입니다.") }
                else if state.page > 0 { interface::tr("표지가 있는 검색 결과가 없습니다.") }
                else { interface::tr("메타데이터 관리와 같은 검색을 사용합니다. 결과에서 표지를 선택한 뒤 미리보기를 확인하고 저장하세요.") };
            let blank = col().gap(px(10.)).flex_1().items_center().justify_center()
                .child(icon("Search", 24., c.muted))
                .child(label(message.to_owned(), 12., 480., c.muted).max_w(px(250.)).whitespace_normal().text_center());
            return panel.child(blank);
        }
        let grid = Grid::new(l, &t.sources);
        let mut cards = grid.list("art-search-results");
        let mut line_items = grid.row();
        for (i, entry) in state.results.entries.iter().enumerate() {
            let title = entry.title().to_owned();
            let byline = match entry {
                Entry::Catalog(item) => [item.provider.display_name(), item.fields.get("writer").map_or("", String::as_str)]
                    .into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · "),
                #[cfg(feature = "visual-checks")]
                Entry::Sample(_) => Provider::Ridi.display_name().to_owned(),
                _ => interface::tr("통합검색").to_owned(),
            };
            let selected = state.selected == Some(i) && t.scope.as_ref().is_some_and(|key| matches!(t.origins.get(key), Some(Origin::Catalog)));
            let mut thumbnail = center().relative().w_full().flex_none().h(px(grid.height)).mb(px(3.))
                .rounded(px(5.)).bg(rgb(c.panel)).p(px(6.)).overflow_hidden();
            let dimensions = if let Some(Some((picture, asset))) = state.visible.get(&i) {
                thumbnail = thumbnail.child(img(picture.clone()).size_full().object_fit(ObjectFit::Contain));
                let (x, y) = asset.dimensions();
                format!("{x} × {y}")
            } else {
                thumbnail = thumbnail.child(icon("ImageOutline", 24., c.muted));
                interface::tr("크기 확인 불가").to_owned()
            };
            if selected {
                thumbnail = thumbnail.child(center().absolute().right(px(5.)).top(px(5.)).size(px(21.)).rounded_full()
                    .bg(rgb(c.accent)).child(icon("Check", 14., c.button)));
            }
            let caption = |text: String, size, weight, ink| {
                line(text, size, weight, ink).w_full().px(px(2.)).line_height(px(interface::size(size) * 1.4))
            };
            let card = col().min_w_0().w(px(grid.width)).border_1().flex_none().gap(px(3.)).p(px(7.))
                .border_color(rgb(c.line)).rounded(px(9.)).child(thumbnail)
                .child(caption(title.clone(), 12., 600., c.ink))
                .child(style::title_hint(caption(byline.clone(), 11., 450., c.muted).id(("art-byline", i)), byline, c))
                .child(style::title_hint(caption(dimensions.clone(), 11., 450., c.muted).id(("art-size", i)), dimensions, c));
            if t.report.is_none() {
                let button = self.art_candidate_button(card, "art-source-card", i, selected, cx,
                    move |s, w, cx| s.choose_art_hit(i, w, cx));
                line_items = line_items.child(style::title_hint(button, title, c));
            } else { line_items = line_items.child(card.opacity(0.5)); }
            if (i + 1).is_multiple_of(grid.columns) || i + 1 == state.results.entries.len() {
                cards = cards.child(line_items);
                line_items = grid.row();
            }
        }
        panel.child(self.scroll_region(cards, &t.sources, 49, cx).h_full())
    }
}
