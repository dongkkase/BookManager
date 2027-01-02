//! Empty states after a library is connected. The registration prompt,
//! reading history and daily picks depend on different sets of books.
use super::*;
use crate::shell::BarButton;

pub(crate) fn empty_section(glyph: &'static str, size: f32, title: &'static str, message: &'static str, c: Colors) -> Div {
    let line_height = leading(interface::size(12.), 1.6);
    let text = |value: &'static str, weight, ink| label(value, 12., weight, ink)
        .whitespace_normal().line_height(px(line_height));
    let height = 2. * (22. + 1.) + size + 2. * (9. + line_height);
    center().w_full().flex_col().min_h(px(height.max(135.))).gap(px(9.)).py(px(22.)).px(px(16.))
        .border_1().border_color(rgb(c.line)).bg(rgb(c.soft)).rounded(c.card_radius()).text_center()
        .child(icon(glyph, size, c.muted))
        .child(text(title, interface::list_weight(650.), c.ink))
        .child(text(message, 450., c.muted))
}

impl Desk {
    pub(super) fn library_button(&self, settings: bool, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let id = if settings { "empty-library-settings" } else { "open-library" };
        let key = BarButton::Dashboard(id, 0);
        let hover = self.bar_hover.amount(key);
        let color = mix(c.ink, c.accent, hover);
        let button = lettering::control(12., 560., color);
        let title = interface::tr(if settings { "라이브러리 설정" } else { "라이브러리 열기" });
        let item = outline(c).h_auto().min_h(px(header_hit())).rounded(c.round(9.)).px(px(13.)).py(px(9.))
            .bg(rgb(mix(c.card, c.soft, hover))).shadow(c.card_shadow())
            .when(!settings, |n| n.child(icon("LibraryBig", 16., color)))
            .child(shaped_caption(button.shape(title, w), leading(button.size, 1.5)))
            .when(settings, |n| n.child(icon("ChevronRight", 16., color)));
        self.bar_button(click(item, id, cx, move |s, w, cx| {
            if settings { s.open_library_settings(w, cx); }
            else if let Some(id) = s.last_library() { s.open_library_root(id, w, cx); }
        }), key, cx)
    }

    pub(super) fn registered_empty(&self, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let room = width - 40. - 25. - 24. - 51. - caption_width(w, "라이브러리 설정", 12., 560.);
        let stack = room < interface::size(120.);
        let text = col().gap(px(4.)).flex_1()
            .child(c.heading("라이브러리를 채워 보세요", 17., 720.)
                .whitespace_normal().line_height(px(interface::size(23.8))))
            .child(label("표시할 도서가 없습니다. 라이브러리 설정에서 등록한 폴더와 검색 인덱스를 확인하세요.",
                12., 450., c.muted).whitespace_normal().line_height(px(interface::size(19.2))));
        let heading = row().gap(px(12.)).child(icon("BookOpen", 25., c.ink)).child(text);
        let container = if stack { col().items_start().child(heading.w_full()) }
            else { row().child(heading.flex_1()) };
        container.w_full().flex_none().py(px(14.)).px(px(20.)).gap(px(12.))
            .rounded(c.card_radius()).bg(rgb(c.soft)).child(self.library_button(true, w, cx))
    }

    pub(super) fn empty_history(&self, max: f32, w: &Window) -> Div {
        let width = max * if max <= 420. { 0.9 } else { 0.65 };
        let note = Lettering { size: interface::size(13.), weight: 450., spacing: -0.02, ink: 0xe2eaff };
        let panel = col().flex_1().justify_center().items_start().gap(px(9.)).mt(px(12.));
        if self.lib.activity.checking {
            return panel.child(onboard::prose("최근 읽은 항목을 불러오는 중...", note, width, 1.6, w));
        }
        let heading = Lettering { size: interface::size(24.), weight: 720., spacing: -0.02, ink: 0xffffff };
        panel.child(onboard::prose("아직 읽기 기록이 없습니다", heading, width, 1.3, w))
            .child(onboard::prose("책을 열면 이곳에서 다시 찾고 이어서 읽을 수 있습니다.", note, width, 1.6, w))
    }

    fn empty_picks_message(&self) -> &'static str {
        if self.daily.loading() { "오늘의 추천 도서를 고르는 중..." }
        else { "추천할 읽지 않은 첫 권이나 단독권이 없습니다." }
    }

    pub(super) fn empty_picks_height(&self, card: &layout::Recommendation, w: &Window) -> f32 {
        let width = (card.width - 2. * (card.pad + 1.)).max(1.);
        let copy = Lettering { size: interface::size(13.), weight: 450., spacing: -0.02, ink: self.c.muted };
        let lines = copy.wrap_lines(interface::tr(self.empty_picks_message()), px(width), None, w);
        card.top + header_hit() + 12. + 38. + card.gap + 1.5 * copy.size * lines.len() as f32 + 12. + 2.
    }

    pub(super) fn empty_picks(&self, gap: f32) -> Div {
        let c = self.c;
        center().flex_1().w_full().flex_col().gap(px(gap)).mt(px(12.)).text_center()
            .child(icon("BookOpen", 38., c.muted))
            .child(label(self.empty_picks_message(), 13., 450., c.muted)
                .whitespace_normal().line_height(px(interface::size(19.5))))
    }
}
