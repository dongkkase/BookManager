use super::*;

pub(super) struct Hint(pub &'static str);

impl Render for Hint {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        div().rounded(px(6.)).px(px(10.)).py(px(7.)).bg(rgb(chrome().ink)).shadow(shadow(0x16273833,2.,8.))
            .child(label(self.0,12.,500.,chrome().card))
    }
}

const SEARCH:&str=if cfg!(target_os="macos") {"⌘ F"}else{"Ctrl + F"};
const COPY:&str=if cfg!(target_os="macos") {"⌘ C"}else{"Ctrl + C"};
const WHEEL:&str=if cfg!(target_os="macos") {"⌘ + 휠"}else{"Ctrl + 휠"};
const PAN:&str=if cfg!(target_os="macos") {"⌥ + 드래그"}else{"Alt + 드래그"};

pub(super) fn tooltip(id:&str)->Option<&'static str> {
    Some(match id {
        "file-prev"=>"이전 파일  [","file-next"=>"다음 파일  ]",
        "first"=>"처음으로  Home","last"=>"끝으로  End",
        "prev"=>"왼쪽으로  ←","next"=>"오른쪽으로  →",
        "fit_width_or_height"=>"가로 맞춤  7","fit_height"=>"높이 맞춤  8",
        "show_full_size"=>"전체 맞춤  9","fit_to_page"=>"원본 크기  0",
        "read_mode_auto_page"=>"자동 보기","read_mode_one_page"=>"한장보기  1",
        "read_mode_double_page"=>"두장보기  2","read_mode_scroll"=>"스크롤  3",
        "tray-toggle"=>"슬라이드 바  T","bookmark"=>"북마크 추가 또는 해제  B",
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
            0=>{
                let mut rows=vec![
                    ("","Tab","툴바를 표시하거나 숨깁니다. 숨긴 뒤 창 위쪽에 포인터를 올리면 잠시 나타납니다."),
                    ("","[   /   ]","이전 파일과 다음 파일로 이동합니다."),
                    ("","←  →    ↑  ↓","쪽을 넘깁니다. 좌우 키는 설정의 방향키 동작을 따릅니다."),
                    ("","Page Up · Page Down","이전·다음 쪽으로 이동합니다. 스크롤에서는 설정한 양만큼 이동합니다."),
                    ("","Home · End","이 책의 처음과 끝으로 이동합니다."),
                    ("","1   /   2   /   3","한장보기, 두장보기, 스크롤로 전환합니다."),
                    ("","+   /   −","확대하거나 축소합니다."),
                    ("",WHEEL,"페이지에서 포인터가 가리키는 곳을 기준으로 확대하거나 축소합니다."),
                    ("",PAN,"확대한 페이지를 끌어 움직입니다."),
                    ("","B   /   Shift + B","현재 쪽의 북마크를 전환하거나 북마크 목록을 봅니다."),
                    ("",SEARCH,"본문 검색창에 입력합니다."),
                    ("","L   /   H","목차 또는 하이라이트를 엽니다. 선택한 글이 있으면 H로 강조합니다."),
                    ("","T   /   G","슬라이드 바를 전환하거나 쪽 번호를 입력합니다."),
                    ("","P   /   S","두장보기에서 책 넘김 효과를 전환하거나 뷰어 설정을 엽니다."),
                    ("","Enter · F11","전체 화면을 전환합니다. 본문 더블클릭과 마우스 휠 클릭도 가능합니다."),
                    ("","F1   /   Esc","사용법을 열거나 열린 메뉴부터 닫습니다. 메뉴와 전체 화면을 닫은 뒤 Esc를 누르면 책을 닫습니다."),
                ];
                if fit {rows.insert(6,("","0   /   7   /   8   /   9","원본 크기, 가로 맞춤, 높이 맞춤, 전체 맞춤을 적용합니다."));}
                if !comic {rows.insert(12,("",COPY,"선택한 문장을 복사합니다."));}
                if text {rows.insert(13,("","Space","TTS 도구 모음이 열려 있을 때 재생과 일시 정지를 전환합니다."));}
                rows
            }
            1=>{
                let mut rows=vec![
                    ("toolbar","툴바 표시","툴바를 숨긴 뒤 창 위쪽에 포인터를 올려 다시 고정할 수 있습니다."),
                    ("double_left","이전·다음 파일","열었던 목록에서 앞뒤 책을 엽니다. 좁은 창에서는 [ 와 ] 키를 사용하세요."),
                    ("previous_page","처음·끝","첫 쪽 또는 마지막 쪽으로 이동합니다."),
                    ("read_mode_auto_page","자동 보기","창 비율과 책의 종류에 따라 한 쪽과 두 쪽을 선택합니다."),
                    ("read_mode_scroll","스크롤","페이지를 세로로 이어서 읽습니다. 하단에서 스크롤 속도와 자동 이동을 설정합니다."),
                    ("ZoomIn","확대와 축소","배율을 누르면 조절하거나 100%로 초기화할 수 있습니다."),
                    ("slide_navigation","슬라이드 바","쪽 미리보기를 펼치고 원하는 쪽을 누릅니다."),
                    ("BookmarkFill","북마크","읽던 위치를 표시합니다. 같은 위치에서 다시 누르면 해제됩니다."),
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
                        ("Settings","오른쪽 클릭","본문에서 우클릭하면 뷰어 설정을 엽니다."),
                    ]);
                }
                if self.session.kind=="epub" {rows.push(("","삽화와 링크","삽화를 눌러 확대하고 링크로 이동한 뒤 돌아오기 버튼으로 복귀합니다."));}
                rows
            }
        }
    }

    pub(super) fn guide(&self,cx:&Context<Self>)->Div {
        let width=(self.viewport.w-28.).clamp(300.,760.);
        let height=(self.viewport.h-36.).clamp(260.,640.);
        let compact=width<520.;
        let mut tabs=row().w_full().flex_none().gap(px(4.)).flex_wrap();
        for (i,topic) in TOPICS.into_iter().enumerate() {
            let active=i==self.help_topic;
            tabs=tabs.child(tap(cx,("help-tab",i),Action::Help(i),
                center().px(px(if compact {7.}else{13.})).h(px(32.)).rounded(px(8.))
                    .when(active,|d|d.bg(rgb(chrome().tint)))
                    .child(label(topic,if compact {11.}else{13.},600.,if active {chrome().accent}else{chrome().muted})))
                .hover(|n|n.bg(rgb(chrome().tint))));
        }
        let mut body=col().id("help-rows").w_full().flex_1().min_h_0()
            .overflow_y_scroll().track_scroll(&self.panel_scroll);
        for (symbol,title,explanation) in self.guide_rows() {
            let caption=row().gap(px(7.)).flex_none().when(!compact,|n|n.w(px(189.)))
                .when(!symbol.is_empty(),|n|n.child(icon(symbol,15.,chrome().accent)))
                .child(label(title,13.,600.,if self.help_topic==0 {chrome().accent}else{chrome().ink}));
            body=body.child(row().when(compact,|n|n.flex_col().items_start().gap(px(6.))).w_full().py(px(13.)).pr(px(12.))
                .flex_none().border_b_1().border_color(rgb(chrome().line)).child(caption)
                .child(div().when(!compact,|n|n.flex_1().min_w_0()).text_size(px(crate::interface::size(13.))).line_height(px(crate::interface::size(20.))).text_color(rgb(chrome().muted))
                    .child(crate::interface::tr(explanation))));
        }
        let panel=at((self.viewport.w-width)*0.5,(self.viewport.h-height)*0.5,width,height)
            .flex().flex_col().gap(px(13.)).bg(rgb(chrome().card)).rounded(px(16.)).p(px(20.)).occlude()
            .shadow(shadow(0x10233644,6.,26.))
            .on_mouse_down_out(cx.listener(|s,_,w,cx|s.action(Action::Dismiss,w,cx)))
            .child(row().w_full().flex_none().child(label("뷰어 사용법",19.,700.,chrome().ink)).child(grow())
                .child(tool(cx,"dismiss","X",Action::Dismiss,false,true)))
            .child(tabs).child(body);
        at(0.,0.,self.viewport.w,self.viewport.h).occlude().bg(rgba(0x101d305c)).child(panel)
    }
}
