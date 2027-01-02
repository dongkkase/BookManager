use super::*;
use crate::shared::{Shared,metadata::Draft};

#[derive(Default)]
pub(super) struct Report {
    pub logs:Vec<(PathBuf,String,bool)>,
    pub positions: HashMap<usize, usize>,
    pub saved:usize,
    pub failed:usize,
    pub skipped:usize,
}

fn checked(q:&Queue,state:&Editor)->Result<Vec<usize>> {
    ensure!(!state.new.busy,"표지 후보를 확인한 뒤 저장하세요.");
    ensure!(q.checked>0,"표지를 바꿀 책을 먼저 체크하세요.");
    ensure!(state.missing==0, interface::translated!("체크한 책 중 {}권에 표지가 없습니다.", number(state.missing)));
    let mut unique=HashSet::new();
    let mut identical=HashMap::<&str,&Candidate>::new();
    let mut items=vec![];
    for (i,file) in q.files.iter().enumerate().filter(|(_,f)|f.checked) {
        if !unique.insert(key(&file.path)) {continue;}
        let image=state.selected(file).context("체크한 파일에 표지가 없습니다.")?;
        let draft=file.meta.as_ref().context("파일 정보를 다시 확인하세요.")?;
        if let Some(hash)=draft.text_hash() && let Some(other)=identical.insert(hash,image) {
            ensure!(image.matches(other),"내용이 같은 TXT는 표지를 공유합니다. 같은 후보로 지정하거나 하나만 체크하세요.");
        }
        items.push(i);
    }
    Ok(items)
}

fn collect(q:&Queue,state:&Editor)->Result<Vec<(usize,Request)>> {
    checked(q,state)?.into_iter().map(|i|{
        let file=&q.files[i];
        let draft=file.meta.as_ref().context("파일 정보를 확인하세요.")?.artwork_snapshot();
        let image=state.selected(file).context("표지가 누락되었습니다.")?.clone();
        Ok((i,Request{path:file.path.clone(),stamp:file.stamp.clone(),draft,image,options:state.policy()}))
    }).collect()
}

fn reload(link:&Shared,path:PathBuf)->Result<Source> {
    let p=Progress::default();
    let mut item=Source::inspect(path,Tab::Tools,&p)?;
    let draft=Draft::load(Some(&link.read()?),&item.path,&item.stamp,Default::default(),Default::default(),&p)?;
    item.fields=draft.saved.clone();
    item.meta=Some(Box::new(draft));
    prepare_cover(&mut item);
    Ok(item)
}

fn run(link:&Shared,root:&Path,items:Vec<(usize,Request)>,p:&Progress)->(Report,Vec<(usize,Source)>) {
    let total=items.len();
    let mut report=Report::default();
    let mut done=Vec::new();
    let mut written=HashSet::new();
    for (n,(i,mut request)) in items.into_iter().enumerate() {
        report.positions.insert(i, report.logs.len());
        let path=request.path.clone();
        let name=filename(&path);
        if p.stopped() {
            report.skipped+=1;
            report.logs.push((path,crate::interface::tr("중단됨").into(),false));
            continue;
        }
        p.mark("표지 저장",&name,n,total);
        let hash=request.draft.text_hash().map(str::to_string);
        let local=p.file_progress();
        let result=(||{
            if hash.as_ref().is_some_and(|h|written.contains(h)) {
                let fresh=Draft::load(Some(&link.read()?),&path,&request.stamp,Default::default(),Default::default(),&local)?;
                ensure!(fresh.text_hash()==hash.as_deref(),"TXT 본문이 바뀌었습니다.");
                *request.draft=fresh;
            }
            request.save(link,root,&local)
        })();
        match result {
            Ok(saved)=>{
                if let Some(hash)=hash {written.insert(hash);}
                let mut note = interface::tr("표지를 저장했습니다.").to_owned();
                if saved.path != path {
                    note.push_str(&format!("\n{}: {}", interface::tr("저장 파일"), saved.path.display()));
                }
                if let Some(file) = saved.backup {
                    note.push_str(&format!("\n{}: {}", interface::tr("백업"), file.display()));
                }
                if saved.linked.as_ref().is_some_and(|file| !file.is_file()) {
                    note.push_str(&format!("\n{}", interface::tr("·  저장했지만 다시 읽을 수 없습니다. 목록을 새로 고치세요.")));
                }
                match reload(link,saved.path.clone()) {
                    Ok(file)=>done.push((i,file)),
                    Err(_)=>{
                        note.push_str("  ");
                        note.push_str(crate::interface::tr("·  저장했지만 다시 읽을 수 없습니다. 목록을 새로 고치세요."));
                    }
                }
                report.saved+=1;
                report.logs.push((path, note, true));
            }
            Err(e)=>{
                report.failed+=1;
                report.logs.push((path,e.to_string(),false));
            }
        }
    }
    p.finish();
    (report,done)
}

impl Desk {
    pub(super) fn art_confirm(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.menu != Menu::None || self.work_busy() || self.pending || self.work.tools.covers.report.is_some() { return; }
        let Some(link)=self.lib.shared.clone() else {return;};
        let requests=match collect(&self.work.queues[SLOT],&self.work.tools.covers) {
            Ok(v)=>v,
            Err(e)=>{self.message(interface::tr(&e.to_string()).to_owned(),cx);return;}
        };
        if !self.work_output_allowed(requests.iter().map(|(_,v)|&v.path),cx) {return;}
        let root=profile::root();
        self.run_job(FileJob::SaveCovers(requests.len()),w,cx,move |p|Ok(run(&link,&root,requests,&p)),|s,(report,done),w,cx|{
            let q=&mut s.work.queues[SLOT];
            let editor=&mut s.work.tools.covers;
            for (i,mut file) in done {
                let row=&mut q.files[i];
                if row.path!=file.path && let Some(chosen)=editor.candidates.remove(&Scope::File(row.path.clone())) {
                    editor.candidates.insert(Scope::File(file.path.clone()),chosen);
                }
                if row.path != file.path && let Some(origin) = editor.origins.remove(&Scope::File(row.path.clone())) {
                    editor.origins.insert(Scope::File(file.path.clone()), origin);
                }
                file.checked=row.checked;
                *row=file;
            }
            if report.saved>0 {
                q.revision+=1;
                editor.release(w,cx);
            }
            s.finish_tool_batch(report.saved > 0, report.skipped > 0, w, cx);
            s.work.tools.covers.report=Some(report);
            s.pop(Menu::ArtDone,w,cx);
        });
    }
}
