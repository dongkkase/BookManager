use super::*;
use crate::shell::BarButton;

pub(super) fn help(text:impl crate::interface::Caption,c:Colors)->Div {
    div().text_size(px(interface::size(12.))).line_height(px(interface::size(19.2))).font(interface::ui_font(400.)).text_color(rgb(c.muted)).child(text.caption())
}

pub(super) fn choice_name(list:List,name:&str)->String {
    match list {
        List::Search(services::Choice::Region(i))=>services::region_caption(i,name),
        List::Search(services::Choice::Media)=>crate::controls::exclusions::type_label(name).to_owned(),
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

// Match the inherited workspace spacing when measuring and painting a single line.
pub(super) fn caption_line(text: String, size: f32, weight: f32, ink: u32, height: f32) -> Div {
    let face = Lettering::listing(size, weight, ink);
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
        let width = |text: &str, size, weight| f32::from(Lettering::listing(size, weight, 0).shape(interface::tr(text), w).width).ceil();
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

    pub(super) fn preference_fieldset_width(&self) -> f32 {
        let padding = (self.width * 0.015).clamp(14., 22.);
        // Reserve the content scrollbar and both borders of the fieldset.
        self.width.min(1240.) - self.preference_sidebar() - 2. * (self.preference_inset() + padding) - 12.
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

    pub(super) fn click_preference_page(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(w, cx);
        self.prefs.keyboard_nav &= self.prefs.focus == Focus::Pages && self.prefs.page == page;
        self.prefs.set_page(page, w, cx);
    }

    fn preference_nav(&self, compact: bool, scale: f32, cx: &Context<Self>) -> Div {
        let p=&self.prefs;
        let c=self.c;
        let mut list=if compact {row()}else{col()};
        let mut edge = 16.;
        for (i,&(name,text)) in PAGES.iter().enumerate(){
            let on=p.page==i;
            let ink=if on {c.accent}else{c.ink};
            let hover=BarButton::Preference("page",i);
            let copy=if compact {
                col().flex_none().child(line(text,12.,600.,ink).line_height(px(interface::size(12.) * 1.4)))
            } else {
                let shade=if on {mix(ink,c.muted,0.2)}else{c.muted};
                // Snap the two lines at their cumulative positions, including
                // the one-pixel border, padding and the gaps between lines and rows.
                edge += 11.;
                let title = snapped_height(&mut edge, leading(interface::size(12.), 1.4), scale);
                edge += 4.;
                let summary = snapped_height(&mut edge, leading(interface::size(11.), 1.35), scale);
                edge += 15.;
                col().flex_1().gap(px(4.))
                    .child(caption_line(interface::tr(text).into(),12.,600.,ink,title))
                    .child(caption_line(interface::tr(PAGE_COPY[i].0).into(),11.,500.,shade,summary))
            };
            let n=row().flex_none().px(px(if compact {11.}else{12.})).py(px(if compact {7.}else{10.}))
                .gap(px(if compact {8.}else{11.})).rounded(px(9.)).border_1().border_color(rgba(0))
                .shadow(form::focus_ring(c, on && p.keyboard_nav && p.focus==Focus::Pages))
                .bg(if on {rgb(c.tint)}else{self.bar_colors(hover,false).1}).child(icon(name,16.,ink)).child(copy)
                .when(!compact,|n|n.w_full());
            let n=if i==4 {n.child(icon(if on{"ChevronDown"}else{"ChevronRight"},14.,ink))}else{n};
            let item=click(n,("pref-page",i),cx,move |s,w,cx|s.click_preference_page(i, w, cx));
            list=list.child(self.bar_button(item,hover,cx));
            if i==4 && on && !compact {
                list=list.child(self.preference_subnav(false, scale, &mut edge, cx));
            }
        }
        if compact{
            let mut nav=col().w_full().flex_none().px(px(16.)).py(px(8.)).border_b_1().border_color(rgb(c.line))
                .child(self.horizontal_strip(shell::Strip::Pages,list.w_full().gap(px(4.)).id("pref-nav-sm"),cx));
            if p.page==4 {nav=nav.child(self.preference_subnav(true, scale, &mut edge, cx));}
            nav
        }else{
            let nav=list.gap(px(4.)).w_full().h_full().pl(px(self.preference_inset())).pr(px(16.)).py(px(16.))
                .id("pref-side").overflow_y_scroll();
            col().w(px(self.preference_sidebar())).h_full().flex_none().child(self.scroll_region(nav,&p.navigation,14,cx))
        }
    }

    fn preference_subnav(&self, compact: bool, scale: f32, edge: &mut f32, cx: &Context<Self>) -> Div {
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
            let mut height = (interface::size(11.) * 1.5 + 16.).max(interface::size(28.));
            if !compact {
                height = snapped_height(edge, height, scale);
                *edge += 4.;
            }
            let node=row().min_h(px(height)).flex_none().rounded(px(6.)).px(px(9.))
                .border_1().border_color(rgba(0)).shadow(form::focus_ring(c,focused))
                .bg(if on {rgb(c.tint)}else{bg}).child(line(title,11.,500.,if on {c.accent}else{ink}));
            let item=click(node,("pref-section",i),cx,move|s,w,cx|{
                s.focus.focus(w,cx);
                s.prefs.keyboard_nav &= s.prefs.focus == Focus::Sections && s.prefs.section == i;
                s.prefs.set_section(i, compact, w, cx);
            });
            tabs=tabs.child(self.bar_button(item,hover,cx));
        }
        if compact {
            return col().flex_none().mt(px(8.)).pt(px(8.)).border_t_1().border_color(rgb(c.line))
                .child(self.horizontal_strip(shell::Strip::Sections,tabs.id("pref-section-sm"),cx));
        }
        *edge += 6.;
        // Keep the painted positions so an arrow key can reveal the next
        // section before laying out its page, including a fully hidden row.
        col().flex_none().child(tabs.flex_none().id("pref-section-list").smooth_scroll(&p.subnavigation))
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

    fn preference_body(&self,w:&Window,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        p.form.prepare(p.actions());
        let c=self.c;
        let inset=self.preference_inset();
        let (symbol,name)=PAGES[p.page];
        let title=if p.page==4 {API[p.section]}else{name};
        let width = (self.width.min(1240.) - self.preference_sidebar() - 2. * inset - 10. - 20. - 28.).max(1.);
        let title_font = Lettering {
            size: interface::size(18.), spacing: -0.035, ink: c.ink,
            weight: if cfg!(target_os = "macos") && interface::uses_bundled_face() { 400. } else { 750. },
        };
        let paragraph = |value, face: Lettering, ratio| {
            let lines = face.settings_lines(interface::tr(value), px(width), px(0.), w);
            shaped_paragraph(lines, width, leading(face.size, ratio))
        };
        // The symbol spans both grid rows, including the gap above an
        // empty subtitle on the metadata settings pages.
        let heading = col().flex_1().min_w_0().gap(px(3.)).child(paragraph(title, title_font, 1.4))
            .when(p.page == 4, |n| n.pb(px(3.)))
            .when(p.page != 4, |n| n.child(paragraph(PAGE_COPY[p.page].1, Lettering::workspace(12., 400., c.muted), 1.6)));
        let header=row().w_full().flex_none().gap(px(20.)).child(heading).child(icon(symbol,28.,c.accent))
            .mb(px(if self.width<=760. {-6.}else{2.}));
        let mut body=col().w_full().h_full().gap(px(18.)).pl(px(inset)).pr(px(inset+10.)).pt(px(18.)).pb(px(24.)).child(header);
        let mut editor=None;
        if p.loading {
            body=body.child(help("설정을 읽고 있습니다.",c));
        }else if !p.ready {
            body=body.child(help("기존 앱과 연결된 저장 폴더를 먼저 확인하세요.",c));
        }else if p.page==2 && p.folders.is_some() {
            let (registration,maintenance,drawer)=self.preference_library(w,cx);
            body=body.child(registration).when(!p.guiding_library(), |n|n.child(maintenance));
            if let Some((floating,height))=drawer {
                // Keep the page behind the editor and reserve the same scroll padding as the drawer.
                body = body.pb(px(height + 32.));
                editor=Some(floating.id("prefs-folder-editor").on_click(|_,_,cx|cx.stop_propagation()));
            }
        }else if p.page==3 {
            body=body.child(self.preference_viewers(w,cx)).child(self.association_panel(w,cx));
        }else{
            body=body.child(match p.page {
                0=>self.preference_general(w, cx),
                1=>self.preference_processing(cx),
                2=>self.local_library(cx),
                4=>self.preference_services(w,cx),
                5=>self.preference_speech(cx),
                6=>self.preference_privacy(cx),
                _=>self.preference_licenses(w,cx),
            });
        }
        let body=body.id("preferences-content").overflow_y_scroll();
        let viewport=self.scroll_region(body,&p.scroll,13,cx);
        col().relative().overflow_hidden().flex_1().min_w_0().min_h_0().when(!self.preference_compact(),|n|n.h_full())
            .child(viewport).children(editor)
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
        let yes=outline(c).h(px(35.)).child(label("비우고 적용",13.,630.,c.button))
            .when(apply,|n|n.border_2().border_color(rgb(c.ink)));
        let buttons=row().gap(px(8.)).child(grow())
            .child(button(cancel,"prefs-reset-cancel",c,cx,|s,_,_|s.prefs.confirm_reset=None))
            .child(crate::style::primary_button(yes,"prefs-reset-apply",c,cx,Self::commit_preferences));
        center().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(), 5.)).child(body.child(buttons))
    }

    pub(super) fn apply_notes(&self) -> Vec<&'static str> {
        let p = &self.prefs;
        let mut notes = Vec::new();
        if p.draft.requires_reset(&p.saved) {
            notes.push("적용하면 압축 정리·파일명 변경·메타데이터 작업 목록이 비워집니다.");
        }
        if let Some(empty) = p.folders.as_ref().and_then(library::State::roots_changed) {
            notes.push(if empty { "적용하면 폴더 탭으로 이동합니다." }
                else { "라이브러리 변경 후 폴더 탭에서 인덱스를 갱신합니다." });
        }
        if p.saved.hardware_acceleration != p.draft.hardware_acceleration {
            notes.push("가속 변경은 재시작 후 반영됩니다.");
        }
        notes
    }

    fn preference_message(&self) -> Stateful<Div> {
        let p = &self.prefs;
        let c = self.c;
        let notes = self.apply_notes();
        let text = if !p.saving && !p.guiding_library() && !notes.is_empty() {
            let message = notes.into_iter().map(interface::tr).collect::<Vec<_>>().join(" ");
            label(message, 12., 600., c.gold).line_height(px(interface::size(12.) * 1.55))
        } else {
            let message = if p.saving { "설정을 저장하고 있습니다." }
                else if p.guiding_library() { "저장하면 대시보드로 돌아가 책을 찾기 시작합니다." }
                else { p.status.as_deref().unwrap_or("적용을 누르면 변경사항이 저장됩니다. 관리 작업은 별도로 실행됩니다.") };
            label(interface::tr(message).to_owned(), 11., 400., c.muted).line_height(px(interface::size(11.) * 1.5))
        };
        col().flex_1().min_w_0().max_h(px(self.height * 0.15)).id("preference-save-info").overflow_y_scroll()
            .child(text.whitespace_normal().w_full().flex_none())
    }

    pub(crate) fn preferences_view(&self,w:&Window,cx:&Context<Self>)->Div {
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
            .shadow(form::focus_ring(c, p.focus==Focus::Dismiss && p.keyboard_nav))
            .child(icon("X",18.,mix(c.muted,c.ink,progress)));
        let face = Lettering::listing(16., 700., c.ink);
        let head=row().gap(px(14.)).h(px(close_height + if short {10.}else{20.})).px(px(inset)).flex_none()
            .child(shaped_caption(face.shape(interface::tr("환경 설정"), w), leading(face.size, 1.4)).flex_none())
            .when(!narrow && !short, |n| n.child(caption_line(
                interface::tr("앱 표시와 파일 작업 환경을 설정합니다.").into(), 12., 400., c.muted, leading(interface::size(12.), 1.5),
            ).flex_1()))
            .child(grow())
            .child(self.bar_button(click(dismiss,"pref-dismiss",cx,Self::close_preferences),x_button,cx));
        let main=if narrow {col()}else{row().items_start()};
        let side=self.preference_nav(narrow, w.scale_factor(), cx);
        let main=main.w_full().flex_1().min_h_0().overflow_hidden().child(side).child(self.preference_body(w,cx));
        let mut bottom=row().flex_none().py(px(if short {5.}else{13.})).px(px(inset)).gap(px(8.));
        if !p.secrets.valid() {
            bottom=bottom.child(help("인증 값의 형식을 확인하세요.",c).text_color(rgb(c.danger)).flex_1());
        }else if let Some(e)=&p.error {
            bottom=bottom.child(help(e.clone(),c).text_color(rgb(0xd05045)).flex_1().max_h(px(48.)).overflow_hidden())
                .child(button(chip("RefreshCw","다시 불러오기",c),"prefs-refresh",c,cx,|s,_,cx|s.read_preferences(cx)));
        }else{
            bottom=bottom.child(crate::style::scroll::Area(self.preference_message()));
        }
        let cancel_target = BarButton::Preference("cancel", 0);
        let apply_target = BarButton::Preference("apply", 0);
        let action = |caption: &'static str, focus, paper, ink, target, enabled| {
            let hover = if enabled { self.bar_hover.amount(target) } else { 0. };
            let font = Lettering::listing(12., 600., ink);
            center().min_w(px(if self.width <= 760. { 62. } else { 76. })).px(px(13.)).h(px(action_height))
                .bg(rgb(if focus == Focus::Apply { c.primary_fill(hover) } else { mix(paper, c.hover, hover) }))
                .rounded(px(6.)).relative().flex_none()
                .child(shaped_caption(font.shape(interface::tr(caption), w), font.size))
                .when(p.keyboard_nav && p.focus == focus, |n| n.child(visible_ring(c.accent, 11., 5.)))
        };
        let cancel = action("취소", Focus::Close, c.card, c.ink, cancel_target, !p.saving);
        bottom = if p.saving {
            bottom.child(cancel.opacity(0.5))
        } else {
            bottom.child(self.bar_button(click(cancel, "prefs-cancel", cx, Self::close_preferences), cancel_target, cx))
        };
        let caption = if p.saving { "저장 중" } else if p.guiding_library() { "저장하고 시작" } else { "적용" };
        let apply = action(caption, Focus::Apply, c.accent, c.button, apply_target, p.can_apply());
        bottom = if p.can_apply() {
            bottom.child(self.bar_button(click(apply, "prefs-apply", cx, Self::save_preferences), apply_target, cx))
        } else { bottom.child(apply.opacity(0.5)) };
        let dialog=col().w_full().max_w(px(1240.)).h_full().overflow_hidden()
            .child(head).child(hairline(c.line)).child(main)
            .when_some(p.maintenance_error.as_ref(), |dialog, message| {
                let body = col().id("preferences-maintenance-error").max_h(px(self.height * 0.2))
                    .mx(px(if narrow { 14. } else { 24. })).mb(px(if narrow { 10. } else { 12. }))
                    .px(px(12.)).py(px(10.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                    .bg(rgb(c.panel)).overflow_y_scroll()
                    .child(label(message.clone(), 11., 400., c.gold).line_height(px(interface::size(11.) * 1.6))
                        .whitespace_normal().w_full().flex_none());
                dialog.child(crate::style::scroll::Area(body))
            })
            .child(hairline(c.line)).child(bottom);
        let mask=col().absolute().inset_0().occlude().pt(px(workspace_header_height()))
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
        if let Some(yes)=p.restart_choice {return mask.child(self.local_question(Question::Restart,yes,cx));}
        if let Some(yes)=p.speech.confirm {return mask.child(self.local_question(Question::Install,yes,cx));}
        if let Some(modal)=self.service_dialog(w,cx) {return mask.child(modal);}
        if let Some(choice)=p.confirm_reset {return mask.child(self.reset_question(choice,cx));}
        mask.children(self.preference_choices(w, cx))
    }
}
