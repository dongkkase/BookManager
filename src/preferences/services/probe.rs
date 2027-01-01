use super::*;
use serde_json::{Value,json};

impl Desk {
    pub(in crate::preferences) fn service_report(&self,cx:&App)->Value {
        let p=&self.prefs;
        if p.page!=4 {return Value::Null;}
        let Some(state)=&p.search else {return Value::Null;};
        let v=&state.draft.current;
        json!({
            "count":p.actions().len(),
            "media":api::type_key(api::TYPES[state.media]),
            "active":state.active(),"ai":v.ai,
            "clearingCache":p.clearing_search_cache,
            "cacheFailed":p.maintenance_error.is_some(),
            "cacheButton":if p.section == 5 {p.form.bounds(0).map(|b|[b.left(), b.top(), b.size.width, b.size.height].map(f32::from))}else{None},
            "sidebarY":f32::from(p.navigation.offset().y),
            "manualFocus":match state.dialog {Some(Dialog::Guide(_,index))=>Some(index),_=>None},
            "staged":api::API_FIELDS.map(|(key,_)|state.draft.staged(key)),
            "configured":api::API_FIELDS.map(|(key,_)|v.keys_present.contains(key)),
            "disabled":api::ALL.map(|item|v.disabled.contains(&item)),
            "filters":api::TYPES.map(|t|v.filter(t).0.each_ref().map(Vec::len)),
            "ruleHeight":state.rule_height,
            "viewport":[f32::from(p.scroll.bounds().top()),f32::from(p.scroll.bounds().bottom()),f32::from(p.scroll.offset().y),f32::from(p.scroll.max_offset().y)],
            "termDraft":state.fields[3].read(cx).content.chars().count(),
            "termY":p.form.terms.each_ref().map(|s| -f32::from(s.offset().y)),
            "termMax":p.form.terms.each_ref().map(|s| f32::from(s.max_offset().y)),
            "ruleBounds":if p.section==3 {p.form.bounds(0).map(|b|[f32::from(b.left()),f32::from(b.top()),f32::from(b.right()),f32::from(b.bottom())])}else{None},
            "labels":v.options.iter().enumerate().map(|(i,code)|region_caption(i,code)).collect::<Vec<_>>(),
            "ruleScroll":state.fields[2].read(cx).paragraph_scroll(),
            "ruleSelection":state.fields[2].read(cx).selection_offsets(),
            "lines":state.fields[2].read(cx).content.split('\n').count(),
            "options":v.options,
            "sources":MEDIA.map(|m|v.preferences[m.kind()].name()),
        })
    }

    pub(in crate::preferences) fn exercise_services(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && self.prefs.page==4 && self.prefs.ready);
        let state=self.prefs.search.as_mut().unwrap();
        state.prepare(w,cx);
        let command=match op {
            "defaults"|"catalog"|"cover"|"tags"|"filters"|"cache"=>{
                let i=["defaults","catalog","cover","tags","filters","cache"].iter().position(|&v|v==op).unwrap();
                self.focus.focus(w,cx);
                self.prefs.set_section(i, self.preference_compact(), w, cx);
                return;
            }
            "many-terms"=>{
                assert_eq!(self.prefs.section,4);
                let field=state.fields[3].clone();
                self.preference_action(PrefAction::Service(Action::Edit(3)),1,w,cx);
                let text=(1..=42).map(|i|format!("sample term {i}")).collect::<Vec<_>>().join(", ");
                field.update(cx,|input,cx|input.set(&text,w,cx));
                assert!(self.service_field_key("enter",false,false,w,cx));
                return;
            }
            "rules-large"=>{
                assert_eq!(self.prefs.section,3);
                let text=(0..60).map(|i|format!("source {i} -> result {i}")).collect::<Vec<_>>().join("\n");
                state.fields[2].update(cx,|field,cx|field.set(&text,w,cx));
                return;
            }
            "rules-taller"|"rules-shorter"|"rules-wheel"|"rules-left"|"rules-right"|"rules-bottom"=>{
                assert_eq!(self.prefs.section,3);
                let area=self.prefs.form.bounds(0).expect("tag rules editor");
                let button=MouseButton::Left;
                let events=if matches!(op, "rules-left" | "rules-right" | "rules-bottom") {
                    let x = if op == "rules-right" {area.right()-px(5.)} else {area.left()+px(5.)};
                    let y = if op == "rules-bottom" {area.bottom()-px(14.)} else {area.top()+px(15.)};
                    let position = point(x, y);
                    vec![
                        PlatformInput::MouseDown(MouseDownEvent{position,button,click_count:1,..Default::default()}),
                        PlatformInput::MouseUp(MouseUpEvent{position,button,click_count:1,..Default::default()}),
                    ]
                } else if op=="rules-wheel" {
                    vec![PlatformInput::Scroll(ScrollEvent {
                        position:area.center(),delta:ScrollDelta::Pixels(point(px(0.),px(72.))),..Default::default()
                    })]
                } else {
                    let position=area.bottom_right()-point(px(6.),px(6.));
                    let end=position+point(px(0.),px(if op=="rules-taller"{63.}else{-100.}));
                    vec![
                        PlatformInput::MouseDown(MouseDownEvent{position,button,click_count:1,..Default::default()}),
                        PlatformInput::MouseMove(MouseMoveEvent{position:end,pressed_button:Some(button),modifiers:Default::default()}),
                        PlatformInput::MouseUp(MouseUpEvent{position:end,button,click_count:1,..Default::default()}),
                    ]
                };
                w.on_next_frame(move|w,cx|{for e in events {w.dispatch_event(e,cx);}});
                cx.notify();
                return;
            }
            "type"|"bad-type"=>{
                self.enter_credential(Secret::Search(1),if op=="type" {"fixture-google"}else{"not\nvalid"},w,cx);
                return;
            }
            "reveal"|"erase"=>{
                let key=Secret::Search(1);
                let action=if op=="reveal" {PrefAction::Reveal(key)}else{PrefAction::Erase(key)};
                self.preference_action(action,1,w,cx);
                return;
            }
            "google"|"token"|"invalid"=>{
                let (index,key)=match op {
                    "token"=>(6+state.engine(),"fixture-ai"),
                    "invalid"=>(1,"invalid\nfixture"),
                    _=>(1,"fixture-google"),
                };
                self.stage_service_key(index,Some(key));
                return;
            }
            "during-save"=>{
                self.save_preferences(w,cx);
                self.stage_service_key(1,Some("updated-fixture"));
                return;
            }
            "model"|"rules"|"terms"|"genres"|"ignore"=>{
                let (i,value)=match op {
                    "rules"=>(2,"추리, 탐정 -> 미스터리\nSF -> 과학"),
                    "terms"=>(3," 외전 , 완결\n외전"),
                    "genres"=>(4,"공포"),
                    "ignore"=>(5,"종료, 연재"),
                    _=>(state.engine(),"fixture-model"),
                };
                let field=state.fields[i].clone();
                self.preference_action(PrefAction::Service(Action::Edit(i)),1,w,cx);
                field.update(cx,|input,cx|input.set(value,w,cx));
                return;
            }
            "field-tab"|"field-enter"|"field-backspace"|"field-escape"=>{
                assert!(self.service_field_key(&op[6..],false,false,w,cx));
                return;
            }
            "itunes"|"kobo"|"audible"=>{
                let i=match op {"itunes"=>0,"kobo"=>3,_=>4};
                self.preference_choose(List::Search(Choice::Region(i)),1);
                return;
            }
            "kobo-focus"|"audible-focus"=>{
                let target=PrefAction::Service(Action::Switch(if op=="kobo-focus" {Provider::Kobo}else{Provider::Audible}));
                let i=self.prefs.actions().iter().position(|&v|v==target).unwrap();
                self.prefs.focus=Focus::Body(i);
                self.scroll_preference(i);
                return;
            }
            "naver"=>Action::Help(None),
            "yes24"=>Action::Help(Some(Provider::Yes24)),
            "ridi"=>Action::Switch(Provider::Ridi),
            "remove"=>{self.stage_service_key(1,None);return;}
            "pdf"|"txt"|"epub"=>{
                let index=match op {"pdf"=>3,"txt"=>2,_=>1};
                self.preference_choose(List::Search(Choice::Media),index);
                return;
            }
            "remove-term"=>Action::Remove(0,0),
            "clear"=>Action::Clear,
            _=>panic!("unknown service test"),
        };
        self.preference_action(PrefAction::Service(command),1,w,cx);
    }
}
