use super::*;
use crate::writer::presets::Entry;

pub(in crate::work::tools::writer) const PARAGRAPHS: [(Command, &str, f32); 9] = [
    (Paragraph, "본문", 13.), (Heading1, "제목 1", 24.), (Heading2, "제목 2", 21.),
    (Heading3, "제목 3", 18.), (Heading4, "제목 4", 16.), (Heading5, "제목 5", 14.),
    (Heading6, "제목 6", 12.), (Blockquote, "인용", 13.), (CodeBlock, "코드", 13.),
];
pub(in crate::work::tools::writer) const BLOCKS: [(&str, &str); 7] = [
    ("", "문단 스타일 해제"), ("lead", "리드 문단"), ("subtitle", "부제"), ("note", "안내 상자"),
    ("warning", "주의 상자"), ("quotation", "인용 강조"), ("signature", "서명"),
];
pub(in crate::work::tools::writer) const INLINE: [(&str, &str); 5] = [
    ("", "글자 스타일 해제"), ("emphasis", "강조 글자"), ("muted", "보조 글자"),
    ("keyboard", "키보드 입력"), ("small", "작은 글자"),
];
pub(in crate::work::tools::writer) const MARKERS: [(&str, &str, u32, u32); 7] = [
    ("yellowMarker", "노란 형광펜", 0xfff176, 0x29291f), ("greenMarker", "초록 형광펜", 0xb9f6ca, 0x193b27),
    ("pinkMarker", "분홍 형광펜", 0xf8bbd0, 0x4a2233), ("blueMarker", "파란 형광펜", 0xb3e5fc, 0x173c4e),
    ("redPen", "빨간 펜", 0, 0xc62828), ("greenPen", "초록 펜", 0, 0x237538),
    ("", "하이라이트 제거", 0, 0),
];

pub(in crate::work::tools::writer) fn paragraph(s: &Session, at: usize) -> usize {
    let node = &s.flow.row(at).node;
    if node.kind == "heading" { node.attrs["level"].as_u64().unwrap_or(1).clamp(1, 6) as usize }
    else if node.kind == "codeBlock" { 8 }
    else if s.on(Style::Paragraph(Block::Quote), at) { 7 }
    else { 0 }
}

fn sample(key: &str, name: &'static str, c: Colors) -> Div {
    let ink = match key {
        "subtitle" | "muted" => c.muted, "note" => 0x203e60, "warning" => 0x6e4916,
        "emphasis" => 0x9f1239, "keyboard" => 0x263449, _ => c.ink,
    };
    let size = match key { "lead" => 15.6, "subtitle" => 14.3, "small" => 11., _ => 13. };
    let text = line(name, size, if key == "emphasis" { 700. } else { 440. }, ink);
    let mut item = row().w_full().flex_1();
    item = match key {
        "note" | "warning" => {
            let (bg, edge) = if key == "note" { (0xedf5ff, 0x6089bd) } else { (0xfff5df, 0xc58a2c) };
            item.border_l(px(4.)).border_color(rgb(edge)).bg(rgb(bg)).px(px(13.)).py(px(10.))
        }
        "keyboard" => item.font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })
            .bg(rgb(0xeef0f2)).border_1().rounded(px(3.)).border_color(rgb(0xcbd0d6)).px(px(4.)),
        "signature" => item.justify_end().italic(),
        "subtitle" => item.italic(),
        "quotation" => item.italic().border_l(px(3.)).border_color(rgb(0x85998a)).pl(px(13.)),
        _ => item,
    };
    item.child(text)
}

impl Desk {
    pub(super) fn paragraph_name(&self, s: &Session, at: usize) -> String {
        let name = &s.flow.row(at).node.attrs["paragraphFormat"]["name"];
        name.as_str().unwrap_or_else(|| editor_label(PARAGRAPHS[paragraph(s, at)].1)).to_owned()
    }

    pub(in crate::work::tools) fn writer_custom_menu(&self, pick: Choice, w: &Window, cx: &Context<Self>) -> Option<Div> {
        if let Choice::Ink(i) = pick { return Some(self.book_ink(i, cx)); }
        if pick == Choice::Date { return Some(self.book_calendar(w, cx)); }
        if !matches!(pick, Choice::Paragraph | Choice::Style | Choice::Marker) { return None; }
        let c = self.c;
        let t = self.studio();
        let s = t.session.as_ref()?;
        let at = t.body.read(cx).range().start;
        let marks = s.marks(at);
        let node = &s.flow.row(at).node;
        let mut list = col().w_full().flex_none().p(px(5.));
        let mut management = col().w_full().flex_none().px(px(5.)).pb(px(11.));
        let heading = |name: &'static str| row().w_full().px(px(9.)).pt(px(10.)).pb(px(5.)).flex_none()
            .child(label(name, 11., 400., c.muted));
        let rows = PARAGRAPHS.len() + t.presets.formats.as_ref().map_or(0, |lib| lib.records.len());
        let mut footer = 0.;
        let option = |i: usize, selected: bool, content: Div| {
            let pinned = pick == Choice::Paragraph && i >= rows;
            let id = if pinned { "writer-manage-format" } else { "writer-menu" };
            let n = content.w_full().flex_none().gap(px(10.))
                .when_else(pinned, |n| n.min_h(px(37.)).py(px(7.)).px(px(9.)).rounded(px(4.)).border_1().border_color(rgba(0)),
                    |n| n.min_h(px(interface::size(28.).max(35.))).px(px(10.)).py(px(6.)).rounded(px(6.)))
                .when(selected, |d| d.bg(rgb(c.tint)))
                .when(pinned && keyboard::was_focused((id, i), w), |d| d.bg(rgb(c.tint)).border_color(rgb(c.accent)));
            let button = click(n, (id, i), cx, move |d, w, cx| {
                d.menu = Menu::None;
                d.restore_control(true, w, cx);
                d.choose_style(pick, i, selected, w, cx);
            }).hover(move |n| if pinned { n.bg(rgb(c.tint)).border_color(rgb(c.accent)) } else { n.bg(rgb(c.tint)) });
            keyboard::checked(selected);
            button
        };
        match pick {
            Choice::Paragraph => {
                let own = node.attrs["paragraphFormat"]["id"].as_str();
                let current = paragraph(s, at);
                for (i, (cmd, title, size)) in PARAGRAPHS.into_iter().enumerate() {
                    let selected = own.is_none() && i == current;
                    let n = row()
                        .child(line(editor_label(title), size, if (1..=6).contains(&i) { interface::list_weight(690.) } else { 470. }, if selected { c.accent } else { c.ink })
                            .flex_1().when(i == 7, |n| n.italic().border_l(px(3.)).border_color(rgb(c.accent)).pl(px(8.)))
                            .when(i == 8, |n| n.font_family(if cfg!(windows) { "Consolas" } else { "Menlo" })))
                        .children(shortcuts::shortcut(cmd).map(|k| label(k, 10., 400., c.muted).flex_none()
                            .font_family(if cfg!(windows) { "Consolas" } else { "Menlo" }).text_size(px(10.))));
                    list = list.child(option(i, selected, n));
                }
                let mut next = PARAGRAPHS.len();
                if let Some(lib) = &t.presets.formats && !lib.records.is_empty() {
                    list = list.child(heading("사용자 정의 문단 형식"));
                    for f in &lib.records {
                        let size = f.0["fontSize"].as_f64().unwrap_or(14.).min(24.) as f32;
                        let weight = if f.0["bold"] == true { 700. } else { 450. };
                        let n = row().child(line(f.name().to_owned(), size, weight, c.ink)
                            .when(f.0["italic"] == true, |n| n.italic()));
                        list = list.child(option(next, own == Some(f.id()), n));
                        next += 1;
                    }
                }
                management = management.child(hairline(c.line).my(px(6.)));
                footer = 24.;
                let face = Lettering::workspace(13., 400., c.ink);
                let leading = (face.size * 1.44).round();
                for (i, (name, glyph)) in [("현재 문단에서 형식 만들기", "ToolPlus"), ("문단 형식 관리", "ToolSliders")].into_iter().enumerate() {
                    let lines = face.normal_lines(interface::tr(name), px(288. - 20. - 16. - 10.), None, w);
                    footer += (lines.len() as f32 * leading + 16.).max(37.);
                    management = management.child(option(next + i, false, row().child(icon(glyph, 16., c.ink))
                        .child(col().flex_1().min_w_0().children(lines.into_iter().map(|line| shaped_caption(line, leading))))));
                }
            }
            Choice::Style => {
                let inline = marks.iter().find(|m| m.kind == "inlineStyle").and_then(|m| m.attrs["preset"].as_str());
                for (i, &(key, title)) in BLOCKS.iter().chain(INLINE.iter()).enumerate() {
                    if i == 0 { list = list.child(heading("문단 스타일")); }
                    if i == BLOCKS.len() { list = list.child(heading("글자 스타일")); }
                    let selected = !key.is_empty() && if i < BLOCKS.len() { node.attr("blockStyle") == key } else { inline == Some(key) };
                    list = list.child(option(i, selected, row().child(sample(key, title, c))));
                }
            }
            Choice::Marker => {
                for (i, (preset, name, bg, ink)) in MARKERS.into_iter().enumerate() {
                    let selected = marks.iter().any(|m| m.kind == "highlight" && m.attrs["preset"] == preset);
                    let n = row().when(preset.is_empty(), |n| n.child(icon("ToolEraser", 15., c.ink)))
                        .when(!preset.is_empty(), |n| n.child(center().w(px(30.)).h(px(22.))
                            .when(bg != 0, |n| n.bg(rgb(bg))).child(label("Ab", 13., 500., ink))))
                        .child(line(name, 13., 470., c.ink));
                    list = list.child(option(i, selected, n));
                }
            }
            _ => return None,
        }
        // Only the samples scroll. The two management actions stay reachable
        // below a long set of custom formats, including at large UI sizes.
        let pinned = pick == Choice::Paragraph;
        let height = px((self.height - 26. - footer).max(80.));
        let scroll = &self.keys.scroll;
        let content = if keyboard::is_passive() {
            div().w_full().max_h(height).overflow_hidden().child(list.relative().top(self.popup_transition.closing_offset()))
        } else {
            let body = col().id("writer-format-items").max_h(height).w_full().overflow_y_scroll()
                .when(scroll.max_offset().y > px(0.), |d| d.pr(px(10.))).child(list);
            self.scroll_region(body, scroll, 77, cx).flex_initial().flex().flex_col()
        };
        Some(col().child(content).when(pinned, |d| d.child(management))
            .when(!keyboard::is_passive(), |d| d.on_mouse_move(cx.listener(Self::drag_in_panel))))
    }

    fn choose_style(&mut self, pick: Choice, i: usize, on: bool, w: &mut Window, cx: &mut Context<Self>) {
        match pick {
            Choice::Paragraph if i < PARAGRAPHS.len() => self.author_command(PARAGRAPHS[i].0, w, cx),
            Choice::Paragraph => {
                let n = i - PARAGRAPHS.len();
                let lib = self.studio().presets.formats.as_ref();
                if let Some(style) = lib.and_then(|l| l.records.get(n)) {
                    self.apply_paragraph(style.clone(), w, cx);
                } else {
                    self.open_presets(presets::Page::Formats, n == lib.map_or(0, |l| l.records.len()), w, cx);
                }
            }
            Choice::Style if i < BLOCKS.len() => self.writer_format(Style::Paragraph(Block::Style(if on { "" } else { BLOCKS[i].0 })), w, cx),
            Choice::Style => self.writer_preset("inlineStyle", if on { "" } else { INLINE[i - BLOCKS.len()].0 }, w, cx),
            Choice::Marker => self.writer_preset("highlight", MARKERS[i].0, w, cx),
            _ => {}
        }
    }
}
