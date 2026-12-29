use super::*;
use super::super::view::help;

const BUTTONS:[Action;4]=[Action::Refresh,Action::All,Action::None,Action::Apply];

struct Hint(String,Colors);
impl Render for Hint {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        label(self.0.clone(),12.,550.,self.1.ink).max_w(px(440.)).whitespace_normal()
            .px(px(10.)).py(px(6.)).rounded(px(7.)).bg(rgb(self.1.card)).border_1().border_color(rgb(self.1.line))
    }
}

impl State {
    pub(in super::super) fn enabled(&self, action: Action) -> bool {
        self.editable() && match action {
            Action::Toggle(ext) => self.status.entries.iter().any(|e| e.ext == ext && e.supported),
            Action::Refresh | Action::All => self.status.entries.iter().any(|e| e.supported),
            Action::None | Action::Apply => !self.choices.is_empty(),
            Action::System => self.status.windows,
        }
    }

    pub(in super::super) fn actions(&self)->impl Iterator<Item=Action> {
        policy().map(Action::Toggle).chain(BUTTONS).chain(self.status.windows.then_some(Action::System))
    }

}

impl Desk {
    pub(in super::super) fn scroll_preference(&self,i:usize){
        let p=&self.prefs;
        if matches!(p.page,0|1|3|4|5|6|7) {
            if let Some(bounds) = p.form.control_bounds(i) {
                crate::keyboard::reveal_navigation(&p.scroll, bounds);
            }
            return;
        }
        if p.page==2 && p.folders.is_some() {self.scroll_folder_action(i);return;}
        p.scroll.scroll_to_item(i);
    }

    fn association_control(&self,action:Action,index:usize,cx:&Context<Self>)->AnyElement{
        let c = self.c;
        let p = &self.prefs;
        let a = &p.associations;
        let enabled = !p.saving && !p.choosing_viewer && a.enabled(action);
        let focused = enabled && p.keyboard_nav && p.focus == Focus::Body(index);
        let mut tip = None;
        let body = if let Action::Toggle(ext) = action {
            let entry = a.status.entries.iter().find(|e| e.ext == ext);
            let checked = a.choices.contains(ext);
            let (title, ink, edge, fill) = match entry {
                Some(e) if e.supported && e.default => ("BookManager", c.ink, c.accent, c.tint),
                Some(e) if e.supported && !e.handler.is_empty() => {
                    tip = Some(e.handler.clone());
                    ("다른 앱", c.gold, c.edge, mix(c.card, c.gold, 0.10))
                }
                Some(e) if e.supported => ("연결 없음", c.muted, c.line, c.soft),
                _ => ("지원 불가", c.muted, c.line, c.soft),
            };
            let check = center().relative().flex_none().size(px(interface::size(15.))).rounded(px(2.5)).border_1()
                .bg(rgb(c.card)).border_color(rgb(if checked { c.accent } else { mix(c.card, c.ink, 0.58) }))
                .when(checked, |n| n.bg(rgb(c.accent)).child(icon("Check", interface::size(12.), c.button)))
                .when(focused, |n| n.child(keyboard_ring(c, 0., 6.)));
            let badge = line(title, 10., 500., ink).line_height(px((interface::size(10.) * 1.45).ceil()))
                .px(px(6.)).py(px(2.)).rounded(px(10.)).border_1().border_color(rgb(edge)).bg(rgb(fill));
            row().flex_1().gap(px(7.)).p(px(10.)).border_1().rounded(px(6.))
                .border_color(rgb(if checked { mix(c.line, c.accent, 0.32) } else { c.line }))
                .bg(rgb(if checked { c.tint } else { c.panel }))
                .child(center().w(px(18.)).flex_none().child(p.form.mark(check, index)))
                .child(label(ext.to_ascii_uppercase(), 12., 500., c.ink).min_w(px(42.)).flex_none())
                .child(div().flex_1().min_w_0().flex().justify_end().child(badge))
        } else {
            let working = a.pending == Some(action) || (action == Action::Apply && a.saving);
            let title = match action {
                Action::Refresh if working => "새로고침 중...",
                Action::Refresh if interface::current() == 1 => "Refresh Status",
                Action::Refresh => "상태 새로고침",
                Action::None => "작업 선택 지우기",
                Action::All => "전체 선택",
                Action::Apply if working => "연결 중...",
                Action::Apply => "BookManager로 연결",
                Action::System if working => "설정 여는 중...",
                Action::System => "Windows 기본 앱 설정 열기",
                Action::Toggle(_) => unreachable!(),
            };
            let primary = action == Action::Apply;
            let button = center().flex_none().px(px(12.)).min_h(px(interface::size(28.).max(36.)))
                .rounded(px(6.)).border_1().border_color(rgb(c.edge))
                .bg(rgb(if primary { c.accent } else { c.card }))
                .when(focused, |n| n.child(keyboard_ring(c, 11., 5.)))
                .child(label(title, 12., 500., if primary { c.button } else { c.ink }));
            p.form.mark(button, index)
        };
        let id = ("association", index);
        let mut node = if enabled {
            let button = click(body, id, cx, move |s,w,cx| {
                s.prefs.keyboard_nav = false;
                s.preference_action(PrefAction::Association(action),1,w,cx);
            });
            match action {
                Action::Toggle(_) => button,
                Action::Apply => button.hover(|n| n.opacity(0.86)),
                _ => button.hover(move |n| n.bg(rgb(c.hover))).active(move |n| n.bg(rgb(c.tint))),
            }
        } else {
            body.opacity(if matches!(action, Action::Toggle(_)) { 0.58 } else { 0.55 }).id(id)
        };
        if let Some(name)=tip {
            node=node.tooltip(move|_,cx|cx.new(|_|Hint(name.clone(),c)).into());
        }
        node.into_any_element()
    }

    pub(in super::super) fn association_panel(&self,cx:&Context<Self>)->Div {
        let c = self.c;
        let a = &self.prefs.associations;
        let mut panel = self.form_group("파일 연결")
            .child(form::immediate(c).mt(px(12.)))
            .child(form::copy("BookManager를 통해 열 확장자를 체크한 뒤 적용하세요. 상태 배지는 현재 기본 앱 연결을 표시합니다.",c))
            .child(form::copy("체크는 BookManager로 연결할 대상을 선택합니다. 적용 시 위 뷰어 경로도 함께 저장됩니다. 기존 기본 앱을 다른 앱으로 바꾸려면 운영체제 설정을 사용하세요.",c).mt(px(14.)));
        let message = |text: String, tone, edge, fill| {
            form::copy(text,c).w_full().px(px(10.)).py(px(8.)).text_color(rgb(tone))
                .line_height(px(interface::size(11.) * 1.45)).border_1().border_color(rgb(edge))
                .rounded(px(4.)).bg(rgb(fill))
        };
        let warning = mix(c.card, c.gold, 0.10);
        if !a.ready {
            panel = panel.child(message(interface::tr("파일 연결 상태를 확인하는 중...").into(), c.ink, c.edge, c.soft));
        } else if let Some(text) = a.status.disabled {
            panel = panel.child(message(interface::tr(text).into(), c.gold, c.line, warning));
        }
        let mut index = self.prefs.viewer_actions().count();
        let narrow = self.width <= 760.;
        for (title, group) in GROUPS {
            if a.status.entries.is_empty() {
                index += group.len();
                continue;
            }
            let mut section = col().w_full().flex_none().gap(px(6.))
                .child(label(title, 11., 600., c.ink).mb(px(1.)));
            for fields in group.chunks(if narrow { 1 } else { 2 }) {
                let mut pair = row().w_full().gap(px(6.));
                for ext in fields {
                    pair = pair.child(self.association_control(Action::Toggle(ext), index, cx));
                    index += 1;
                }
                section = section.child(pair);
            }
            panel = panel.child(section);
        }
        let mut controls = row().w_full().flex_none().flex_wrap().gap(px(7.)).justify_end();
        for action in BUTTONS {
            controls = controls.child(self.association_control(action, index, cx));
            index += 1;
        }
        panel = panel.child(controls);
        if a.status.windows {
            let note = form::copy("Windows 시스템 설정에서 BookManager를 기본 앱으로 한 번 더 선택해야 합니다.", c)
                .line_height(px(interface::size(11.) * 1.45)).text_color(rgb(c.gold));
            let button = self.association_control(Action::System, index, cx);
            let notice = if narrow { col().items_start().child(note) } else { row().child(note.flex_1()) };
            panel = panel.child(notice.w_full().flex_none().gap(px(10.)).py(px(9.)).px(px(10.))
                .rounded(px(4.)).border_1().border_color(rgb(c.line)).bg(rgb(warning)).child(button));
        }
        if let Some((failed,text)) = &a.feedback {
            let tone = if *failed { c.danger } else { c.good };
            panel = panel.child(message(text.clone(), tone, if *failed { c.edge } else { c.line }, mix(c.card, tone, 0.10)));
        }
        panel
    }

    pub(in super::super) fn association_question(&self,apply:bool,cx:&Context<Self>)->Div{
        let a=&self.prefs.associations;
        let c=self.c;
        let mut body=card(c).w(px((self.width-48.).clamp(280.,520.))).max_h(px((self.height-38.).max(270.)))
            .p(px(20.)).gap(px(12.))
            .child(label("파일 연결을 적용할까요?",17.,680.,c.ink));
        let mut details=col().gap(px(10.)).id("association-review").overflow_y_scroll()
            .child(help(policy().filter(|ext|a.choices.contains(ext)).map(|e|e.to_ascii_uppercase()).collect::<Vec<_>>().join(", "),c)
                .text_color(rgb(c.accent)))
            .child(help(if a.status.windows {"선택한 형식을 기본 앱 후보로 등록합니다. 해제한 후보 중 현재 기본 앱은 유지됩니다."}
                else{"선택한 형식의 기본 앱을 BookManager로 바꿉니다. 같은 파일 유형으로 분류되는 확장자도 함께 바뀔 수 있습니다."},c));
        let retained=a.status.retained(&a.choices);
        if !retained.is_empty(){
            details=details.child(help(interface::translated!("현재 기본 앱 유지 · {}",retained.into_iter().collect::<Vec<_>>().join(", ")),c));
        }
        details=details.child(help("뷰어 경로를 먼저 저장합니다. 이후 환경 설정을 취소해도 저장한 경로와 파일 연결은 유지됩니다.",c));
        let no=outline(c).h(px(36.)).child(label("취소",13.,610.,c.ink)).when(!apply,|n|n.border_color(rgb(c.accent)));
        let yes=outline(c).h(px(36.)).bg(rgb(c.accent)).child(label("연결 적용",13.,630.,0xffffff))
            .when(apply,|n|n.border_2().border_color(rgb(c.ink)));
        let buttons=row().flex_none().gap(px(8.)).child(grow())
            .child(button(no,"association-cancel",c,cx,|s,_,_|s.prefs.associations.confirm=None))
            .child(click(yes,"association-apply",cx,Self::confirm_associations));
        body=body.child(details).child(buttons);
        center().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(),5.)).child(body)
    }
}
