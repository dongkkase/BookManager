//! Choices in this pane are an explicit action. Selecting a box, saving
//! unrelated preferences or dismissing the pane must never change defaults.
use super::*;
use std::collections::BTreeSet;

#[cfg(target_os="macos")]
#[path="associations/mac.rs"]
mod platform;
#[cfg(windows)]
#[path="associations/windows.rs"]
mod platform;
#[cfg(not(any(target_os="macos",windows)))]
#[path="associations/other.rs"]
mod platform;
#[cfg(any(windows,test))]
mod registration;
mod controls;
#[cfg(feature="visual-checks")]
mod probe;

const GROUPS:[(&str,&[&str]);4]=[
    ("코믹",&["zip","cbz","rar","cbr","7z","cb7"]),
    ("문서",&["epub","pdf"]),
    ("텍스트",&["txt","text","log","md"]),
    ("오디오",crate::audio::EXTENSIONS),
];
type Extension=&'static str;
type Selection=BTreeSet<Extension>;

fn policy()->impl Iterator<Item=Extension>{
    GROUPS.into_iter().flat_map(|(_,list)|list.iter().copied())
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Action { Toggle(Extension),Refresh,All,None,Apply,System }

#[derive(Clone,Default)]
struct Entry {
    ext:Extension,
    supported:bool,
    registered:bool,
    default:bool,
    handler:String,
}

#[derive(Default,Clone)]
struct Status {
    windows:bool,
    disabled:Option<&'static str>,
    entries:Vec<Entry>,
}

impl Status {
    fn selected(&self)->Selection {
        self.entries.iter().filter(|e|e.supported && if self.windows {e.registered}else{e.default})
            .map(|e|e.ext).collect()
    }

    fn available(&self)->Selection {
        self.entries.iter().filter(|e|e.supported).map(|e|e.ext).collect()
    }

    fn current(&self)->Selection {
        self.entries.iter().filter(|e|e.default).map(|e|e.ext).collect()
    }

    fn retained(&self,choices:&Selection)->Selection {
        if self.windows {self.current().difference(choices).copied().collect()}else{Selection::new()}
    }
}

#[derive(Default)]
struct Applied {
    failed:Selection,
    retained:Selection,
}

#[derive(Default)]
pub(super) struct State {
    status:Status,
    choices:Selection,
    ready:bool,
    pending:Option<Action>,
    pub(super) saving:bool,
    pub(super) confirm:Option<bool>,
    returning:bool,
    feedback:Option<(bool,String)>,
    #[cfg(feature="visual-checks")]
    mock:probe::Mock,
}

impl State {
    pub(super) fn busy(&self) -> bool { self.pending.is_some() }

    fn refreshed(&mut self,status:Status){
        self.choices=status.selected();
        self.status=status;
        self.ready=true;
        self.pending=None;
        self.returning=false;
        self.confirm=None;
    }

    fn editable(&self)->bool {
        self.ready && !self.busy() && self.status.disabled.is_none() && self.confirm.is_none()
    }

    fn result(&mut self,target:&Selection,mut applied:Applied){
        applied.failed.extend(target.difference(&self.choices));
        let names=|list:&Selection|list.iter().map(|e|e.to_ascii_uppercase()).collect::<Vec<_>>().join(", ");
        let mut message=if applied.failed.is_empty(){
            interface::tr(if self.status.windows {"기본 앱 후보를 등록했습니다. Windows 설정에서 기본 앱을 선택하세요."}
                else {"선택한 확장자의 파일 연결을 적용했습니다."}).to_owned()
        }else{
            interface::translated!("연결하지 못한 형식 {}개 · {}",applied.failed.len(),names(&applied.failed))
        };
        if !applied.retained.is_empty() {
            message.push(' ');
            message.push_str(&interface::translated!("기본 앱으로 사용 중인 형식은 유지했습니다. {}",names(&applied.retained)));
        }
        self.feedback=Some((!applied.failed.is_empty(),message));
    }
}

enum Job { Probe, Apply(Selection), Settings }
enum Response { Probed(Status), Applied(Status,Selection,Applied), Opened(bool) }

fn run(job:Job)->Response {
    match job {
        Job::Probe=>Response::Probed(platform::inspect()),
        Job::Settings=>Response::Opened(platform::settings()),
        Job::Apply(target)=>{
            let result=platform::apply(&target);
            Response::Applied(platform::inspect(),target,result)
        }
    }
}

impl Desk {
    pub(super) fn ensure_associations(&mut self,cx:&mut Context<Self>){
        let p=&self.prefs;
        if p.opened && p.ready && !p.loading && p.page==3 && !p.associations.ready && !p.associations.busy() {
            self.association_job(Job::Probe,cx);
        }
    }

    pub(crate) fn association_return(&mut self,cx:&mut Context<Self>){
        let p=&self.prefs;
        let a=&p.associations;
        if p.opened && a.returning && !p.saving && !p.loading && !a.busy() && a.confirm.is_none() {
            self.association_job(Job::Probe,cx);
        }
    }

    fn association_job(&mut self,job:Job,cx:&mut Context<Self>){
        let revision=self.prefs.revision;
        let a=&mut self.prefs.associations;
        a.pending = Some(match &job {
            Job::Probe => Action::Refresh,
            Job::Apply(_) => Action::Apply,
            Job::Settings => Action::System,
        });
        a.feedback=None;
        a.returning=matches!(job,Job::Settings);
        if self.automated {
            #[cfg(feature="visual-checks")]
            {
                let response=a.mock.run(job);
                self.association_done(response,cx);
            }
            #[cfg(not(feature="visual-checks"))]
            self.association_done(Response::Probed(Status{disabled:Some("이 환경에서는 파일 연결을 지원하지 않습니다."),..Default::default()}),cx);
            return;
        }
        let task=cx.background_spawn(async move{run(job)});
        cx.spawn(async move |s,cx|{
            let response=task.await;
            let _=s.update(cx,|s,cx|{
                if s.prefs.revision==revision {s.association_done(response,cx);}
            });
        }).detach();
    }

    fn association_done(&mut self,response:Response,cx:&mut Context<Self>){
        let a=&mut self.prefs.associations;
        let refreshing = a.pending.take() == Some(Action::Refresh) && a.ready;
        match response {
            Response::Probed(status)=>{
                a.refreshed(status);
                if refreshing && a.status.disabled.is_none() {
                    a.feedback = Some((false,interface::tr("현재 파일 연결 상태를 새로고침했습니다.").to_owned()));
                }
            }
            Response::Applied(status,choices,result)=>{
                a.refreshed(status);
                a.result(&choices,result);
                self.prefs.status=Some(interface::tr("뷰어 경로를 저장했습니다. 파일 연결 결과는 위에서 확인하세요.").to_owned());
            }
            Response::Opened(opened)=>{
                a.returning=opened;
                a.feedback=Some((!opened,interface::tr(if opened{"설정에서 돌아올 때 다시 확인합니다."}
                    else{"Windows 기본 앱 설정을 열 수 없습니다."}).to_owned()));
            }
        }
        cx.notify();
    }

    pub(super) fn association_action(&mut self,action:Action,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        if !p.opened || p.saving || p.choosing_viewer || !p.ready || p.page!=3 || p.loading {return;}
        let a=&mut p.associations;
        if a.busy() || a.confirm.is_some() {return;}
        a.feedback=None;
        a.returning=false;
        if action==Action::Refresh {self.association_job(Job::Probe,cx);return;}
        if !a.editable(){return;}
        match action {
            Action::Toggle(ext) if a.status.available().contains(ext)=>{
                if !a.choices.remove(ext){a.choices.insert(ext);}
            }
            Action::All=>a.choices=a.status.available(),
            Action::None=>{
                a.choices.clear();
                // Clearing the selection disables this button and returns focus to the dialog.
                p.focus=Focus::Dialog;
            }
            Action::Apply if a.choices.is_empty()=>{
                a.feedback=Some((true,interface::tr("연결할 확장자를 하나 이상 선택하세요.").to_owned()));
            }
            Action::Apply=>a.confirm=Some(false),
            Action::System if a.status.windows=>self.association_job(Job::Settings,cx),
            _=>{}
        }
        cx.notify();
    }

    pub(super) fn confirm_associations(&mut self,w:&mut Window,cx:&mut Context<Self>){
        let p=&mut self.prefs;
        let a=&mut p.associations;
        if a.confirm.take().is_none() || !a.editable() || a.choices.is_empty()
            || !a.choices.is_subset(&a.status.available()) || p.saving || p.choosing_viewer
            || !p.ready || !p.opened || p.loading || p.page!=3 {return;}
        a.saving=true;
        let mut submitted=p.saved.clone();
        submitted.viewer_paths.clone_from(&p.draft.viewer_paths);
        self.submit_preferences(submitted,None,None,w,cx);
    }

    pub(super) fn apply_associations(&mut self,cx:&mut Context<Self>){
        let target=self.prefs.associations.choices.clone();
        self.association_job(Job::Apply(target),cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Applied,Entry,PathBuf,Selection,State,Status,policy};

    #[test]
    fn extension_policy_matches_legacy_launch_and_packaged_manifest(){
        let policy_file=include_str!("../../backup/legacy2/electron/fileAssociationPolicy.js");
        let audio_file=include_str!("../../backup/legacy2/electron/audioMetadata.js");
        let manifest=include_str!("../../Info.plist");
        let mut old=Vec::new();
        for list in policy_file.split("extensions: Object.freeze([").skip(1) {
            old.extend(list.split(']').next().unwrap().split('\'').filter_map(|s|s.strip_prefix('.')));
        }
        let audio=audio_file.split_once("AUDIO_EXTENSION_VALUES = Object.freeze([").unwrap().1;
        old.extend(audio.split(']').next().unwrap().split('\'').filter_map(|s|s.strip_prefix('.')));
        assert_eq!(policy().collect::<Vec<_>>(),old);
        let manifest=manifest.split_once("<key>CFBundleTypeExtensions</key>").unwrap().1.split("</array>").next().unwrap();
        let packaged=manifest.split("<string>").skip(1).map(|s|s.split('<').next().unwrap()).collect::<Selection>();
        assert_eq!(packaged,policy().collect());
        assert_eq!(packaged.len(),28);
        for ext in policy(){
            let path=PathBuf::from(format!("a.{}",ext.to_ascii_uppercase()));
            assert!(crate::reading::supported(&path),"{ext}");
            assert!(crate::library::EXTENSIONS.contains(&ext),"{ext}");
        }
        assert!(!crate::reading::supported(std::path::Path::new("book.exe")));
    }

    #[test]
    fn checked_targets_are_distinct_from_installed_defaults_and_failed_results(){
        let mut state=State::default();
        let mut status=Status { entries:vec![
            Entry{ext:"zip",default:true,supported:true,..Default::default()},
            Entry{ext:"pdf",registered:true,supported:true,..Default::default()},
            Entry{ext:"cb7",..Default::default()},
        ],..Default::default()};
        state.refreshed(status.clone());
        assert_eq!(state.choices,Selection::from(["zip"]));
        status.windows=true;
        state.refreshed(status);
        assert_eq!(state.choices,Selection::from(["pdf"]));
        assert_eq!(state.status.available(),Selection::from(["zip","pdf"]));
        assert_eq!(state.status.retained(&state.choices),Selection::from(["zip"]));
        state.result(&Selection::from(["pdf","zip"]),Applied::default());
        assert!(state.feedback.is_some_and(|v|v.0 && v.1.contains("ZIP")));
    }
}
