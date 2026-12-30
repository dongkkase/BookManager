use super::*;
use super::render::Geometry;
use crate::style::{Passage, mix, text_style};

fn language(value: &str) -> &str {
    let label = lookup::option_label("language", value);
    label.rsplit_once(" (").filter(|(name, _)| !name.is_empty() && label != value)
        .map_or(value, |(name, _)| name)
}

impl Desk {
    fn result_cover(&self, v: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let height = (width * 1.5).min(self.height * 0.43).min(340.);
        let local = v.current().and_then(|i|v.thumbs.images.get(&i)).and_then(Option::as_ref);
        let cover = v.image.as_ref().map(|p|&p.0).or(local);
        if let Some(pic) = cover {
            let image = center().w(px(width)).h(px(height)).overflow_hidden()
                .child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain));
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
                return div().w(px(width)).flex_none().child(click(image,"preview-api-image",cx,move |s,w,cx| {
                    s.preview_search_cover(pic.clone(), title.clone(), author.clone(), w, cx);
                }));
            }
            image
        } else {
            self.file_art(width,height,false).flex_none().bg(rgb(self.c.soft)).border_color(rgba(0)).rounded(px(6.))
                .shadow(shadow(0x11192826,5.,14.))
        }
    }

    fn result_origin(&self, v: &Session, hit: &Hit, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut origin = row().w_full().gap(px(10.)).flex_none();
        let mut badge = row().px(px(8.)).py(px(4.)).rounded(px(6.)).bg(rgb(c.tint)).gap(px(4.))
            .child(label(hit.provider.display_name(),12.,interface::list_weight(650.),c.accent));
        if !hit.link.is_empty() {
            let link = hit.link.clone();
            badge = badge.child(icon("ArrowUpRight",13.,c.accent));
            origin = origin.child(button(badge,"api-view",c,cx,move |_,_,cx|cx.open_url(&link)));
        } else { origin = origin.child(badge); }
        let language = language(get(&hit.fields,"language"));
        if !language.is_empty() { origin = origin.child(line(language.to_owned(),12.,540.,c.muted)); }
        let color = if v.assist.translated { c.accent } else { c.ink };
        let caption = if v.assist.translated { "원문" } else { "번역" };
        let width = caption_width(w, "번역 중...", 12.5, 560.).max(caption_width(w, caption, 12.5, 560.)) + 47.;
        let translate = center().min_w(px(width)).h(px(super::render::action_height())).px(px(12.)).gap(px(6.))
            .group("result-translate").when(v.assist.translated, |n|n.bg(rgb(c.tint)))
            .rounded(px(8.)).border_1().border_color(rgb(c.line))
            .child(icon("Languages",15.,color).group_hover("result-translate",move |n|n.text_color(rgb(c.accent))))
            .child(label(caption,12.5,560.,color)
                .group_hover("result-translate",move |n|n.text_color(rgb(c.accent))));
        origin.child(grow()).child(click(translate,"translate-selection",cx,Self::translate_selected)
            .hover(move |n|n.bg(rgb(c.tint))))
    }

    fn result_title(&self, v: &Session, hit: &Hit, compact: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut text = col().min_w_0().w_full().gap(px(9.));
        let ink = text_style( if compact { 20. } else { 24. },interface::list_weight(700.),c.ink).whitespace_normal().w_full();
        let area = Passage::SearchResult(v.current().unwrap_or_default());
        text = text.child(self.selectable(ink,area,0,hit.title.clone(),cx));
        for (index, (key,title)) in [("writer","작가"),("penciller","그림 작가")].into_iter().enumerate() {
            let value = get(&hit.fields,key);
            if value.is_empty() { continue; }
            let node = text_style(13.,580.,c.ink).whitespace_normal().min_w_0().flex_1();
            text = text.child(row().w_full().items_start().gap(px(7.))
                .child(label(title,12.,550.,c.muted)).child(self.selectable(node,area,index+1,value.to_owned(),cx)));
        }
        if hit.credits { text = text.child(label("첫 권 크레딧 기준",12.,530.,c.muted)); }
        if v.detail_pending { text = text.child(label("상세 정보 확인 중…",12.,530.,c.muted)); }
        if !v.notice.is_empty() { text = text.child(label(v.notice.clone(),12.,540.,c.danger).whitespace_normal()); }
        let mut highlights = row().w_full().gap(px(8.)).flex_wrap();
        let mut has = false;
        let score = if hit.score.is_empty() { get(&hit.fields,"rating") } else { &hit.score };
        if !score.is_empty() {
            has = true;
            highlights = highlights.child(super::render::score_star(14., c.gold)).child(label(score.to_owned(),13.,interface::list_weight(650.),c.gold));
        }
        let count = if interface::current() == 1 { "Total Volumes" } else { "전체권수" };
        for (key,name) in [("volume_count",count), ("page_count","페이지 수"), ("age_rating","")] {
            let value = get(&hit.fields,key);
            if value.is_empty() { continue; }
            if has { highlights = highlights.child(rule(c.line,14.)); }
            if !name.is_empty() { highlights = highlights.child(label(name,12.,500.,c.muted)); }
            highlights = highlights.child(label(value.to_owned(),13.,interface::list_weight(600.),c.ink));
            has = true;
        }
        if has { text = text.child(highlights.mt(px(5.))); }
        text
    }

    fn result_facts(&self, v: &Session, hit: &Hit, w: &Window, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut facts = col().w_full().mt(px(4.)).border_t_1().border_color(rgb(c.line)).pt(px(14.)).gap(px(8.));
        let fields = &hit.fields;
        let date = ["year","month","day"].map(|key|get(fields,key)).into_iter()
            .filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
        let isbn = get(fields,"isbn");
        let isbn = if isbn.is_empty() && v.media.kind() == "book" { "—" } else { isbn };
        let published = if interface::current() == 1 { "Pub. Date" } else { "출간일" };
        let items = [("출판사",get(fields,"publisher")),(published,date.as_str()),("장르",get(fields,"genre")),
            ("ISBN",isbn),("낭독자",get(fields,"narrator"))];
        let area = Passage::SearchResult(v.current().unwrap_or_default());
        let label_width = items.iter().filter(|(_, value)| !value.is_empty())
            .map(|(key, _)| caption_width(w, key, 12., 490.)).fold(0., f32::max).min(width * 0.35);
        for (i,(key,value)) in items.into_iter().enumerate() {
            if value.is_empty() { continue; }
            let node = text_style(13.,540.,c.ink).whitespace_normal().line_height(px(interface::size(19.))).flex_1().min_w_0();
            facts = facts.child(row().items_start().w_full().gap(px(22.))
                .child(label(key,12.,490.,c.muted).w(px(label_width)).flex_none().whitespace_normal())
                .child(self.selectable(node,area,i+3,value.to_owned(),cx)));
        }
        facts
    }

    pub(super) fn hit_card(&self, geo: Geometry, v: &Session, hit: &Hit, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.metadata.explorer;
        let padding = if geo.narrow { 16. } else { 32. };
        let width = (geo.width - geo.results - 2. * padding - 12.).max(1.);
        let compact = width < 520.;
        let mut body = col().size_full().id("api-preview").overflow_y_scroll().pl(px(padding)).pr(px(padding+10.))
            .py(px(if geo.narrow {16.} else {29.})).gap(px(22.));
        let mut detail = col().w_full().flex_none().gap(px(if compact {14.} else {12.}));
        let source = self.result_origin(v,hit,w,cx);
        let title = self.result_title(v,hit,compact,cx);
        let cover_width = (if compact { width * 0.29 } else { width * 0.31 }).min(216.);
        let facts = self.result_facts(v, hit, w, if compact { width } else { width - cover_width - 32. }, cx);
        let cover = self.result_cover(v, cover_width, w, cx);
        if compact {
            detail = detail.child(source);
            if width < 335. { detail = detail.child(cover).child(title); }
            else { detail = detail.child(row().w_full().items_start().gap(px(18.)).child(cover)
                .child(div().flex_1().min_w_0().child(title))); }
            detail = detail.child(facts);
        } else {
            let info = col().flex_1().min_w_0().gap(px(12.)).child(source).child(title).child(facts);
            detail = detail.child(row().w_full().items_start().gap(px((width*0.05).clamp(22.,36.))).child(cover).child(info));
        }
        body = body.child(detail);
        let tags = api::split_tags(&format!("{}, {}",get(&hit.fields,"tags"),get(&hit.fields,"genre")));
        if !tags.is_empty() {
            let mut group = row().w_full().gap(px(7.)).flex_wrap();
            for (i,tag) in tags.into_iter().enumerate() {
                let excluded = d.policy.filter(v.media).excluded(2,&tag);
                let color = if excluded { c.ink } else { c.accent };
                let node = row().gap(px(5.)).max_w_full().min_h(px(interface::row_height(28.))).rounded_full()
                    .px(px(10.)).py(px(3.)).border_1().border_color(rgb(if excluded { c.line } else { mix(c.tint,c.accent,0.17) }))
                    .when(!excluded,|e|e.bg(rgb(mix(c.card,c.tint,0.65))))
                    .when(excluded,|n|n.opacity(0.48))
                    .child(icon(if excluded { "Minus" } else { "Check" },12.,color))
                    .child(label(tag.clone(),12.5,550.,color).min_w_0().whitespace_normal()
                        .line_height(px(interface::size(16.))).when(excluded, |n|n.line_through()));
                if v.source != Provider::Library {
                    let tip = if excluded { "클릭하면 메타데이터 적용에 이 태그를 포함합니다." }
                        else { "클릭하면 메타데이터 적용에서 이 태그를 제외합니다." };
                    let control = click(node,("api-tag",i),cx,move |s,w,cx|s.toggle_tag(&tag,w,cx))
                        .hover(move|n|n.border_color(rgb(c.accent)));
                    group = group.child(explain(control,tip,c));
                } else { group = group.child(node); }
            }
            let header = row().w_full().gap(px(8.)).child(icon("Tags",15.,c.accent))
                .child(label("장르 · 태그",14.,interface::list_weight(650.),c.ink)).child(grow())
                .when(v.source != Provider::Library,|n|n.child(line("클릭하면 적용할 때만 제외됩니다.",11.5,490.,c.muted)));
            body = body.child(col().w_full().flex_none().border_t_1().border_color(rgb(c.line)).pt(px(20.)).gap(px(13.))
                .child(header).child(group));
        }
        let text = get(&hit.fields,"summary");
        let summary = if text.is_empty() { interface::tr("줄거리가 없습니다.") } else { text };
        let style = text_style(14.,430.,if text.is_empty() { c.muted } else { c.ink }).line_height(px(interface::size(25.)))
            .w_full().whitespace_normal();
        body = body.child(col().w_full().flex_none().border_t_1().border_color(rgb(c.line)).pt(px(20.)).gap(px(10.))
            .child(row().gap(px(8.)).child(icon("BookOpenText",15.,c.accent)).child(label("줄거리",14.,interface::list_weight(650.),c.ink)))
            .child(self.selectable(style,Passage::SearchResult(v.current().unwrap_or_default()),8,summary.to_owned(),cx)));
        self.scroll_region(body,&v.card,18,cx)
    }
}
