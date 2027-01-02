//! Local model installation and private cloud voice settings.
use super::*;
use crate::{narration::installer,shared::voice};
mod view;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Action {
    Install,
    Retry,
    File,
}

#[derive(Default)]
pub(super) struct State {
    pub editor:Option<voice::Draft>,
    pub confirm:Option<bool>,
    pub choosing:bool,
    model:Option<installer::Status>,
    watching:bool,
    retrying:bool,
}

impl State {
    pub fn dirty(&self)->bool {self.editor.as_ref().is_some_and(voice::Draft::dirty)}

    pub fn checking(&self)->bool { self.model.is_none() || self.retrying }

    pub fn can_install(&self)->bool {self.model.as_ref().is_some_and(|m|!m.valid && !m.busy && !m.unknown)}

    fn model_action(&self)->Option<Action> {
        let model=self.model.as_ref()?;
        if model.busy {None}
        else if model.unknown {Some(Action::Retry)}
        else if model.valid {None}
        else {Some(Action::Install)}
    }

    fn set_model(&mut self, model: installer::Status, focus: &mut Focus, scroll: &ScrollHandle) {
        let before=self.model_action().is_some();
        // The install notice above the credentials changes height. A user
        // editing the last field at the bottom should stay there.
        if self.model.as_ref().is_some_and(|old| old.valid != model.valid)
            && matches!(*focus, Focus::Body(i) if i >= usize::from(before))
            && scroll.max_offset().y > px(0.)
            && (scroll.offset().y + scroll.max_offset().y).abs() < px(1.)
        {
            scroll.scroll_to_bottom();
        }
        self.model=Some(model);
        let after=self.model_action().is_some();
        // A status check can finish while a credential is being edited.
        // Preserve that control when the leading model action changes.
        if before!=after && let Focus::Body(i)=*focus {
            *focus = if after {
                Focus::Body(i + 1)
            } else if i > 0 {
                Focus::Body(i - 1)
            } else if self.model.as_ref().is_some_and(|m| m.busy) {
                // The install button disappears. Tab restarts at the dialog's close button.
                Focus::Dialog
            } else {
                Focus::Panel
            };
        }
    }

    pub fn actions(&self, clearing_cache: bool)->Vec<PrefAction> {
        let mut fields=vec![];
        if let Some(action)=self.model_action() && (!clearing_cache || action!=Action::Install) {
            fields.push(PrefAction::Speech(action));
        }
        if let Some(draft)=&self.editor {
            for i in 0..2 {
                fields.extend(Secret::Voice(i).actions(draft.original.present(i) || draft.staged(i).is_some()));
            }
        }
        fields
    }
}

impl Desk {
    pub(super) fn preference_speech_tick(&mut self,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        if p.page!=5 || !p.ready {p.speech.model=None;p.speech.retrying=false;return;}
        #[cfg(feature="visual-checks")]
        if self.automated && p.speech.model.as_ref().is_some_and(|m|m.busy) && !installer::busy() {return;}
        if p.speech.watching || (!p.speech.retrying && p.speech.model.as_ref().is_some_and(|m|!m.busy) && !installer::busy()) {return;}
        self.watch_speech_model(false, cx);
    }

    fn watch_speech_model(&mut self, installing: bool, cx: &mut Context<Self>) {
        self.prefs.speech.watching=true;
        let revision=self.prefs.revision;
        cx.spawn(async move |weak,cx|{
            loop {
                // Checking all 17 files can touch a slow shared profile. Never
                // stat the files on the UI thread, even for the first check.
                let status=cx.background_spawn(async {installer::status()}).await;
                let active=weak.update(cx,|s,cx|{
                    // Only the initiating watcher reports completion. A later status
                    // check (including a reopened dialog) must not replay the notice.
                    if installing && !status.busy {
                        s.finish_speech_install(&status, revision, cx);
                    }
                    let p=&mut s.prefs;
                    if !p.opened || p.revision!=revision {return installing && status.busy;}
                    p.speech.retrying=false;
                    p.speech.watching=status.busy && (installing || p.page==5);
                    if p.page==5 {
                        p.speech.set_model(status, &mut p.focus, &p.scroll);
                        cx.notify();
                    }
                    p.speech.watching
                });
                if !matches!(active,Ok(true)) {break;}
                cx.background_executor().timer(std::time::Duration::from_millis(160)).await;
            }
        }).detach();
    }

    fn speech_install_error(&mut self, reason: &str, revision: u64, cx: &mut Context<Self>) {
        let message = interface::translated!("Supertonic 3 모델 설치 실패: {}", interface::tr(reason));
        self.maintenance_notice(revision, message, cx);
    }

    fn finish_speech_install(&mut self, status: &installer::Status, revision: u64, cx: &mut Context<Self>) {
        if status.valid && status.percent == 100 {
            self.message(interface::tr("Supertonic 3 모델 설치가 완료되었습니다."), cx);
        } else {
            let reason = if status.unknown || status.message.is_empty() {
                "모델 설치 상태를 확인할 수 없습니다."
            } else {
                &status.message
            };
            self.speech_install_error(reason, revision, cx);
        }
    }

    pub(super) fn run_install(&mut self,cx:&mut Context<Self>) {
        self.prefs.speech.confirm=None;
        if self.automated || installer::busy() {return;}
        self.prefs.maintenance_error = None;
        if let Err(e) = installer::start(true) {
            self.speech_install_error(&e.to_string(), self.prefs.revision, cx);
            return;
        }
        self.prefs.speech.set_model(installer::Status { busy: true, ..Default::default() }, &mut self.prefs.focus, &self.prefs.scroll);
        self.watch_speech_model(true, cx);
    }

    #[cfg(feature="visual-checks")]
    fn stage_speech(&mut self,i:usize,value:&str) {
        let p=&mut self.prefs;
        let Some(editor)=&mut p.speech.editor else {return;};
        if !p.saving {
            p.status=editor.stage(i,value).err().map(|e|interface::tr(&e.to_string()).to_owned());
        }
    }

    pub(super) fn speech_action(&mut self,action:Action,w:&mut Window,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        if p.page!=5 || p.speech.confirm.is_some() || p.speech.choosing {return;}
        match action {
            Action::Retry if !p.speech.watching=>{
                p.speech.retrying=true;
                self.preference_speech_tick(cx);
            }
            Action::Install if !p.maintenance_busy() && p.speech.can_install()=>{
                if !self.ask_preference(Question::Install,w,cx) {self.prefs.speech.confirm=Some(false);}
            }
            _ if p.saving || p.speech.editor.is_none()=>return,
            Action::File if !self.automated=>{
                let choice=cx.prompt_for_paths(PathPromptOptions{
                    files:true,directories:false,multiple:false,
                    prompt:Some(interface::tr("서비스 계정 JSON 선택").to_owned().into()),
                });
                let revision=p.revision;
                p.speech.choosing=true;
                cx.spawn_in(w,async move|weak,cx|{
                    let result=choice.await;
                    let _=weak.update_in(cx,|s,w,cx|{
                        if !s.prefs.opened || s.prefs.revision!=revision {return;}
                        s.prefs.speech.choosing=false;
                        match result {
                            Ok(Ok(Some(paths))) if !paths.is_empty()=>s.enter_credential(Secret::Voice(1),&paths[0].to_string_lossy(),w,cx),
                            Ok(Ok(_))=>{}
                            _=>s.prefs.status=Some(interface::tr("서비스 계정 JSON을 선택할 수 없습니다.").into()),
                        }
                        cx.notify();
                    });
                }).detach();
            }
            _=>{}
        }
        cx.notify();
    }

    pub(super) fn speech_confirm(&mut self,yes:bool,cx:&mut Context<Self>) {
        if self.prefs.speech.confirm.take().is_some() && yes {self.run_install(cx);}
    }
}
