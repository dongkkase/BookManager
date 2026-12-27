use super::*;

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
    let link = |t: Tab, hint| Card { title: t.caption(), icon: t.icon(), hint, route: Destination::Tab(t) };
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

impl Desk {
    pub(crate) fn catalog_open(&self) -> bool {
        self.work.tab == Tab::Tools && self.work.tools.current == Tool::Home
    }

    fn tool_groups(&self, stacked: bool, compact: bool, padding: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let item_height = (self.height * 0.1).clamp(76., 104.);
        let gap = (self.width * 0.015).clamp(12., 24.);
        let highlighted = |index| self.keys.catalog_hover == Some(index) || self.keys.catalog_focus == Some(index);
        let mut groups = if stacked { col().gap(px(24.)) } else { row().items_stretch().gap(px(gap)) }.w_full().flex_none();
        for (i, group) in cards().into_iter().enumerate() {
            let tone = [c.accent, c.good, c.gold][i];
            let title = ["텍스트와 편집", "압축과 이미지", "문서 및 메타데이터"][i];
            let mut content = style::card(c).when_else(stacked, |v| v.w_full(), |v| v.flex_1())
                .p(px(if compact { 13. } else { padding }))
                .child(row().w_full().gap(px(12.)).mb(px(12.))
                    .child(c.heading(title, 16., 700.).line_height(px(interface::size(16.) * 1.5)).whitespace_normal().flex_1())
                    .child(label(interface::translated!("{}개", group.len()), 13., 500., c.muted)));
            for (j, card) in group.into_iter().enumerate() {
                let index = i * 12 + j;
                let hovered = self.keys.catalog_hover == Some(index);
                let focused = self.keys.catalog_focus == Some(index);
                let divider = j > 0 && !highlighted(index) && !highlighted(index - 1);
                let node = row().w_full().gap(px((self.width * 0.011).clamp(10., 18.))).min_h(px(item_height))
                    .flex_none().px(px(if compact { 2. } else { 8. })).py(px(16.))
                    .border_t_1().border_color(if divider { rgb(c.line) } else { rgba(0) })
                    .rounded(c.round(0.))
                    .when(hovered || focused, |n| n.bg(rgb(mix(c.card, tone, 0.07))).rounded(c.round(10.)))
                    .when(focused, |n| n.shadow(vec![BoxShadow {
                        color: rgb(c.accent).into(), offset: point(px(0.), px(0.)),
                        blur_radius: px(0.), spread_radius: px(2.), inset: false,
                    }]))
                    .child(center().size(px(if compact { 34. } else { 42. })).flex_none().rounded(px(11.))
                        .bg(rgb(mix(c.card, tone, 0.12))).child(icon(card.icon, 21., tone)))
                    .child(col().flex_1().gap(px(4.))
                        .child(label(card.title, 14., 670., c.ink).line_height(px(interface::size(14.) * 1.5)).whitespace_normal())
                        .child(label(card.hint, 13., 400., c.muted).line_height(px(interface::size(13.) * 1.5)).whitespace_normal()))
                    .when(!compact, |n| n.child(icon("ChevronRight", 16., if hovered { tone } else { c.muted })));
                content = content.child(click(node, ("tool-entry", index), cx, move |s, w, cx| match card.route {
                    Destination::Tab(t) => s.select_tab(t, w, cx),
                    Destination::Open(t) => s.open_tool(t, Vec::new(), w, cx),
                }).on_hover(cx.listener(move |s, inside: &bool, _, cx| {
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

    pub(super) fn tool_catalog(&mut self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let usable = self.width / interface::scale().max(1.);
        let stacked = usable <= 760.;
        let compact = !stacked && usable <= 1030.;
        let side = if usable <= 1030. { 16. } else { (self.width * 0.03).clamp(20., 46.) };
        let padding = (self.width * 0.017).clamp(14., 26.);
        let head = if stacked { col().gap(px(13.)).items_start() } else { row().justify_between().gap(px(12.)) };
        let head = head.w_full().mb(px((self.width * 0.02).clamp(16., 28.))).flex_none()
            .child(col().gap(px(9.)).child(c.heading("파일 도구", 24., 740.).line_height(px(interface::size(24.) * 35. / 24.)))
                .child(label("작업할 파일과 목적에 맞는 도구를 선택하세요.", 14., 400., c.muted).line_height(px(interface::size(14.) * 1.6)).whitespace_normal()))
            .child(self.controls(keyboard::Area::Toolbar, |_| {
                button(outline(c).px(px(12.)).child(icon("Settings", 16., c.muted))
                    .child(label("파일 처리 설정", 12., 580., c.ink)), "tool-settings", c, cx,
                    |s, w, cx| s.open_preference_page(1, w, cx))
            }));
        let groups = self.controls(keyboard::Area::Catalog, |s| s.tool_groups(stacked, compact, padding, cx));
        let future = ["텍스트 인코딩 변환", "텍스트 분할/병합", "TXT → EPUB", "TXT → PDF", "이미지 → PDF",
            "이미지 해상도 변경", "AI 화질 향상", "PDF 분할/병합", "PDF OCR"];
        let mut badges = row().flex_wrap().gap(px(8.)).w_full();
        for name in future {
            badges = badges.child(label(name, 12., 400., c.muted).line_height(px(interface::size(12.) * 1.5)).py(px(8.)).px(px(11.)).bg(rgb(c.soft))
                .border_1().border_color(rgb(c.line)).rounded(px(7.)));
        }
        let upcoming = style::card(c).w_full().mt(px((self.width * 0.015).clamp(12., 24.))).gap(px(16.)).p(px(padding))
            .child(c.heading("준비 중", 16., 700.).line_height(px(interface::size(16.) * 1.5))).child(badges);
        let scroll = &self.keys.catalog_scroll;
        let gutter = if scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let body = col().id("tool-catalog").size_full().overflow_y_scroll()
            .pl(px(side)).pr(px(side + gutter))
            .pt(px(if stacked { 18. } else { side })).pb(px(if stacked { 26. } else { side }))
            .child(head).child(groups).child(upcoming);
        col().size_full().items_center().when(!c.backdrop, |n| n.bg(rgb(c.bg)))
            .child(self.scroll_region(body, scroll, 22, cx).max_w(px(1680.)))
    }
}
