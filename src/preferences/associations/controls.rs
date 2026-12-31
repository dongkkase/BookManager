use super::*;

const BUTTONS:[Action;4]=[Action::Refresh,Action::All,Action::None,Action::Apply];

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

    fn association_control(&self,action:Action,index:usize,w:&Window,cx:&Context<Self>)->AnyElement{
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
            let size = interface::size(15.);
            let check = center().relative().flex_none().size(px(size))
                .child(native_checkbox(size,checked,c))
                .when(focused, |n| n.child(visible_ring(c.accent,0.,5.)));
            let text = Lettering::workspace(10., 500., ink).shape(interface::tr(title), w);
            let height = shaped_height(&text, w);
            let badge = div().min_w_0().overflow_hidden().child(shaped_caption(text, height))
                .px(px(6.)).py(px(2.)).rounded(px(10.)).border_1().border_color(rgb(edge)).bg(rgb(fill));
            let badge = title_hint(badge.id(("association-badge",index)), tip.unwrap_or_else(|| interface::tr(title).to_owned()), c);
            row().flex_1().group("checkbox-label").gap(px(7.)).p(px(10.)).border_1().rounded(px(6.))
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
            let face = Lettering::workspace(12., 500., if primary { c.button } else { c.ink });
            let button = center().relative().flex_none().px(px(12.)).min_h(px(interface::size(28.).max(36.)))
                .rounded(px(6.)).border_1().border_color(rgb(c.edge))
                .bg(rgb(if primary { c.accent } else { c.card }))
                .when(focused, |n| n.child(visible_ring(c.accent, 11., 5.)))
                .child(shaped_caption(face.shape(interface::tr(title),w),face.size * 1.25));
            p.form.mark(button, index)
        };
        let id = ("association", index);
        let node = if enabled {
            let command = PrefAction::Association(action);
            if matches!(action, Action::Toggle(_)) {
                click(body, id, cx, move |s, w, cx| {
                    s.prefs.keyboard_nav &= s.prefs.focus == Focus::Body(index);
                    s.preference_action(command, 1, w, cx);
                })
            } else {
                self.preference_action_button(body, id, command, cx)
            }
        } else {
            body.opacity(if matches!(action, Action::Toggle(_)) { 0.58 } else { 0.55 }).id(id)
        };
        node.into_any_element()
    }

    pub(in super::super) fn association_panel(&self,w:&Window,cx:&Context<Self>)->Div {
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
            let heading = Lettering::workspace(11., 600., c.ink).shape(interface::tr(title), w);
            let height = shaped_height(&heading, w);
            let mut section = col().w_full().flex_none().gap(px(6.))
                .child(shaped_caption(heading, height).mb(px(1.)));
            for fields in group.chunks(if narrow { 1 } else { 2 }) {
                let mut pair = row().w_full().gap(px(6.));
                for ext in fields {
                    pair = pair.child(self.association_control(Action::Toggle(ext), index, w, cx));
                    index += 1;
                }
                section = section.child(pair);
            }
            panel = panel.child(section);
        }
        let mut controls = row().w_full().flex_none().flex_wrap().gap(px(7.)).justify_end();
        for action in BUTTONS {
            controls = controls.child(self.association_control(action, index, w, cx));
            index += 1;
        }
        panel = panel.child(controls);
        if a.status.windows {
            let note = form::copy("Windows 시스템 설정에서 BookManager를 기본 앱으로 한 번 더 선택해야 합니다.", c)
                .line_height(px(interface::size(11.) * 1.45)).text_color(rgb(c.gold));
            let button = self.association_control(Action::System, index, w, cx);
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
}
