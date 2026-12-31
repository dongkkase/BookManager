use super::*;
use crate::style::{Lettering, shaped_caption, shaped_paragraph};

#[derive(Clone, Copy)]
enum Destination { Tab(Tab), Open(Tool) }

#[derive(Clone, Copy)]
struct Card {
    title: &'static str,
    hint: &'static str,
    icon: &'static str,
    route: Destination,
}

fn cards() -> [Vec<Card>; 3] {
    let tool = |v: Tool, hint, icon| Card {
        title: if v == Tool::Writer { "EPUB 에디터" } else { v.title() },
        icon, hint, route: Destination::Open(v),
    };
    let link = |t: Tab, hint| Card {
        title: if t == Tab::Renamer && interface::current() == interface::language("en") {
            "Inner File Renamer"
        } else { t.caption() },
        icon: t.icon(), hint, route: Destination::Tab(t),
    };
    [
        vec![
            tool(Tool::Cleaner, "줄바꿈과 공백, 문단 정리", "FileText"),
            tool(Tool::Writer, "장 구성부터 내보내기까지", "NotebookPen"),
            tool(Tool::Names, "분리된 한글과 파일명 확인", "FilePenLine"),
        ],
        vec![
            link(Tab::Organizer, "폴더 구조와 저장 경로 확인"),
            link(Tab::Renamer, "이미지 순서와 파일명 변경"),
            tool(Tool::Cover, "원본 표지와 후보 비교", "ImageOutline"),
            tool(Tool::Epub, "이미지와 내부 자료 용량 줄이기", "SlidersHorizontal"),
        ],
        vec![
            link(Tab::Metadata, "원본과 검색 결과를 대조해 편집"),
            tool(Tool::RemoveTags, "불필요한 장르와 태그 제거", "Minus"),
            tool(Tool::AddTags, "분류 추가와 권·화 정리", "Plus"),
        ],
    ]
}

fn card_index(group: usize, position: usize) -> usize { group * 12 + position }

impl Desk {
    pub(super) fn remember_tool_card(&mut self) {
        let tool = self.work.tools.current;
        // The legacy catalog remounts at the top, focuses its trigger, then
        // removes the shared file toolbar. Tabs that hide it keep their offset.
        self.keys.catalog_scroll.set_offset(point(px(0.), px(0.)));
        let toolbar = if self.queue_tool_open() { self.work.transfer.file_toolbar_height() } else { px(0.) };
        self.keys.return_card = cards().into_iter().enumerate().find_map(|(group, items)| {
            let position = items.iter().position(|item| matches!(item.route, Destination::Open(t) if t == tool))?;
            Some((("tool-entry", card_index(group, position)).into(), toolbar))
        });
    }

    pub(crate) fn catalog_open(&self) -> bool {
        self.work.tab == Tab::Tools && self.work.tools.current == Tool::Home
    }

    fn tool_groups(&self, width: f32, padding: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let item_height = (self.height * 0.1).clamp(76., 104.);
        let gap = (self.width * 0.015).clamp(12., 24.);
        let stacked = self.width <= 760.;
        let compact = !stacked && self.width <= 1030.;
        let padding = if compact { 13. } else { padding };
        let inner = (if stacked { width } else { (width - gap * 2.) / 3. }) - 2. * (padding + 1.);
        let inset = if compact { 2. } else { 8. };
        let spacing = (self.width * 0.011).clamp(10., 18.);
        let art = if compact { 34. } else { interface::size(34.).max(42.) };
        let text_width = (inner - inset * 2. - art - spacing - if compact { 0. } else { 16. + spacing }).max(1.);
        let caption = |text, points, weight, ink| {
            let font = Lettering::listing(points, weight, ink);
            let lines = font.wrap_lines(interface::tr(text), px(text_width), None, w);
            shaped_paragraph(lines, text_width, font.size * 1.5)
        };
        let key = |index| shell::BarButton::ToolAction("tool-entry", index);
        let highlight = |index| self.bar_hover.amount(key(index));
        let mut groups = if stacked { col().gap(px(24.)) } else { row().items_stretch().gap(px(gap)) }.w_full().flex_none();
        for (i, group) in cards().into_iter().enumerate() {
            let tone = [c.accent, c.good, c.gold][i];
            let title = ["텍스트와 편집", "압축과 이미지", "문서 및 메타데이터"][i];
            let count = format!("{}{}", group.len(), ["개", " tools", "件"][interface::current()]);
            let number = Lettering { spacing: -0.025, ..Lettering::workspace(13., 500., c.muted) }.shape(&count, w);
            let available = (inner - f32::from(number.width) - 12.).max(1.);
            let heading = Lettering { spacing: -0.025, ..Lettering::listing(16., 700., c.ink) };
            let heading = if c.classic {
                c.heading(title, 16., 700.).whitespace_normal().flex_1()
            } else {
                let lines = heading.normal_lines(interface::tr(title), px(available), None, w);
                col().w(px(available)).flex_none().children(lines.into_iter().map(|line| {
                    let height = style::shaped_height(&line, w);
                    shaped_caption(line, height)
                }))
            };
            let mut content = style::card(c).when_else(stacked, |v| v.w_full(), |v| v.flex_1())
                .p(px(padding))
                .child(row().w_full().justify_between().gap(px(12.)).mb(px(12.))
                    .child(heading).child(shaped_caption(number, interface::size(13.) * 1.5)));
            for (j, card) in group.into_iter().enumerate() {
                let index = card_index(i, j);
                let hovered = self.keys.catalog_hover == Some(index);
                let focused = self.keys.catalog_focus == Some(index);
                let amount = highlight(index);
                let divider = if j == 0 { 0. } else { 1. - amount.max(highlight(index - 1)) };
                let node = row().w_full().gap(px(spacing)).min_h(px(item_height))
                    .flex_none().px(px(inset)).py(px(16.))
                    .border_t_1().border_color(rgba((c.line << 8) | (255. * divider).round() as u32))
                    .rounded(c.round(10. * amount))
                    .when(amount > 0., |n| n.bg(rgb(mix(c.card, tone, 0.07 * amount))))
                    .when(focused, |n| n.shadow(vec![BoxShadow {
                        color: rgb(c.accent).into(), offset: point(px(0.), px(0.)),
                        blur_radius: px(0.), spread_radius: px(2.), inset: false,
                    }]))
                    .child(center().size(px(art)).flex_none().rounded(px(11.))
                        .bg(rgb(mix(c.card, tone, 0.12))).child(icon(card.icon, 21., tone)))
                    .child(col().flex_1().gap(px(4.))
                        .child(caption(card.title, 14., 670., c.ink))
                        .child(caption(card.hint, 13., 400., c.muted)))
                    .when(!compact, |n| n.child(icon("ChevronRight", 16., if hovered { tone } else { c.muted })));
                content = content.child(click(node, ("tool-entry", index), cx, move |s, w, cx| match card.route {
                    Destination::Tab(t) => {
                        s.select_tab(t, w, cx);
                        if s.work.tab == t { s.work.from_catalog.focus(w, cx); }
                    }
                    Destination::Open(t) => {
                        s.open_tool(t, Vec::new(), w, cx);
                        if s.work.tools.current == t && s.menu == Menu::None && s.focus.is_focused(w) {
                            s.work.from_catalog.focus(w, cx);
                        }
                    }
                }).hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(move |s, inside: &bool, _, cx| {
                    s.track_bar_hover(key(index), *inside);
                    if *inside || s.keys.catalog_hover == Some(index) {
                        s.keys.catalog_hover = inside.then_some(index);
                        cx.notify();
                    }
                })));
            }
            groups = groups.child(content);
        }
        groups
    }

    pub(super) fn tool_catalog(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let stacked = self.width <= 760.;
        let side = if self.width <= 1030. { 16. } else { (self.width * 0.03).clamp(20., 46.) };
        let gutter = if self.keys.catalog_scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let width = self.width.min(1680.) - 2. * side - gutter;
        let title = Lettering { spacing: -0.042, ..Lettering::listing(24., 700., c.ink) };
        let height = (title.size * 35. / 24.).round();
        let title = if c.classic { c.heading("파일 도구", 24., 740.).line_height(px(height)) }
            else { shaped_caption(title.shape(interface::tr("파일 도구"), w), height) };
        let padding = (self.width * 0.017).clamp(14., 26.);
        let head = if stacked { col().gap(px(13.)).items_start() } else { row().justify_between().gap(px(12.)) };
        let head = head.w_full().mb(px((self.width * 0.02).clamp(16., 28.))).flex_none()
            .child(col().gap(px(9.)).track_focus(&self.work.from_catalog).child(title)
                .child(label("작업할 파일과 목적에 맞는 도구를 선택하세요.", 14., 400., c.muted).line_height(px(interface::size(14.) * 1.6)).whitespace_normal()))
            .child(self.controls(keyboard::Area::Toolbar, |_| {
                button(outline(c).h(px(style::header_hit())).px(px(12.)).child(icon("Settings", 16., c.ink))
                    .child(label("파일 처리 설정", 12., 580., c.ink)), "tool-settings", c, cx,
                    |s, w, cx| s.open_preference_page(1, w, cx))
            }));
        let groups = self.controls(keyboard::Area::Catalog, |s| s.tool_groups(width, padding, w, cx));
        let future = ["텍스트 인코딩 변환", "텍스트 분할/병합", "TXT → EPUB", "TXT → PDF", "이미지 → PDF",
            "이미지 해상도 변경", "AI 화질 향상", "PDF 분할/병합", "PDF OCR"];
        let mut badges = row().flex_wrap().gap(px(8.)).w_full();
        for name in future {
            badges = badges.child(label(name, 12., 400., c.muted).line_height(px(interface::size(12.) * 1.5)).py(px(8.)).px(px(11.)).bg(rgb(c.soft))
                .border_1().border_color(rgb(c.line)).rounded(px(7.)));
        }
        let upcoming = style::card(c).w_full().mt(px((self.width * 0.015).clamp(12., 24.))).gap(px(16.)).p(px(padding))
            .child(c.heading("준비 중", 16., interface::list_weight(700.)).line_height(px(interface::size(16.) * 1.5))).child(badges);
        let scroll = &self.keys.catalog_scroll;
        let body = col().id("tool-catalog").size_full().overflow_y_scroll()
            .pl(px(side)).pr(px(side + gutter))
            .pt(px(if stacked { 18. } else { side })).pb(px(if stacked { 26. } else { side }))
            .child(head).child(groups).child(upcoming);
        col().size_full().items_center().when(!c.backdrop, |n| n.bg(rgb(c.bg)))
            .child(self.scroll_region(body, scroll, 22, cx).max_w(px(1680.)))
    }
}
