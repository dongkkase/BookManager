use super::*;
use super::render::Geometry;
use super::super::layout::{button_size, dialog_caption};
use crate::style::{Passage, mix, text_style};

fn language(value: &str) -> &str {
    let label = lookup::option_label("language", value);
    label.rsplit_once(" (").filter(|(name, _)| !name.is_empty() && label != value)
        .map_or(value, |(name, _)| name)
}

impl Desk {
    fn result_cover(&self, v: &Session, width: f32, compact: bool, w: &Window, cx: &Context<Self>) -> Div {
        let height = (width * 1.5).min(self.height * 0.43).min(340.);
        let local = v.current().and_then(|i|v.thumbs.images.get(&i)).and_then(Option::as_ref);
        let cover = v.image.as_ref().map(|p|&p.0).or(local);
        let mut shadows = style::css_shadow(0x0a15231f, 8., 19.);
        shadows.extend(style::css_shadow(0x0a152326, 1., 3.));
        if let Some(pic) = cover {
            let (x, y) = render::fit_cover(pic, width, height);
            // Only the actual artwork is a zoom target. The wider layout
            // keeps a 2:3 slot, while narrow previews flow up under the image.
            let slot = row().w(px(width)).h(px(if compact { y } else { height }))
                .flex_none().items_start().justify_center();
            let image = center().w(px(x)).h(px(y)).flex_none().rounded_l(px(5.)).rounded_r(px(8.))
                .shadow(shadows)
                .child(img(pic.clone()).size_full().rounded_l(px(5.)).rounded_r(px(8.)).object_fit(ObjectFit::Contain));
            if v.image.is_some() && let Some(hit) = v.hit() {
                let c = self.c;
                let focused = w.last_input_was_keyboard() && self.result_button_focused("preview-api-image", w);
                let zoom = center().absolute().bottom(px(8.)).right(px(7.)).size(px(24.)).rounded(px(6.))
                    .bg(rgb(c.accent)).child(icon("ZoomIn",16.,c.button))
                    .when(!focused, |n|n.opacity(0.).group_hover("result-cover", |n|n.opacity(1.)));
                let image = image.relative().group("result-cover").child(self.preview.anchor()).child(zoom);
                let pic = pic.clone();
                let title = hit.title.clone();
                let author = get(&hit.fields,"writer").to_owned();
                return slot.child(click(image,"preview-api-image",cx,move |s,w,cx| {
                    s.preview_metadata_cover(pic.clone(), None, title.clone(), author.clone(), w, cx);
                }));
            }
            slot.child(image)
        } else {
            self.file_art(width,height,false).flex_none().bg(rgb(self.c.soft)).border_color(rgba(0))
                .rounded_l(px(5.)).rounded_r(px(8.)).shadow(shadows)
        }
    }

    fn result_origin(&self, v: &Session, hit: &Hit, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut origin = row().w_full().gap(px(10.)).flex_none();
        let mut badge = row().px(px(8.)).py(px(3.)).min_h(px(interface::size(24.).max(24.)))
            .rounded(px(6.)).bg(rgb(c.tint)).gap(px(3.))
            .child(dialog_caption(hit.provider.display_name(),640.,c.accent));
        if !hit.link.is_empty() {
            let link = hit.link.clone();
            badge = badge.child(icon("ArrowUpRight",13.,c.accent));
            origin = origin.child(click(badge,"api-view",cx,move |_,_,cx|cx.open_url(&link))
                .hover(|n|n.underline()));
        } else { origin = origin.child(badge); }
        let language = language(get(&hit.fields,"language"));
        if !language.is_empty() { origin = origin.child(line(language.to_owned(),12.,480.,c.muted)); }
        let key = shell::BarButton::Context(Menu::MetaSearch, "translate-selection", 0);
        let translating = matches!(v.assist.running, Some(api::ai::Task::Translate(_)));
        let enabled = v.assist.running.is_none() && !v.detail_pending && !v.image_pending;
        let over = if v.assist.translated { 1. } else if enabled { self.bar_hover.amount(key) } else { 0. };
        let color = mix(c.ink, c.accent, over);
        let caption = if v.assist.translated { "원문" } else { "번역" };
        let face = Lettering::workspace_at_size(button_size(), 560., color);
        let idle = face.shape(interface::tr(caption), w);
        let loading = face.shape(interface::tr("번역 중..."), w);
        let width = idle.width.max(loading.width) + px(47.);
        let label = if translating { loading } else { idle };
        let translate = center().min_w(width).h(px(super::render::action_height())).px(px(12.)).gap(px(6.))
            .bg(rgb(mix(c.card, c.tint, over))).rounded(px(8.)).border_1().border_color(rgb(c.line))
            .child(icon("Languages", 15., color)).child(style::shaped_caption(label, button_size() * 1.28));
        origin.child(grow()).child(if enabled {
            let button = self.bar_button(click(translate, "translate-selection", cx, Self::translate_selected), key, cx);
            if v.assist.result.is_some() { button } else {
                let policy = &self.work.metadata.explorer.policy;
                let (code, name) = interface::LANGUAGES[interface::current()];
                let recipient = policy.recipient(api::ai::Task::Translate(code));
                let tip = interface::translated!("선택한 결과를 {}에 전송해 {}로 번역합니다.", interface::tr(recipient), name);
                explain(button, tip, c)
            }
        } else { translate.opacity(0.65).id("translate-selection") })
    }

    fn result_title(&self, v: &Session, hit: &Hit, compact: bool, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut face = Lettering::listing(if compact { 20. } else { 25. }, 700., c.ink);
        face.spacing = -0.035;
        let title = Paragraph::new(&hit.title, face, width, leading(face.size, 1.34), w);
        let area = Passage::SearchResult(v.current().unwrap_or_default());
        let mut text = col().min_w_0().w_full().gap(px(8.))
            .child(self.selectable_paragraph(area, 0, title, cx));
        for (index, (key,title)) in [("writer","작가"),("penciller","그림 작가")].into_iter().enumerate() {
            let value = get(&hit.fields,key);
            if value.is_empty() { continue; }
            let node = text_style(14.,580.,c.ink).whitespace_normal().min_w_0().flex_1();
            text = text.child(row().w_full().items_start().gap(px(7.))
                .child(label(title,12.,480.,c.muted).mt(px((interface::size(14.) - interface::size(12.)).max(0.)))).child(self.selectable(node,area,index+1,value.to_owned(),cx)));
        }
        if hit.credits { text = text.child(label("첫 권 크레딧 기준",12.,530.,c.muted)); }
        if v.detail_pending { text = text.child(label("상세 정보 확인 중…",12.,530.,c.muted)); }
        if !v.notice.is_empty() { text = text.child(label(v.notice.clone(),12.,540.,c.danger).whitespace_normal()); }
        let mut highlights = row().w_full().gap(px(6.)).flex_wrap();
        let stat_gap = if compact { 9. } else { 14. };
        let mut has = false;
        let score = if hit.score.is_empty() { get(&hit.fields,"rating") } else { &hit.score };
        if !score.is_empty() {
            has = true;
            highlights = highlights.child(row().gap(px(5.)).child(super::render::score_star(14., c.gold))
                .child(label(score.to_owned(), 13., interface::list_weight(620.), c.gold)));
        }
        let count = if interface::current() == 1 { "Total Volumes" } else { "전체권수" };
        for (key,name) in [("volume_count",count), ("page_count","페이지 수"), ("age_rating","")] {
            let value = get(&hit.fields,key);
            if value.is_empty() { continue; }
            let mut stat = row().gap(px(7.));
            if has {
                stat = stat.relative().ml(px(stat_gap * 2. - 6.))
                    .child(div().absolute().left(px(-stat_gap)).top(px(2.)).bottom(px(2.)).w(px(1.)).bg(rgb(c.line)));
            }
            if !name.is_empty() { stat = stat.child(label(name,12.,480.,c.muted)); }
            highlights = highlights.child(stat.child(label(value.to_owned(),13.,interface::list_weight(620.),c.ink)));
            has = true;
        }
        if has { text = text.child(highlights.mt(px(6.))); }
        text
    }

    fn result_facts(&self, v: &Session, hit: &Hit, w: &Window, width: f32, compact: bool, cx: &Context<Self>) -> Option<Div> {
        let c = self.c;
        let mut facts = col().w_full().mt(px(if compact { 0. } else { 4. })).border_t_1().border_color(rgb(c.line))
            .pt(px(14.)).gap(px(if compact { 6. } else { 8. }));
        let fields = &hit.fields;
        let date = ["year","month","day"].map(|key|get(fields,key)).into_iter()
            .filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
        let isbn = get(fields,"isbn");
        let isbn = if isbn.is_empty() && v.media.kind() == "book" { "—" } else { isbn };
        let published = if interface::current() == 1 { "Pub. Date" } else { "출간일" };
        let items = [("출판사",get(fields,"publisher")),(published,date.as_str()),("장르",get(fields,"genre")),
            ("ISBN",isbn),("낭독자",get(fields,"narrator"))];
        let area = Passage::SearchResult(v.current().unwrap_or_default());
        let caption = Lettering::workspace(12., 400., c.muted);
        let label_width = items.iter().filter(|(_, value)| !value.is_empty())
            .map(|(key, _)| f32::from(caption.shape(interface::tr(key), w).width))
            .reduce(f32::max)?.min(width * 0.35);
        let step = leading(interface::size(13.), 1.48);
        let mut edge = 0.;
        for (i,(key,value)) in items.into_iter().enumerate() {
            if value.is_empty() { continue; }
            let height = snapped_height(&mut edge, step, w.scale_factor());
            let node = text_style(13.,540.,c.ink).whitespace_normal().line_height(px(height)).flex_1().min_w_0();
            let lines = caption.normal_lines(interface::tr(key), px(label_width), None, w);
            facts = facts.child(row().items_start().w_full().gap(px(if compact { 18. } else { 22. }))
                .child(shaped_paragraph(lines, label_width, leading(caption.size, 1.48)).mt(px(1.)))
                .child(self.selectable(node,area,i+3,value.to_owned(),cx)));
        }
        Some(facts)
    }

    pub(super) fn hit_card(&self, geo: Geometry, v: &Session, hit: &Hit, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.metadata.explorer;
        let inner = geo.width - 2.;
        let padding = if geo.narrow { 16. } else { (inner * 0.0265).clamp(20.,32.) };
        let vertical = if geo.narrow { 16. } else { (inner * 0.0245).clamp(20.,30.) };
        let width = (inner - geo.results - 2. * padding - 10.).max(1.);
        let compact = width < 520.;
        let stacked = width < 335.;
        let gap = if compact { 18. } else { (width * 0.05).clamp(22.,36.) };
        let mut body = col().size_full().id("api-preview").overflow_y_scroll().pl(px(padding)).pr(px(padding+10.))
            .py(px(vertical)).gap(px(if compact { 16. } else { 22. }));
        let mut detail = col().w_full().flex_none().gap(px(if compact {14.} else {12.}));
        let source = self.result_origin(v,hit,w,cx);
        let mut cover_width = if stacked { (width * 0.55).min(170.) }
            else if compact { width * 0.29 } else { (width * 0.31).min(216.) };
        let facts = self.result_facts(v, hit, w, if compact { width } else { width - cover_width - gap }, compact, cx);
        if !compact && facts.is_none() && v.image.is_none() { cover_width = 104.; }
        let title = self.result_title(v, hit, compact, if stacked { width } else { width - cover_width - gap }, w, cx);
        let cover = self.result_cover(v, cover_width, compact, w, cx);
        if compact {
            detail = detail.child(source);
            if stacked { detail = detail.child(center().w_full().child(cover)).child(title); }
            else { detail = detail.child(row().w_full().items_start().gap(px(gap)).child(cover)
                .child(div().flex_1().min_w_0().child(title))); }
            detail = detail.children(facts);
        } else {
            let info = col().flex_1().min_w_0().gap(px(12.)).child(source).child(title).children(facts);
            detail = detail.child(row().w_full().items_start().gap(px(gap)).child(cover).child(info));
        }
        body = body.child(detail);
        let section_top = if compact { 16. } else { 20. };
        let heading = |icon_name, text: String| {
            let mut face = Lettering::listing(15., 670., c.ink);
            face.spacing = -0.02;
            row().gap(px(8.)).child(icon(icon_name,16.,c.accent))
                .child(shaped_caption(face.shape(&text, w), face.size * 1.46))
        };
        let tags = api::split_tags(&format!("{}, {}",get(&hit.fields,"tags"),get(&hit.fields,"genre")));
        if !tags.is_empty() {
            let mut group = row().w_full().gap(px(7.)).flex_wrap();
            for (i,tag) in tags.into_iter().enumerate() {
                let excluded = d.policy.filter(v.media).excluded(2,&tag);
                let color = if excluded { c.ink } else { c.accent };
                let key = shell::BarButton::Context(Menu::MetaSearch, "api-tag", i);
                let focused = self.result_option_index("api-tag", w) == Some(i) && w.last_input_was_keyboard();
                let over = if focused { 1. } else { self.bar_hover.amount(key) };
                let border = if excluded { c.line } else { mix(c.tint, c.accent, 0.17) };
                let node = row().gap(px(5.)).max_w_full().min_h(px((2. * interface::size(12.)).max(28.))).rounded_full()
                    .px(px(10.)).py(px(3.)).border_1().border_color(rgb(mix(border, c.accent, over)))
                    .when(!excluded,|e|e.bg(rgb(mix(c.card,c.tint,0.65))))
                    .when(excluded,|n|n.opacity(0.48))
                    .child(icon(if excluded { "Minus" } else { "Check" },12.,color))
                    .child(dialog_caption(tag.clone(),550.,color).min_w_0().whitespace_normal()
                        .when(excluded, |n|n.line_through()));
                if v.source != Provider::Library {
                    let tip = if excluded { "클릭하면 메타데이터 적용에 이 태그를 포함합니다." }
                        else { "클릭하면 메타데이터 적용에서 이 태그를 제외합니다." };
                    let control = click(node, ("api-tag", i), cx, move |s, w, cx| s.toggle_tag(&tag, w, cx));
                    group = group.child(explain(self.bar_button(control, key, cx), tip, c));
                } else { group = group.child(node); }
            }
            let title = format!("{} · {}", interface::tr("장르"), interface::tr("태그"));
            let header = row().w_full().gap(px(12.)).justify_between().flex_wrap()
                .child(heading("Tags", title))
                .when(v.source != Provider::Library, |n| {
                    let caption = Lettering::workspace(11., 400., c.muted);
                    let lines = caption.normal_lines(interface::tr("클릭하면 적용할 때만 제외됩니다."), px(width), None, w);
                    let room = lines.iter().map(|line| f32::from(line.width)).fold(0., f32::max);
                    n.child(shaped_paragraph(lines, room, caption.size * 1.45).w(px(room)))
                });
            body = body.child(col().w_full().flex_none().border_t_1().border_color(rgb(c.line)).pt(px(section_top)).gap(px(12.))
                .child(header).child(group));
        }
        let text = get(&hit.fields,"summary");
        let summary = if text.is_empty() { interface::tr("줄거리가 없습니다.") } else { text };
        let size = if text.is_empty() { 13. } else { 14. };
        let style = text_style(size,430.,if text.is_empty() { c.muted } else { c.ink })
            .line_height(px(leading(interface::size(size), 1.8))).w_full().whitespace_normal();
        body = body.child(col().w_full().flex_none().border_t_1().border_color(rgb(c.line)).pt(px(section_top)).gap(px(10.))
            .child(heading("BookOpenText", interface::tr("줄거리").to_owned()))
            .child(self.selectable(style,Passage::SearchResult(v.current().unwrap_or_default()),8,summary.to_owned(),cx)));
        self.scroll_region(body,&v.card,18,cx)
    }
}
