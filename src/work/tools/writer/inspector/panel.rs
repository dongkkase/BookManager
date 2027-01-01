use super::*;

fn color(value:&Value,default:u32)->u32 {
    value.as_str().and_then(|v|u32::from_str_radix(v.strip_prefix('#')?,16).ok()).unwrap_or(default)
}

fn preview_cover(f: &Inspector, p: &Project, width: f32) -> Div {
    let body = center().w_full().mt(px(3.)).overflow_hidden().flex_none();
    if p.cover["mode"] == "image" {
        let Some(pic) = &f.picture else { return body; };
        let size = pic.size(0);
        let ratio = u32::from(size.height) as f32 / u32::from(size.width).max(1) as f32;
        return body.h(px((width * ratio).min(300.)))
            .child(img(pic.clone()).object_fit(ObjectFit::Contain).size_full());
    }
    // Keep the 1200 × 1800 cover geometry independent of the application's font size.
    let scale = width.min(200.) / 1200.;
    let unit = |n: f32| px(n * scale);
    let bg = color(&p.cover["background"], 0x253c34);
    let fg = color(&p.cover["color"], 0xf5f0df);
    let mut design = div().relative().flex_none().w(unit(1200.)).h(unit(1800.))
        .bg(rgb(bg)).text_color(rgb(fg)).overflow_hidden()
        .font_family(if cfg!(target_os = "macos") { "AppleMyungjo" } else { "Batang" });
    for y in [190., 1560.] {
        design = design.child(div().absolute().left(unit(120.)).top(unit(y)).w(unit(960.)).h(px(1.))
            .bg(rgb(mix(bg, fg, scale * 2.))));
    }
    let text = |value: String, baseline: f32, size: f32| div().absolute().left(unit(120.)).top(unit(baseline - size))
        .w(unit(1080.)).line_height(unit(size * 1.24)).text_size(unit(size)).whitespace_nowrap()
        .overflow_hidden().child(value);
    design = design.child(text(p.meta("publisher").to_string(), 330., 28.))
        .child(text(p.cover["subtitle"].as_str().unwrap_or_default().to_string(), 1430., 30.))
        .child(text(p.meta("author").to_string(), 1660., 36.));
    let chars = p.meta("title").chars().take(112).collect::<Vec<_>>();
    for (i, chunk) in chars.chunks(14).enumerate() {
        design = design.child(text(chunk.iter().collect(), 560. + i as f32 * 100., 64.));
    }
    body.child(design)
}

impl Desk {
    fn inspector_field(&self, p: &Project, i: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let f = &self.studio().inspector;
        let height = property_height(i);
        let color_field = matches!(i, 9 | 10 | 16..19);
        let input = row().relative().min_w_0().flex_1().gap(px(6.)).px(px(9.)).rounded(px(5.))
            .h(px(height)).bg(rgb(c.soft)).text_size(px(interface::size(11.)))
            .when(color_field, |v| v.font_family(interface::code_family()).font_weight(FontWeight::NORMAL))
            .border_1().border_color(rgb(if f.invalid[i] { c.danger } else { c.line }));
        let input = if i == 5 { input.child(f.fields[i].clone()) } else { TextInput::padded(&f.fields[i], input) };
        let input = input.id(("book-property", i))
            .when(f.fields[i].focus_handle(cx).is_focused(w), |n| n.child(style::visible_ring(c.accent, 9., 4.)));
        let mut line = row().w_full().gap(px(7.)).flex_none();
        if color_field {
            let sample = color(read(p, i), c.ink);
            let swatch = center().w(px(38.)).h(px(height)).flex_none().px(px(5.)).py(px(7.)).rounded(px(5.))
                .bg(rgb(c.soft)).border_1().border_color(rgb(c.line))
                .child(div().size_full().border_1().border_color(rgb(if c.dark { c.edge } else { 0x8f8f8f })).bg(rgb(sample)));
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
        let title = label(editor_label(property(i).1), 11., 400., c.muted).line_height(px(inspector_step()));
        let title = if color_field { title.id(("book-color-label", i)) } else { TextInput::label(&f.fields[i], title, cx) };
        col().w_full().gap(px(7.)).flex_none().child(title).child(line.child(input))
    }

    pub(in crate::work::tools::writer) fn inspector_action(&self, title: &'static str, id: &'static str, cx: &Context<Self>,
        action: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static) -> Div {
        let c = self.c;
        let key = crate::shell::BarButton::ToolAction(id, 0);
        let node = center().h(px(action_height())).px(px(11.)).rounded(px(7.))
            .bg(rgb(mix(c.card, c.tint, self.bar_hover.amount(key))))
            .border_1().border_color(rgb(c.line)).child(label(title, 12., 400., c.ink));
        row().w_full().flex_none().child(self.bar_button(click(node, id, cx, action), key, cx))
    }

    fn book_options(&self, s: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let f = &self.studio().inspector;
        let c = self.c;
        let p = s.project();
        let mut pane = col().w_full().gap(px(13.)).px(px(13.)).py(px(16.))
            .child(label(editor_label("책 정보"), 11., interface::list_weight(600.), c.ink).line_height(px(inspector_step())).mb(px(2.)));
        if !f.valid() {pane=pane.child(muted(crate::interface::tr(&f.error).to_owned(),c));}
        for i in 0..8 {
            pane = pane.child(if i == 4 { self.publication_field(w, cx) } else { self.inspector_field(p, i, w, cx) });
        }
        pane = pane.child(hairline(c.line).mt(px(9.)).mb(px(5.))).child(label("표지", 11., interface::list_weight(600.), c.ink).line_height(px(inspector_step())).mb(px(2.)))
            .child(self.book_dropdown(Choice::CoverMode, "book-cover-mode", "표지", cx));
        if p.cover["mode"] == "design" {
            for i in 8..11 { pane = pane.child(self.inspector_field(p, i, w, cx)); }
        } else if p.cover["mode"] == "image" {
            pane = pane.child(self.book_dropdown(Choice::CoverImage, "book-cover-image", "이미지 표지", cx))
                .child(self.inspector_action("이미지 삽입", "book-import-image", cx, |d, w, cx| {
                    d.pick_writer_asset(assets::AssetUse::Cover, w, cx);
                }));
        }
        if p.cover["mode"] == "design" || p.cover["mode"] == "image" && f.picture.is_some() {
            pane = pane.child(preview_cover(f, p, (width - 26.).max(1.)));
        } else if p.cover["mode"] == "none" {
            pane = pane.pb(px(29.));
        }
        pane
    }

    fn style_options(&self, s: &Session, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = s.project();
        let f = &self.studio().inspector;
        let hint = |title: &'static str| {
            let face = Lettering::workspace(11., 400., c.muted);
            let inner = (width - 26.).max(1.);
            shaped_paragraph(face.normal_lines(interface::tr(title), px(inner), None, w), inner, leading(face.size, 1.7))
        };
        let mut pane = col().w_full().gap(px(13.)).px(px(13.)).py(px(16.))
            .child(label("책 기본 서식", 11., interface::list_weight(600.), c.ink).line_height(px(inspector_step())).mb(px(2.)))
            .child(hint("책 전체의 기본 모양입니다. 툴바에서 지정한 글자·문단 서식과 공통·장별 CSS에 따라 일부 모양이 달라질 수 있습니다."));
        if !f.valid() { pane = pane.child(muted(interface::tr(&f.error).to_owned(), c)); }
        let mut strip = row().w_full().flex_none().my(px(2.)).gap(px(7.));
        for (i, (key, title)) in [("literary", "문학"), ("modern", "모던"), ("quiet", "여백")].into_iter().enumerate() {
            let v = crate::writer::preset(key);
            let sample = center().w_full().h(px(59.)).rounded(px(5.))
                .bg(rgb(color(&v["background"], c.card)))
                .child(label("Aa", 26., 400., color(&v["accent"], c.accent)).font_family("Georgia"));
            let tile = col().flex_1().min_w_0().items_center().rounded(px(5.)).gap(px(8.))
                .child(sample).child(label(title, 10., 400., c.ink).line_height(px((interface::size(10.) * 1.47).round())));
            strip = strip.child(click(tile, ("book-preset", i), cx, move |d, w, cx| d.set_book("preset", key, w, cx)));
        }
        pane = pane.child(strip).child(self.book_dropdown(Choice::BookFont, "book-font", "글꼴", cx))
            .child(self.inspector_action("폰트 가져오기", "book-import-font", cx,
                |d, w, cx| d.pick_writer_asset(assets::AssetUse::Font, w, cx)));
        for j in 0..NUMBERS.len() { pane = pane.child(self.style_slider(p, j, cx)); }
        for i in 16..19 { pane = pane.child(self.inspector_field(p, i, w, cx)); }
        pane.child(hairline(c.line).mt(px(9.)).mb(px(5.)))
            .child(label("공통 CSS", 11., interface::list_weight(600.), c.ink).line_height(px(inspector_step())).mb(px(2.)))
            .child(col().w_full().flex_none().child(hint("책 전체에 적용할 CSS와 프리셋을 관리합니다."))
                .child(self.inspector_action("공통 CSS", "book-common", cx, |d, w, cx| d.source_tab(Some(false), w, cx))))
    }

    pub(in crate::work::tools::writer) fn writer_inspector(&self,s:&Session,width:f32,w:&Window,cx:&Context<Self>)->Div {
        let c=self.c;
        let active=self.studio().right.unwrap_or(Panel::Properties);
        let scroll = self.writer_panel_scroll(55);
        let reserve = active != Panel::Properties && scroll.max_offset().y > px(0.);
        let detail = match active {
            Panel::Styles => self.style_options(s, width - if reserve { 10. } else { 0. }, w, cx),
            Panel::Book => self.book_options(s, width - if reserve { 10. } else { 0. }, w, cx),
            _ => self.chapter_details(s, width, w, cx),
        };
        let details = div().id(("write-right", active as usize)).size_full().overflow_y_scroll()
            .when(reserve, |p| p.pr(px(10.)))
            .child(detail);
        col().w_full().flex_1().min_h_0().bg(rgb(c.card))
            .child(self.scroll_region(details, &scroll, 55, cx))
    }
}
