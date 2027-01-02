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
            "completionNotice":self.status.as_deref()==Some(interface::tr("Supertonic 3 모델 설치가 완료되었습니다.")),
            "installError":p.maintenance_error.as_ref().is_some_and(|message|
                *message==interface::translated!("Supertonic 3 모델 설치 실패: {}", "local model test")),
            "valid":state.model.as_ref().is_some_and(|m|m.valid),
            "unknown":state.model.as_ref().is_some_and(|m|m.unknown),
            "corrupt":state.model.as_ref().is_some_and(|m|m.corrupt),
            "installable":state.can_install(),
            "staged":state.editor.as_ref().map(|draft|[draft.staged(0),draft.staged(1)]),
            "present":state.editor.as_ref().map(|draft|[draft.original.present(0),draft.original.present(1)]),
        })
    }

    pub(in crate::preferences) fn exercise_speech(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.prefs.page==5 && self.prefs.ready);
        let action=match op {
            "key"=>{self.enter_credential(Secret::Voice(0),"fixture-speech",w,cx);return;}
            "invalid"=>{self.stage_speech(0,"invalid key");return;}
            "invalid-json"=>{self.stage_speech(1,"{}");return;}
            "clear"=>PrefAction::Erase(Secret::Voice(0)),
            "show-key" => PrefAction::Reveal(Secret::Voice(0)),
            "drag-key" | "quick-drag-key" => {
                let field = self.prefs.secrets.test_input(Secret::Voice(0)).read(cx);
                let bounds = field.rendered_bounds().expect("visible voice key");
                let start = point(bounds.left() + px(1.), bounds.center().y);
                let end = start + point(px(23.), px(0.));
                let fast = op == "quick-drag-key";
                w.on_next_frame(move |w, cx| {
                    let button = MouseButton::Left;
                    w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                        button, position: start, click_count: 1, ..Default::default()
                    }), cx);
                    if !fast {
                        w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                            pressed_button: Some(button), position: end, ..Default::default()
                        }), cx);
                    }
                    w.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                        button, position: end, click_count: 1, ..Default::default()
                    }), cx);
                });
                return;
            }
            "undo-json"=>PrefAction::Erase(Secret::Voice(1)),
            "unknown"|"missing"|"corrupt"|"ready"|"progress"|"failed"=>{
                let state=&self.prefs.speech;
                assert!(!state.watching && state.confirm.is_none());
                let status=installer::Status {
                    unknown:op=="unknown",corrupt:op=="corrupt",valid:op=="ready",busy:op=="progress",
                    directory:(op=="ready").then(||PathBuf::from("models/supertonic-3")),
                    percent:match op {"progress"=>68,"ready"=>100,_=>0},
                    message:match op {"progress"=>"모델 내려받기","failed"=>"local model test",_=>""}.into(),
                };
                if status.busy {
                    self.prefs.maintenance_error=None;
                } else if matches!(op,"ready"|"failed") && state.model.as_ref().is_some_and(|m|m.busy) {
                    self.finish_speech_install(&status, self.prefs.revision, cx);
                }
                self.prefs.speech.set_model(status, &mut self.prefs.focus, &self.prefs.scroll);
                cx.notify();
                return;
            }
            "last"=>{self.prefs.scroll.scroll_to_bottom();return;}
            "first"=>{self.prefs.scroll.set_offset(point(px(0.),px(0.)));return;}
            _=>panic!("unknown speech test"),
        };
        self.preference_action(action,1,w,cx);
    }
}
