use super::*;
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};

impl Desk {
    pub(crate) fn exit_probe(&self)->serde_json::Value {
        let stage=match self.exit.stage{
            Stage::Idle=>"idle",Stage::Confirm(false)=>"no",Stage::Confirm(true)=>"yes",
            Stage::Waiting(_)=>"waiting",Stage::Stopping=>"stopping",
        };
        serde_json::json!({"stage":stage,"busy":self.work_busy(),"reader":reader::active(),
            "handoffFailed":self.status.as_deref()==Some("교체 절차를 시작하지 못했습니다. 현재 앱을 유지합니다."),
            "cancelled":self.exit.cancelled.load(Ordering::Acquire),"ticket":self.exit.serial,
            "restarting":self.exit.restart})
    }

    pub(crate) fn exercise_exit(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>)->Option<Keystroke>{
        assert!(self.automated && cx.try_global::<crate::placement::Positions>().is_some());
        match op {
            "start"|"commit"|"update"|"organizer"|"renamer"|"tags-preview"|"tags-scan"|"tags-remove"|"tags-add"
            | "load-archive" | "load-rename" | "load-metadata" | "load-covers" | "save-cover" | "save-covers" => {
                use crate::work::{FileJob, Tab};
                assert!(!self.work_busy());
                self.exit.release=Arc::new(AtomicBool::new(false));
                self.exit.cancelled=Arc::new(AtomicBool::new(false));
                let release=self.exit.release.clone();
                let cancelled=self.exit.cancelled.clone();
                let commit=op=="commit";
                let tags = op.starts_with("tags-");
                let verifying = matches!(op, "tags-remove" | "tags-add");
                let preview = op == "tags-preview";
                let path = profile::root().join("books/CBZ/같은 시리즈 1권.cbz");
                let task = match op {
                    "load-archive" => Some(FileJob::LoadQueue(Tab::Organizer)),
                    "load-rename" => Some(FileJob::LoadQueue(Tab::Renamer)),
                    "load-metadata" => Some(FileJob::LoadQueue(Tab::Metadata)),
                    "load-covers" => Some(FileJob::LoadQueue(Tab::Tools)),
                    "save-cover" => Some(FileJob::SaveCovers(1)),
                    "save-covers" => Some(FileJob::SaveCovers(3)),
                    _ => None,
                };
                let archive = match op {
                    "organizer" => Some("압축 평탄화"),
                    "renamer" => Some("내부 파일명 변경"),
                    _ => None,
                };
                let operation = move |progress: crate::work::Progress| {
                    let start=Instant::now();
                    if commit{assert!(progress.finish());}
                    if tags {
                        if !preview {
                            progress.tag_file("CBZ 정보 검사", &path, 1, 2);
                            if verifying { progress.tag_stage("수정 결과 검증"); }
                        }
                    } else if let Some(task) = task {
                        let single = matches!(task, FileJob::SaveCovers(1));
                        progress.mark("", "푸른 섬 02권.cbz", if single { 0 } else { 1 }, if single { 1 } else { 3 });
                    } else if archive.is_some() {
                        for i in 0..38 {
                            progress.archive_file("sample.cbz", i, 100, true);
                        }
                        progress.archive_file("00 씨앗 여행 01권.cbz", 38, 100, false);
                    } else {
                        progress.mark("변경된 도서 확인","",1,3);
                    }
                    while !release.load(Ordering::Acquire) && start.elapsed()<Duration::from_secs(60) {
                        cancelled.store(progress.stopped(),Ordering::Release);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Ok(())
                };
                if tags {
                    self.exercise_tag_job(op, w, cx, operation);
                } else if op == "update" {
                    self.run_update_job("0.10.0".into(), w, cx, operation, |_, _, _, _| {});
                } else {
                    let job = task.unwrap_or_else(|| FileJob::Named(archive.unwrap_or("라이브러리 갱신")));
                    self.run_job(job, w, cx, operation, |_, _, _, _| {});
                }
            }
            "missing-worker"=>self.stage_missing_update_worker(),
            "restart"=>self.request_restart(w,cx),
            "release"=>self.exit.release.store(true,Ordering::Release),
            "expire"=>{
                assert!(matches!(self.exit.stage,Stage::Waiting(_)));
                self.exit.stage=Stage::Waiting(Instant::now()-LIMIT);
            }
            "duplicate"=>{
                self.request_exit(w,cx);
                self.request_exit(w,cx);
            }
            "exit"=>{
                assert!(matches!(self.exit.stage,Stage::Waiting(_)));
                self.exit.release.store(true,Ordering::Release);
            }
            "menu"=>{cx.dispatch_action(&ExitApplication);}
            "reader"=>reader::exercise_quit(cx),
            "voice"=>narration::manage::open(None,self.c,true,cx),
            action if action.starts_with("lock-")=>self.exercise_lock(&action["lock-".len()..],w,cx),
            "cmd-w"|"enter"|"escape"|"tab"|"shift-tab"|"left"|"right"|"f1"|"f2"|"f3"|"space"=>return Some(Keystroke::parse_with_os(op,OperatingSystem::Mac).unwrap()),
            _=>panic!("invalid exit test"),
        }
        None
    }

    pub(crate) fn waiting_exit_probe(&self,stage:&str)->bool{
        match stage {
            "closing-expire"=>matches!(self.exit.stage,Stage::Waiting(_)),
            "closing-release"=>self.work_busy() || self.exit.draining(),
            _ if stage.starts_with("closing-")=>false,
            _=>self.work_busy(),
        }
    }
}
