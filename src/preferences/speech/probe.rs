use super::*;
use serde_json::{json,Value};

impl Desk {
    pub(in crate::preferences) fn speech_report(&self)->Value {
        let p=&self.prefs;
        if p.page!=5 {return Value::Null;}
        let state=&p.speech;
        json!({
            "count":p.actions().len(),
            "confirm":state.confirm,
            "busy":state.model.as_ref().is_some_and(|m|m.busy),
            "valid":state.model.as_ref().is_some_and(|m|m.valid),
            "staged":state.editor.as_ref().map(|draft|[draft.staged(0),draft.staged(1)]),
            "present":state.editor.as_ref().map(|draft|[draft.original.present(0),draft.original.present(1)]),
        })
    }

    pub(in crate::preferences) fn exercise_speech(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.prefs.page==5 && self.prefs.ready);
        let action=match op {
            "key"=>{self.stage_speech(0,"fixture-speech");return;}
            "invalid"=>{self.stage_speech(0,"invalid key");return;}
            "invalid-json"=>{self.stage_speech(1,"{}");return;}
            "clear"=>Action::Clear(0),
            "undo-json"=>Action::Clear(1),
            "last"=>{self.prefs.scroll.scroll_to_bottom();return;}
            "first"=>{self.prefs.scroll.set_offset(point(px(0.),px(0.)));return;}
            _=>panic!("unknown speech test"),
        };
        self.preference_action(PrefAction::Speech(action),1,w,cx);
    }
}
