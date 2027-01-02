use super::*;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Question {Install,Search,Duplicates,Restart}

impl Question {
    fn title(self) -> &'static str {
        match self {
            Self::Install => "Supertonic 3 (로컬)",
            Self::Search => "검색 캐시 비우기",
            Self::Duplicates => "경고",
            Self::Restart => "재시작 확인",
        }
    }

    pub(super) fn message(self)->String {
        match self {
            Self::Restart => format!("{}\n{}", interface::tr("하드웨어 가속 설정이 변경되었습니다."),
                interface::tr("변경사항을 적용하려면 프로그램을 다시 시작해야 합니다. 지금 재시작하시겠습니까?")),
            Self::Install=>interface::translated!("Supertonic 3 모델 약 {}MB를 다운로드할까요? 모델은 Supertonic OpenRAIL-M 라이선스로 제공됩니다.",
                crate::narration::installer::archive_mib()),
            Self::Search=>interface::tr("검색 결과와 표지 이미지 캐시를 모두 삭제하시겠습니까?").into(),
            Self::Duplicates=>format!("{}\n{}",interface::tr("저장된 모든 중복 매칭 결과 캐시를 삭제하시겠습니까?"),
                interface::tr("(매칭 속도가 일시적으로 느려질 수 있습니다.)")),
        }
    }
}

impl Desk {
    pub(super) fn answer_restart(&mut self, yes: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.prefs.restart_choice = None;
        if yes && !self.exit.active() && self.menu == Menu::Preferences
            && self.prefs.interactive() && !self.prefs.dirty() {
            self.close_preferences(w, cx);
            self.request_restart(w, cx);
        }
        cx.notify();
    }

    pub(super) fn local_question(&self,question:Question,yes:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let id = if question == Question::Restart { "restart-confirm" } else { "speech-confirm" };
        let mut actions=row().w_full().justify_end().flex_none().gap(px(10.)).flex_wrap();
        for (i,title) in ["아니오","예"].into_iter().enumerate() {
            let option=outline(c).h(px(interface::row_height(36.)))
                .when(yes==(i==1),|n|n.border_2().border_color(rgb(c.accent)))
                .child(label(title,12.5,610.,c.ink));
            actions=actions.child(button(option,(id,i),c,cx,move|s,w,cx| {
                if question == Question::Restart { s.answer_restart(i == 1, w, cx); }
                else { s.speech_confirm(i == 1, cx); }
            }));
        }
        let dialog=card(c).w(px((self.width-60.).clamp(270.,520.))).max_h(px((self.height-72.).max(220.)))
            .p(px(20.)).gap(px(15.)).child(label(question.title(),16.,690.,c.ink).whitespace_normal().flex_none())
            .child(crate::style::scroll::Area(col().id("preference-question-details").overflow_y_scroll()
                .child(view::help(question.message(),c))))
            .child(actions);
        center().absolute().inset_0().occlude().child(crate::style::backdrop(c.scrim(),5.)).child(dialog)
    }

    pub(super) fn ask_preference(&mut self,question:Question,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.automated {return false;}
        if self.prefs.question.is_some() || self.prefs.saving {return true;}
        let title = question.title();
        let Some(reply)=crate::popup::yes_no(w,interface::tr(title),&question.message(),cx) else {return false;};
        self.prefs.question=Some(question);
        let revision=self.prefs.revision;
        let page=self.prefs.page;
        cx.spawn_in(w,async move|weak,cx|{
            let yes=reply.await;
            let _=weak.update_in(cx,|s,w,cx|{
                let p=&mut s.prefs;
                if p.revision!=revision || p.question!=Some(question) {return;}
                p.question=None;
                cx.notify();
                if !p.opened || p.page!=page || s.menu!=Menu::Preferences || p.saving || !p.ready {return;}
                s.focus.focus(w,cx);
                if !yes {return;}
                match question {
                    Question::Restart => s.answer_restart(true, w, cx),
                    Question::Install if !p.speech.choosing && p.speech.can_install()=>s.run_install(cx),
                    Question::Search if p.search.as_ref().is_some_and(|state|!state.active())=>s.clear_search_cache(cx),
                    Question::Duplicates if p.editing_folders() && !s.pending=>{
                        s.pop(Menu::ClearDuplicates,w,cx);
                        if s.menu==Menu::ClearDuplicates {
                            s.prefs.returning=true;
                            s.clear_matches(w,cx);
                        }
                    }
                    _=>{}
                }
            });
        }).detach();
        true
    }
}
