//! Local model installation and private cloud voice settings.
use super::*;
use crate::{narration::installer,shared::voice};
mod view;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Action {
    Install,
    Verify,
    Stop,
    Paste(usize),
    Clear(usize),
    File,
}

#[derive(Default)]
pub(super) struct State {
    pub editor:Option<voice::Draft>,
    pub confirm:Option<bool>,
    pub choosing:bool,
    model:Option<installer::Status>,
    watching:bool,
}

impl State {
    pub fn dirty(&self)->bool {self.editor.as_ref().is_some_and(voice::Draft::dirty)}

    pub fn actions(&self)->Vec<PrefAction> {
        let mut fields=vec![];
        if let Some(model)=&self.model {
            let action=if model.busy {Action::Stop}else if model.valid {Action::Verify}else{Action::Install};
            fields.push(PrefAction::Speech(action));
        }
        if let Some(draft)=&self.editor {
            for i in 0..2 {
                fields.push(PrefAction::Speech(Action::Paste(i)));
                if i==1 {fields.push(PrefAction::Speech(Action::File));}
                if draft.original.present(i) || draft.staged(i).is_some() {
                    fields.push(PrefAction::Speech(Action::Clear(i)));
                }
            }
        }
        fields
    }
}

impl Desk {
    pub(super) fn preference_speech_tick(&mut self,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        if p.page!=5 || !p.ready {p.speech.model=None;return;}
        if p.speech.model.is_none() || installer::busy() {
            p.speech.model=Some(installer::status());
        }
        if p.speech.watching || !p.speech.model.as_ref().is_some_and(|s|s.busy) {return;}
        p.speech.watching=true;
        let revision=p.revision;
        cx.spawn(async move |weak,cx|{
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(160)).await;
                let active=weak.update(cx,|s,cx|{
                    let p=&mut s.prefs;
                    if !p.opened || p.revision!=revision {return false;}
                    let status=installer::status();
                    p.speech.watching=status.busy && p.page==5;
                    p.speech.model=Some(status);
                    cx.notify();
                    p.speech.watching
                });
                if !matches!(active,Ok(true)) {break;}
            }
        }).detach();
    }

    fn run_install(&mut self,download:bool,cx:&mut Context<Self>) {
        self.prefs.speech.confirm=None;
        if self.automated || installer::busy() {return;}
        if let Err(e)=installer::start(download) {self.prefs.status=Some(e.to_string());}
        self.prefs.speech.model=None;
        self.preference_speech_tick(cx);
    }

    fn stage_speech(&mut self,i:usize,value:&str) {
        let p=&mut self.prefs;
        let Some(editor)=&mut p.speech.editor else {return;};
        if !p.saving {
            p.status=editor.stage(i,value).err().map(|e|interface::tr(&e.to_string()).to_owned());
        }
    }

    pub(super) fn speech_action(&mut self,action:Action,cx:&mut Context<Self>) {
        let p=&mut self.prefs;
        if p.page!=5 || p.speech.confirm.is_some() || p.speech.choosing {return;}
        match action {
            Action::Install if !installer::busy()=>p.speech.confirm=Some(false),
            Action::Stop if !self.automated=>installer::cancel(),
            Action::Verify=>self.run_install(false,cx),
            _ if p.saving || p.speech.editor.is_none()=>return,
            Action::Paste(i) if !self.automated=>{
                let text=cx.read_from_clipboard().and_then(|v|v.text()).unwrap_or_default();
                self.stage_speech(i,&text);
            }
            Action::Clear(i)=>{
                p.speech.editor.as_mut().unwrap().toggle_delete(i);
                p.changed();
                if let Focus::Body(n)=p.focus {
                    p.focus=Focus::Body(n.min(p.actions().len().saturating_sub(1)));
                }
            }
            Action::File if !self.automated=>{
                let choice=cx.prompt_for_paths(PathPromptOptions{
                    files:true,directories:false,multiple:false,
                    prompt:Some(interface::tr("서비스 계정 JSON 선택").to_owned().into()),
                });
                let revision=p.revision;
                p.speech.choosing=true;
                cx.spawn(async move|weak,cx|{
                    let result=choice.await;
                    let _=weak.update(cx,|s,cx|{
                        if !s.prefs.opened || s.prefs.revision!=revision {return;}
                        s.prefs.speech.choosing=false;
                        match result {
                            Ok(Ok(Some(paths))) if !paths.is_empty()=>s.stage_speech(1,&paths[0].to_string_lossy()),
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
        if self.prefs.speech.confirm.take().is_some() && yes {self.run_install(true,cx);}
    }
}
