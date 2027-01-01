//! Keep disk browsing separate from the registered catalog. Existing IDs are
//! stable until the next library load, even if a scan is retried or cancelled.
use super::*;
use super::{places,scan::{self,Child,Event,Job,Queue}};
use std::{collections::{HashMap,HashSet,VecDeque},io,time::Instant};

const CACHE:usize=8;

#[derive(Clone,Copy,PartialEq,Eq)]
enum Problem { Failed(io::ErrorKind), Stopped, Skipped(usize) }

#[derive(Default)]
pub(crate) struct Tree {
    pub roots:Vec<usize>,
    pub widest:Option<(usize, super::tree::Kind)>,
    pub viewport: super::tree::Viewport,
    queue:Queue,
    indexed:HashSet<usize>,
    recent:VecDeque<usize>,
    errors:HashMap<usize,Problem>,
    current:Option<usize>,
}

impl Tree {
    pub(crate) fn pending(&self)->bool {self.queue.pending()}
    pub fn busy(&self,id:usize)->bool {self.queue.busy(id)}
    pub fn failed(&self,id:usize)->bool {self.errors.contains_key(&id)}
    pub fn unknown(&self,id:usize)->bool {!self.indexed.contains(&id)}

    fn install(&mut self,lib:&mut Library,paths:Vec<PathBuf>) {
        *self=Self::default();
        let mut seen=lib.roots.iter().map(|&i|places::key(&lib.folders[i].path)).collect::<HashSet<_>>();
        for path in paths {
            if !seen.insert(places::key(&path)) {continue;}
            if let Some(i)=lib.reference_folder(&path) {self.roots.push(i);}
        }
    }

    fn remember(&mut self,lib:&mut Library,id:usize) {
        self.recent.retain(|&i|i!=id);
        self.recent.push_back(id);
        if self.recent.len()>CACHE
            && let Some(at)=self.recent.iter().position(|&i|Some(i)!=self.current)
            && let Some(old)=self.recent.remove(at) {
            let dir=&mut lib.folders[old];
            // Keep the tree and IDs for history. Rebuild file rows on a later visit.
            dir.direct=Vec::new();
            dir.sample.clear();
            dir.bytes=0;
            dir.latest=0;
            dir.count=0;
        }
    }

    fn stop(&mut self,id:usize) {
        if self.busy(id) {
            self.queue.cancel(id);
            self.errors.insert(id,Problem::Stopped);
        }
    }

    fn put(lib:&mut Library,id:usize,data:Vec<Child>,first:bool,files:bool,seen:&mut HashSet<usize>) {
        if first {
            let folder=&mut lib.folders[id];
            folder.children.clear();
            if files {
                folder.direct.clear();
                folder.sample.clear();
                folder.bytes=0;
                folder.count=0;
                folder.latest=0;
            }
        }
        for entry in data {
            if let Some((size,modified))=entry.file {
                let Some(book)=lib.unregistered_book(&entry.path,Some(id)) else {continue;};
                if !seen.insert(book) {continue;}
                lib.books[book].size=size;
                lib.books[book].modified_ms = modified;
                let dir=&mut lib.folders[id];
                dir.direct.push(book);
                dir.bytes=dir.bytes.saturating_add(size);
                dir.latest = dir.latest.max(modified / 1000);
                dir.count+=1;
            } else if let Some(child)=lib.reference_folder(&entry.path) && child!=id {
                if lib.folders[child].transient {lib.folders[child].parent=Some(id);}
                lib.folders[id].children.push(child);
            }
        }
    }

    fn order(lib:&mut Library,id:usize) {
        let mut children=std::mem::take(&mut lib.folders[id].children);
        children.sort_unstable_by(|&a,&b|lib.folders[a].name.cmp(&lib.folders[b].name).then(a.cmp(&b)));
        children.dedup();
        lib.folders[id].children=children;
        lib.folders[id].sample = lib.direct_previews(id);
    }
}

impl Desk {
    pub(crate) fn install_places(&mut self) {
        let roots=if self.lib.local && !self.automated {places::roots()} else {vec![]};
        self.directories.install(&mut self.lib,roots);
    }

    pub(crate) fn browse_here(&mut self,path:PathBuf,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.local || self.pending || !path.is_absolute() {return;}
        let mut parent:Option<usize>=None;
        for level in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
            let Some(id)=self.lib.reference_folder(level) else {return;};
            if self.lib.folders[id].transient {
                if let Some(p)=parent {
                    self.lib.folders[id].parent=Some(p);
                    if self.lib.folders[p].transient {
                        let children=&mut self.lib.folders[p].children;
                        if !children.contains(&id) {children.push(id);}
                    }
                } else if !self.directories.roots.contains(&id) {
                    self.directories.roots.push(id);
                }
            }
            parent=Some(id);
        }
        if let Some(id)=parent {self.go(Route::Folder(id),w,cx);}
    }

    pub(crate) fn visit_directory(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let id=match self.browser.route {
            Route::Folder(id) if self.lib.folders[id].transient=>Some(id),
            _=>None,
        };
        if let Some(prev)=self.directories.current && Some(prev)!=id && !self.browser.expanded.contains(&prev) {
            self.directories.stop(prev);
        }
        self.directories.current=id;
        if let Some(id)=id {
            if self.directories.recent.contains(&id) && !self.directories.failed(id) {
                self.directories.remember(&mut self.lib,id);
                self.check_cover_stamps(Some(id),w,cx);
            } else {self.refresh_directory(id,w,cx);}
        }
        self.schedule_folder_alert(w, cx);
    }

    pub(crate) fn refresh_directory(&mut self,id:usize,w:&mut Window,cx:&mut Context<Self>) {
        if !self.lib.folders[id].transient {return;}
        if self.directories.current == Some(id) { self.cancel_folder_alert(); }
        self.directories.errors.remove(&id);
        self.directories.queue.request(id,true);
        self.start_directories(w,cx);
    }

    pub(crate) fn expand_directory(&mut self,id:usize,open:bool,w:&mut Window,cx:&mut Context<Self>) {
        if open {self.browser.expanded.insert(id);} else {self.browser.expanded.remove(&id);}
        if self.lib.folders[id].transient {
            if !open {
                if self.directories.current!=Some(id) {self.directories.stop(id);}
            } else if self.directories.unknown(id) || self.directories.failed(id) {
                self.directories.errors.remove(&id);
                self.directories.queue.request(id,self.directories.current==Some(id));
                self.start_directories(w,cx);
            }
        } else if open {
            if self.lib.visible_children(id).is_empty() { self.directories.indexed.insert(id); }
            self.check_directory(id, w, cx);
        }
        cx.notify();
    }

    fn start_directories(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        while let Some(job)=self.directories.queue.start() {
            let path=self.lib.folders[job.id].path.clone();
            let (tx,rx)=async_channel::bounded(4);
            let worker=job.clone();
            let progressive=job.files && !self.directories.recent.contains(&job.id);
            cx.background_spawn(async move {scan::read(&path,&worker,tx)}).detach();
            cx.spawn_in(w,async move |view,cx|{
                let mut rows=vec![];
                let mut seen=HashSet::new();
                let mut first=true;
                let mut last=Instant::now();
                let mut result=Err(io::ErrorKind::Interrupted);
                while let Ok(event)=rx.recv().await {
                    if job.stopped() {break;}
                    match event {
                        Event::Failed(e)=>{result=Err(e);break;}
                        Event::Complete(skipped)=>{result=Ok(skipped);break;}
                        Event::Batch(batch)=>rows.extend(batch),
                    }
                    if progressive && (first || last.elapsed().as_millis()>=160) {
                        let batch=std::mem::take(&mut rows);
                        if view.update_in(cx,|s,_,cx|{
                            if !s.directories.queue.current(&job) || job.stopped() {return;}
                            s.apply_children(&job,batch,first,&mut seen,cx);
                        }).is_err() {return;}
                        first=false;
                        last=Instant::now();
                    }
                }
                let _=view.update_in(cx,|s,w,cx|{
                    if !s.directories.queue.current(&job) {return;}
                    s.directories.queue.finish(&job);
                    if !job.stopped() {
                        match result {
                            Ok(skipped)=>{
                                if first || !rows.is_empty() {s.apply_children(&job,rows,first,&mut seen,cx);}
                                Tree::order(&mut s.lib,job.id);
                                s.directories.indexed.insert(job.id);
                                if job.files {
                                    s.directories.remember(&mut s.lib,job.id);
                                    s.check_cover_stamps(Some(job.id),w,cx);
                                    if s.directories.current == Some(job.id) { s.schedule_folder_alert(w, cx); }
                                }
                                if skipped>0 {s.directories.errors.insert(job.id,Problem::Skipped(skipped));}
                            }
                            Err(error)=>{s.directories.errors.insert(job.id,Problem::Failed(error));}
                        }
                    }
                    if job.files { s.reveal_previous_folder(job.id); }
                    s.start_directories(w,cx);
                });
            }).detach();
        }
        cx.notify();
    }

    fn apply_children(&mut self,job:&Job,data:Vec<Child>,first:bool,seen:&mut HashSet<usize>,cx:&mut Context<Self>) {
        Tree::put(&mut self.lib,job.id,data,first,job.files,seen);
        if self.browser.route==Route::Folder(job.id) {
            self.rebuild_directory();
        }
        cx.notify();
    }
}

impl Desk {
    fn directory_status(&self)->Option<(usize,String,bool)> {
        let Route::Folder(id)=self.browser.route else {return None;};
        if self.directories.busy(id) {
            return Some((id,interface::tr("폴더를 읽고 있습니다.").to_owned(),true));
        }
        let text=match self.directories.errors.get(&id)? {
            Problem::Failed(io::ErrorKind::NotFound)=>"폴더를 찾지 못했습니다. 경로와 연결 상태를 확인하세요.",
            Problem::Failed(io::ErrorKind::PermissionDenied)=>"이 폴더에 접근할 권한이 없습니다.",
            Problem::Failed(_)=>"이 폴더를 읽을 수 없습니다. 연결 상태를 확인하세요.",
            Problem::Stopped=>"폴더 읽기를 중단했습니다.",
            Problem::Skipped(n)=>return Some((id,interface::translated!("읽지 못한 항목 {}개",number(*n)),false)),
        };
        Some((id,interface::tr(text).to_owned(),false))
    }

    pub(crate) fn directory_notice(&self,compact:bool,cx:&Context<Self>)->Option<Div> {
        let (id,status,busy)=self.directory_status()?;
        let c=self.c;
        let (symbol,title)=if busy {("X","중단")} else {("RefreshCw","다시 시도")};
        let action=button(chip(symbol,title,c),"directory-stop",c,cx,move|s,w,cx|{
            if busy {s.directories.stop(id);cx.notify();}
            else {s.refresh_directory(id,w,cx);}
        });
        if compact {
            return Some(row().gap(px(6.)).min_w_0()
                .child(line(status,12.,600.,c.muted).min_w_0()).child(action));
        }
        let mut notice=col().items_center().justify_center().flex_1().gap(px(12.)).px(px(16.))
            .child(icon(if busy {"FolderOpen"} else {"AlertCircle"},28.,c.muted))
            .child(label(status,13.5,600.,c.muted).whitespace_normal());
        if busy {
            let bar=div().w(px(54.)).h_full().rounded_full().bg(rgb(c.accent));
            let fill=if self.automated || cx.global::<settings::Motion>().reduced(cx) {
                bar.ml(px(66.)).into_any_element()
            } else {
                bar.with_animation("directory-progress",Animation::new(Duration::from_millis(1400)).repeat().with_max_fps(24.),
                    |n,t|n.ml(px(240.*t-54.))).into_any_element()
            };
            notice=notice.child(div().w(px(186.)).h(px(4.)).rounded_full().bg(rgb(c.line)).overflow_hidden().child(fill));
        }
        Some(notice.child(action))
    }
}

#[cfg(feature="visual-checks")]
impl Desk {
    pub(crate) fn exercise_directory(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>) {
        assert!(self.automated && crate::placement::test_window(&std::env::args().collect::<Vec<_>>()).unwrap());
        let base=profile::root().parent().unwrap().to_owned();
        let loose=base.join("loose");
        match op {
            "standalone" => {
                self.install_library(Library::empty(), false, false, w, cx);
                self.directories.install(&mut self.lib, vec![loose, base.join("empty")]);
                self.go(Route::Folder(self.directories.roots[0]), w, cx);
            }
            "roots"=>{
                self.directories.install(&mut self.lib,vec![base.join("books"),loose.clone(),base.join("empty"),
                    loose,base.join("gone")]);
            }
            "expand"|"collapse"=>{
                let id=self.directories.roots[0];
                self.tree_cursor=Some(Route::Folder(id));
                self.tree_focus.focus(w,cx);
                let expand=op=="expand";
                if expand {
                    self.expand_directory(id,true,w,cx);
                    self.expand_directory(id,false,w,cx);
                }
                self.tree_key(if expand {"right"} else {"left"},w,cx);
            }
            "empty-branch"|"missing-branch"=>{
                let index=if op=="empty-branch" {1}else{2};
                let id=self.directories.roots[index];
                self.tree_cursor=Some(Route::Folder(id));
                self.tree_focus.focus(w,cx);
                self.tree_key("right",w,cx);
            }
            "select"|"empty"|"gone"|"cancel"=>{
                let id=self.directories.roots[match op {"empty"=>1,"gone"=>2,_=>0}];
                self.go(Route::Folder(id),w,cx);
                if op=="cancel" {self.directories.stop(id);}
            }
            "retry"=>{self.rescan(w,cx);self.rescan(w,cx);}
            "history"=>self.history(false,w,cx),
            "away"=>self.go(Route::All,w,cx),
            "late"=>{
                let id=self.directories.roots[0];
                self.refresh_directory(id,w,cx);
                self.go(Route::All,w,cx);
                self.browser.all(&self.lib);
            }
            _ if op.starts_with("level-")=>{
                let n=op[6..].parse::<usize>().unwrap();
                assert!(n<10);
                let path=loose.join(format!("level-{n}"));
                let id=self.lib.directory(&path).unwrap();
                self.go(Route::Folder(id),w,cx);
            }
            _=>panic!("unknown directory operation"),
        }
        cx.notify();
    }

    pub(crate) fn directory_report(&self)->Value {
        use super::tree::Kind;
        let tree=&self.directories;
        let rows=tree.rows(&self.lib,&self.browser.expanded);
        let first=tree.roots.first().copied();
        let (active,error)=match self.browser.route {
            Route::Folder(i)=>(self.lib.folders[i].transient,tree.errors.get(&i)),
            _=>(false,None),
        };
        serde_json::json!({
            "roots":tree.roots.len(),
            "emptyRows":rows.iter().filter(|r|r.kind==Kind::Empty).count(),
            "retryRows":rows.iter().filter(|r|r.kind==Kind::Failed).count(),
            "children":first.map(|id|self.lib.folders[id].children.len()),
            "open":first.is_some_and(|id|self.browser.expanded.contains(&id)),
            "visited":tree.recent.len(),"oldest":first.is_some_and(|id|tree.recent.contains(&id)),
            "registered":self.lib.registered().len(),"active":active,
            "files":self.browser.files,"folders":self.browser.folders,
            "error":match error {Some(Problem::Failed(io::ErrorKind::NotFound))=>"missing",Some(Problem::Failed(_))=>"error",
                Some(Problem::Stopped)=>"stopped",Some(Problem::Skipped(_))=>"partial",None=>"none"},
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Child,HashSet,Library,Tree,CACHE};

    #[test]
    fn normalized_aliases_count_once_across_batches_and_late_scans_keep_visible_rows() {
        let root=std::env::temp_dir();
        let mut lib=Library::empty();
        let mut tree=Tree::default();
        let mut ids=Vec::new();
        for n in 0..=CACHE {
            let path=root.join(format!("test-{n}"));
            let id=lib.reference_folder(&path).unwrap();
            ids.push(id);
            if n==0 {tree.current=Some(id);}
            let mut seen=HashSet::new();
            for (index,name) in ["가.txt","\u{1100}\u{1161}.txt"].into_iter().enumerate() {
                Tree::put(&mut lib,id,vec![Child{path:path.join(name),file:Some((9,11))}],index==0,true,&mut seen);
            }
            let folder=&lib.folders[id];
            assert_eq!((folder.direct.len(),folder.count,folder.bytes),(1,1,9));
            tree.remember(&mut lib,id);
        }
        assert_eq!(tree.recent.len(),CACHE);
        assert_eq!(lib.folders[ids[0]].direct.len(),1);
        assert!(lib.folders[ids[1]].direct.is_empty());
        assert_eq!(lib.registered().len(),0);
    }
}
