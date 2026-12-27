use super::*;

impl Desk {
    pub(in crate::work) fn metadata_report(&self)->Option<crate::work::results::Report>{
        let r=self.work.metadata.result.as_ref()?;
        let mut report=crate::work::results::Report::new("메타데이터 저장 결과",r.entries.clone());
        report.cancelled=r.cancelled>0;
        report.summary=interface::translated!("저장 {}권 · 실패 {}권 · 건너뜀 {}권 · 취소 {}권",number(r.saved),number(r.failed),number(r.skipped),number(r.cancelled));
        report.warn(r.log_warning,"파일은 저장했지만 작업 로그를 남기지 못했습니다.");
        Some(report)
    }

    pub(super) fn ask_metadata(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::None || self.work_busy() { return; }
        self.finish_metadata_input(w,cx);
        let message = confirmation(menu);
        if !self.automated && let Some(reply) = crate::popup::yes_no(w,interface::tr("경고"),interface::tr(message),cx) {
            let queue = &self.work.queues[2];
            let revision = queue.revision;
            let file = self.metadata_active().map(|v| v.path.clone());
            let group = self.work.metadata.tree.selected;
            cx.spawn_in(w,async move |view,cx| {
                if !reply.await { return; }
                let _ = view.update_in(cx, |s,w,cx| {
                    if s.menu == Menu::None && s.work.tab == Tab::Metadata && !s.work_busy()
                        && revision == s.work.queues[2].revision && group == s.work.metadata.tree.selected
                        && file.as_ref() == s.metadata_active().map(|v| &v.path) {
                        s.accept_metadata_question(menu,w,cx);
                    }
                });
            }).detach();
        } else {
            self.pop(menu,w,cx);
        }
    }

    pub(crate) fn cancel_metadata_question(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tree = matches!(self.menu,Menu::MetaRemove(_));
        self.menu = Menu::None;
        if tree { self.work.metadata.tree_focus.focus(w,cx); }
        else { self.restore_control(true,w,cx); }
        cx.notify();
    }

    fn accept_metadata_question(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        match menu {
            Menu::MetaReset => self.metadata_action(Action::Reset,w,cx),
            Menu::MetaRemove(g) if self.work.metadata.tree.selected == Some(g) => {
                self.metadata_remove(tree::Row::Group(g),w,cx);
                self.work.metadata.tree_focus.focus(w,cx);
            }
            _ => (),
        }
    }

    pub(crate) fn metadata_dialog(&self,menu:Menu,cx:&Context<Self>)->Div {
        if menu == Menu::MetaArtwork { return self.artwork_dialog(cx); }
        let c = self.c;
        let yes = outline(c).min_w(px(74.)).justify_center().child(label("예",13.,590.,c.ink));
        let no = outline(c).min_w(px(74.)).justify_center().bg(rgb(c.tint)).child(label("아니오",13.,590.,c.accent));
        col().w_full().gap(px(22.)).p(px(16.))
            .child(label(confirmation(menu),14.,580.,c.ink).whitespace_normal())
            .child(row().w_full().gap(px(8.)).child(grow())
                .child(button(no,"meta-close",c,cx,Self::cancel_metadata_question))
                .child(button(yes,"meta-confirm",c,cx,move|s,w,cx| s.accept_metadata_question(menu,w,cx))))
    }
}

fn confirmation(menu: Menu) -> &'static str {
    match menu {
        Menu::MetaReset => "이 시리즈 전체의 메타데이터를 원래 상태로 초기화하시겠습니까?",
        Menu::MetaRemove(_) => "선택한 시리즈 그룹과 포함된 항목을 목록에서 삭제하시겠습니까?",
        _ => unreachable!("metadata confirmation"),
    }
}
