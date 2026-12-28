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

impl Desk {
    fn help_description(&self, area: Passage, i: usize, text: &'static str, cx: &Context<Self>) -> Div {
        let size = interface::size(12.);
        let block = div().text_size(px(size)).line_height(px(size * 1.7)).w_full().mb(px(12.))
            .text_color(rgb(self.c.muted));
        self.selectable(block, area, i, interface::tr(text).to_owned(), cx)
    }

    fn guide_link(&self, g: &Guide, action: Action, title: String, cx: &Context<Self>) -> Div {
        let c = self.c;
        let id = match action { Action::Follow(i) => 60 + i, Action::Link(i) => 70 + i, _ => unreachable!() };
        let node = row().gap(px(6.)).min_h(px(interface::row_height(31.))).py(px(6.)).rounded(px(7.))
            .text_size(px(interface::size(12.))).line_height(px(interface::size(12.) * 1.45))
            .font(interface::ui_font(550.)).text_color(rgb(c.accent))
            .child(div().min_w_0().child(title)).child(icon("ArrowRight", 14., c.accent));
        row().w_full().flex_none().mb(px(9.)).child(self.guide_button(g, action, id, node, cx))
    }

    fn faq(&self, g: &Guide, i: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let open = g.expanded[i];
        let (title, detail, destination) = if let Some(&(title, text, link)) = FAQ.get(i) {
            (title, text, Some(link))
        } else {
            let (title, text) = EXAMPLES[i - FAQ.len()];
            (title, text, None)
        };
        let ink = if open { c.accent } else { c.ink };
        let item = row().w_full().py(px(13.)).gap(px(9.))
            .child(paragraph(interface::tr(title).to_owned(), 12., ink).flex_1().min_w_0().font(interface::ui_font(630.)))
            .child(icon(if open { "ChevronUp" } else { "ChevronDown" }, 14., ink));
        let mut block = col().w_full().flex_none()
            .when(i != 0 && i != FAQ.len(), |n| n.border_t_1().border_color(rgb(c.line)))
            .child(self.guide_button(g, Action::Question(i), 50 + i, item, cx));
        if open {
            block = block.child(self.help_description(if i < FAQ.len() { Passage::Help } else { Passage::Contact }, i, detail, cx));
            if let Some(title) = destination {
                block = block.child(self.guide_link(g, Action::Follow(i), interface::tr(title).to_owned(), cx));
            }
        }
        block
    }

    pub(super) fn help_view(&self, g: &Guide, width: f32, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let inset = if g.dialog { 22. } else { 2. };
        let scrollbar = if g.support.max_offset().y > px(0.) { 10. } else { 0. };
        let width = width - scrollbar;
        let small = width < 750.;
        let gap = if small { 10. } else { 18. };
        let mut shortcuts = if small { col() } else { row().items_stretch() }.w_full().flex_none().gap(px(gap)).mb(px(20.));
        for (i, (name, title, action, ink)) in [
            ("Folders", "서재 시작하기", Action::Manage, c.accent),
            ("Keyboard", "키보드로 작업하기", Action::Shortcut, c.good),
            ("History", "새 소식 살펴보기", Action::History, c.gold),
        ].into_iter().enumerate() {
            let tint = if i == 0 { c.tint } else { mix(c.card, ink, 0.1) };
            let tile = center().size(px(38.)).flex_none().rounded(px(9.)).bg(rgb(tint)).child(icon(name, 19., ink));
            let node = view::section(c).flex_row().items_center().gap(px(9.))
                .when(!small, |n| n.flex_1()).when(small, |n| n.w_full().p(px(9.)))
                .child(tile).child(paragraph(interface::tr(title).to_owned(), 12., c.ink).font(interface::ui_font(660.)).flex_1().min_w_0())
                .child(icon("ChevronRight", 16., c.muted));
            shortcuts = shortcuts.child(self.guide_button(g, action, 10 + i, node, cx));
        }
        let mut questions = view::section(c).child(view::heading("자주 묻는 질문", c).mb(px(12.)));
        for i in 0..FAQ.len() {
            questions = questions.child(self.faq(g, i, cx));
        }
        let mut contact = view::section(c)
            .child(row().gap(px(9.)).mb(px(12.)).child(icon("BookOpen", 16., c.accent)).child(view::heading("도움말·문의", c)));
        for (i, (title, site, _)) in LINKS.into_iter().enumerate() {
            let caption = format!("{} · {site}", interface::tr(title));
            contact = contact.child(self.guide_link(g, Action::Link(i), caption, cx));
        }
        for (i, text) in ["사용 중인 버전과 재현 순서를 적어 주세요. 공개 채널에 보낼 때는 경로·계정·인증 정보를 지워 주세요.",
            "아래 문구는 작성 예시입니다. 여기서 전송되지 않습니다."].into_iter().enumerate() {
            contact = contact.child(self.help_description(Passage::Contact, i, text, cx));
        }
        for i in FAQ.len()..g.expanded.len() {
            contact = contact.child(self.faq(g, i, cx));
        }
        let bar = if g.dialog { SupportBar::Dialog } else { SupportBar::Page };
        contact = contact.child(row().w_full().mt(px(12.)).border_t_1().border_color(rgb(c.line)).pt(px(12.))
            .child(self.support_actions(true, bar, w, cx).ml(px(10.)).mb(px(4.))
                .pl(px(8.)).border_l_1().border_color(rgb(c.line)).flex_wrap().flex_shrink(1.)));
        let grid = if small { col().child(questions.w_full()).child(contact.w_full()) } else {
            row().items_start().child(questions.w(px((width - gap) * 1.55 / 2.55))).child(contact.flex_1())
        };
        col().id(if g.dialog { "guide-help-dialog" } else { "guide-help" }).size_full().min_h_0().overflow_y_scroll()
            .pl(px(inset)).pr(px(inset + scrollbar)).pt(px(if g.dialog { 4. } else { 0. }))
            .pb(px(if g.dialog { 20. } else { 12. })).child(shortcuts).child(grid.w_full().flex_none().gap(px(gap)))
    }
}
