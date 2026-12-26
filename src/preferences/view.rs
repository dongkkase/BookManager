use super::*;

pub(super) fn help(text:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(interface::size(12.5))).line_height(px(interface::size(20.))).font(interface::ui_font(500.)).text_color(rgb(c.muted)).child(text.caption())
}

fn choice_name(list:List,name:&str)->String {
    match list {
        List::Format|List::Compression=>interface::tr(name).to_owned(),
        List::Font if name=="Default"=>interface::tr("기본값").into(),
        _=>name.to_owned(),
    }
}

fn toggle(enabled:bool,c:Colors)->Div {
    row().w(px(35.)).h(px(21.)).rounded_full().p(px(3.)).flex_none().bg(rgb(if enabled {c.accent}else{c.edge}))
        .when(enabled,|n|n.justify_end()).child(div().size(px(15.)).rounded_full().bg(rgb(0xffffff)))
}

fn details(action:PrefAction,p:&Panel)->(&'static str,String) {
    use PrefAction::*;
    let (title,caption)=match action{
        Show(List::Language)=>("언어","적용하기 전에 화면 번역을 확인할 수 있습니다."),
        Show(List::Font)=>("앱 글꼴","기본 글꼴과 설치한 글꼴 중에서 선택합니다."),
        Show(List::Scale)=>("표시 배율","뷰어의 본문과 편집 중인 책의 글자 크기는 유지됩니다."),
        Play=>("작업 완료 알림음","파일 처리가 끝나면 선택한 소리를 재생합니다."),
        Show(List::Sound)=>("알림음","다른 소리를 선택하면 미리 들을 수 있습니다."),
        Listen=>("미리 듣기","선택한 알림음을 한 번 재생합니다."),
        Native=>return ("Rust 앱 데이터",profile::root().display().to_string()),
        Data=>return ("저장 폴더",p.data.display().to_string()),
        Screen=>("화면 설정","테마, 사이드바, 추천 도서 자동 넘김과 화면 효과를 설정합니다."),
        Show(List::Format)=>("변환 형식","원래 형식을 유지하거나 저장할 압축 형식을 지정합니다."),
        Backup=>("원본 백업","파일을 바꾸기 전에 원본을 bak 폴더에 보관합니다."),
        Flatten=>("폴더 평탄화","압축 안의 하위 폴더를 정리합니다."),
        Pass=>("건너뛴 파일도 메타데이터로 전달","내부 파일명 변경에서 건너뛴 파일을 다음 작업에 포함합니다."),
        Webp=>("전체 WebP 변환","압축 파일 안의 이미지를 WebP로 변환합니다."),
        Quality=>("이미지 품질","1~100% 사이에서 선택합니다. WebP는 100%에서 무손실로 저장합니다."),
        Show(List::Compression)=>("압축 수준","내부 파일명 변경 시 사용할 압축 수준을 선택합니다."),
        Threads=>return ("동시 처리 수",interface::format("논리 코어 {}개 중 최대 {}개까지 사용할 수 있습니다.",&[&values::cores().to_string(),&values::core_limit(values::cores()).to_string()])),
        Acceleration=>("하드웨어 가속",startup::graphics::caption(p.saved.hardware_acceleration,p.draft.hardware_acceleration)),
        Log=>("작업 기록 저장","파일과 같은 폴더의 BookManager.operations.bmlog에 기록을 추가합니다."),
        Detail=>("상세 기록","이름과 메타데이터가 변경되기 전과 후의 값도 포함합니다."),
        Library=>("라이브러리 관리","폴더를 추가하거나 해제하고 표시 이름, 그룹과 순서를 편집합니다."),
        Association(_)=>("파일 연결",""),
        Folder(_)=>("라이브러리",""),
        Viewer(i)=>(launch::viewer::TITLES[i],""),
        Reader=>("뷰어 사용 방법","책을 여는 방법과 뷰어 단축키를 확인합니다."),
        Api=>return (API[p.section],interface::tr(["책 유형마다 먼저 검색할 서비스를 선택합니다.","검색에 사용할 서비스와 국가, 지역을 설정합니다.",
            "표지를 분석할 서비스와 모델, API 키를 관리합니다.","같은 뜻으로 쓰이는 태그를 대표 태그로 묶습니다.",
            "표시할 검색 결과와 제외할 장르, 태그를 정합니다.","확인 후 검색 결과 캐시만 비웁니다."][p.section]).into()),
        Voice=>("음성 읽기와 API 키","기본 음성, 클라우드와 로컬 음성, 발음과 재생 설정을 관리합니다."),
        Errors=>("오류 보고","앱의 안정성 개선을 위해 오류 유형, 앱 버전과 운영체제 정보를 포함할 수 있습니다."),
        Usage=>("사용 통계","언어와 기능 사용 횟수 등 앱 개선에 필요한 통계를 포함할 수 있습니다."),
        Notice(i)=>return (notices::all()[i].0,String::new()),
    };
    (title,interface::tr(caption).into())
}

const PAGE_COPY: [(&str, &str); 8] = [
    ("화면 표시 · 알림", "앱에서 사용할 언어와 글꼴, 작업 알림을 설정합니다."),
    ("변환 · 품질 · 성능", "파일을 정리하고 변환할 때 사용할 기본 옵션을 설정합니다."),
    ("폴더 · 인덱스 · 캐시", "라이브러리 폴더를 등록하고 검색용 인덱스를 관리합니다."),
    ("외부 뷰어 · 기본 앱", "파일 종류별 뷰어와 BookManager로 열 확장자를 설정합니다."),
    ("검색 서비스 · 인증 정보", "자주 사용하는 검색 서비스와 API 인증 정보를 관리합니다."),
    ("로컬 모델 · 클라우드", "음성 읽기에 사용할 모델과 서비스 인증 정보를 설정합니다."),
    ("오류 보고 · 사용 통계", "문제 해결과 사용성 개선을 위해 보낼 정보를 선택합니다."),
    ("오픈소스 · 저작권", "BookManager와 포함된 구성요소의 라이선스 정보를 확인합니다."),
];

impl Desk {
    pub(super) fn preference_inset(&self) -> f32 {
        (self.width * 0.0225).clamp(16., 32.)
    }

    pub(super) fn preference_compact(&self) -> bool {
        self.width <= 760. || self.width < 540. + 232. * interface::scale().max(1.)
    }

    pub(super) fn preference_sidebar(&self) -> f32 {
        if self.preference_compact() { return 0.; }
        let base = 232. * interface::scale().max(1.) + if interface::current() > 0 { 26. } else { 0. };
        (base.min(324.) + self.preference_inset() + 6.).max(280.)
    }

    fn preference_nav(&self,compact:bool,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let mut list=if compact {row()}else{col()};
        for (i,&(name,text)) in PAGES.iter().enumerate(){
            let on=p.page==i;
            let ink=if on {c.accent}else{c.ink};
            let copy=col().when(compact,|n|n.flex_none()).when(!compact,|n|n.flex_1()).gap(px(2.))
                .child(line(text,13.,if on{680.}else{630.},ink))
                .when(!compact,|n|n.child(line(PAGE_COPY[i].0,11.5,540.,if on {mix(ink,c.muted,0.2)}else{c.muted})));
            let n=row().flex_none().px(px(12.)).py(px(if compact {7.}else{10.}))
                .gap(px(11.)).rounded(px(9.)).border_1()
                .border_color(if on && p.keyboard_nav && p.focus==Focus::Pages {rgb(c.accent)}else{rgba(0)})
                .when(on,|n|n.bg(rgb(c.tint))).child(icon(name,16.,ink)).child(copy)
                .when(!compact,|n|n.w_full());
            let n=if i==4 && !compact {n.child(icon(if on{"ChevronDown"}else{"ChevronRight"},14.,ink))}else{n};
            list=list.child(button(n,("pref-page",i),c,cx,move |s,w,cx|{
                s.focus.focus(w,cx);
                s.prefs.keyboard_nav=false;
                s.prefs.set_page(i);
            }));
            if i==4 && on && !compact {
                list=list.child(self.preference_subnav(false,cx));
            }
        }
        if compact{
            let mut nav=col().w_full().flex_none().px(px(16.)).py(px(8.))
                .child(list.w_full().gap(px(4.)).id("pref-nav-sm").track_scroll(&p.navigation).overflow_x_scroll());
            if p.page==4 {nav=nav.child(self.preference_subnav(true,cx));}
            nav
        }else{
            col().w(px(self.preference_sidebar())).h_full().pl(px(self.preference_inset())).pr(px(6.)).py(px(16.)).flex_none()
                .child(list.gap(px(4.)).w_full().id("pref-side").track_scroll(&p.navigation).overflow_y_scroll())
        }
    }

    fn preference_subnav(&self,compact:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let mut tabs=if compact {row()}else{col().pl(px(21.))};
        for (i,&title) in API.iter().enumerate(){
            let on=p.section==i;
            let node=row().h(px(30.)).gap(px(7.)).flex_none().rounded(px(6.)).px(px(7.))
                .border_1().border_color(if on && p.keyboard_nav && p.focus==Focus::Sections {rgb(c.accent)}else{rgba(0)})
                .child(dot(2.5,if on {c.accent}else{c.edge})).child(line(title,12.,if on{650.}else{540.},if on {c.accent}else{c.muted}));
            tabs=tabs.child(button(node,("pref-section",i),c,cx,move|s,_,_|{
                s.prefs.section=i;
                s.prefs.keyboard_nav=false;
                s.prefs.focus=Focus::Sections;
            }));
        }
        if compact {div().w_full().child(tabs.id("pref-section-sm").track_scroll(&p.subnavigation).overflow_x_scroll())}else{tabs.flex_none()}
    }

    fn preference_row(&self,i:usize,action:PrefAction,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let v=&p.draft;
        let a=&v.archive;
        if let PrefAction::Viewer(index)=action {return self.viewer_row(index,p.focus==Focus::Body(i),cx);}
        let (title,caption)=details(action,p);
        let text=col().gap(px(4.)).flex_1().child(label(title,14.,620.,c.ink).whitespace_normal())
            .when(!caption.is_empty(),|n|n.child(help(caption,c)));
        let mut panel=row().w_full().flex_none().gap(px(12.)).px(px(14.)).py(px(13.)).min_h(px(50.)).rounded(px(9.))
            .border_1().border_color(rgb(if p.focus==Focus::Body(i){c.accent}else{c.line})).bg(rgb(c.card)).child(text);
        let mut separate=false;
        use PrefAction::*;
        panel=match action {
            Play=>panel.child(toggle(a.play_sound,c)),
            Backup=>panel.child(toggle(a.backup,c)),
            Flatten=>panel.child(toggle(a.flatten,c)),
            Webp=>panel.child(toggle(a.webp,c)),
            Pass=>panel.child(toggle(v.pass_skip_meta,c)),
            Acceleration=>panel.child(toggle(v.hardware_acceleration,c)),
            Log=>panel.child(toggle(a.logging,c)),
            Detail=>panel.child(toggle(a.detailed,c)),
            Errors=>panel.child(toggle(v.telemetry_error_reports,c)),
            Usage=>panel.child(toggle(v.telemetry_usage_stats,c)),
            Show(list)=>panel.child(outline(c).max_w(px(if self.width<740. {150.}else{218.}))
                .child(line(choice_name(list,p.titles(list)[p.index(list)]),12.5,600.,c.ink)).child(icon("ChevronDown",14.,c.muted))),
            Listen=>panel.child(chip("Play","미리 듣기",c)),
            Native|Data=>panel.child(chip("FolderOpen","폴더 열기",c)),
            Notice(n)=>panel.child(icon(if p.expanded==Some(n){"ChevronUp"}else{"ChevronDown"},15.,c.muted)),
            Threads|Quality=>{
                let text=if action==Quality {format!("{}%",a.quality)}else{a.max_threads.to_string()};
                separate=true;
                for (j,delta) in [-1,1].into_iter().enumerate(){
                    if j==1 {panel=panel.child(center().w(px(47.)).child(label(text.clone(),13.,620.,c.ink)));}
                    panel=panel.child(button(square(if j==0 {"Minus"}else{"Plus"},c).bg(rgb(c.soft)),("prefs-step",i*2+j),c,cx,
                        move|s,w,cx|s.preference_action(action,delta,w,cx)));
                }
                panel
            }
            _=>panel.child(icon("ChevronRight",16.,c.accent)),
        };
        let mut node=col().w_full().flex_none().gap(px(8.));
        if separate {node=node.child(panel);}
        else{node=node.child(button(panel,("prefs-row",i),c,cx,move|s,w,cx|s.preference_action(action,1,w,cx)));}
        if action==Show(List::Scale) {
            let size=14.*v.font_scale as f32/100.;
            let name=&v.font_family;
            let mut example=col().p(px(14.)).gap(px(7.)).rounded(px(8.)).bg(rgb(c.soft)).child(
                div().font(interface::preview(name,cx)).text_size(px(size.round())).line_height(px((size*1.6).round()))
                    .text_color(rgb(c.ink)).child("가나다  BookManager  あいう  123"));
            if !interface::fonts(cx).iter().any(|f|f.eq_ignore_ascii_case(name)) {
                example=example.child(help("설치되지 않은 글꼴입니다. 기본 글꼴로 표시합니다.",c));
            }
            node=node.child(example);
        }
        if let Notice(n)=action && p.expanded==Some(n){
            let mut copy=col().w_full().flex_none().bg(rgb(c.soft)).p(px(14.)).rounded(px(8.));
            for section in notices::all()[n].1.split("\n\n"){
                copy=copy.child(help(section,c).text_color(rgb(c.ink)).flex_none().mb(px(12.)));
            }
            node=node.child(copy);
        }
        node
    }
}

impl Desk {
    fn preference_choices(&self,list:List,selected:usize,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let count=p.titles(list).len();
        let size=(count as f32*36.).min((self.height-172.).clamp(110.,372.));
        let items=uniform_list("pref-choice-list",count,cx.processor(move|s,range:std::ops::Range<usize>,_,cx|{
            let titles=s.prefs.titles(list);
            range.map(|n|{
                let current=s.prefs.index(list)==n;
                let row=row().h(px(36.)).w_full().rounded(px(6.)).px(px(9.)).gap(px(8.))
                    .when(n==selected,|e|e.bg(rgb(c.tint))).child(line(choice_name(list,titles[n]),13.,600.,if current {c.accent}else{c.ink}).flex_1())
                    .when(list==List::Font,|e|e.child(label(if n<interface::BUNDLED.len(){"기본 제공"}else if n<interface::fonts(cx).len(){"시스템"}else{"미설치"},10.,510.,c.muted)))
                    .when(current,|e|e.child(icon("Check",15.,c.accent)));
                button(row,("pref-choice",n),c,cx,move|s,_,_|s.preference_choose(list,n))
            }).collect::<Vec<_>>()
        })).w_full().h(px(size)).track_scroll(&p.choices);
        let inner=card(c).w(px(384.)).max_w_full().p(px(15.)).gap(px(9.))
            .child(row().child(label(details(PrefAction::Show(list),p).0,15.,680.,c.ink)).child(grow())
            .child(button(square("X",c),"choice-close",c,cx,|s,_,_|s.prefs.selected=None))).child(items);
        center().absolute().inset_0().occlude().bg(rgba(0x13223a58))
            .child(div().absolute().inset_0().on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx|{
                s.prefs.selected=None;cx.stop_propagation();cx.notify();
            }))).child(inner.occlude())
    }

    fn preference_body(&self,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let compact=self.preference_compact();
        let mut pane=col().flex_1().when(!compact,|n|n.h_full()).gap(px(if compact {10.}else{18.}))
            .px(px(self.preference_inset())).pt(px(if compact {8.}else{18.})).pb(px(14.));
        let (symbol,name)=PAGES[p.page];
        let title=if p.page==4 {API[p.section]}else{name};
        let heading=col().flex_1().gap(px(3.)).child(line(title,19.,710.,c.ink))
            .when(p.page!=4 && self.height>580.,|n|n.child(help(PAGE_COPY[p.page].1,c)));
        pane=pane.child(row().w_full().flex_none().gap(px(20.)).child(heading).child(icon(symbol,28.,c.accent)));
        if p.loading {return pane.child(help("설정을 읽고 있습니다.",c));}
        if !p.ready {return pane.child(help("기존 앱과 연결된 저장 폴더를 먼저 확인하세요.",c));}
        if p.page==2 && p.folders.is_some() {return pane.child(self.preference_library(cx));}
        let mut context=col().w_full().flex_none().gap(px(6.));
        match p.page {
            2=>context=context.child(help(interface::format("등록된 라이브러리 {}개",&[&number(self.lib.roots.len())]),c)),
            6=>{
                let state=match crate::telemetry::connected(){
                    [false,false]=>"현재 Rust 버전에는 전송 서비스가 연결되어 있지 않습니다.",
                    [true,false]=>"오류 보고 서비스만 연결되어 있습니다.",
                    [false,true]=>"사용 통계 서비스만 연결되어 있습니다.",
                    [true,true]=>"오류 보고와 사용 통계 서비스가 연결되어 있습니다.",
                };
                context=context.child(help("두 앱은 설정을 공유합니다. 책 제목·본문·파일 경로·검색어·API 키와 오류 원문은 보내지 않습니다.",c))
                    .child(help("사용 통계에는 무작위 설치 ID가 포함됩니다. 끄고 적용하면 Rust의 ID를 삭제하고 전송 대기열을 비웁니다.",c))
                    .child(help(state,c));
            }
            7=>context=context.child(help("BookManager  ·  MIT License  ·  Copyright (c) 2026 dongkkase",c)),
            _=>{}
        }
        let mut content=col().w_full().flex_1().gap(px(9.)).pr(px(4.)).id("preferences-content")
            .track_scroll(&p.scroll).overflow_y_scroll();
        let mut intro=matches!(p.page,2|6|7).then_some(context);
        for (i,action) in p.actions().into_iter().enumerate(){
            if matches!(action,PrefAction::Association(_)){break;}
            let entry=self.preference_row(i,action,cx);
            content=content.child(if let Some(intro)=intro.take(){
                col().w_full().flex_none().gap(px(14.)).child(intro).child(entry)
            }else{entry});
        }
        if p.page==3 {content=content.children(self.association_rows(cx));}
        pane.child(content)
    }

    fn reset_question(&self,apply:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let counts=self.task_counts();
        let mut body=card(c).w(px((self.width-48.).clamp(280.,510.))).p(px(22.)).gap(px(14.))
            .child(label("작업 목록을 비울까요?",17.,680.,c.ink))
            .child(help("변환 형식, WebP 또는 이미지 품질을 변경하면 다음 목록과 저장하지 않은 편집 내용이 사라집니다. 원본 파일은 유지됩니다.",c));
        for (i,name) in ["압축 평탄화","내부 파일명 변경","메타데이터"].into_iter().enumerate(){
            if counts[i]==0 {continue;}
            body=body.child(row().w_full().gap(px(8.)).child(line(name,13.,570.,c.ink).flex_1())
                .child(label(interface::translated!("{}개",number(counts[i])),13.,650.,c.accent)));
        }
        let cancel=outline(c).h(px(35.)).child(label("취소",13.,610.,c.ink)).when(!apply,|n|n.border_color(rgb(c.accent)));
        let yes=outline(c).h(px(35.)).bg(rgb(c.accent)).child(label("비우고 적용",13.,630.,0xffffff))
            .when(apply,|n|n.border_2().border_color(rgb(c.ink)));
        let buttons=row().gap(px(8.)).child(grow())
            .child(button(cancel,"prefs-reset-cancel",c,cx,|s,_,_|s.prefs.confirm_reset=None))
            .child(button(yes,"prefs-reset-apply",c,cx,Self::commit_preferences));
        center().absolute().inset_0().occlude().bg(rgba(0x13223a70)).child(body.child(buttons))
    }

    pub(crate) fn preferences_view(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let narrow=self.preference_compact();
        let inset=self.preference_inset();
        let short=self.height<=580.;
        let head=row().gap(px(14.)).h(px(if short {42.}else{52.})).px(px(inset)).flex_none()
            .child(label("환경 설정",17.,710.,c.ink).flex_none())
            .when(!narrow && !short,|n|n.child(line("앱 표시와 파일 작업 환경을 설정합니다.",12.5,530.,c.muted)))
            .child(grow())
            .child(button(square("X",c).bg(rgb(c.soft)).size(px(32.)),"pref-dismiss",c,cx,Self::close_preferences));
        let main=if narrow {col()}else{row().items_start()};
        let side=self.preference_nav(narrow,cx);
        let main=main.w_full().flex_1().min_h_0().overflow_hidden().child(side).child(self.preference_body(cx));
        let mut bottom=row().flex_none().h(px(if short {48.}else{62.})).px(px(inset)).gap(px(9.));
        if let Some(e)=&p.error {
            bottom=bottom.child(help(e.clone(),c).text_color(rgb(0xd05045)).flex_1().max_h(px(48.)).overflow_hidden())
                .child(button(chip("RefreshCw","다시 불러오기",c),"prefs-refresh",c,cx,|s,_,cx|s.read_preferences(cx)));
        }else{
            let msg=p.status.as_deref().unwrap_or(if p.saving {"설정을 저장하고 있습니다."}
                else if p.dirty() {"적용하지 않은 변경이 있습니다."}
                else if self.lib.shared.is_none() {"Rust 앱에만 저장"}
                else if narrow {"기존 서재와 설정 공유 중"}
                else {"적용을 누르면 변경사항이 저장됩니다. 관리 작업은 별도로 실행됩니다."});
            bottom=bottom.child(help(interface::tr(msg).to_owned(),c).flex_1().max_h(px(if short {42.}else{58.})).overflow_hidden());
        }
        let apply=outline(c).min_w(px(76.)).bg(rgb(c.accent)).px(px(18.)).h(px(36.)).child(label(if p.saving{"저장 중"}else{"적용"},13.,660.,0xffffff))
            .when(p.focus==Focus::Apply,|n|n.border_2().border_color(rgb(c.ink)));
        let cancel=outline(c).min_w(px(76.)).h(px(36.)).px(px(14.)).child(label("취소",13.,620.,c.ink))
            .when(p.focus==Focus::Close,|n|n.border_color(rgb(c.accent)));
        bottom=bottom.child(button(cancel,"prefs-cancel",c,cx,Self::close_preferences));
        bottom=if p.can_apply(){bottom.child(click(apply,"prefs-apply",cx,Self::save_preferences).hover(|s|s.opacity(0.85)))}
            else{bottom.child(apply.opacity(0.48))};
        let dialog=col().w_full().max_w(px(1240.)).h_full().overflow_hidden()
            .child(head).child(hairline(c.line)).child(main).child(hairline(c.line)).child(bottom);
        let mut mask=col().absolute().inset_0().occlude().pt(px(56.))
            .child(center().w_full().flex_1().min_h_0().bg(rgb(c.bg)).child(dialog));
        if let Some(choice)=p.associations.confirm {return mask.child(self.association_question(choice,cx));}
        if let Some(choice)=p.confirm_reset {return mask.child(self.reset_question(choice,cx));}
        if let Some((list,n))=p.selected {mask=mask.child(self.preference_choices(list,n,cx));}
        mask
    }
}
