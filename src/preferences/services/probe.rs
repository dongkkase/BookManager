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
            "staged":api::API_FIELDS.map(|(key,_)|state.draft.staged(key)),
            "configured":api::API_FIELDS.map(|(key,_)|v.keys_present.contains(key)),
            "disabled":api::ALL.map(|item|v.disabled.contains(&item)),
            "filters":api::TYPES.map(|t|v.filter(t).0.each_ref().map(Vec::len)),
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
                self.prefs.set_section(i);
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
