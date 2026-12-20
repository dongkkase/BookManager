use super::*;
use crate::files::engine::{valid,Version,Plan,Change};

impl Desk {
    pub(crate) fn work_output_allowed<'a>(&mut self,paths:impl Iterator<Item=&'a PathBuf>,cx:&mut Context<Self>)->bool {
        if self.audio.is_some() || self.opening_book || self.tracking_reader {
            self.message("열어 둔 책과 오디오 플레이어를 닫아 주세요.",cx);
            return false;
        }
        if self.lib.shared.is_none() {
            self.message("기존 DB 공유 연결을 확인하세요. 사본에서는 원본 파일을 변경하지 않습니다.",cx);
            return false;
        }
        if self.automated {
            let root=profile::root().parent().unwrap().join("books");
            return runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false)
                && paths.into_iter().all(|p|p.starts_with(&root));
        }
        true
    }

    pub(super) fn reload_archive(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
        let Some(i)=q.active else {return;};
        let old=&q.files[i];
        let (path,checked,optimize,strip)=(old.path.clone(),old.checked,old.pages.optimize,old.pages.strip);
        self.clear_previews(w,cx);
        self.run_job("압축 파일 다시 불러오기",w,cx,move|p|{
            let mut file=Source::inspect(path,Tab::Renamer,&p)?;
            file.checked=checked;
            file.pages.optimize=optimize;
            file.pages.strip=strip;
            anyhow::ensure!(p.finish(),"작업 중단");
            Ok(file)
        },move|s,file,w,cx|{
            s.work.queues[1].files[i]=file;
            s.work.queues[1].detail=UniformListScrollHandle::new();
            s.focus_source(i,w,cx);
        });
    }

    pub(super) fn edit_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
        let Some(f)=q.active.and_then(|i|q.files.get(i)) else {return;};
        let name=filename(&f.path);
        self.pop(Menu::ArchiveName,w,cx);
        self.start_edit(Edit::Source,&name,w,cx);
    }

    pub(super) fn rename_archive(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
        let Some(file)=q.active.and_then(|i|q.files.get(i)) else {return;};
        let value=self.work.rename.input.read(cx).content.trim().to_string();
        if !valid(&value) || intake::ext(Path::new(&value))!=intake::ext(&file.path) {
            self.message("기존 확장자를 유지하고 사용할 수 있는 파일명을 입력하세요.",cx);
            return;
        }
        let from=file.path.clone();
        let to=from.with_file_name(value);
        let stamp=file.stamp.clone();
        if from==to {self.menu=Menu::None;self.focus.focus(w,cx);cx.notify();return;}
        if !self.work_output_allowed([&from,&to].into_iter(),cx) {return;}
        let link=self.lib.shared.clone().unwrap();
        self.clear_previews(w,cx);
        self.run_job("압축 파일 이름 변경",w,cx,move |p|{
            let version=Version::read(&from)?;
            crate::publication::replace::check(&from,&stamp)?;
            let plan=Plan::new(vec![Change{from,to:to.clone(),version}]);
            let map=link.change_paths(&profile::root(),&plan,None,&p)?;
            let versions=import::identity(&to).ok().flatten().map(|v|(snapshot::key(&to),v)).into_iter().collect();
            Ok((map,versions))
        },|s,(map,versions),w,cx|{
            s.work.remap(&map,&versions);
            s.files.completed=Some(map);
            s.rescan(w,cx);
            s.message("압축 파일 이름을 변경했습니다.",cx);
        });
    }

    pub(super) fn run_renamer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
        if q.checked==0 {self.message("변경할 압축 파일을 체크하세요.",cx);return;}
        let files=q.files.iter().enumerate().filter(|(_,f)|f.checked).map(|(i,f)|(i,f.clone())).collect::<Vec<_>>();
        if !self.work_output_allowed(files.iter().map(|(_,f)|&f.path),cx) {return;}
        let opts=self.work.rename.opts.clone();
        let link=self.lib.shared.clone().unwrap();
        self.work.rename.editing=None;
        self.clear_previews(w,cx);
        self.run_job("내부 파일명 변경",w,cx,
            move|p|crate::telemetry::Activity::start(crate::telemetry::Feature::Renamer,None)
                .result(engine::run(files,&opts,&link,&profile::root(),&p),p.stopped()),
            |s,mut result,w,cx|{
                let queue=&mut s.work.queues[1];
                let changed=!result.changed.is_empty();
                for (i,file) in result.changed.drain(..) {queue.files[i]=file;}
                queue.detail=UniformListScrollHandle::new();
                s.work.queues[0]=Queue::default();
                s.work.queues[2]=Queue::default();
                s.work.rename.inside=false;
                if changed {
                    s.files.completed=Some(result.map.clone());
                    s.rescan(w,cx);
                }
                s.work.rename.result=Some(result);
                s.work_sound();
                s.pop(Menu::ArchiveDone,w,cx);
            });
    }

    pub(super) fn rename_next(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.pending {self.message("서재 갱신이 끝난 뒤 다시 시도하세요.",cx);return;}
        let include=self.pass_skipped();
        if self.work_busy() || self.saving_catalog {return;}
        if self.work.rename.result.as_ref().is_none_or(|v|v.forward_count(include)==0){return;}
        let Some(result)=self.work.rename.result.take() else {return;};
        self.menu=Menu::None;
        self.add_work(Tab::Metadata,result.metadata_paths(include),true,w,cx);
    }
}
