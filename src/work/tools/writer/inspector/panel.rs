use super::*;

fn color(value:&Value,default:u32)->u32 {
    value.as_str().and_then(|v|u32::from_str_radix(v.strip_prefix('#')?,16).ok()).unwrap_or(default)
}

fn preview_cover(f:&Inspector,p:&Project,c:Colors)->Div {
    let body=center().w_full().h(px(285.)).overflow_hidden().flex_none();
    if p.cover["mode"]=="image" {
        if let Some(pic)=&f.picture {return body.child(img(pic.clone()).object_fit(ObjectFit::Contain).size_full());}
        return body.child(muted(if f.loading {"표지 불러오는 중"} else {"표지 이미지를 선택하세요."},c));
    }
    let bg=color(&p.cover["background"],0x253c34);
    let fg=color(&p.cover["color"],0xf5f0df);
    let mut design=div().relative().w(px(190.)).h(px(285.)).bg(rgb(bg)).text_color(rgb(fg)).overflow_hidden()
        .font_family(if cfg!(target_os="macos") {"AppleMyungjo"} else {"Batang"});
    for y in [30.,247.] {
        design=design.child(div().absolute().left(px(19.)).top(px(y)).w(px(152.)).h(px(1.)).bg(rgb(fg)));
    }
    let text=|value:String,baseline:f32,size:f32|div().absolute().left(px(19.)).top(px(baseline-size))
        .w(px(159.)).line_height(px(size*1.24)).text_size(px(size)).whitespace_nowrap().overflow_hidden().child(value);
    design=design.child(text(p.meta("publisher").to_string(),52.,6.5))
        .child(text(p.cover["subtitle"].as_str().unwrap_or_default().to_string(),226.,7.))
        .child(text(p.meta("author").to_string(),263.,7.5));
    let chars=p.meta("title").chars().take(112).collect::<Vec<_>>();
    for (i,chunk) in chars.chunks(14).enumerate() {
        design=design.child(text(chunk.iter().collect(),88.7+i as f32*15.83,10.15));
    }
    body.child(design)
}

impl Desk {
    fn inspector_field(&self, p: &Project, i: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.studio().inspector;
        let height = if i == 5 { 65. } else { 32. };
        let mut input = row().min_w_0().flex_1().gap(px(6.)).px(px(9.)).rounded(px(6.))
            .h(px(interface::row_height(height))).bg(rgb(c.soft)).text_size(px(interface::size(11.)))
            .border_1().border_color(rgb(if f.invalid[i] { c.danger } else { c.line }))
            .child(f.fields[i].clone()).id(("book-property", i))
            .track_focus(&f.fields[i].focus_handle(cx))
            .focus(move |n| n.border_color(rgb(c.accent)).bg(rgb(c.card)));
        if i == 4 {
            let calendar = center().size(px(21.)).rounded(px(4.)).child(icon("CalendarDays", 14., c.ink));
            input = input.child(explain(button(calendar, "book-published", c, cx, Self::open_book_calendar), "발행일", c));
        }
        let mut line = row().w_full().gap(px(8.)).flex_none();
        if matches!(i, 9 | 10 | 16..19) {
            let sample = color(read(p, i), c.ink);
            let swatch = center().w(px(38.)).h(px(32.)).p(px(5.)).rounded(px(6.))
                .bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
                .child(div().size_full().border_1().border_color(rgb(c.edge)).bg(rgb(sample)));
            line = line.child(button(swatch, ("inspector-color", i), c, cx, move |d, w, cx| {
                let owner = d.studio().inspector.owner.clone();
                let panel = d.studio().right;
                if d.pick_color(sample, move |s| s.in_studio() && s.menu == Menu::None && s.studio().right == panel
                    && s.studio().session.as_ref().is_some_and(|s| s.work.id == owner)
                    && (i >= 16 || s.studio().session.as_ref().is_some_and(|s| s.project().cover["mode"] != "image")),
                    move |s, rgb, w, cx| s.studio().inspector.fields[i].update(cx, |f, cx| f.set(&format!("#{rgb:06x}"), w, cx)),
                    w, cx) { return; }
                d.pop(Menu::ToolChoice(ToolChoice::Writer(Choice::Ink(Some(i)))), w, cx);
            }));
        }
        col().w_full().gap(px(6.)).flex_none().child(label(property(i).1, 11., 470., c.muted)).child(line.child(input))
    }

    fn inspector_action(&self, title: &'static str, id: &'static str, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Div {
        let c = self.c;
        let node = center().h(px(interface::row_height(32.))).px(px(11.)).rounded(px(6.))
            .border_1().border_color(rgb(c.line)).child(label(title, 12., 500., c.ink));
        row().w_full().flex_none().child(button(node, id, c, cx, action))
    }

    fn book_options(&self, s: &Session, cx: &Context<Self>) -> Div {
        let f = &self.studio().inspector;
        let c = self.c;
        let p = s.project();
        let mut pane = col().w_full().gap(px(14.)).px(px(14.)).py(px(16.)).child(label("책 정보", 11., 600., c.ink));
        if !f.valid() {pane=pane.child(muted(crate::interface::tr(&f.error).to_owned(),c));}
        for i in 0..8 { pane = pane.child(self.inspector_field(p, i, cx)); }
        pane = pane.child(hairline(c.line).mt(px(7.))).child(label("표지", 11., 600., c.ink))
            .child(self.book_dropdown(Choice::CoverMode, "book-cover-mode", "표지", cx));
        if p.cover["mode"] == "design" {
            for i in 8..11 { pane = pane.child(self.inspector_field(p, i, cx)); }
        } else if p.cover["mode"] == "image" {
            pane = pane.child(self.book_dropdown(Choice::CoverImage, "book-cover-image", "이미지 표지", cx))
                .child(self.inspector_action("이미지 삽입", "book-import-image", cx, |d, w, cx| {
                    d.pick_writer_asset(assets::AssetUse::Cover, w, cx);
                }));
        }
        if p.cover["mode"] == "design" || p.cover["mode"] == "image" && f.picture.is_some() {
            pane = pane.child(preview_cover(f, p, c));
        }
        pane
    }

    fn style_options(&self, s: &Session, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = s.project();
        let f = &self.studio().inspector;
        let mut pane = col().w_full().gap(px(14.)).px(px(14.)).py(px(16.))
            .child(label("책 기본 서식", 11., 600., c.ink))
            .child(label("책 전체의 기본 모양입니다. 툴바에서 지정한 글자·문단 서식과 공통·장별 CSS에 따라 일부 모양이 달라질 수 있습니다.", 11., 450., c.muted)
                .line_height(px(interface::size(18.))).w_full().whitespace_normal().flex_none());
        if !f.valid() { pane = pane.child(muted(interface::tr(&f.error).to_owned(), c)); }
        let mut strip = row().w_full().flex_none().gap(px(7.));
        for (i, (key, title)) in [("literary", "문학"), ("modern", "모던"), ("quiet", "여백")].into_iter().enumerate() {
            let v = crate::writer::preset(key);
            let sample = center().w_full().h(px(interface::row_height(60.))).rounded(px(6.))
                .bg(rgb(color(&v["background"], c.card)))
                .child(label("Aa", 26., 650., color(&v["accent"], c.accent))
                    .font_family(if cfg!(windows) { "Times New Roman" } else { "Times" }));
            let tile = col().flex_1().min_w_0().items_center().rounded(px(6.)).gap(px(7.))
                .child(sample).child(label(title, 10., 500., c.ink));
            strip = strip.child(button(tile, ("book-preset", i), c, cx, move |d, w, cx| d.set_book("preset", key, w, cx)));
        }
        pane = pane.child(strip).child(self.book_dropdown(Choice::BookFont, "book-font", "글꼴", cx))
            .child(self.inspector_action("폰트 가져오기", "book-import-font", cx,
                |d, w, cx| d.pick_writer_asset(assets::AssetUse::Font, w, cx)));
        for j in 0..NUMBERS.len() { pane = pane.child(self.style_slider(p, j, cx)); }
        for i in 16..19 { pane = pane.child(self.inspector_field(p, i, cx)); }
        pane.child(hairline(c.line).mt(px(7.))).child(label("공통 CSS", 11., 600., c.ink))
            .child(label("책 전체에 적용할 CSS와 프리셋을 관리합니다.", 11., 460., c.muted).w_full().whitespace_normal())
            .child(self.inspector_action("공통 CSS", "book-common", cx, |d, w, cx| d.writer_prompt(Dialog::Css(false), w, cx)))
    }

    pub(in crate::work::tools::writer) fn writer_inspector(&self,s:&Session,cx:&Context<Self>)->Div {
        let c=self.c;
        let active=self.studio().right.unwrap_or(Panel::Properties);
        let detail=match active {Panel::Styles=>self.style_options(s,cx),Panel::Book=>self.book_options(s,cx),_=>self.chapter_details(s,cx)};
        let details = div().id(("write-right", active as usize)).size_full().overflow_y_scroll().child(detail);
        col().w_full().flex_1().min_h_0().bg(rgb(c.card))
            .child(self.scroll_region(details, &self.writer_panel_scroll(55), 55, cx))
    }
}
