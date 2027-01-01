//! Adding a library starts a smart scan. Removing a sidebar entry only
//! updates the registered paths and reloads the catalog.
use super::*;
use shared::scan::{Registration,Scope};

mod panel;
mod browse;
mod previews;
#[cfg(feature="visual-checks")]
mod probe;

#[derive(Default)]
struct Setup {
    books:usize,
    covers:usize,
    failed:usize,
    stopped:bool,
    errors:Vec<String>,
}

#[derive(Default)]
pub struct Registry {
    history:browse::History,
    previews: previews::Watch,
    choosing_scan:bool,
}

fn without_library(rows:&[Registration],path:&std::path::Path)->Option<Vec<Registration>> {
    let key=snapshot::key(path);
    let mut next=rows.to_vec();
    next.retain(|row|snapshot::key(&row.path)!=key);
    (next.len()+1==rows.len()).then_some(next)
}

impl Desk {
    pub fn library_setup(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.lib.shared.is_none() { self.pick(w,cx); }
        else if self.lib.registrations.is_empty() && self.lib.offline.is_empty() && self.lib.roots.is_empty() {
            self.open_first_library(w,cx);
        } else { self.open_preference_page(2,w,cx); }
    }

    pub(crate) fn unregister_library(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        if !self.lib.roots.contains(&id) {return;}
        let before=self.lib.registrations.clone();
        if self.automated && !self.safe_registry_fixture(before.iter().map(|r|&r.path)) {return;}
        let Some(next)=without_library(&before,&self.lib.folders[id].path) else {return;};
        self.run_job("라이브러리 제거",w,cx,move|progress|{
            ensure_ready(&progress)?;
            link.register(&before,&next)?;
            Ok(next.is_empty())
        },|s,empty,w,cx|{
            if empty {s.go(Route::Dashboard,w,cx);}
            s.replace_catalog(Vec::new(),true,w,cx);
        });
    }

    pub(crate) fn refresh_registered_folders(&mut self,paths:Vec<PathBuf>,w:&mut Window,cx:&mut Context<Self>) {
        self.start_registered_folders(paths.into_iter(),Setup::default(),w,cx);
    }

    fn start_registered_folders(&mut self,mut paths:std::vec::IntoIter<PathBuf>,mut summary:Setup,w:&mut Window,cx:&mut Context<Self>){
        if self.exit.draining() {summary.stopped=true;}
        let Some(root)=paths.next().filter(|_|!summary.stopped) else {
            self.rescan(w,cx);
            let message=if summary.stopped {
                interface::tr("폴더 등록을 마쳤습니다. 중단된 폴더는 라이브러리 갱신에서 다시 시도하세요.").into()
            }else if !summary.errors.is_empty() {
                format!("{} · {}",interface::tr("폴더를 등록했습니다. 일부 폴더를 다시 갱신해 주세요."),summary.errors[0])
            }else{
                interface::format("등록한 폴더에서 {}권을 찾았습니다. 표지 {}개 · 읽기 실패 {}권",
                    &[&number(summary.books),&number(summary.covers),&number(summary.failed)])
            };
            self.message(message,cx);
            return;
        };
        let Some(link)=self.lib.shared.clone() else{return;};
        self.stop_volumes();
        self.tracking.invalidate();
        self.run_job("라이브러리 갱신",w,cx,move|progress|{
            let scope=Scope::Library{root,priority:None,metadata:false,force:false};
            match link.scan(scope,&progress){
                Ok(report)=>{
                    summary.books+=report.total;
                    summary.covers+=report.covers;
                    summary.failed+=report.failed;
                }
                Err(_) if progress.stopped()=>summary.stopped=true,
                Err(e)=>summary.errors.push(e.to_string()),
            }
            Ok(summary)
        },move|s,report,w,cx|{
            let remaining=if report.stopped{Vec::new().into_iter()}else{paths};
            s.start_registered_folders(remaining,report,w,cx);
        });
    }

    pub(crate) fn safe_registry_fixture<'a>(&self,paths:impl Iterator<Item=&'a PathBuf>)->bool {
        let root=profile::root().parent().unwrap().join("books");
        runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)
            && paths.into_iter().all(|p|p.starts_with(&root))
    }

    pub fn root_actions(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        self.pop(Menu::Root(id), w, cx);
    }

    pub fn refresh_selected(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        let selection=catalog::Picker::selected(Entry::Book(id),&self.browser,&self.lib);
        let paths=selection.into_iter().filter_map(|e|match e {
            Entry::Book(i) if i<self.lib.registered().len()=>self.lib.path(i),
            _=>None,
        }).collect();
        self.start_scan(Scope::Books(paths),w,cx);
    }

    pub fn scan_root(&mut self,id:usize,metadata:bool,force:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.roots.contains(&id) || self.work_busy() || self.pending || self.saving_catalog || self.find.index.busy() {return;}
        self.remember_library(id);
        let priority=if let Route::Folder(i)=self.browser.route {Some(self.lib.folders[i].path.clone())} else {None};
        self.start_scan(Scope::Library{root:self.lib.folders[id].path.clone(),priority,metadata,force},w,cx);
    }

    pub(crate) fn refresh_context_folder(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.work_busy() || self.saving_catalog { return; }
        if self.lib.folders[id].transient {
            self.refresh_directory(id, w, cx);
            return;
        }
        if let Route::Folder(active) = self.browser.route && self.lib.under(id, active) {
            self.refresh_listing(w, cx);
        } else if self.lib.shared.is_some() && let Some(&root) = self.lib.roots.iter().find(|&&r| self.lib.under(id, r)) {
            let scope = Scope::Folder {
                root: self.lib.folders[root].path.clone(),
                dir: self.lib.folders[id].path.clone(),
                recursive: false,
            };
            self.start_scan(scope, w, cx);
        } else {
            self.rescan(w, cx);
        }
    }

    // Explicit user refresh only. Reopening the shared DB after a write or a
    // foreground change must never start another disk scan.
    pub(crate) fn refresh_listing(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending || self.work_busy() || self.saving_catalog {return;}
        let global=self.browser.full_search()
            || (self.browser.tags.active() && self.browser.can_search_all() && self.browser.global_search);
        if self.lib.shared.is_some() && self.work.tab==work::Tab::Folder && !global
            && let Route::Folder(id)=self.browser.route && !self.lib.folders[id].transient
            && let Some(&root)=self.lib.roots.iter().find(|&&r|self.lib.under(id,r))
            && (!self.automated || self.safe_registry_fixture(self.lib.registrations.iter().map(|r|&r.path))) {
            let scope=Scope::Folder {
                root:self.lib.folders[root].path.clone(),dir:self.lib.folders[id].path.clone(),
                recursive:self.browser.recursive || !self.browser.query.is_empty(),
            };
            self.start_scan(scope,w,cx);
        } else {
            self.rescan(w,cx);
        }
    }

    fn start_scan(&mut self,scope:Scope,w:&mut Window,cx:&mut Context<Self>) {
        let Some(link)=self.lib.shared.clone() else {return;};
        if self.automated && !self.safe_registry_fixture(self.lib.registrations.iter().map(|r|&r.path)) {return;}
        let title=match scope {
            Scope::Folder{..}=>"목록 새로고침",
            Scope::Books(_)=>"선택 도서 강제 업데이트",
            Scope::Library{metadata:true,..}=>"메타데이터 최적화",
            Scope::Library{..}=>"라이브러리 갱신",
        };
        self.stop_volumes();
        self.tracking.invalidate();
        self.run_job(title,w,cx,move|progress|{
            let result=link.scan(scope,&progress);
            let message=match result {
                Ok(r)=>{
                    let mut text=crate::interface::translated!("총 {}권 · 정보 {}권 · 표지 {}개",number(r.total),number(r.processed),number(r.covers));
                    if r.added+r.updated+r.removed>0 {text.push_str(&crate::interface::translated!(" · 추가 {} · 변경 {} · 색인 제외 {}",r.added,r.updated,r.removed));}
                    if r.hidden>0 {text.push_str(&crate::interface::translated!(" · 미연결 {}권 보존",r.hidden));}
                    if r.failed>0 {text.push_str(&crate::interface::translated!(" · 읽기 실패 {}권",r.failed));}
                    text
                }
                Err(_) if progress.stopped()=>"중단했습니다. 이전 서재 목록을 유지합니다.".into(),
                Err(err)=>err.to_string(),
            };
            Ok(message)
        },|s,message,w,cx|{
            s.rescan(w,cx);
            s.message(message,cx);
        });
    }
}

fn ensure_ready(progress:&work::Progress)->anyhow::Result<()> {
    anyhow::ensure!(progress.finish(),"설정 변경을 중단했습니다.");
    Ok(())
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn unregister_uses_the_path_even_when_an_offline_root_precedes_a_nested_folder() {
    let rows=["offline","books","books/소설"].map(|path|Registration::new(PathBuf::from(path)));
    let child=snapshot::key(&rows[2].path);
    assert_eq!(without_library(&rows,&child).unwrap(),&rows[..2]);
    assert_eq!(without_library(&rows,&rows[1].path).unwrap(),[rows[0].clone(),rows[2].clone()]);
    assert!(without_library(&rows,std::path::Path::new("missing")).is_none());
    assert!(without_library(&[rows[2].clone(),rows[2].clone()],&child).is_none());
}
