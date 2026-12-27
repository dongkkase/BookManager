use super::*;

#[derive(Clone)]
pub(super) struct PhotoDrag {
    pub index: usize,
    pub token: Arc<AtomicBool>,
    title: String,
    colors: Colors,
}

impl Render for PhotoDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        outline(self.colors).shadow_sm().max_w(px(276.)).child(icon("ToolImage", 15., self.colors.accent))
            .child(line(self.title.clone(), 12., 540., self.colors.ink))
    }
}

impl Desk {
    fn result_image(&self, p: &Profile, width: f32, height: f32, photos: bool) -> Div {
        let c = self.c;
        let frame = center().w(px(width)).h(px(height)).flex_none().overflow_hidden().bg(rgb(c.soft))
            .rounded(px(if photos { width / 2. } else { 6. }));
        if let Some(Some(image)) = self.portraits.thumbnails.get(&p.photo_url) {
            return frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover));
        }
        if photos { return frame.child(icon("ToolImage", 25., c.muted)); }
        let initials = directory::initials(&p.name);
        frame.child(label(initials, if width > 80. { 36. } else { 22. }, 500., c.muted))
    }

    fn result_cell(&self, edit: &Editor, i: usize, p: &Profile, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let selected = edit.selected == Some(i);
        let photos = edit.tab == Tab::Pictures;
        let frame = if photos { col().w(px(width)).items_center().gap(px(10.)) }
            else { row().w_full().gap(px(12.)) };
        let mut frame = frame.relative().flex_none().p(px(if photos { 9. } else { 12. })).rounded(px(7.))
            .border_1().border_color(rgba(0)).when(selected, |n| n.bg(rgb(mix(c.panel, c.accent, 0.1)))
                .border_color(rgb(mix(c.line, c.accent, 0.6))));
        let source = search::label(&p.provider);
        if photos {
            let size = (width - 20.).min(96.);
            frame = frame.child(self.result_image(p, size, size, true))
                .child(col().w_full().min_w_0().gap(px(5.)).child(line(p.name.clone(), 12., 650., c.ink))
                    .child(line(source, 11., 400., c.muted)))
                .when(selected, |n| n.child(div().absolute().right(px(8.)).top(px(8.)).child(icon("ToolCheck", 12., c.accent))));
        } else {
            let summary = if p.top_work.is_empty() { &p.description } else { &p.top_work };
            frame = frame.child(self.result_image(p, 56., 68., false))
                .child(col().flex_1().min_w_0().gap(px(5.)).child(line(p.name.clone(), 13., 650., c.ink))
                    .child(label(source, 11., 400., c.muted))
                    .when(!summary.is_empty(), |n| n.child(label(summary.clone(), 11., 400., c.muted)
                        .whitespace_normal().line_height(px(interface::size(16.5))).max_h(px(interface::size(33.))).overflow_hidden())))
                .when(selected, |n| n.child(icon("ToolCheck", 12., c.accent)));
        }
        let holder = if photos { div().w(px(width)).flex_none() } else { div().w_full().flex_none() };
        if edit.busy { return holder.child(frame.opacity(0.55)); }
        let mut card = click(frame, ("author-result", i), cx, move |s, w, cx| s.use_candidate(i, w, cx))
            .hover(move |n| n.bg(rgb(mix(c.card, c.accent, 0.09))).border_color(rgb(c.accent)));
        if edit.google() {
            let drag = PhotoDrag { index: i, token: edit.task.clone(), title: p.name.clone(), colors: c };
            card = card.on_mouse_down(MouseButton::Right, cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                s.web_picture_context(true, i, e.position, cx);
                cx.stop_propagation();
            })).on_drag(drag, |hit, _, _, cx| cx.new(|_| hit.clone()));
        }
        holder.child(card)
    }

    pub(super) fn candidate_list(&self, edit: &Editor, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let photos = edit.tab == Tab::Pictures;
        let report = edit.current(cx);
        if edit.google() && report.is_none() {
            return center().flex_1().min_w_0().child(label(if edit.searching { "검색 중…" }
                else { "검색 버튼이나 Enter 키로 Google 이미지를 검색하세요." }, 13., 400., c.muted)
                .max_w(px(interface::size(201.))).text_center().whitespace_normal().line_height(px(interface::size(22.1))));
        }
        let mut body = col().w_full().flex_none().p(px(12.)).pr(px(22.)).gap(px(8.));
        if let Some(report) = report.filter(|report| !report.items.is_empty()) {
            let items = &report.items[..edit.shown.min(report.items.len())];
            if photos {
                let available = (width - 36.).max(64.);
                let cols = ((available + 10.) / 130.).floor().max(1.) as usize;
                let item_width = (available + 10.) / cols as f32 - 10.;
                for (index, group) in items.chunks(cols).enumerate() {
                    body = body.child(row().w_full().flex_none().gap(px(10.)).children(group.iter().enumerate().map(|(j, p)|
                        self.result_cell(edit, index * cols + j, p, item_width, cx))));
                }
            } else {
                for (i, p) in items.iter().enumerate() {
                    body = body.child(self.result_cell(edit, i, p, width, cx));
                }
            }
            if report.items.len() > edit.shown || report.next.is_some() {
                let title = if edit.searching { "검색 중…" } else if photos { "사진 더 보기" } else { "더 보기" };
                body = body.child(control(c, "profile-more", title, "", !edit.busy, cx, |s, _, cx| s.more_authors(cx)));
            }
        } else {
            let text = if edit.searching { "검색 중…" } else if report.is_some() { "검색 결과가 없습니다. 다른 검색어를 입력해 보세요." }
                else { "검색어와 소스를 선택하고 검색하세요." };
            body = body.child(empty(c, "", text).flex_none().h(px(100.)));
        }
        self.scroll_region(col().size_full().id("author-results").overflow_y_scroll().child(body), &edit.scroll, 65, cx)
    }

    fn author_summary(&self, p: &Profile, cx: &Context<Self>) -> Div {
        let c = self.c;
        let heading = col().flex_1().min_w_0().gap(px(12.))
            .child(label(p.name.clone(), 24., 670., c.ink).whitespace_normal())
            .when(search::profile_reference(p), |n| n.child(link(c, "profile-link", search::label(&p.provider),
                p.source_url.clone(), cx)));
        let mut contents = col().flex_none().w_full().gap(px(18.)).p(px(24.))
            .child(row().w_full().gap(px(20.)).child(self.result_image(p, 112., 136., false)).child(heading));
        let mut details = col().gap(px(16.)).py(px(20.)).border_t_1().border_b_1().border_color(rgb(c.line));
        let works = if p.top_work.is_empty() { p.works.join(", ") } else { p.top_work.clone() };
        let mut show = false;
        for (title, data) in [("출생", &p.birth_date), ("사망", &p.death_date), ("대표작", &works)] {
            if !data.is_empty() {
                show = true;
                details = details.child(row().items_start().gap(px(12.))
                    .child(label(title, 13., 400., c.muted).w(px(75.)).flex_none())
                    .child(label(data.clone(), 13., 400., c.ink).whitespace_normal().flex_1().min_w_0()));
            }
        }
        if show { contents = contents.child(details); }
        if !p.description.is_empty() {
            contents = contents.child(col().gap(px(10.)).child(label("소개", 12., 650., c.muted))
                .child(label(p.description.clone(), 13., 400., c.ink).whitespace_normal().line_height(px(interface::size(23.4)))));
        }
        if search::reference(&p.image_source_url) {
            contents = contents.child(link(c, "profile-credit", "사진 출처", p.image_source_url.clone(), cx));
        }
        contents
    }

    pub(super) fn author_results(&self, edit: &Editor, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let left = if self.width > 720. { (width * 0.38).max(230.) } else { (width * 0.42).max(160.) };
        let results = col().h_full().w(px(left)).flex_none().border_r_1().border_color(rgb(c.line))
            .child(self.candidate_list(edit, left, cx));
        let detail = if let Some(p) = edit.selection(cx) {
            let scroll = col().size_full().id("author-preview").overflow_y_scroll().child(self.author_summary(p, cx));
            self.scroll_region(scroll, &edit.preview_scroll, 66, cx)
        } else {
            empty(c, "ToolUser", "검색 결과를 선택하면 상세 정보를 확인할 수 있습니다.")
        };
        row().items_stretch().child(results).child(detail)
    }
}
