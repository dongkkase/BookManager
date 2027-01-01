use super::*;
use crate::files::engine::valid;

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

    pub(super) fn reload_archive(&mut self, i: usize, w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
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
            s.work.queues[1].revision += 1;
            s.work.queues[1].detail=UniformListScrollHandle::new();
            if s.work.queues[1].select_row(i) { s.reveal_renamer_row(false, i); }
            s.work.after_queue.focus(w, cx);
            s.message("파일 구조를 다시 불러왔습니다.", cx);
        });
    }

    pub(super) fn edit_source(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
        let Some(f)=self.archive_source_index().and_then(|i|q.files.get(i)) else {return;};
        let path=f.path.clone();
        let stamp=f.stamp.clone();
        self.run_job("원본 파일 확인",w,cx,move |p|{
            crate::publication::replace::check(&path,&stamp)?;
            anyhow::ensure!(p.finish(),"작업 중단");
            Ok(path)
        },|s,path,w,cx|{
            let q=&s.work.queues[1];
            if s.archive_source_index().and_then(|i|q.files.get(i)).is_none_or(|file|file.path!=path) {return;}
            s.pop(Menu::ArchiveName,w,cx);
            s.start_edit(Edit::Source,&filename(&path),w,cx);
        });
    }

    pub(super) fn rename_archive(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        let q=&self.work.queues[1];
        let Some(index) = self.archive_source_index() else { return; };
        let file = &q.files[index];
        let value=self.work.rename.input.read(cx).content.trim().to_string();
        if value.is_empty() || value == filename(&file.path) {
            self.cancel_archive_name(w,cx);
            return;
        }
        if !valid(&value) || intake::ext(Path::new(&value))!=intake::ext(&file.path) {
            self.message("기존 확장자를 유지하고 사용할 수 있는 파일명을 입력하세요.",cx);
            return;
        }
        let from=file.path.clone();
        let to=from.with_file_name(value).with_extension(from.extension().unwrap_or_default());
        let stamp=file.stamp.clone();
        if snapshot::key(&from)==snapshot::key(&to) {self.menu=Menu::None;self.focus.focus(w,cx);cx.notify();return;}
        if !self.work_output_allowed([&from,&to].into_iter(),cx) {return;}
        let link=self.lib.shared.clone().unwrap();
        let wait = self.retire_previews(w,cx);
        self.run_job("압축 파일 이름 변경",w,cx,move |p|{
            wait(&p)?;
            let map=link.rename_source_file(&profile::root(),&from,&to,&stamp,&p)?;
            let versions=import::identity(&to).ok().flatten().map(|v|(snapshot::key(&to),v)).into_iter().collect();
            Ok((map,versions))
        },move |s,(map,versions),w,cx|{
            s.work.remap(&map,&versions);
            if let Some(file) = s.work.queues[1].files.get_mut(index) {
                file.pages.manual.clear();
            }
            if s.work.queues[1].select_row(index) { s.reveal_renamer_row(false, index); }
            s.files.completed=Some(map);
            s.rescan(w,cx);
            s.message("압축 파일 이름을 변경했습니다.",cx);
        });
    }

    pub(super) fn confirm_renamer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        self.work.rename.legacy_cbr=false;
        if self.work.rename.opts.format == "cbr" { self.pop(Menu::ArchiveConfirm,w,cx); }
        else { self.run_renamer(w,cx); }
    }

    pub(super) fn run_renamer(&mut self,w:&mut Window,cx:&mut Context<Self>) {
        if self.work_busy() { return; }
        let q=&self.work.queues[1];
        if q.checked==0 {self.message("변경할 압축 파일을 체크하세요.",cx);return;}
        let files=q.files.iter().enumerate().filter(|(_,f)|f.checked).map(|(i,f)|(i,f.clone())).collect::<Vec<_>>();
        if !self.work_output_allowed(files.iter().map(|(_,f)|&f.path),cx) {return;}
        let opts=self.work.rename.opts.clone();
        let legacy_cbr=std::mem::take(&mut self.work.rename.legacy_cbr);
        let link=self.lib.shared.clone().unwrap();
        self.work.rename.editing=None;
        let wait = self.retire_previews(w,cx);
        let sources = files.iter().map(|(_, file)| file.path.clone()).collect::<Vec<_>>();
        self.work.rename.result = None;
        self.run_reported_job("내부 파일명 변경", w, cx,
            move |p| {
                wait(&p)?;
                crate::telemetry::Activity::start(crate::telemetry::Feature::Renamer,None)
                    .result(engine::run(files,&opts,legacy_cbr,&link,&profile::root(),&p),p.stopped())
            },
            move |s, result, cancelled, w, cx| {
                let report = match result {
                    Ok(mut saved) => {
                        if !saved.changed.is_empty() {
                            let queue = &mut s.work.queues[1];
                            for (i, file) in saved.changed.drain(..) { queue.files[i] = file; }
                            queue.revision += 1;
                            queue.detail = UniformListScrollHandle::new();
                            s.reset_other_tasks(Tab::Renamer, cx);
                            s.files.completed = Some(saved.map.clone());
                            s.rescan(w, cx);
                        }
                        s.work.rename.inside = false;
                        s.rename_report(saved)
                    }
                    Err(error) => crate::work::results::Report::archive_failure(
                        "내부 파일명 변경 결과", &sources, error, cancelled),
                };
                if !report.cancelled && !report.entries.is_empty() { s.work_sound(); }
                s.work.rename.result = Some(report);
                s.pop(Menu::ArchiveDone, w, cx);
            });
    }
}
