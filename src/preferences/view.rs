use super::*;
use crate::shell::BarButton;

pub(super) fn help(text:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(interface::size(12.))).line_height(px(interface::size(19.2))).font(interface::ui_font(400.)).text_color(rgb(c.muted)).child(text.caption())
}

pub(super) fn choice_name(list:List,name:&str)->String {
    match list {
        List::Search(services::Choice::Region(i))=>services::region_caption(i,name),
        List::Format|List::Compression|List::Motion|List::Search(_)=>interface::tr(name).to_owned(),
        List::Sound=>name.strip_suffix(".wav").or_else(||name.strip_suffix(".mp3")).unwrap_or(name).to_owned(),
        _=>name.to_owned(),
    }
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

fn lettering(size: f32, weight: f32, ink: u32) -> Lettering {
    let size = interface::size(size);
    Lettering { size, weight, spacing: -0.018 * interface::size(13.) / size, ink }
}

// Match the inherited workspace spacing when measuring and painting a single line.
pub(super) fn caption_line(text: String, size: f32, weight: f32, ink: u32, height: f32) -> Div {
    let face = lettering(size, weight, ink);
    let text = text.replace(['\r', '\n'], " ");
    div().min_w_0().h(px(height)).overflow_hidden().child(canvas(|_, _, _| (), move |r, _, w, cx| {
        use unicode_segmentation::UnicodeSegmentation;
        let mut line = face.shape(&text, w);
        if line.width > r.size.width {
            let end = r.size.width - face.shape("…", w).width;
            let stop = line.index_for_x(end.max(px(0.))).unwrap_or(0);
            let at = text.grapheme_indices(true).map(|(i, _)| i).take_while(|&i| i <= stop).last().unwrap_or(0);
            line = face.shape(&format!("{}…", &text[..at]), w);
        }
        let _ = line.paint(r.origin, r.size.height, TextAlign::Left, None, w, cx);
    }).size_full())
}

pub(super) struct NavigationWidth {
    key: (usize, u16, SharedString),
    pages: f32,
    expanded: f32,
}

impl Panel {
    pub(super) fn measure_navigation(&mut self, w: &Window) {
        let key = (interface::current(), self.saved.font_scale, interface::ui_font(500.).family);
        if self.nav_measure.as_ref().is_some_and(|cached| cached.key == key) { return; }

        // The sidebar uses the longest unwrapped caption, including the search disclosure.
        let width = |text: &str, size, weight| f32::from(lettering(size, weight, 0).shape(interface::tr(text), w).width).ceil();
        let mut pages = 0_f32;
        for (i, &(_, name)) in PAGES.iter().enumerate() {
            let copy = width(name, 12., 600.).max(width(PAGE_COPY[i].0, 11., 500.));
            pages = pages.max(26. + 16. + 11. + copy + if i == 4 { 11. + 14. } else { 0. });
        }
        let expanded = API.iter().map(|name| 22. + 9. + 20. + width(name, 11., 500.))
            .fold(pages, f32::max);
        self.nav_measure = Some(NavigationWidth { key, pages, expanded });
    }
}

impl Desk {
    pub(super) fn preference_inset(&self) -> f32 {
        (self.width * 0.0225).clamp(16., 32.)
    }

    pub(super) fn preference_compact(&self) -> bool {
        self.width <= 760. || self.width < 540. + 232. * interface::scale().max(1.)
    }

    pub(super) fn preference_sidebar(&self) -> f32 {
        if self.preference_compact() { return 0.; }
        let Some(nav) = &self.prefs.nav_measure else { return 280.; };
        let content = if self.prefs.page == 4 { nav.expanded } else { nav.pages };
        (content + self.preference_inset() + 16.).max(280.)
    }

    fn preference_nav(&self,compact:bool,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let mut list=if compact {row()}else{col()};
        for (i,&(name,text)) in PAGES.iter().enumerate(){
            let on=p.page==i;
            let ink=if on {c.accent}else{c.ink};
            let hover=BarButton::Preference("page",i);
            let copy=if compact {
                col().flex_none().child(line(text,12.,600.,ink).line_height(px(interface::size(12.) * 1.4)))
            } else {
                let shade=if on {mix(ink,c.muted,0.2)}else{c.muted};
                col().flex_1().gap(px(4.))
                    .child(caption_line(interface::tr(text).into(),12.,600.,ink,(interface::size(12.)*1.4).ceil()))
                    .child(caption_line(interface::tr(PAGE_COPY[i].0).into(),11.,500.,shade,(interface::size(11.)*1.35).ceil()))
            };
            let n=row().flex_none().px(px(if compact {11.}else{12.})).py(px(if compact {7.}else{10.}))
                .gap(px(if compact {8.}else{11.})).rounded(px(9.)).border_1().border_color(rgba(0))
                .shadow(choice_ring(c,false,on && p.keyboard_nav && p.focus==Focus::Pages))
                .bg(if on {rgb(c.tint)}else{self.bar_colors(hover,false).1}).child(icon(name,16.,ink)).child(copy)
                .when(!compact,|n|n.w_full());
            let n=if i==4 {n.child(icon(if on{"ChevronDown"}else{"ChevronRight"},14.,ink))}else{n};
            let item=click(n,("pref-page",i),cx,move |s,w,cx|{
                s.focus.focus(w,cx);
                s.prefs.keyboard_nav=false;
                s.prefs.set_page(i,cx);
            });
            list=list.child(self.bar_button(item,hover,cx));
            if i==4 && on && !compact {
                list=list.child(self.preference_subnav(false,cx));
            }
        }
        if compact{
            let mut nav=col().w_full().flex_none().px(px(16.)).py(px(8.)).border_b_1().border_color(rgb(c.line))
                .child(self.horizontal_strip(shell::Strip::Pages,list.w_full().gap(px(4.)).id("pref-nav-sm"),cx));
            if p.page==4 {nav=nav.child(self.preference_subnav(true,cx));}
            nav
        }else{
            let nav=list.gap(px(4.)).w_full().h_full().pl(px(self.preference_inset())).pr(px(16.)).py(px(16.))
                .id("pref-side").overflow_y_scroll();
            col().w(px(self.preference_sidebar())).h_full().flex_none().child(self.scroll_region(nav,&p.navigation,14,cx))
        }
    }

    fn preference_subnav(&self,compact:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let mut tabs=if compact {row().gap(px(4.))}else{
            col().gap(px(4.)).mb(px(6.)).ml(px(22.)).pl(px(8.)).border_l_1().border_color(rgb(c.line))
        };
        for (i,&title) in API.iter().enumerate(){
            let on=p.section==i;
            let hover=BarButton::Preference("section",i);
            let (ink,bg)=self.bar_colors(hover,false);
            let focused=on && p.keyboard_nav && p.focus==Focus::Sections;
            let node=row().min_h(px(interface::size(16.5)+16.)).flex_none().rounded(px(6.)).px(px(9.))
                .border_1().border_color(if focused {rgb(c.accent)}else{rgba(0)})
                .when(focused,|n|n.shadow(vec![BoxShadow {inset:true,..outline_ring(c.accent,2.)}]))
                .bg(if on {rgb(c.tint)}else{bg}).child(line(title,11.,500.,if on {c.accent}else{ink}));
            let item=click(node,("pref-section",i),cx,move|s,w,cx|{
                s.focus.focus(w,cx);
                s.prefs.set_section(i);
                s.prefs.keyboard_nav=false;
            });
            tabs=tabs.child(self.bar_button(item,hover,cx));
        }
        if compact {
            return col().flex_none().mt(px(8.)).pt(px(8.)).border_t_1().border_color(rgb(c.line))
                .child(self.horizontal_strip(shell::Strip::Sections,tabs.id("pref-section-sm"),cx));
        }
        let reveal=p.show_section.clone();
        let scroll=p.navigation.clone();
        tabs.flex_none().on_children_prepainted(move|bounds,w,_|{
            if let Some(index)=reveal.take() && let Some(&target)=bounds.get(index)
                && crate::keyboard::reveal(&scroll,target)!=px(0.) {w.refresh();}
        })
    }

    pub(crate) fn preference_sections(&self)->ScrollHandle {self.prefs.subnavigation.clone()}

    pub(crate) fn preference_scroll(&self,sidebar:bool)->ScrollHandle {
        if sidebar {self.prefs.navigation.clone()}else{self.prefs.scroll.clone()}
    }

    fn local_library(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let text=col().gap(px(4.)).flex_1().child(label("라이브러리 관리",14.,620.,c.ink).whitespace_normal())
            .child(help("폴더를 추가하거나 해제하고 표시 이름, 그룹과 순서를 편집합니다.",c));
        let control=row().w_full().flex_none().gap(px(12.)).px(px(14.)).py(px(13.)).min_h(px(50.))
            .bg(rgb(c.card)).child(text).child(icon("ChevronRight",16.,c.accent));
        let field=self.form_field(control,PrefAction::Library,true);
        self.form_page().child(help(interface::translated!("등록된 라이브러리 {}개",number(self.lib.roots.len())),c))
            .child(self.form_button(field,PrefAction::Library,cx))
    }

    fn preference_choices(&self,list:List,selected:usize,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let count=p.titles(list).len();
        let anchor=p.actions().iter().position(|a|*a==PrefAction::Show(list))
            .and_then(|i|p.form.choice_bounds(i).or_else(||p.form.bounds(i)));
        let viewport=p.scroll.bounds();
        let bounds=self.content_bounds(anchor.unwrap_or(viewport));
        let screen_width=(self.width-16.).max(1.);
        let width=f32::from(bounds.size.width).clamp(184_f32.min(screen_width),screen_width);
        let x=(f32::from(bounds.right())-width).clamp(8.,self.width.max(width+16.)-width-8.);
        let height=interface::row_height(29.);
        let below=self.height-f32::from(bounds.bottom())-14.;
        let above=f32::from(bounds.top())-14.;
        let up=below<(height*count.min(7) as f32) && above>below;
        let available=if up {above}else{below};
        let size=(height*count as f32).min((height*12.).min(available-8.).max(height));
        let at=if up {f32::from(bounds.top())-size-12.}else{f32::from(bounds.bottom())+2.};
        let y=at.clamp(4.,(self.height-size-14.).max(4.));
        let items=uniform_list("pref-choice-list",count,cx.processor(move|s,range:std::ops::Range<usize>,_,cx|{
            let titles=s.prefs.titles(list);
            let current=s.prefs.index(list);
            range.map(|n|{
                let active=n==selected;
                let ink=if active {0xffffff}else{c.ink};
                let row=row().h(px(height)).w_full().rounded(px(5.)).px(px(6.)).gap(px(5.))
                    .when(active,|e|e.bg(rgb(c.accent)))
                    .child(center().size(px(15.)).when(n==current,|e|e.child(icon("Check",14.,ink))))
                    .child(line(choice_name(list,titles[n]),12.,450.,ink).flex_1());
                click(row,("pref-choice",n),cx,move|s,_,_|s.preference_choose(list,n))
                    .on_mouse_move(cx.listener(move|s,_,_,cx|{
                        if let Some((open,index))=s.prefs.selected && open==list && n!=index {
                            s.prefs.selected=Some((list,n));
                            s.prefs.keyboard_nav=false;
                            cx.notify();
                        }
                    }))
            }).collect::<Vec<_>>()
        })).w_full().h(px(size)).track_scroll(&p.choices);
        let inner=card(c).absolute().left(px(x)).top(px(y)).w(px(width)).p(px(4.)).rounded(px(9.))
            .shadow(shadow(0x00000033,6.,18.)).child(items);
        div().absolute().inset_0().occlude()
            .child(div().absolute().inset_0().on_mouse_down(MouseButton::Left,cx.listener(|s,_,_,cx|{
                s.prefs.selected=None;cx.stop_propagation();cx.notify();
            }))).child(inner.occlude())
    }

    fn preference_body(&self,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        p.form.prepare(p.actions());
        let c=self.c;
        let inset=self.preference_inset();
        let (symbol,name)=PAGES[p.page];
        let title=if p.page==4 {API[p.section]}else{name};
        let heading=col().flex_1().gap(px(3.)).child(label(title,18.,750.,c.ink).line_height(px(interface::size(25.2))).whitespace_normal())
            .when(p.page!=4,|n|n.child(help(PAGE_COPY[p.page].1,c)));
        let header=row().w_full().flex_none().gap(px(20.)).child(heading).child(icon(symbol,28.,c.accent))
            .mb(px(if self.width<=760. {-6.}else{2.}));
        let mut body=col().w_full().h_full().gap(px(18.)).pl(px(inset)).pr(px(inset+10.)).pt(px(18.)).pb(px(24.)).child(header);
        let mut editor=None;
        let mut covered=0.;
        if p.loading {
            body=body.child(help("설정을 읽고 있습니다.",c));
        }else if !p.ready {
            body=body.child(help("기존 앱과 연결된 저장 폴더를 먼저 확인하세요.",c));
        }else if p.page==2 && p.folders.is_some() {
            let (registration,maintenance,drawer)=self.preference_library(cx);
            body=body.child(registration).when(!p.guiding_library(), |n|n.child(maintenance));
            if let Some((floating,height))=drawer {
                // Keep keyboard reveal and the scroll thumb inside the visible viewport.
                covered=height;
                editor=Some(floating.id("prefs-folder-editor").on_click(|_,_,cx|cx.stop_propagation()));
            }
        }else if p.page==3 {
            body=body.child(self.preference_viewers(cx)).child(self.association_panel(cx));
        }else{
            body=body.child(match p.page {
                0=>self.preference_general(cx),
                1=>self.preference_processing(cx),
                2=>self.local_library(cx),
                4=>self.preference_services(cx),
                5=>self.preference_speech(cx),
                6=>self.preference_privacy(cx),
                _=>self.preference_licenses(cx),
            });
        }
        let body=body.id("preferences-content").overflow_y_scroll();
        let viewport=self.scroll_region(body,&p.scroll,13,cx)
            .when(p.keyboard_nav && p.focus==Focus::Panel,|n|n.child(div().absolute().inset(px(2.)).border_2().border_color(rgb(c.accent))));
        col().relative().overflow_hidden().flex_1().min_w_0().min_h_0().when(!self.preference_compact(),|n|n.h_full())
            .child(viewport.mb(px(covered))).children(editor)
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
        center().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(), 5.)).child(body.child(buttons))
    }

    pub(super) fn apply_notes(&self)->Vec<(&'static str,&'static str)> {
        let p=&self.prefs;
        let mut notes=Vec::new();
        if p.draft.requires_reset(&p.saved) && self.task_counts()!=[0;3] {
            notes.push(("적용하면 압축 정리·파일명 변경·메타데이터 작업 목록이 비워집니다.","작업 목록 초기화"));
        }
        if let Some(empty)=p.folders.as_ref().and_then(library::State::roots_changed) {
            notes.push(if empty {("등록한 폴더를 모두 해제하면 대시보드로 이동합니다.","대시보드로 이동")}else{
                ("라이브러리 변경 후 폴더 탭에서 인덱스를 갱신합니다.","폴더 인덱스 갱신")
            });
        }
        if p.saved.hardware_acceleration!=p.draft.hardware_acceleration && startup::graphics::restart(p.draft.hardware_acceleration) {
            notes.push(("가속 변경은 재시작 후 반영됩니다.","재시작 필요"));
        }
        notes
    }

    fn preference_message(&self,narrow:bool,short:bool)->Div {
        let p=&self.prefs;
        let c=self.c;
        let notes=self.apply_notes();
        let mut text=help(p.status.as_deref().map(interface::tr).unwrap_or_else(||interface::tr(
            if p.saving {"설정을 저장하고 있습니다."}
            else if p.dirty() {"적용하지 않은 변경이 있습니다."}
            else {"적용을 누르면 변경사항이 저장됩니다. 관리 작업은 별도로 실행됩니다."}
        )).to_owned(),c);
        if p.guiding_library() && !p.saving {
            text=help("저장하면 대시보드로 돌아가 책을 찾기 시작합니다.", c);
        } else if !p.saving && !notes.is_empty() {
            let brief=narrow || notes.len()>1 || self.width<interface::size(965.);
            let labels=notes.into_iter().map(|(full,small)|interface::tr(if brief {small}else{full})).collect::<Vec<_>>();
            let message=if brief {format!("{} · {}",interface::tr("변경 적용 시"),labels.join(" · "))}else{labels.join(" ")};
            text=form::copy(message,c).font(interface::ui_font(650.)).text_color(rgb(c.gold));
        }
        text.text_size(px(interface::size(11.))).line_height(px(interface::size(16.5))).flex_1().max_h(px(if short {42.}else{58.})).overflow_hidden()
    }

    pub(crate) fn preferences_view(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let narrow=self.preference_compact();
        let inset=self.preference_inset();
        let short=self.height<=580.;
        let x_button=BarButton::Preference("dismiss",0);
        let progress=self.bar_hover.amount(x_button);
        let close_height = interface::size(24.).max(32.);
        let action_height = interface::size(28.).max(36.);
        let dismiss=center().w(px(32.)).h(px(close_height)).rounded(px(8.)).bg(rgb(mix(c.soft,c.hover,progress)))
            .shadow(choice_ring(c,false,p.focus==Focus::Dismiss && p.keyboard_nav))
            .child(icon("X",18.,mix(c.muted,c.ink,progress)));
        let head=row().gap(px(14.)).h(px(close_height + if short {10.}else{20.})).px(px(inset)).flex_none()
            .child(label("환경 설정",16.,700.,c.ink).flex_none())
            .when(!narrow && !short,|n|n.child(line("앱 표시와 파일 작업 환경을 설정합니다.",12.,400.,c.muted)))
            .child(grow())
            .child(self.bar_button(click(dismiss,"pref-dismiss",cx,Self::close_preferences),x_button,cx));
        let main=if narrow {col()}else{row().items_start()};
        let side=self.preference_nav(narrow,cx);
        let main=main.w_full().flex_1().min_h_0().overflow_hidden().child(side).child(self.preference_body(cx));
        let mut bottom=row().flex_none().h(px(action_height + if short {10.}else{26.})).px(px(inset)).gap(px(8.));
        if !p.secrets.valid() {
            bottom=bottom.child(help("인증 값의 형식을 확인하세요.",c).text_color(rgb(c.danger)).flex_1());
        }else if let Some(e)=&p.error {
            bottom=bottom.child(help(e.clone(),c).text_color(rgb(0xd05045)).flex_1().max_h(px(48.)).overflow_hidden())
                .child(button(chip("RefreshCw","다시 불러오기",c),"prefs-refresh",c,cx,|s,_,cx|s.read_preferences(cx)));
        }else{
            bottom=bottom.child(self.preference_message(narrow,short));
        }
        let apply_button=BarButton::Preference("apply",0);
        let apply=center().min_w(px(76.)).bg(rgb(c.accent)).px(px(14.)).h(px(action_height)).rounded(px(6.))
            .shadow(choice_ring(c,false,p.keyboard_nav && p.focus==Focus::Apply))
            .child(label(if p.saving{"저장 중"}else if p.guiding_library(){"저장하고 시작"}else{"적용"},12.,600.,c.button));
        let cancel_button=BarButton::Preference("cancel",0);
        let cancel=center().min_w(px(76.)).h(px(action_height)).px(px(14.)).rounded(px(6.))
            .bg(rgb(mix(c.bg,c.hover,self.bar_hover.amount(cancel_button))))
            .shadow(choice_ring(c,false,p.keyboard_nav && p.focus==Focus::Close))
            .child(label("취소",12.,600.,c.ink));
        bottom=bottom.child(self.bar_button(click(cancel,"prefs-cancel",cx,Self::close_preferences),cancel_button,cx));
        bottom=if p.can_apply(){
            let node=click(apply.opacity(1.-0.15*self.bar_hover.amount(apply_button)),"prefs-apply",cx,Self::save_preferences);
            bottom.child(self.bar_button(node,apply_button,cx))
        }else{bottom.child(apply.opacity(0.48))};
        let dialog=col().w_full().max_w(px(1240.)).h_full().overflow_hidden()
            .child(head).child(hairline(c.line)).child(main).child(hairline(c.line)).child(bottom);
        let mut mask=col().absolute().inset_0().occlude().pt(px(workspace_header_height()))
            .on_mouse_move(cx.listener(Self::drag_in_panel))
            .on_mouse_up(MouseButton::Left,cx.listener(Self::end_drag))
            .child(center().w_full().flex_1().min_h_0().bg(rgb(c.bg)).child(dialog)
                .id("settings-layer").on_click(cx.listener(|s,event:&ClickEvent,w,cx|{
                    let inset=px((s.width-1240.).max(0.)*0.5);
                    let x=event.position().x;
                    if x<inset || x>px(s.width)-inset {s.close_preferences(w,cx);}
                    else if s.prefs.folder_inputs().is_some() {s.dismiss_folder_editor(w,cx);}
                })));
        if p.guiding_library() && p.saving {
            return mask.child(div().absolute().inset_0().occlude());
        }
        if let Some(yes)=p.speech.confirm {return mask.child(self.speech_question(yes,cx));}
        if let Some(modal)=self.service_dialog(cx) {return mask.child(modal);}
        if let Some(choice)=p.associations.confirm {return mask.child(self.association_question(choice,cx));}
        if let Some(choice)=p.confirm_reset {return mask.child(self.reset_question(choice,cx));}
        if let Some((list,n))=p.selected {mask=mask.child(self.preference_choices(list,n,cx));}
        mask
    }
}
