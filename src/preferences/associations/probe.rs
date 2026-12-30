//! Deterministic, in-memory alternate handlers for the linked desktop check.
//! Nothing here opens system settings or modifies user defaults.
use super::*;
use serde_json::{json,Value};

pub(super) struct Mock {
    windows:bool,
    disabled:bool,
    missing_cb7:bool,
    defaults:Selection,
    registered:Selection,
    applies:usize,
    probes:usize,
    settings:usize,
    fail:bool,
}

impl Default for Mock {
    fn default()->Self{
        Self{windows:false,disabled:false,missing_cb7:false,defaults:Selection::from(["pdf"]),registered:Selection::from(["epub"]),
            applies:0,probes:0,settings:0,fail:false}
    }
}

impl Mock {
    fn probe(&mut self)->Status {
        self.probes+=1;
        let entries=policy().map(|ext|Entry{ext,supported:!self.missing_cb7 || ext!="cb7",default:self.defaults.contains(ext),
            handler:if ext=="zip"{"Preview".into()}else{String::new()},registered:self.registered.contains(ext)}).collect();
        Status{windows:self.windows,entries,disabled:self.disabled.then_some("이 환경에서는 파일 연결을 지원하지 않습니다.")}
    }

    pub(super) fn run(&mut self,job:Job)->Response{
        match job {
            Job::Probe=>Response::Probed(self.probe()),
            Job::Apply(target)=>{
                self.applies+=1;
                let mut applied=Applied::default();
                let mut accepted=target.clone();
                if self.fail && accepted.remove("rar"){applied.failed.insert("rar");}
                if self.windows {
                    applied.retained=self.defaults.difference(&target).copied().collect();
                    self.registered=accepted.union(&self.defaults).copied().collect();
                }else{
                    self.defaults.extend(accepted);
                }
                Response::Applied(self.probe(),target,applied)
            }
            Job::Settings=>{self.settings+=1;self.defaults.insert("zip");Response::Opened(true)}
        }
    }
}

impl State {
    pub(in crate::preferences) fn report(&self)->Value{
        json!({"ready":self.ready,"applies":self.mock.applies,"queries":self.mock.probes,"settings":self.mock.settings,
            "windows":self.status.windows,"disabled":self.status.disabled.is_some(),
            "selected":self.choices,"defaults":self.status.current(),"available":self.status.available().len(),
            "registered":self.status.entries.iter().filter(|e|e.registered).map(|e|e.ext).collect::<Selection>(),
            "error":self.feedback.as_ref().is_some_and(|f|f.0),"returning":self.returning})
    }

    pub(in crate::preferences) fn previous(&mut self,old:&mut State){
        self.mock=std::mem::take(&mut old.mock);
    }
}

impl Desk {
    pub(in crate::preferences) fn exercise_association(&mut self,key:&str,w:&mut Window,cx:&mut Context<Self>){
        let mock=&mut self.prefs.associations.mock;
        let action=match key {
            "all"=>Action::All,
            "none"=>Action::None,
            "refresh"=>Action::Refresh,
            "apply"=>Action::Apply,
            "system"=>Action::System,
            "windows"=>{*mock=Mock{windows:true,..Default::default()};self.prefs.associations.ready=false;Action::Refresh}
            "mac"=>{*mock=Mock::default();self.prefs.associations.ready=false;Action::Refresh}
            "missing-cb7"=>{mock.missing_cb7=true;Action::Refresh}
            "disabled"=>{mock.disabled=true;Action::Refresh}
            "failure"=>{mock.fail=true;return;}
            "return"=>{self.association_return(cx);return;}
            "top"=>{self.prefs.scroll.scroll_to_top_of_item(2);return;}
            "bottom"|"result"=>{self.prefs.scroll.scroll_to_bottom();return;}
            ext=>Action::Toggle(policy().find(|v|*v==ext).unwrap()),
        };
        self.preference_action(PrefAction::Association(action),1,w,cx);
    }
}
