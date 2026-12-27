use super::*;

fn description(provider:Provider)->Key {
    use Provider::*;
    match provider {
        Ridi=>"리디의 도서·만화·웹소설에서 작품 소개, 저자, 출판사와 표지를 검색합니다.",
        Munpia=>"문피아 웹소설의 줄거리, 작가, 장르와 연재 정보를 검색합니다.",
        Kmas=>"국내 웹툰의 줄거리, 글·그림 작가와 연재 정보를 검색합니다.",
        Yes24=>"YES24 도서의 저자, 출판사, ISBN, 소개와 표지를 검색합니다.",
        Google=>"Google Books의 도서 목록에서 저자, 출판 정보, 소개와 표지를 검색합니다.",
        Anilist=>"AniList의 만화 작품에서 줄거리, 작가, 장르·태그와 표지를 검색합니다.",
        MangaBaka=>"MangaBaka의 만화·웹툰·라이트노벨에서 작품 소개, 글·그림 작가, 장르·태그와 표지를 검색합니다.",
        Vine=>"코믹스 데이터베이스에서 시리즈 소개, 출판사, 이슈 수와 표지를 검색합니다.",
        Goodreads=>"영어권 독서 커뮤니티의 도서 목록에서 소개, 저자, 시리즈와 표지를 검색합니다.",
        Hardcover=>"독서 기록·평가 서비스의 도서 목록에서 소개, 저자, 시리즈와 장르를 검색합니다.",
        OpenLibrary=>"Internet Archive의 공개 도서 목록에서 저자, 판본별 출판 정보와 표지를 검색합니다.",
        Itunes=>"Apple Books의 전자책·오디오북 소개, 저자와 표지를 검색합니다. 검색 국가와 표지 해상도를 선택할 수 있습니다.",
        Kobo=>"Kobo 전자책의 소개, 저자, 시리즈와 표지를 검색합니다. 스토어 국가와 도서 언어를 선택할 수 있습니다.",
        Lubimy=>"폴란드 도서 서비스의 공개 목록에서 소개, 저자, 출판 정보와 표지를 검색합니다.",
        Ranobe=>"라이트노벨 데이터베이스에서 판본별 발매 정보, 소개, ISBN과 표지를 검색합니다.",
        Amazon=>"Amazon 미국 도서 목록에서 저자, 출판 정보와 표지를 검색합니다.",
        Audible=>"선택한 국가의 Audible 오디오북에서 소개, 저자, 시리즈와 표지를 검색합니다.",
        AudNexus=>"Audible 검색 결과를 바탕으로 커뮤니티 데이터베이스에서 오디오북 소개, 저자와 시리즈 정보를 가져옵니다.",
        Libro=>"Libro.fm의 오디오북 목록에서 제목, 저자, ISBN과 표지를 검색합니다.",
        Library|Unified=>"",
    }
}

fn guide(provider:Provider)->Key {
    use Provider::*;
    match provider {
        Ridi=>"API 키 없이 리디의 공개 도서 목록을 검색합니다. 소스를 활성화하고 적용한 뒤 제목이나 저자로 검색하세요. 서비스 변경이나 접근 제한으로 검색이 실패할 수 있습니다.",
        Munpia=>"API 키 없이 문피아의 웹소설을 검색합니다. 소스를 활성화하고 적용한 뒤 작품명으로 검색하세요. 작품에 등록된 저자, 소개, 장르와 표지를 가져옵니다.",
        Kmas=>"API 키 없이 한국 웹툰의 공개 작품 정보를 검색합니다. 소스를 활성화하고 적용한 뒤 만화 검색에서 작품명을 입력하세요. 작품에 등록된 글·그림 작가, 소개와 표지를 가져옵니다.",
        Yes24=>"예스24 Developers에 로그인하고 API Key 신청에서 활용 목적과 설명을 입력해 키를 발급받으세요. 발급한 값을 API Key 입력란에 붙여 넣고 적용합니다. 발급한 키는 API Keys 페이지에서 다시 확인할 수 있습니다.",
        Google=>"Google Cloud Console에서 프로젝트를 선택하고 Books API를 사용 설정하세요. 사용자 인증 정보에서 API 키를 만든 뒤 API Key 입력란에 붙여 넣고 적용합니다. 이 검색에는 OAuth 클라이언트 ID 대신 API 키를 사용합니다.",
        Anilist=>"API 키 없이 AniList의 만화 정보를 검색합니다. 소스를 활성화하고 적용한 뒤 작품명으로 검색하세요. 등록된 제목, 작가, 장르, 평점과 표지를 가져옵니다.",
        MangaBaka=>"API 키 없이 MangaBaka의 만화·웹툰·라이트노벨 정보를 검색합니다. 소스를 활성화하고 적용한 뒤 작품명으로 검색하세요. 만화에서는 만화·웹툰을, EPUB·TXT·PDF에서는 소설을 검색합니다. 제목, 글·그림 작가, 소개, 장르·태그와 표지를 가져옵니다. 데이터는 MangaBaka와 연결된 원본 제공자에서 제공하며, 검색 결과의 작품 링크에서 출처를 확인할 수 있습니다.",
        Vine=>"Comic Vine API 페이지에서 발급받은 API Key를 입력하고 적용하세요. 만화 시리즈(Volume)의 제목, 출판사, 소개와 표지를 검색합니다.",
        Goodreads=>"API 키 없이 공개 도서 검색 페이지에서 제목, 저자, 평점 등의 정보를 가져옵니다. 페이지 변경이나 접근 제한의 영향을 받을 수 있습니다.",
        Hardcover=>"Hardcover에 로그인한 뒤 계정 설정의 API 페이지에서 토큰을 발급해 입력하세요. Bearer 접두사가 있는 값도 사용할 수 있습니다. 인증 오류가 나면 토큰 만료 여부를 확인해 갱신하세요.",
        OpenLibrary=>"API 키 없이 Open Library의 공개 도서 검색을 사용합니다. 제목이나 ISBN으로 검색할 수 있으며 일부 도서는 표지나 상세 정보가 없을 수 있습니다.",
        Itunes=>"API 키가 필요하지 않습니다. 검색할 스토어 국가와 표지 해상도를 선택하세요. 오디오북에서는 해당 국가의 오디오북 카탈로그를 검색합니다.",
        Kobo=>"API 키 없이 선택한 국가의 공개 Kobo 스토어를 검색합니다. 도서 언어를 선택하거나 모든 언어로 검색할 수 있습니다. 웹페이지 변경이나 접근 제한으로 검색이 실패할 수 있습니다.",
        Lubimy=>"API 키 없이 폴란드 도서 서비스의 공개 검색 페이지를 사용합니다. 폴란드어 제목으로 검색하면 도움이 됩니다. 웹페이지 변경이나 접근 제한의 영향을 받을 수 있습니다.",
        Ranobe=>"API 키 없이 라이트노벨의 판본 정보를 검색합니다. 제목이나 ISBN으로 검색해 발매일, 페이지 수, 표지를 가져올 수 있으며 저자나 시리즈 정보는 없을 수 있습니다.",
        Amazon=>"API 키 없이 Amazon.com의 공개 도서 목록을 검색합니다. 소스를 활성화하고 적용한 뒤 제목으로 검색하세요. 페이지 변경이나 접근 제한으로 검색이 실패할 수 있습니다.",
        Audible=>"API 키 없이 선택한 지역의 오디오북 카탈로그를 검색합니다. 계정 구매 목록을 가져오지는 않으며, 비공식 연동이므로 서비스 변경이나 접근 제한의 영향을 받을 수 있습니다.",
        AudNexus=>"API 키 없이 제목으로 Audible에서 ASIN을 찾은 뒤 AudNexus의 상세 정보를 가져옵니다. ASIN 직접 검색도 가능합니다. Audible과 같은 지역 설정을 사용하며, AudNexus에 등록되지 않은 도서는 상세 정보가 없을 수 있습니다. 비공식 서비스입니다.",
        Libro=>"API 키 없이 공개 오디오북 카탈로그에서 제목, 저자, ISBN, 표지 등 기본 정보를 검색합니다. 계정 구매 목록은 가져오지 않습니다. 비공식 연동으로, 서비스 변경이나 접근 제한에 따라 검색이 실패할 수 있습니다.",
        Library|Unified=>"",
    }
}

impl Desk {
    pub(in crate::preferences) fn preference_services(&self,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let form=self.form_page();
        let Some(state)=&p.search else {
            return form.child(form::copy("기존 앱과 연결된 저장 폴더를 먼저 확인하세요.",c));
        };
        let select=|choice:Choice|self.form_select(List::Search(choice),choice.title(),cx);
        match p.section {
            0=>{
                let mut group=self.form_group("자주 사용하는 검색 API");
                for i in 0..MEDIA.len() {
                    group=group.child(select(Choice::Source(i)));
                    let provider=state.draft.current.preferences[MEDIA[i].kind()];
                    if !state.draft.current.disabled.contains(&provider) && !state.draft.configured(provider) {
                        group=group.child(form::copy("이 검색원에는 API 키가 필요합니다.",c));
                    }
                }
                form.child(group.child(form::copy("선택한 값은 메타데이터 관리의 검색 API 드롭다운 기본값으로 사용됩니다.",c)))
            }
            1=>{
                let group_title=|title:Key|label(title,13.,650.,c.ink).whitespace_normal().flex_none();
                let help=PrefAction::Service(Action::Help(None));
                let incomplete=[4,5].into_iter().any(|i|{
                    let key=api::API_FIELDS[i].0;
                    !state.draft.staged(key).unwrap_or(state.draft.current.keys_present.contains(key))
                });
                let photo_header=row().w_full()
                    .child(self.provider_name("네이버 이미지 검색",incomplete))
                    .child(self.form_button(self.form_field(square("CircleHelp",c),help,false),help,cx));
                let mut form=form.child(form::copy("활성화한 소스만 검색 API 목록과 통합검색에 사용됩니다. 변경사항은 ‘적용’을 누르면 반영됩니다.",c))
                    .child(col().flex_none().gap(px(12.)).child(group_title("저자 사진 검색"))
                        .child(self.service_card().child(photo_header)
                            .child(form::copy("저자 상세 화면에서 검색한 사진을 직접 선택할 때 사용합니다. 저장한 키는 수동 사진 검색에만 사용됩니다.",c))
                            .child(hairline(c.line))
                            .child(self.credential_input(Secret::Search(4),"Client ID",cx)).child(self.credential_input(Secret::Search(5),"Client Secret",cx))));
                let group_for=|title|col().w_full().flex_none().gap(px(10.)).child(group_title(title));
                let mut group=group_for("도서");
                for provider in api::ALL {
                    if provider==Provider::Audible {
                        form=form.child(group);
                        group=group_for("오디오북");
                    }
                    group=group.child(self.provider_card(state,provider,cx));
                }
                form.child(group).child(form::copy("국가와 언어에 따라 검색되는 도서가 달라집니다. Audible, AudNexus, Libro.fm은 오디오북 검색에서 사용할 수 있습니다.",c))
                    .child(form::copy("Goodreads, Kobo, LubimyCzytac은 공개 웹페이지를 읽습니다. Audible, AudNexus, Libro.fm 연동은 비공식 방식이므로 서비스 변경이나 접근 제한으로 검색이 실패할 수 있습니다.",c))
            }
            2=>{
                let engine=state.engine();
                form.child(self.form_group("AI 표지 제목 검색")
                    .child(select(Choice::Engine)).child(self.credential_input(Secret::Search(6+engine),"API Key:",cx))
                    .child(form::copy("선택한 AI 모델이 표지를 판독하고 웹 검색으로 검증해 원제·영문명·한글명 후보를 찾습니다. Gemini와 OpenAI API Key는 각각 저장됩니다.",c)))
            }
            3=>form.child(self.form_group("태그 표준화 규칙")
                .child(form::copy("치환할 태그를 '기존태그 -> 새태그' 형식으로 줄바꿈하여 입력하세요. (예: Shounen, 소년만화 -> 소년)",c))
                .child(self.service_editor_row(state,2,"",cx))),
            4=>form.child(self.service_filters(state,cx)),
            _=>{
                let action=PrefAction::Service(Action::Clear);
                let node=outline(c).rounded(px(6.)).gap(px(8.)).child(icon("Trash2",15.,c.danger))
                    .child(label("검색 캐시 비우기",12.,600.,c.danger));
                form.child(self.form_group("검색 캐시")
                    .child(form::immediate(c))
                    .child(form::copy("현재 앱의 메모리에 임시로 저장한 검색 결과만 지웁니다. 서재와 API 키는 그대로 유지됩니다.",c))
                    .child(row().child(self.form_button(self.form_field(node,action,true),action,cx))))
            }
        }
    }

    fn service_editor_row(&self,state:&State,i:usize,title:Key,cx:&Context<Self>)->Div {
        let c=self.c;
        let action=PrefAction::Service(Action::Edit(i));
        let editor=col().bg(rgb(c.card)).px(px(12.)).py(px(8.)).text_size(px(interface::size(12.))).child(state.fields[i].clone())
            .on_mouse_down(MouseButton::Left,cx.listener(move |s,_,_,_|{
                s.prefs.keyboard_nav=false;
                if let Some(index)=s.prefs.actions().iter().position(|&v|v==action) {
                    s.prefs.focus=Focus::Body(index);
                }
            }));
        col().w_full().flex_none().gap(px(6.))
            .when(!title.is_empty(),|n|n.child(label(title,12.5,560.,c.ink).whitespace_normal()))
            .child(self.form_field(editor,action,true))
    }

    fn provider_name(&self,title:Key,incomplete:bool)->Div {
        let c=self.c;
        col().min_w_0().flex_1().gap(px(3.))
            .child(label(title,12.,600.,c.ink).whitespace_normal())
            .when(incomplete,|n|n.child(label("설정 필요",11.,500.,c.gold)))
    }

    fn service_card(&self)->Div {
        col().gap(px(8.)).w_full().p(px(15.)).flex_none().rounded(px(9.))
            .border_1().border_color(rgb(self.c.line)).bg(rgb(self.c.card))
    }

    fn provider_card(&self,state:&State,provider:Provider,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut card=self.service_card();
        let toggle=PrefAction::Service(Action::Switch(provider));
        let guide=PrefAction::Service(Action::Help(Some(provider)));
        let enabled=!state.draft.current.disabled.contains(&provider);
        let key=provider.key().and_then(|key|api::API_FIELDS.iter().position(|v|v.0==key));
        let width=self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset()-42.;
        let stack=width<610.*interface::scale().max(1.);
        let mut header=row().w_full().flex_none().gap(px(12.))
            .child(self.provider_name(provider.name(),enabled && !state.draft.configured(provider)));
        if let Some(i)=key && !stack {
            header=header.child(div().w(relative(0.55)).child(self.credential_input(Secret::Search(i),"API Key",cx)));
        }
        let switch=self.form_field(self.preference_toggle(toggle,enabled),toggle,false).rounded_full();
        let control=self.form_field(square("CircleHelp",c),guide,false);
        header=header.child(self.form_button(switch,toggle,cx)).child(self.form_button(control,guide,cx));
        card=card.child(header);
        if let Some(i)=key && stack {
            card=card.child(self.credential_input(Secret::Search(i),"API Key",cx));
        }
        card=card.child(form::copy(description(provider),c));
        for &i in regions(provider) {
            card=card.child(self.form_select(List::Search(Choice::Region(i)),REGIONS[i],cx));
        }
        card
    }
}

impl Desk {
    fn service_manual(&self,source:Option<Provider>,index:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let title=source.map_or("네이버 이미지 검색",Provider::name);
        let text=source.map_or("NAVER API HUB Application의 인증 정보에서 Client ID·Client Secret을 복사한 뒤 적용하세요. NAVER 검색의 이미지를 선택해야 합니다.",guide);
        let scroll=&p.search.as_ref().unwrap().help_scroll;
        let focus=|node:Div,slot|node.when(index==slot && p.keyboard_nav,|n|n.border_2().border_color(rgb(c.accent)));
        let header=row().w_full().flex_none().px(px(24.)).py(px(20.)).gap(px(16.))
            .child(col().flex_1().gap(px(4.)).child(label("검색 소스 설정 안내",11.,400.,c.muted))
                .child(label(title,16.,700.,c.ink).line_height(px(interface::size(24.)))))
            .child(button(focus(square("X",c).size(px(34.)),0),"pref-help-x",c,cx,|s,_,cx|s.service_dialog_select(0,cx)));
        let mut body=col().w_full().min_h_0().gap(px(14.)).px(px(24.)).py(px(20.)).child(form::copy(text,c).flex_none());
        if source.is_none() {
            let mut steps=col().w_full().flex_none().gap(px(8.)).pl(px(8.));
            for (i,step) in [
                "네이버 클라우드 콘솔 → Application Services → NAVER API HUB로 이동합니다.",
                "Subscription → 서비스 이용 신청을 진행합니다.",
                "Application → 등록에서 NAVER 검색의 이미지를 선택합니다.",
                "이름을 BookManager로 등록한 뒤 인증 정보에서 Client ID·Client Secret을 확인합니다.",
            ].into_iter().enumerate() {
                steps=steps.child(row().items_start().gap(px(5.)).child(form::copy(format!("{}.",i+1),c))
                    .child(form::copy(step,c).flex_1()));
            }
            body=body.child(label("NAVER API HUB 키 발급 방법",12.,700.,c.ink).flex_none()).child(steps);
        }
        let urls=links(source);
        let last=urls.len()+1;
        for (i,(title,_)) in urls.into_iter().enumerate() {
            let pos=i+1;
            let anchor=row().gap(px(6.)).rounded(px(4.)).child(label(title,12.,500.,c.accent)
                .whitespace_normal().underline()).child(icon("ArrowUpRight",14.,c.accent));
            body=body.child(row().flex_none().child(click(focus(anchor,pos),("pref-help-link",pos),cx,
                move|s,_,cx|s.service_dialog_select(pos,cx)).hover(|n|n.opacity(0.82))));
        }
        let close=outline(c).min_w(px(76.)).h(px(36.)).rounded(px(6.)).bg(rgb(c.tint))
            .child(label("닫기",12.,600.,c.ink));
        let footer=row().w_full().flex_none().justify_end().py(px(14.)).px(px(24.))
            .child(button(focus(close,last),"pref-help-end",c,cx,|s,_,cx|s.service_dialog_select(0,cx)));
        let dialog=card(c).rounded(px(10.)).w(px(640.)).max_w_full().max_h_full().overflow_hidden().occlude()
            .shadow(shadow(0x000000a6,18.,55.)).child(header).child(hairline(c.line))
            .child(body.id("pref-help-body").track_scroll(scroll).overflow_y_scroll())
            .child(hairline(c.line)).child(footer);
        center().absolute().inset_0().top(px(56.)).occlude().p(px(16.)).bg(rgb(c.bg))
            .child(div().absolute().inset_0().on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx|{
                s.service_dialog_select(0,cx);
                cx.stop_propagation();
                cx.notify();
            }))).child(dialog)
    }

    pub(in crate::preferences) fn service_dialog(&self,cx:&Context<Self>)->Option<Div> {
        let c=self.c;
        let dialog=self.prefs.search.as_ref()?.dialog?;
        let (title,copy,options,selected)=match dialog {
            Dialog::Guide(provider,index)=>return Some(self.service_manual(provider,index,cx)),
            Dialog::Clear(yes)=>("검색 캐시 비우기",Question::Search.message(),["아니오","예"],usize::from(yes)),
        };
        let mut buttons=row().flex_none().flex_wrap().justify_end().gap(px(8.));
        for (i,text) in options.into_iter().enumerate() {
            let option=outline(c).h(px(interface::row_height(35.)))
                .when(i==selected,|n|n.border_2().border_color(rgb(c.accent)))
                .child(label(text,12.5,620.,c.ink));
            buttons=buttons.child(button(option,("service-option",i),c,cx,move|s,_,cx|s.service_dialog_select(i,cx)));
        }
        let body=card(c).w(px((self.width-60.).clamp(270.,535.))).max_h(px((self.height-72.).max(220.)))
            .p(px(20.)).gap(px(14.))
            .child(label(title,16.,670.,c.ink).whitespace_normal().flex_none())
            .child(col().id("service-details").overflow_y_scroll().child(super::super::view::help(copy,c)))
            .child(buttons);
        Some(center().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(),5.)).child(body))
    }
}
