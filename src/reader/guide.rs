use super::*;

pub(super) struct Hint(pub &'static str);

impl Render for Hint {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        div().rounded(px(6.)).px(px(10.)).py(px(7.)).bg(rgb(chrome().ink)).shadow(shadow(0x16273833,2.,8.))
            .child(label(self.0,12.,500.,chrome().card))
    }
}

const SEARCH: &str = if cfg!(target_os = "macos") { "⌘F" } else { "Ctrl+F" };
const WHEEL: &str = if cfg!(target_os = "macos") { "⌘+마우스 휠" } else { "Ctrl+마우스 휠" };

const SHORTCUTS: &[(&[&str], &str)] = &[
    (&["Tab"], "상단 툴바를 표시하거나 숨깁니다. 숨긴 상태에서는 창 위쪽에 마우스를 올려 잠시 표시할 수 있습니다."),
    (&["[ / ]"], "이전파일과 다음파일로 이동합니다."),
    (&["← / →", "↑ / ↓", "PageUp / PageDown"], "이전장과 다음장으로 이동합니다. 만화책의 좌우 키는 좌/우 방향키 설정을 따릅니다. ↑·PageUp은 이전, ↓·PageDown은 다음으로 이동하며, 스크롤 모드에서는 설정된 양만큼 본문을 스크롤합니다."),
    (&["마우스 휠"], "한장보기와 두장보기에서는 페이지를 넘기고, 스크롤에서는 본문을 스크롤합니다."),
    (&["스와이프"], "터치 화면에서 좌우로 스와이프해 이전장과 다음장으로 이동합니다."),
    (&["페이지 드래그"], "책넘김 효과에서는 페이지를 끌어서 넘깁니다. 텍스트 페이지는 바깥쪽 가장자리에서 끌고, 짧게 끌었다 놓으면 원래 페이지로 돌아옵니다."),
    (&["Home / End"], "현재 문서의 처음과 끝으로 이동합니다. 두장보기에서는 첫 펼침면과 마지막 펼침면으로, 스크롤 모드에서는 본문 맨 위와 맨 아래로 이동합니다."),
    (&["Space"], "TTS 도구 모음이 열린 동안 재생과 일시정지를 전환합니다."),
    (&["+ / -", WHEEL, "좌클릭+마우스 휠", "우클릭+마우스 휠"], "Ctrl/⌘+휠 또는 마우스 버튼+휠은 페이지 위의 포인터를 기준으로 확대/축소합니다. 100% 미만 구간과 페이지 밖 여백에서는 화면 중앙을 기준으로 합니다. 툴바와 +/- 키는 항상 중앙을 기준으로 조절합니다."),
    (&["0", "7", "8", "9"], "원본 크기, 가로 맞춤, 높이 맞춤, 전체 맞춤으로 전환합니다."),
    (&["B"], "현재 페이지를 책갈피로 추가합니다."),
    (&[SEARCH, "L"], "목차 및 검색 패널을 열고 검색 입력 또는 목차 탭으로 이동합니다."),
    (&["Enter", "F11", "더블클릭", "마우스 휠 클릭"], "뷰어 본문 또는 창 전체화면을 전환합니다."),
    (&["Esc"], "열린 패널을 닫고, 닫을 패널이 없으면 뷰어 창을 닫습니다."),
];

pub(super) fn tooltip(id:&str)->Option<&'static str> {
    Some(match id {
        "file-prev"=>"이전 파일  [","file-next"=>"다음 파일  ]",
        "first"=>"처음으로  Home","last"=>"끝으로  End",
        "prev"=>"왼쪽으로  ←","next"=>"오른쪽으로  →",
        "fit_width_or_height"=>"가로 맞춤  7","fit_height"=>"높이 맞춤  8",
        "show_full_size"=>"전체 맞춤  9","fit_to_page"=>"원본 크기  0",
        "read_mode_auto_page"=>"자동 보기","read_mode_one_page"=>"한장보기  1",
        "read_mode_double_page"=>"두장보기  2","read_mode_scroll"=>"스크롤  3",
        "tray-toggle"=>"슬라이드 바  T","bookmark"=>"책갈피 · 책갈피 추가 (B)",
        "rtl"=>"오른쪽에서 왼쪽","ltr"=>"왼쪽에서 오른쪽",
        "find"=>if cfg!(target_os="macos") {"목차 및 검색  ⌘ F"}else{"목차 및 검색  Ctrl + F"},
        "fullscreen"=>"전체 화면  Enter","help"=>"뷰어 사용법  F1","settings"=>"뷰어 설정  S",
        "dismiss"|"close-panel"=>"닫기  Esc","find-now"=>"검색  Enter",
        _=>return None,
    })
}

const TOPICS:[&str;5]=["단축키","툴바","설정","목차 및 검색","컨텍스트 메뉴"];
type GuideRow=(&'static str,&'static str,&'static str);

impl Reader {
    fn guide_rows(&self)->Vec<GuideRow> {
        let text=self.session.reflowable();
        let comic=self.session.kind=="comic";
        let fit=self.has_fit_choices();
        match self.help_topic {
            1=>{
                let mut rows=vec![
                    ("toolbar","툴바 표시","툴바를 숨긴 뒤 창 위쪽에 포인터를 올려 다시 고정할 수 있습니다."),
                    ("double_left","이전·다음 파일","열었던 목록에서 앞뒤 책을 엽니다. 좁은 창에서는 [ 와 ] 키를 사용하세요."),
                    ("previous_page","처음·끝","첫 쪽 또는 마지막 쪽으로 이동합니다."),
                    ("read_mode_auto_page","자동 보기","창 비율과 책의 종류에 따라 한 쪽과 두 쪽을 선택합니다."),
                    ("read_mode_scroll","스크롤","페이지를 세로로 이어서 읽습니다. 하단에서 스크롤 속도와 자동 이동을 설정합니다."),
                    ("ZoomIn","확대와 축소","배율을 누르면 조절하거나 100%로 초기화할 수 있습니다."),
                    ("slide_navigation","슬라이드 바","쪽 미리보기를 펼치고 원하는 쪽을 누릅니다."),
                    ("BookmarkFill","책갈피","현재 위치를 저장하거나 저장한 책갈피를 편집합니다."),
                    ("full_screen","전체 화면","현재 창을 화면 전체에 표시합니다."),
                    ("Settings","뷰어 설정","현재 형식의 보기 설정을 바꿉니다."),
                ];
                if text {rows.insert(8,("","TTS","목소리와 속도를 고르고 선택한 부분 또는 이어지는 본문을 읽습니다."));}
                if fit {rows.insert(5,("show_full_size","맞춤","화면 폭이나 높이, 전체 페이지, 원본 크기 중 하나를 고릅니다."));}
                rows
            }
            2=>{
                let mut rows=vec![
                    ("read_mode_double_page","페이지 효과","슬라이드와 페이드, 두장보기에서 책 넘김을 고릅니다. 스크롤이나 동작 줄이기에서는 전환 효과가 생략됩니다."),
                    ("","읽는 방향","책을 펼치는 순서와 좌우 방향키의 동작을 따로 설정합니다."),
                    ("","바깥 배경","단색 또는 표시된 페이지의 색을 활용하는 몰입형 배경을 선택합니다."),
                    ("RotateCcw","초기화","현재 형식의 보기 설정을 기본값으로 돌립니다. 독서 기록과 북마크는 유지됩니다."),
                ];
                if comic {rows.insert(1,("","표지 표시","첫 장을 따로 보거나 다음 장과 묶습니다. 가로 장은 단독으로 표시합니다."));}
                if text {
                    rows.insert(1,("","판형과 여백","화면 크기 또는 종이 판형을 고르고 좌우·상하 여백을 조절합니다."));
                    rows.insert(2,("","글꼴과 문단","글꼴, 배율과 간격을 조절하고 글 정렬, 세로쓰기, 줄바꿈, 머릿글과 쪽 번호를 선택합니다."));
                }
                if self.session.kind=="epub" {
                    rows.insert(1,("BookOpen","스타일","원본 스타일은 책의 서식을 사용합니다. 읽기 최적화에서 서체와 문단을 직접 조절합니다."));
                }
                rows
            }
            3=>{
                let mut rows=vec![
                    ("list_search","목차","목차에서 읽을 장을 고릅니다. 목차 정보가 없는 책은 목록이 비어 있습니다."),
                    ("BookmarkFill","북마크","기록한 위치로 돌아갑니다. 휴지통 아이콘으로 표시를 지울 수 있습니다."),
                ];
                if !comic {
                    rows.extend([
                        ("","하이라이트","표시한 문장으로 이동합니다. 하이라이트를 지워도 책의 원문은 유지됩니다."),
                        ("Search","검색결과","검색어를 입력하고 Enter를 누릅니다. 대소문자를 구분하며 최대 200건까지 표시합니다."),
                        ("","문장으로 이동","결과를 누르면 해당 쪽에서 찾은 문장이 강조됩니다. Esc로 검색 패널을 닫습니다."),
                    ]);
                }else{rows.push(("","이미지 문서","만화 이미지의 글자는 본문 검색이나 텍스트 선택을 지원하지 않습니다."));}
                rows
            }
            _=>{
                let mut rows=vec![
                    ("","마우스 휠","쪽 보기에서는 쪽을 넘기고 스크롤 보기에서는 본문을 이동합니다."),
                    ("","드래그","두장보기의 책 넘김 효과에서 바깥 가장자리를 끌면 종이가 따라옵니다. 짧게 끌면 돌아갑니다."),
                ];
                if comic {rows.push(("","단독 표시","두장보기에서 따로 볼 장을 우클릭해 단독 표시하거나 해제합니다."));}
                else {
                    rows.extend([
                        ("","본문 선택","글자를 드래그한 뒤 색상, 밑줄, 취소선 중 하나를 고르거나 복사합니다."),
                        ("Search","선택 문장 검색","이 책에서 찾거나 사전·번역에서 조회할 서비스를 고릅니다. 외부로 보낼 문장을 먼저 확인합니다."),
                    ]);
                }
                if self.session.kind=="epub" {rows.push(("","삽화와 링크","삽화를 눌러 확대하고 링크로 이동한 뒤 돌아오기 버튼으로 복귀합니다."));}
                rows
            }
        }
    }

    fn shortcut_guide(&self, width: f32, compact: bool) -> Div {
        let c = chrome();
        let mut card = card(c).w_full().rounded(c.round(12.)).py(px(8.)).px(px(20.));
        for &(keys, description) in SHORTCUTS {
            if keys == ["Space"] && !self.session.reflowable() { continue; }
            let (keys, description) = if keys[0] == "0" && !self.has_fit_choices() {
                (&keys[..1], "원본 크기로 표시하고 배율을 100%로 되돌립니다.")
            } else { (keys, description) };
            let mut keys_view = row().flex_none().flex_wrap().gap(px(5.)).justify_end()
                .max_w(px((width - 84.).max(140.) * if compact { 1. } else { 0.38 }));
            for &key in keys {
                keys_view = keys_view.child(center().flex_none().px(px(7.)).py(px(3.))
                    .rounded(c.round(5.)).border_1().border_b_2().border_color(rgb(c.line)).bg(rgb(c.soft))
                    .child(label(key, 11., 600., c.ink)));
            }
            card = card.child(row().w_full().flex_none().gap(px(9.)).py(px(9.))
                .when(compact, |n| n.flex_col().items_start())
                .when(keys[0] != "Tab", |n| n.border_t_1().border_color(rgb(c.line)))
                .child(help_text(description).when(!compact, |n| n.flex_1()))
                .child(keys_view));
        }
        card
    }

    pub(super) fn guide(&self, cx: &Context<Self>) -> Div {
        let c = chrome();
        let width = (self.viewport.w * 0.94).min(820.);
        let height = self.viewport.h * 0.84;
        let compact = self.viewport.w <= 720.;
        let mut tabs = row().w_full().flex_none().gap(px(4.)).flex_wrap().px(px(20.)).pt(px(12.)).pb(px(2.));
        for (i, topic) in TOPICS.into_iter().enumerate() {
            let active = i == self.help_topic;
            tabs = tabs.child(tap(cx, ("help-tab", i), Action::Help(i),
                center().px(px(11.)).min_h(px(31.)).py(px(6.)).rounded(c.round(7.))
                    .when(active, |n| n.bg(rgb(c.tint)))
                    .child(label(topic, 12., if active { 690. } else { 550. }, if active { c.accent } else { c.muted })))
                .hover(move |n| n.bg(rgb(if active { c.tint } else { c.hover }))));
        }
        let mut body = col().id("help-rows").w_full().flex_1().min_h_0().p(px(16.)).gap(px(10.))
            .overflow_y_scroll().track_scroll(&self.panel_scroll);
        if self.help_topic == 0 {
            body = body.child(self.shortcut_guide(width, compact));
        } else {
            if self.help_topic == 1 {
                body = body.child(help_text("버튼에 마우스를 올리면 기능과 사용할 수 있는 단축키가 표시됩니다.").flex_none());
            }
            for (symbol, title, explanation) in self.guide_rows() {
                let caption = row().gap(px(9.)).flex_none()
                    .when(!compact, |n| n.w(px(((width - 78.) * 0.275).max(180.))))
                    .when(!symbol.is_empty(), |n| n.child(center().size(px(32.)).flex_none()
                        .rounded(c.round(5.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                        .child(icon(symbol, 16., c.accent))))
                    .child(line(title, 13., 700., c.accent));
                body = body.child(row().w_full().items_start().gap(px(14.)).p(px(10.)).flex_none()
                    .bg(rgb(c.bg)).border_1().border_color(rgb(c.hover)).rounded(c.round(6.))
                    .when(compact, |n| n.flex_col().gap(px(6.)))
                    .child(caption).child(help_text(explanation).when(!compact, |n| n.flex_1())));
            }
        }
        let close = tap(cx, "dismiss", Action::Dismiss, center().size(px(34.)).rounded_full()
            .bg(rgb(c.hover)).child(icon("ReaderXmark", 14., c.ink)))
            .hover(move |n| n.bg(rgb(c.tint)))
            .tooltip(|_, cx| cx.new(|_| Hint("닫기  Esc")).into());
        let panel = at((self.viewport.w - width) * 0.5, (self.viewport.h - height) * 0.5, width, height)
            .flex().flex_col().bg(rgb(c.card)).rounded(c.round(14.)).border_1().border_color(rgb(c.line))
            .occlude().overflow_hidden().shadow(c.floating_shadow())
            .on_mouse_down_out(cx.listener(|s, _, w, cx| s.action(Action::Dismiss, w, cx)))
            .child(row().w_full().flex_none().pt(px(20.)).px(px(22.)).pb(px(16.))
                .child(c.heading("뷰어 사용법", 18., 700.)).child(grow()).child(close))
            .child(tabs).child(self.scrolling_panel(body, cx));
        at(0., 0., self.viewport.w, self.viewport.h).occlude().child(crate::style::backdrop(c.scrim(), 5.)).child(panel)
    }
}

fn help_text(text: &'static str) -> Div {
    div().min_w_0().text_size(px(crate::interface::size(12.))).font(crate::interface::ui_font(400.))
        .line_height(px(crate::interface::size(18.6))).text_color(rgb(chrome().ink))
        .child(crate::interface::tr(text))
}
