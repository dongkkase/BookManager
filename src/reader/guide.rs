use super::*;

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

pub(super) fn page_hint(action: Action, reversed: bool) -> Option<&'static str> {
    Some(match action {
        Action::Boundary(false) => "처음으로 (Home)",
        Action::Boundary(true) => "끝으로 (End)",
        Action::Move(-1) if reversed => "이전장 (→ / ↑ / PageUp)",
        Action::Move(-1) => "이전장 (← / ↑ / PageUp)",
        Action::Move(1) if reversed => "다음장 (← / ↓ / PageDown)",
        Action::Move(1) => "다음장 (→ / ↓ / PageDown)",
        _ => return None,
    })
}

pub(super) fn tooltip(id: &str, action: Action, active: bool) -> Option<&'static str> {
    Some(match id {
        "file-prev" => "이전파일 ([)",
        "file-next" => "다음파일 (])",
        "fit_width_or_height" => "가로 맞춤 (7)",
        "fit_height" => "높이 맞춤 (8)",
        "show_full_size" => "전체 맞춤 (9)",
        "fit_to_page" => "원본 크기 (0)",
        "read_mode_auto_page" => "자동 보기",
        "read_mode_one_page" => "한장보기",
        "read_mode_double_page" => "두장보기",
        "read_mode_scroll" => "스크롤",
        "tray-toggle" if active => "슬라이드 탐색 바 숨기기",
        "tray-toggle" => "슬라이드 탐색 바 표시",
        "bookmark" => "책갈피 · 책갈피 추가 (B)",
        "rtl" => "읽기방향: 오른쪽에서 왼쪽",
        "ltr" => "읽기방향: 왼쪽에서 오른쪽",
        "find" if cfg!(target_os = "macos") => "목차 및 검색 (⌘F / L)",
        "find" => "목차 및 검색 (Ctrl+F / L)",
        "fullscreen" => "전체화면 전환 (F11 / Enter)",
        "help" => "사용법",
        "settings" => "뷰어 설정",
        "dismiss" | "close-panel" => "닫기",
        "find-now" => "검색",
        _ => return page_hint(action, matches!((id, action), ("prev", Action::Move(1)) | ("next", Action::Move(-1)))),
    })
}

const TOPICS:[&str;5]=["단축키","툴바","설정","목차 및 검색","컨텍스트 메뉴"];
type GuideRow=(&'static str,&'static str,&'static str);

impl Reader {
    fn guide_rows(&self) -> &'static [GuideRow] {
        match self.help_topic {
            1 => &[
                ("toolbar", "툴바 표시", "상단 툴바를 표시하거나 숨깁니다. 숨긴 상태에서는 창 위쪽에 마우스를 올려 잠시 표시할 수 있습니다."),
                ("ReaderAnglesLeft", "이전파일 ([)", "현재 파일과 같은 목록에서 이전 파일을 엽니다."),
                ("ReaderAnglesRight", "다음파일 (])", "현재 파일과 같은 목록에서 다음 파일을 엽니다."),
                ("ReaderBackwardStep", "처음으로", "Home 키와 같이 현재 문서의 처음으로 이동합니다. 상단 툴바와 하단 탐색바에서 사용할 수 있습니다."),
                ("ReaderAngleLeft", "이전장", "이전 페이지로 이동합니다. 스크롤 모드에서는 설정된 양만큼 위로 스크롤합니다."),
                ("ReaderAngleRight", "다음장", "다음 페이지로 이동합니다. 스크롤 모드에서는 설정된 양만큼 아래로 스크롤합니다. 문서 끝에서는 다음 파일이 있으면 엽니다."),
                ("ReaderForwardStep", "끝으로", "End 키와 같이 현재 문서의 끝으로 이동합니다. 두장보기에서는 마지막 펼침면을 표시하며, 다음 파일로 넘어가지 않습니다."),
                ("fit_width_or_height", "가로 맞춤", "페이지를 뷰어의 가로 폭에 맞춥니다."),
                ("fit_height", "높이 맞춤", "페이지를 뷰어의 높이에 맞춥니다."),
                ("show_full_size", "전체 맞춤", "페이지 전체가 보이도록 크기를 맞춥니다."),
                ("fit_to_page", "원본 크기", "원본 크기 기준으로 표시합니다."),
                ("plus_minus", "확대/축소", "배율 슬라이더와 리셋 버튼을 열어 확대/축소를 조절합니다."),
                ("read_mode_auto_page", "자동 보기", "화면 비율에 맞춰 한장·두장보기를 전환하고, 가로 페이지는 단독으로 표시하며 웹툰은 스크롤로 읽습니다."),
                ("read_mode_one_page", "한장보기", "한 페이지씩 읽습니다."),
                ("read_mode_double_page", "두장보기", "두 페이지를 펼침 형태로 읽습니다."),
                ("read_mode_scroll", "스크롤", "문서를 세로로 이어서 스크롤합니다."),
                ("@TTS", "TTS", "EPUB/TXT에서 본문을 가리지 않는 상단 TTS 도구 모음을 열어 현재 페이지 본문을 읽습니다. 음성 드롭다운에서 시스템, Supertonic, OpenAI, Google 음성을 선택할 수 있고, 도구 모음이 열린 동안 Space로 재생/일시정지를 전환합니다. 다음/이전 페이지로 이동하면 새 페이지 본문부터 다시 읽고, 페이지 말머리는 읽지 않습니다."),
                ("left_read", "읽기방향", "만화책의 좌우 읽기 방향을 전환합니다. 하단 썸네일과 이동 버튼은 읽기 방향을 따르며, 상단 좌우 이동 버튼은 좌/우 방향키 설정을 따릅니다."),
                ("slide_navigation", "슬라이드 탐색 바", "하단 탐색바를 표시하거나 숨깁니다. 썸네일을 클릭해 해당 페이지나 펼침면으로 이동하고, 휠로 썸네일을 좌우로 탐색합니다. 양쪽 버튼으로 이전장·다음장 또는 문서의 처음·끝으로 이동할 수 있습니다."),
                ("@Cover", "Cover", "만화책 두장보기에서 첫 장을 단독 표지로 처리합니다."),
                ("list_search", "목차 및 검색", "목차, 하이라이트, 검색 결과 패널을 엽니다."),
                ("ReaderBookmark", "책갈피", "책갈피 추가, 삭제, 편집 메뉴를 엽니다."),
                ("full_screen", "전체화면 전환", "뷰어 창 전체화면을 전환합니다."),
                ("help", "사용법", "뷰어 사용법 도움말을 엽니다."),
                ("ReaderGear", "설정", "뷰어 배경, 읽기, 표시 옵션을 조정합니다."),
            ],
            2 => &[
                ("ReaderArrowRightArrowLeft", "좌/우 방향키", "만화책에서 좌우 방향키와 상단 이동 버튼의 방향을 선택합니다. 읽기 방향을 따르거나, 읽기 방향과 관계없이 왼쪽은 이전장·오른쪽은 다음장으로 고정할 수 있습니다."),
                ("ReaderImage", "배경", "단색 배경 또는 페이지 색을 반영하는 몰입형 배경을 선택합니다."),
                ("ReaderPalette", "테마", "텍스트와 PDF 뷰어의 기본 배경과 글자 색을 선택합니다."),
                ("ReaderTextHeight", "글자 배율", "EPUB/TXT 글자 크기를 제작자 스타일 비율을 유지한 채 조절합니다."),
                ("ReaderArrowsUpDown", "줄간격", "EPUB/TXT 본문의 줄 사이 간격을 조절합니다."),
                ("ReaderTextWidth", "글씨 간격", "EPUB/TXT 본문의 글자 사이 간격을 조절합니다."),
                ("fit_height", "상/하 여백", "EPUB/TXT 페이지의 위아래 여백을 조절합니다."),
                ("fit_width_or_height", "좌/우 여백", "EPUB/TXT 페이지의 좌우 여백을 조절합니다."),
                ("ReaderParagraph", "문단 간격", "EPUB/TXT 문단 사이 간격을 조절합니다."),
                ("ReaderAlignJustify", "글 정렬", "본문을 왼쪽, 양쪽, 오른쪽 맞춤으로 표시합니다."),
                ("left_read", "텍스트 방향", "텍스트를 수평 또는 수직 방향으로 표시합니다."),
                ("ReaderWindowMaximize", "머릿글 숨기기", "페이지 상단 제목 표시 여부를 조절합니다."),
                ("ReaderWindowMinimize", "바닥글 숨기기", "페이지 번호 표시 여부를 조절합니다."),
                ("ReaderTurnDown", "줄바꿈", "텍스트 줄바꿈 기준을 단어 또는 글자 단위로 선택합니다."),
                ("ReaderBookOpen", "넘김효과", "페이지 이동 시 효과없음, 슬라이드, 페이드, 책 넘김 효과를 선택합니다. 만화책은 읽기방향에 따라 좌우 방향 효과가 반전됩니다."),
            ],
            3 => &[
                ("ReaderList", "목차", "파일에 포함된 목차를 표시하고 항목을 클릭하면 해당 위치로 이동합니다."),
                ("ReaderMagnifyingGlass", "책에서 찾기", "검색어를 입력하고 Enter를 누르면 정확히 일치하는 문자열을 찾습니다."),
                ("list_search", "검색결과", "검색 결과는 앞뒤 문맥과 함께 표시되며 클릭하면 해당 페이지로 이동합니다."),
                ("ReaderHighlighter", "하이라이트", "본문에서 추가한 하이라이트를 확인하고 이동하거나 삭제합니다."),
            ],
            4 => &[
                ("ReaderComputerMouse", "컨텍스트 메뉴 열기", "텍스트를 드래그하면 선택이 끝난 지점에 플로팅 툴바가 나옵니다. 만화책 두장보기에서는 페이지를 우클릭하면 컨텍스트 메뉴가 나옵니다."),
                ("read_mode_one_page", "이 페이지를 단독장으로 분리", "만화책 두장보기에서 순서가 어긋난 페이지를 단독 페이지로 분리해 이후 펼침 흐름을 다시 맞춥니다."),
            ],
            _ => &[],
        }
    }

    fn shortcut_guide(&self, width: f32, compact: bool, w: &Window) -> Div {
        let c = chrome();
        let mut card = col().flex_none().bg(rgb(c.card)).border_1().border_color(rgb(c.line))
            .w_full().rounded(c.round(12.)).py(px(8.)).px(px(20.));
        let row_width = width - 42.;
        let key_limit = row_width * if compact { 1. } else { 0.38 };
        let key_type = chrome_type(11., 800., c.ink);
        let copy = chrome_type(12., 400., c.ink);
        for &(keys, description) in SHORTCUTS {
            let mut keys_width = 0.;
            let mut keys_view = row().flex_none().gap(px(5.)).justify_end()
                .max_w(px(key_limit));
            for &key in keys {
                let name = if key == WHEEL && crate::interface::current() == 1 {
                    if cfg!(target_os = "macos") { "⌘+Mouse wheel" } else { "Ctrl+Mouse wheel" }
                } else { crate::interface::tr(key) };
                let caption = key_type.shape_weighted(name, w);
                keys_width += f32::from(caption.width) + 16. + if keys_width > 0. { 5. } else { 0. };
                keys_view = keys_view.child(center().flex_none().px(px(7.)).py(px(3.))
                    .rounded(c.round(5.)).border_1().border_b_2().border_color(rgb(c.line)).bg(rgb(c.soft))
                    .child(shaped_caption(caption, 15.95)));
            }
            // A fractional advance can round up when the badge is laid out.
            // Only allow wrapping when the whole group exceeds the CSS limit.
            if keys_width > key_limit { keys_view = keys_view.flex_wrap(); }
            let keys_width = if compact { row_width } else { keys_width.min(key_limit) };
            let room = if compact { row_width } else { row_width - 9. - keys_width };
            let lines = copy.shortcut_lines(crate::interface::tr(description), px(room), w);
            card = card.child(row().w_full().flex_none().gap(px(9.)).py(px(9.))
                .when(compact, |n| n.flex_col().items_start())
                .when(keys[0] != "Tab", |n| n.border_t_1().border_color(rgb(c.line)))
                .child(shaped_paragraph(lines, room, 18.6))
                .child(keys_view.w(px(keys_width))));
        }
        card
    }

    pub(super) fn guide(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = chrome();
        let width = (self.viewport.w * 0.94).min(820.);
        let height = self.viewport.h * 0.84;
        let compact = self.viewport.w <= 720.;
        let mut tabs = row().w_full().flex_none().gap(px(4.)).flex_wrap().px(px(20.)).pt(px(12.)).pb(px(2.));
        for (i, topic) in TOPICS.into_iter().enumerate() {
            let topic = if i == 3 && crate::interface::current() == 1 { "Contents and Search" } else { topic };
            let active = i == self.help_topic;
            let key = Button::Panel("help-tab", i);
            let t = key.amount(self);
            let ink = mix(if active { c.accent } else { c.muted }, c.ink, t);
            tabs = tabs.child(key.watch(tap(cx, ("help-tab", i), Action::Help(i),
                center().px(px(11.)).min_h(px(31.)).py(px(6.)).rounded(c.round(7.))
                    .bg(rgb(mix(if active { c.tint } else { c.card }, c.hover, t)))
                    .child(shaped_caption(chrome_type(12., if active { 800. } else { 600. }, ink)
                        .shape(crate::interface::tr(topic), w), 17.4))), cx));
        }
        let scrollable = self.panel_scroll.max_offset().y > px(0.);
        let content = width - 34. - if scrollable { 10. } else { 0. };
        let help_text = |text, room| {
            let lines = chrome_type(12., 400., c.ink).normal_lines(crate::interface::tr(text), px(room), None, w);
            shaped_paragraph(lines, room, 18.6)
        };
        let mut body = col().id("help-rows").w_full().min_h_0().max_h(px((height - 117.).max(32.))).p(px(16.)).gap(px(10.))
            .when(scrollable, |n| n.pr(px(26.)))
            .overflow_y_scroll().smooth_scroll(&self.panel_scroll);
        if self.help_topic == 0 {
            body = body.child(self.shortcut_guide(content, self.viewport.w <= 600., w));
        } else {
            if self.help_topic == 1 {
                body = body.child(help_text("버튼에 마우스를 올리면 기능과 사용할 수 있는 단축키가 표시됩니다.", content).mb(px(2.)));
            }
            let columns = content - 22. - 14.;
            let first = (columns * (0.38 / 1.38)).max(180.);
            let room = if compact { content - 22. } else { columns - first };
            for &(symbol, title, explanation) in self.guide_rows() {
                let title_width = if compact { room } else { first };
                let heading = chrome_type(13., 850., c.accent)
                    .viewer_heading(panels::panel_text(title), px(title_width), w);
                let stacked = !symbol.is_empty() && heading.width + px(32. + 9.) > px(title_width);
                let caption = row().gap(px(9.)).flex_none().w(px(title_width))
                    .when(stacked, |n| n.flex_col().items_start())
                    .when(!symbol.is_empty(), |n| n.child(center().size(px(32.)).flex_none()
                        .rounded(c.round(5.)).bg(rgb(c.panel)).border_1().border_color(rgb(c.line))
                        .map(|n| {
                            if let Some(text) = symbol.strip_prefix('@') {
                                n.child(label(text, 10., 700., c.ink))
                            } else {
                                n.child(icon(symbol, if symbol.starts_with("Reader") { 14. } else { 18. }, c.ink))
                            }
                        })))
                    .child(shaped_caption(heading, 17.55));
                body = body.child(row().w_full().items_start().gap(px(14.)).p(px(10.)).flex_none()
                    .bg(rgb(c.bg)).border_1().border_color(rgb(c.hover)).rounded(c.round(6.))
                    .when(compact, |n| n.flex_col().gap(px(7.)))
                    .child(caption).child(help_text(explanation, room)));
            }
        }
        let amount = Button::HelpClose.amount(self);
        let lift = if self.reduce(cx) { 0. } else { amount };
        let close = tap(cx, "dismiss", Action::Dismiss, center().size(px(34.)).rounded_full()
            .relative().top(px(-lift)).bg(rgb(mix(c.hover, c.line, amount)))
            .child(icon("ReaderXmark", 14., mix(c.ink, c.accent, amount))));
        let close = title_hint(Button::HelpClose.watch(close, cx), "닫기", c);
        let panel = div().relative().w(px(width)).max_h(px(height))
            .flex().flex_col().bg(rgb(c.card)).rounded(c.round(14.)).border_1().border_color(rgb(c.line))
            .occlude().overflow_hidden().shadow(c.floating_shadow())
            .on_mouse_down_out(cx.listener(|s, _, w, cx| s.action(Action::Dismiss, w, cx)))
            .child(row().w_full().flex_none().pt(px(20.)).px(px(22.)).pb(px(16.))
                .child(c.heading("뷰어 사용법", 18., 830.)).child(grow()).child(close))
            .child(tabs).child(self.scrolling_panel(body, cx).flex_initial().min_h_0());
        at(0., 0., self.viewport.w, self.viewport.h).flex().items_center().justify_center()
            .occlude().child(crate::style::backdrop(c.scrim(), 5.)).child(panel)
    }
}
