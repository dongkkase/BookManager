use super::*;

impl Desk {
    fn photo_stage(&self, edit: &Editor, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let google = edit.google();
        let mut frame = col().relative().w(px(250.)).flex_none().min_h_0().h_full().p(px(16.))
            .border_r_1().border_color(rgb(c.line));
        let image = if edit.arrival.in_flight() { edit.previous_photo.as_ref() }
            else { edit.photo_edit.as_ref().map(|photo| &photo.image) };
        let target = arrival::measure(&edit.anchors.target);
        if let Some(image) = image {
            let h = if google { (self.height * 0.24).clamp(120., 200.) } else { 200. };
            let stage = center().relative().w_full().h(px(h)).flex_none().p(px(8.)).rounded(px(9.)).bg(rgb(c.card))
                .child(target).child(img(image.clone()).size_full().object_fit(ObjectFit::Contain))
                .children(edit.arrival.highlight());
            let origin = edit.photo_source.as_ref();
            let tag = if edit.photo_edit.as_ref().is_some_and(|photo| photo.modified) { "편집한 사진" }
                else { origin.filter(|p| !p.provider.is_empty()).map_or("업로드한 사진", |p| search::label(&p.provider)) };
            let mut detail = col().w_full().flex_none().gap(px(18.)).items_start().pb(px(5.)).child(stage)
                .child(label(tag, 13., 500., c.ink).whitespace_normal());
            if let Some(p) = origin {
                let url = if p.image_source_url.is_empty() { &p.source_url } else { &p.image_source_url };
                let credit = [&p.image_artist, &p.image_license].into_iter().map(String::as_str)
                    .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                if search::reference(url) || crate::work::image_origin(url).is_some() {
                    detail = detail.child(link(c, "profile-credit", "사진 출처", url.clone(), cx));
                }
                if !credit.is_empty() { detail = detail.child(label(credit, 11., 400., c.muted).whitespace_normal()); }
            }
            detail = detail.child(control(self, "author-edit-photo", "사진 편집", "ToolPen", !edit.busy, cx, Self::adjust_portrait));
            frame = frame.child(self.scroll_region(col().size_full().id("photo-stage").overflow_y_scroll().child(detail),
                &edit.preview_scroll, 66, cx));
        } else {
            let hint = if edit.busy && !edit.searching { "사진 불러오는 중…" }
                else if google { "사진을 여기에 끌어 놓으세요." }
                else { "사진을 선택하면 미리 보고 편집할 수 있습니다." };
            let side = if google { 12. } else { 0. };
            let width = 250. - 2. * 16. - 1. - if google { 2. * (side + 1.) } else { 0. };
            frame = frame.child(empty(c, "ToolImage", hint, width, w).relative()
                .py(px(if google { 12. } else { 20. })).px(px(side)).child(target)
                .when(google, |n| n.border_1().border_dashed().border_color(rgb(c.line)).rounded(px(10.)).bg(rgb(c.card))));
        }
        if !google { return frame; }
        let target = frame.when_some(self.portraits.drop_zone.as_ref(), |n, zone| n.child(zone.layer()))
            .id("author-photo-drop")
            .drag_over::<results::PhotoDrag>(move |n, _, _, _| n.bg(rgb(mix(c.panel, c.accent, 0.09)))
                .border_2().border_color(rgb(c.accent)))
            .on_drop(cx.listener(|s, drag: &results::PhotoDrag, w, cx| {
                if s.author_web_picture(drag.index, cx).is_some_and(|item| Arc::ptr_eq(&item.guard, &drag.token)) {
                    s.use_candidate(drag.index, w, cx);
                }
                cx.stop_propagation();
            }));
        div().h_full().flex_none().child(target)
    }

    fn author_upload(&self, edit: &Editor, cx: &Context<Self>) -> Div {
        let c = self.c;
        let cramped = self.height < 680. || self.width <= 720.;
        center().flex_col().min_w_0().flex_1().relative().m(px(if cramped { 12. } else { 22. }))
            .p(px(if cramped { 14. } else { 24. })).gap(px(if cramped { 12. } else { 18. }))
            .rounded(px(10.)).border_1().border_dashed().border_color(rgb(c.line))
            .child(arrival::measure(&edit.anchors.picker))
            .child(icon("ToolImage", glyph_size(36.), c.muted))
            .child(label("사진 파일을 선택하거나 파일·웹브라우저의 이미지를 이곳에 끌어 놓으세요.", 13., 400., c.muted)
                .whitespace_normal().text_center().line_height(px(interface::size(22.1))))
            .child(control(self, "author-pick", "사진 파일 선택", "", !edit.busy, cx, Self::author_choose_photo))
            .child(label("JPG, PNG, WebP, GIF, BMP · 최대 16MB", 11., 400., c.muted).whitespace_normal().text_center())
            .when_some(self.portraits.drop_zone.as_ref(), |n, zone| n.child(zone.layer()))
    }

    pub(super) fn author_pictures(&self, edit: &Editor, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let body = if edit.tab == Tab::Upload {
            self.author_upload(edit, cx)
        } else if edit.google() && edit.current(cx).is_none() {
            let message = if edit.searching { "검색 중…" } else { "검색 버튼이나 Enter 키로 Google 이미지를 검색하세요." };
            // The web surface centers a 44ch note with 16px of padding on each side.
            let face = Lettering::workspace(13., 400., self.c.muted);
            let unit = f32::from(face.shape("0", w).width) - face.spacing * face.size;
            let span = (44. * unit).min(width - 250.) - 32.;
            let lines = face.normal_lines(interface::tr(message), px(span.max(1.)), None, w);
            center().flex_1().min_w_0().flex_col().px(px(16.)).overflow_hidden()
                .children(lines.into_iter().map(|line| shaped_caption(line, leading(face.size, 1.7))))
        } else {
            self.candidate_list(edit, width - 250., w, cx)
        };
        row().items_stretch().child(self.photo_stage(edit, w, cx)).child(body)
    }
}
