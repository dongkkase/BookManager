use super::*;
use crate::shell::support::SupportBar;

const FAQ:[(&str,&str,&str);7]=[
    ("새 서재는 어디에서 연결하나요?","라이브러리 설정에서 책이 들어 있는 폴더를 추가하고 적용하세요. 파일은 원래 위치에 두고 목록을 갱신합니다.","라이브러리 관리"),
    ("파일 형식과 장르를 함께 찾으려면요?","폴더의 태그 검색에서 형식과 장르를 고르고 모두 일치하는 조건으로 검색하세요.","폴더"),
    ("읽던 위치에서 다시 시작하려면요?","대시보드에서 읽던 책과 진행률을 확인하세요. 최근 읽은 책 목록에서도 다시 열 수 있습니다.","대시보드"),
    ("여러 파일의 이름을 함께 바꾸려면요?","폴더에서 대상 파일을 선택하고 Shift+R을 누르세요. 기존 이름과 바뀔 이름을 확인한 뒤 적용하세요.","폴더"),
    ("다른 폴더의 중복 파일을 찾으려면요?","폴더에서 중복 검사를 실행하고 후보의 경로와 용량을 비교하세요. 같은 이름만으로 삭제 대상을 정하지 마세요.","폴더"),
    ("여러 권이 한 압축 파일에 들어 있습니다.","압축 파일 구조 정리에서 트리를 펼쳐 각 권의 내부 폴더와 출력 경로를 확인하세요. 일괄 규칙을 적용한 뒤 개별 이름을 조정할 수 있습니다.","압축 파일 구조 정리(평탄화)"),
    ("만화 페이지 순서가 섞여 있으면요?","내부 파일명 변경에서 이미지를 확인하며 이동 버튼이나 드래그로 순서를 바꾸세요. 실행 전에 새 파일명 순서를 검토하세요.","내부 파일명 변경"),
];

const EXAMPLES:[(&str,&str);2]=[
    ("버그 신고 예시","표지 격자에서 책 세 권을 선택한 뒤 목록 보기로 바꾸면 첫 번째 책만 선택됩니다. 세 권 모두 선택된 상태를 기대했습니다."),
    ("기능 제안 예시","최근에 자주 쓰는 검색 조건을 한 번에 불러오고 싶습니다. 매번 같은 장르와 형식을 지정하는 시간을 줄일 수 있습니다."),
];

struct Column<'a> {
    inner: f32,
    edge: f32,
    w: &'a Window,
}

impl Column<'_> {
    fn height(&mut self, logical: f32) -> Pixels {
        px(snapped_height(&mut self.edge, logical, self.w.scale_factor()))
    }

    fn heading(&mut self, title: &str, ink: u32) -> Div {
        let face = Lettering::listing(13., 700., ink);
        let step = leading(face.size, 1.55);
        shaped_caption(face.shape(interface::tr(title), self.w), self.height(step).into())
    }
}

impl Desk {
    fn help_description(&self, column: &mut Column, area: Passage, i: usize, text: &str, cx: &Context<Self>) -> Div {
        let face = Lettering::workspace(12., 400., self.c.muted);
        let paragraph = Paragraph::new(interface::tr(text), face, column.inner, leading(face.size, 1.7), column.w);
        let height = column.height(paragraph.height());
        self.selectable_paragraph(area, i, paragraph, cx).h(height).mb(px(12.))
    }

    fn guide_link(&self, column: &mut Column, g: &Guide, action: Action, title: &str, cx: &Context<Self>) -> Div {
        let c = self.c;
        let id = match action { Action::Follow(i) => 60 + i, Action::Link(i) => 70 + i, _ => unreachable!() };
        let face = Lettering::workspace(12., 550., c.accent);
        let step = leading(face.size, 1.45);
        let room = (column.inner - 20.).max(1.);
        let lines = face.normal_lines(title, px(room), None, column.w);
        let width = lines.iter().map(|line| f32::from(line.width)).fold(0., f32::max).min(room);
        let height = column.height(header_hit().max(31.).max(12. + step * lines.len() as f32));
        let node = row().gap(px(6.)).h(height).rounded(px(7.)).text_color(rgb(c.accent))
            .child(shaped_paragraph(lines, width, step).w(px(width))).child(icon("ArrowRight", 14., c.accent));
        row().w_full().flex_none().mb(px(9.)).child(self.guide_button(g, action, id, node, cx))
    }

    fn faq(&self, column: &mut Column, g: &Guide, i: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let open = g.expanded[i];
        let (title, detail, destination) = if let Some(&(title, text, link)) = FAQ.get(i) {
            (title, text, Some(link))
        } else {
            let (title, text) = EXAMPLES[i - FAQ.len()];
            (title, text, None)
        };
        let ink = if open { c.accent } else { c.ink };
        let face = Lettering::listing(12., 630., ink);
        let room = (column.inner - 23.).max(1.);
        let lines = face.normal_lines(interface::tr(title), px(room), None, column.w);
        let step = leading(face.size, 1.55);
        let height = column.height(26. + step * lines.len() as f32);
        let item = row().w_full().h(height).gap(px(9.))
            .child(grow().child(shaped_paragraph(lines, room, step).h(height - px(26.))))
            .child(icon(if open { "ChevronUp" } else { "ChevronDown" }, 14., ink));
        let mut block = col().w_full().flex_none()
            .when(i != 0 && i != FAQ.len(), |n| n.border_t_1().border_color(rgb(c.line)))
            .child(self.guide_button(g, Action::Question(i), 50 + i, item, cx));
        if open {
            block = block.child(self.help_description(column, if i < FAQ.len() { Passage::Help } else { Passage::Contact }, i, detail, cx));
            if let Some(title) = destination {
                block = block.child(self.guide_link(column, g, Action::Follow(i), interface::tr(title), cx));
            }
        }
        block
    }

    pub(super) fn help_view(&self, g: &Guide, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let inset = if g.dialog { 22. } else { 2. };
        let scrollbar = if g.support.max_offset().y > px(0.) { 10. } else { 0. };
        let width = width - scrollbar;
        let small = width < 750.;
        let gap = if small { 10. } else { 18. };
        let shortcut_room = if small { width - 20. } else { (width - gap * 2.) / 3. - 42. } - 72.;
        let shortcut_face = Lettering::listing(12., 660., c.ink);
        let mut shortcuts = if small { col() } else { row().items_stretch() }.w_full().flex_none().gap(px(gap)).mb(px(20.));
        for (i, (name, title, action, ink)) in [
            ("Folders", "서재 시작하기", Action::Manage, c.accent),
            ("Keyboard", "키보드로 작업하기", Action::Shortcut, c.good),
            ("History", "새 소식 살펴보기", Action::History, c.gold),
        ].into_iter().enumerate() {
            let tint = if i == 0 { c.tint } else { mix(c.card, ink, 0.1) };
            let tile = center().size(px(38.)).flex_none().rounded(px(9.)).bg(rgb(tint)).child(icon(name, 19., ink));
            let lines = shortcut_face.normal_lines(interface::tr(title), px(shortcut_room), None, w);
            let node = view::section(c).flex_row().items_center().gap(px(9.))
                .when(!small, |n| n.flex_1()).when(small, |n| n.w_full().p(px(9.)))
                .child(tile).child(grow().relative().top(px(1.)).child(shaped_paragraph(lines, shortcut_room, leading(shortcut_face.size, 1.44))))
                .child(icon("ChevronRight", 16., c.muted));
            shortcuts = shortcuts.child(self.guide_button(g, action, 10 + i, node, cx));
        }
        let left = if small { width } else { (width - gap) * 1.55 / 2.55 };
        let right = if small { width } else { width - gap - left };
        // Scroll height is rounded relative to the content, independent of the dialog's origin.
        let edge = if g.dialog && scrollbar == 0. { (self.height * 0.11).clamp(18., 112.).fract() } else { 0. };
        let mut column = Column { inner: left - 42., edge, w };
        let mut questions = view::section(c).child(column.heading("자주 묻는 질문", c.ink).mb(px(12.)));
        for i in 0..FAQ.len() {
            questions = questions.child(self.faq(&mut column, g, i, cx));
        }
        let mut column = Column { inner: right - 42., edge, w };
        let mut contact = view::section(c)
            .child(row().gap(px(9.)).mb(px(12.)).child(icon("BookOpen", 16., c.accent)).child(column.heading("도움말·문의", c.ink)));
        for (i, (title, site, _)) in LINKS.into_iter().enumerate() {
            let caption = format!("{} · {site}", interface::tr(title));
            contact = contact.child(self.guide_link(&mut column, g, Action::Link(i), &caption, cx));
        }
        for (i, text) in ["사용 중인 버전과 재현 순서를 적어 주세요. 공개 채널에 보낼 때는 경로·계정·인증 정보를 지워 주세요.",
            "아래 문구는 작성 예시입니다. 여기서 전송되지 않습니다."].into_iter().enumerate() {
            contact = contact.child(self.help_description(&mut column, Passage::Contact, i, text, cx));
        }
        for i in FAQ.len()..g.expanded.len() {
            contact = contact.child(self.faq(&mut column, g, i, cx));
        }
        let bar = if g.dialog { SupportBar::Dialog } else { SupportBar::Page };
        // The final paragraph and support block share one vertical margin.
        let space = if g.expanded.last() == Some(&true) { 0. } else { 12. };
        contact = contact.child(row().w_full().mt(px(space)).border_t_1().border_color(rgb(c.line)).pt(px(12.))
            .child(self.support_actions(true, bar, w, cx).ml(px(10.)).mb(px(4.))
                .pl(px(8.)).border_l_1().border_color(rgb(c.line))));
        // The support bar stays on one line. Only the part extending past
        // the card and the guide's right padding expands the scroll area.
        let bar_width = 10. + 1. + 8. + shell::support::support_actions_width(w);
        let overflow = (bar_width - column.inner - 21. - inset).round().max(0.);
        let grid = if small { col().child(questions.w(px(width))).child(contact.w(px(width))) } else {
            row().items_start().child(questions.w(px(left))).child(contact.w(px(right)).flex_none())
        };
        let body = col().id(if g.dialog { "guide-help-dialog" } else { "guide-help" }).size_full().min_h_0().overflow_scroll()
            .pl(px(inset)).pr(px(inset + scrollbar)).pt(px(if g.dialog { 4. } else { 0. }))
            .pb(px(if g.dialog { 20. } else { 12. })).child(shortcuts)
            .child(grid.w(px(width + overflow)).flex_none().gap(px(gap)));
        self.guide_scroller(g, body, cx).when(overflow > 0., |n| {
            n.pb(px(10.)).child(self.horizontal_bar(shell::Strip::Support, &g.support, width + inset * 2., overflow, cx))
        })
    }
}
