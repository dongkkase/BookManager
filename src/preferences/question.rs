use super::*;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Question {Install,Search,Duplicates}

impl Question {
    pub(super) fn message(self)->String {
        match self {
            Self::Install=>interface::translated!("Supertonic 3 모델 약 {}MB를 다운로드할까요? 모델은 Supertonic OpenRAIL-M 라이선스로 제공됩니다.",
                crate::narration::installer::archive_mib()),
            // This app caches search results in memory. It does not own the
            // on-disk cover cache used by the Electron app.
            Self::Search=>interface::tr("검색 결과와 표지 이미지 캐시를 모두 삭제하시겠습니까?").into(),
            Self::Duplicates=>format!("{}\n{}",interface::tr("저장된 모든 중복 매칭 결과 캐시를 삭제하시겠습니까?"),
                interface::tr("(매칭 속도가 일시적으로 느려질 수 있습니다.)")),
        }
    }
}

impl Desk {
    pub(super) fn ask_preference(&mut self,question:Question,w:&mut Window,cx:&mut Context<Self>)->bool {
        if self.automated {return false;}
        if self.prefs.question.is_some() || self.prefs.saving {return true;}
        let title=match question {
            Question::Install=>"Supertonic 3 (로컬)",
            Question::Search=>"검색 캐시 비우기",
            Question::Duplicates=>"경고",
        };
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
                    Question::Install if !p.speech.choosing && p.speech.can_install()=>s.run_install(true,cx),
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
