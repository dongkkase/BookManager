use super::*;
use percent_encoding::{NON_ALPHANUMERIC,utf8_percent_encode};

impl Desk {
    pub(super) fn organizer_rule_menu(&mut self,group:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        if group.is_none() && self.work.queues[0].checked==0 {
            self.message("먼저 정리할 파일을 체크하세요.",cx);
            return;
        }
        self.work.organizer.group=group;
        self.pop(Menu::OrgRules,w,cx);
    }

    pub(super) fn organizer_rule(&mut self,i:usize,cx:&mut Context<Self>) {
        let state=&mut self.work.organizer;
        let q=&mut self.work.queues[0];
        let count=if i<3 {state.layout.path_rule(q,state.group,i)} else {state.layout.action(q,state.group,i-3)};
        state.invalidate();
        self.message(format!("원본 {}개에 적용했습니다.",number(count)),cx);
    }

    pub(super) fn organizer_dir(&mut self,group:Option<usize>,file:Option<usize>,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.organizer;
        let q=&self.work.queues[0];
        state.files=if let Some(i)=file {vec![i]} else {state.layout.targets(q,group)};
        let Some(&first)=state.files.first() else {self.message("저장 폴더를 바꿀 파일을 체크하세요.",cx);return;};
        let path=q.files[first].org.target.to_string_lossy();
        let value=if state.files.iter().all(|&i|q.files[i].org.target==q.files[first].org.target) {&path} else {""};
        state.input.update(cx,|input,cx|input.set(value,w,cx));
        self.pop(Menu::OrgPath,w,cx);
        self.work.organizer.input.focus_handle(cx).focus(w,cx);
    }

    pub(super) fn organizer_browse(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let choosing=cx.prompt_for_paths(PathPromptOptions{files:false,directories:true,multiple:false,prompt:Some("저장 폴더 선택".into())});
        cx.spawn_in(w,async move|desk,cx|{
            if let Ok(Ok(Some(paths)))=choosing.await && let Some(path)=paths.first() {
                let _=desk.update_in(cx,|s,w,cx|{
                    if s.menu!=Menu::OrgPath {return;}
                    s.work.organizer.input.update(cx,|f,cx|f.set(&path.to_string_lossy(),w,cx));
                    s.work.organizer.input.focus_handle(cx).focus(w,cx);
                    cx.notify();
                });
            }
        }).detach();
    }

    pub(super) fn apply_organizer_dir(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&mut self.work.organizer;
        let dir=PathBuf::from(state.input.read(cx).content.trim());
        if !dir.is_absolute() || dir.components().any(|v|v==std::path::Component::ParentDir) {
            self.message("저장할 폴더의 전체 경로를 입력하세요.",cx);
            return;
        }
        for i in state.files.drain(..) {
            if let Some(file)=self.work.queues[0].files.get_mut(i) {
                file.org.target=dir.clone();
                file.org.manual=true;
            }
        }
        state.invalidate();
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        cx.notify();
    }

    pub(super) fn organizer_clip(&mut self,group:usize,search:bool,cx:&mut Context<Self>) {
        let q=&self.work.queues[0];
        let files=&self.work.organizer.layout.groups[group].files;
        let target=&q.files[files[0]].org.target;
        if files.iter().any(|&i|q.files[i].org.target!=*target) {
            self.message("저장 경로가 여러 개입니다. 먼저 경로를 하나로 맞춰 주세요.",cx);
            return;
        }
        let name=names::folder(target);
        if name.is_empty() {self.message("검색할 폴더명이 없습니다.",cx);return;}
        if search {
            cx.open_url(&format!("es:{}",utf8_percent_encode(&name,NON_ALPHANUMERIC)));
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(name));
            self.message("폴더명을 복사했습니다.",cx);
        }
    }

    pub(super) fn organizer_names(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&self.work.organizer;
        let q=&self.work.queues[0];
        let targets=state.layout.rows.iter().enumerate().filter(|(i,_)|state.layout.selected.contains(i))
            .filter_map(|(_,row)|row.at).map(|(i,j)|{
                let org=&q.files[i].org;
                let volume=&org.volumes[j];
                let suffix=volume.extension(&self.work.rename.opts.format);
                ((i,j),org.target.join(format!("{}.{suffix}",volume.name)))
            }).collect::<Vec<_>>();
        if targets.is_empty() {self.message("이름을 바꿀 하위 항목을 선택하세요.",cx);return;}
        self.rename_drafts(targets,w,cx);
    }

    pub(crate) fn apply_organizer_preview(&mut self,items:Vec<((usize,usize),String)>,w:&mut Window,cx:&mut Context<Self>) {
        if self.work.tab!=Tab::Organizer {return;}
        let q=&mut self.work.queues[0];
        let mut count=0;
        for ((i,j),text) in items {
            let path=Path::new(&text);
            let name=if intake::archive(&intake::ext(path)) {names::stem(path)} else {text};
            if crate::files::engine::valid(&name)
                && let Some(v)=q.files.get_mut(i).and_then(|f|f.org.volumes.get_mut(j)) {
                v.name=name;
                count+=1;
            }
        }
        self.work.organizer.invalidate();
        self.menu=Menu::None;
        self.focus.focus(w,cx);
        self.message(format!("{}개 출력 예정 이름을 변경했습니다.",number(count)),cx);
    }

    pub(super) fn confirm_organizer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[0];
        if q.checked==0 {self.message("압축 평탄화를 실행할 파일을 체크하세요.",cx);return;}
        if !self.work.organizer.ready() {
            self.message(self.work.organizer.error.clone().unwrap_or_else(||"출력 경로 확인이 끝난 뒤 실행하세요.".into()),cx);
            return;
        }
        self.pop(Menu::OrgConfirm,w,cx);
    }

    pub(super) fn run_organizer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let state=&self.work.organizer;
        if !state.ready() || self.work_busy() {return;}
        let q=&self.work.queues[0];
        if q.checked==0 || q.revision!=state.seen || self.work.rename.opts.format!=state.format {return;}
        let mut items=vec![];
        for (i,file) in q.files.iter().enumerate().filter(|(_,file)|file.checked) {
            let Some(paths)=(0..file.org.volumes.len())
                .map(|j|state.outputs.get(&(i,j)).map(|v|v.path.clone())).collect::<Option<Vec<_>>>() else {return;};
            items.push(engine::Input{file:file.clone(),paths});
        }
        if !self.work_output_allowed(items.iter().flat_map(|v|std::iter::once(&v.file.path).chain(&v.paths)),cx) {return;}
        let opts=self.work.rename.opts.clone();
        let link=self.lib.shared.clone().unwrap();
        self.work.organizer.result=None;
        self.work.organizer.invalidate();
        self.run_job("압축 평탄화",w,cx,
            move |p|crate::telemetry::Activity::start(crate::telemetry::Feature::Organizer,None)
                .result(engine::run(items,&opts,&link,&profile::root(),&p),p.stopped()),
            |s,result,w,cx|{
                let changed=result.skipped<s.work.queues[0].checked;
                s.work.queues[0].remove(false);
                s.work.queues[1]=Queue::default();
                s.work.queues[2]=Queue::default();
                s.work.rename.clear();
                if changed {
                    s.files.completed=Some(result.map.clone());
                    s.rescan(w,cx);
                }
                s.work.organizer.result=Some(result);
                s.work_sound();
                s.pop(Menu::OrgDone,w,cx);
            });
    }

    pub(super) fn organizer_next(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending {return;}
        if let Some(result)=self.work.organizer.result.take() && !result.outputs.is_empty() {
            self.add_work(Tab::Renamer,result.outputs,true,w,cx);
        }
    }
}
