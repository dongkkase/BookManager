use super::*;
use super::render::Geometry;
use crate::style::{Passage, text_style};

fn language(value: &str) -> &str {
    match value {
        "ko" | "kor" => interface::tr("한국어"),
        "en" | "eng" => interface::tr("영어"),
        "ja" | "jpn" => interface::tr("일본어"),
        "zh" | "zho" => interface::tr("중국어"),
        _ => value,
    }
}

impl Desk {
    fn result_cover(&self, v: &Session, width: f32, cx: &Context<Self>) -> Div {
        let height = (width * 1.5).min(self.height * 0.43).min(340.);
        let local = v.current().and_then(|i|v.thumbs.images.get(&i)).and_then(Option::as_ref);
        let cover = v.image.as_ref().map(|p|&p.0).or(local);
        if let Some(pic) = cover {
            let image = center().w(px(width)).h(px(height)).overflow_hidden()
                .child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain));
            if v.image.is_some() && let Some(hit) = v.hit() {
                let image = image.relative().child(self.preview.anchor());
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

    fn result_origin(&self, v: &Session, hit: &Hit, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut origin = row().w_full().gap(px(10.)).flex_none();
        let mut badge = row().px(px(8.)).py(px(4.)).rounded(px(6.)).bg(rgb(c.tint)).gap(px(4.))
            .child(label(hit.provider.name(),12.,650.,c.accent));
        if !hit.link.is_empty() {
            let link = hit.link.clone();
            badge = badge.child(icon("ArrowUpRight",13.,c.accent));
            origin = origin.child(button(badge,"api-view",c,cx,move |_,_,cx|cx.open_url(&link)));
        } else { origin = origin.child(badge); }
        let language = language(get(&hit.fields,"language"));
        if !language.is_empty() { origin = origin.child(line(language.to_owned(),12.,540.,c.muted)); }
        let translate = center().min_w(px(94.)).h(px(interface::row_height(34.))).px(px(11.)).gap(px(6.))
            .rounded(px(8.)).border_1().border_color(rgb(c.line))
            .child(icon("Languages",15.,c.ink)).child(label(if v.assist.translated { "원문" } else { "번역" },12.,570.,c.ink));
        origin.child(grow()).child(button(translate,"translate-selection",c,cx,Self::translate_selected))
    }

    fn result_title(&self, v: &Session, hit: &Hit, compact: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut text = col().min_w_0().w_full().gap(px(9.));
        let ink = text_style( if compact { 20. } else { 24. },700.,c.ink).whitespace_normal().w_full();
        let area = Passage::SearchResult(v.current().unwrap_or_default());
        text = text.child(self.selectable(ink,area,0,hit.title.clone(),cx));
        for (index, (key,title)) in [("writer","작가"),("penciller","그림 작가")].into_iter().enumerate() {
            let value = get(&hit.fields,key);
            if value.is_empty() { continue; }
            let node = text_style(13.,580.,c.ink).whitespace_normal().min_w_0().flex_1();
            text = text.child(row().w_full().items_start().gap(px(7.))
                .child(label(title,12.,550.,c.muted)).child(self.selectable(node,area,index+1,value.to_owned(),cx)));
        }
        if v.detail_pending { text = text.child(label("상세 정보 확인 중…",12.,530.,c.muted)); }
        if !v.notice.is_empty() { text = text.child(label(v.notice.clone(),12.,540.,c.danger).whitespace_normal()); }
        let mut highlights = row().w_full().gap(px(8.)).flex_wrap();
        let mut has = false;
        let score = if hit.score.is_empty() { get(&hit.fields,"rating") } else { &hit.score };
        if !score.is_empty() {
            has = true;
            highlights = highlights.child(super::render::score_star(14., c.gold)).child(label(score.to_owned(),13.,650.,c.gold));
        }
        for (key,name) in [("volume_count","전체권수"), ("age_rating","연령 등급")] {
            let value = get(&hit.fields,key);
            if value.is_empty() { continue; }
            if has { highlights = highlights.child(rule(c.line,14.)); }
            highlights = highlights.child(label(name,12.,500.,c.muted)).child(label(value.to_owned(),13.,600.,c.ink));
            has = true;
        }
        if has { text = text.child(highlights.mt(px(5.))); }
        text
    }

    fn result_facts(&self, v: &Session, hit: &Hit, cx: &Context<Self>) -> Div {
        let c = self.c;
        let mut facts = col().w_full().mt(px(4.)).border_t_1().border_color(rgb(c.line)).pt(px(14.)).gap(px(8.));
        let fields = &hit.fields;
        let date = ["year","month","day"].map(|key|get(fields,key)).into_iter()
            .filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
        let isbn = get(fields,"isbn");
        let isbn = if isbn.is_empty() && v.media.kind() == "book" { "—" } else { isbn };
        let items = [("출판사",get(fields,"publisher")),("출간일",date.as_str()),("장르",get(fields,"genre")),("ISBN",isbn)];
        let area = Passage::SearchResult(v.current().unwrap_or_default());
        for (i,(key,value)) in items.into_iter().enumerate() {
            if value.is_empty() { continue; }
            let node = text_style(13.,540.,c.ink).whitespace_normal().line_height(px(interface::size(19.))).flex_1().min_w_0();
            facts = facts.child(row().items_start().w_full().gap(px(12.))
                .child(label(key,12.,490.,c.muted).w(px(interface::size(if interface::current() == 1 { 72. } else { 42. }))).flex_none())
                .child(self.selectable(node,area,i+3,value.to_owned(),cx)));
        }
        facts
    }

    pub(super) fn hit_card(&self, geo: Geometry, v: &Session, hit: &Hit, cx: &Context<Self>) -> Div {
        let c = self.c;
        let d = &self.work.metadata.explorer;
        let padding = if geo.narrow { 16. } else { 32. };
        let width = (geo.width - geo.results - 2. * padding - 12.).max(1.);
        let compact = width < 520.;
        let mut body = col().size_full().id("api-preview").overflow_y_scroll().pl(px(padding)).pr(px(padding+10.))
            .py(px(if geo.narrow {16.} else {29.})).gap(px(22.));
        let mut detail = col().w_full().flex_none().gap(px(if compact {14.} else {12.}));
        let source = self.result_origin(v,hit,cx);
        let title = self.result_title(v,hit,compact,cx);
        let facts = self.result_facts(v,hit,cx);
        let cover = self.result_cover(v, (if compact { width * 0.29 } else { width * 0.31 }).min(216.), cx);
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
                let color = if excluded { c.muted } else { c.accent };
                let node = row().gap(px(4.)).max_w(px(250.)).h(px(interface::row_height(28.))).rounded_full()
                    .px(px(11.)).border_1().border_color(rgb(if excluded { c.line } else { crate::style::mix(c.card,c.accent,0.28) }))
                    .when(!excluded,|e|e.bg(rgb(crate::style::mix(c.card,c.accent,0.065))))
                    .child(icon(if excluded { "Minus" } else { "Check" },12.,color))
                    .child(line(tag.clone(),12.,540.,color));
                if v.source != Provider::Library {
                    group = group.child(button(node,("api-tag",i),c,cx,move |s,w,cx|s.toggle_tag(&tag,w,cx)));
                } else { group = group.child(node); }
            }
            let header = row().w_full().gap(px(8.)).child(icon("Tags",15.,c.accent))
                .child(label("장르 · 태그",14.,650.,c.ink)).child(grow())
                .when(v.source != Provider::Library,|n|n.child(line("클릭하면 적용할 때만 제외됩니다.",11.5,490.,c.muted)));
            body = body.child(col().w_full().flex_none().border_t_1().border_color(rgb(c.line)).pt(px(20.)).gap(px(13.))
                .child(header).child(group));
        }
        let text = get(&hit.fields,"summary");
        let summary = if text.is_empty() { interface::tr("줄거리가 없습니다.") } else { text };
        let style = text_style(14.,430.,if text.is_empty() { c.muted } else { c.ink }).line_height(px(interface::size(25.)))
            .w_full().whitespace_normal();
        body = body.child(col().w_full().flex_none().border_t_1().border_color(rgb(c.line)).pt(px(20.)).gap(px(10.))
            .child(row().gap(px(8.)).child(icon("BookOpenText",15.,c.accent)).child(label("줄거리",14.,650.,c.ink)))
            .child(self.selectable(style,Passage::SearchResult(v.current().unwrap_or_default()),8,summary.to_owned(),cx)));
        self.scroll_region(body,&v.card,18,cx)
    }
}
