use super::*;
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};

impl Desk {
    pub(crate) fn exit_probe(&self)->serde_json::Value {
        let stage=match self.exit.stage{
            Stage::Idle=>"idle",Stage::Confirm(false)=>"no",Stage::Confirm(true)=>"yes",
            Stage::Waiting(_)=>"waiting",Stage::Stopping=>"stopping",
        };
        serde_json::json!({"stage":stage,"busy":self.work_busy(),"reader":reader::active(),
            "cancelled":self.exit.cancelled.load(Ordering::Acquire),"ticket":self.exit.serial})
    }

    pub(crate) fn exercise_exit(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>)->Option<Keystroke>{
        assert!(self.automated && cx.try_global::<crate::placement::Positions>().is_some());
        match op {
            "start"|"commit"|"update"=>{
                assert!(!self.work_busy());
                self.exit.release=Arc::new(AtomicBool::new(false));
                self.exit.cancelled=Arc::new(AtomicBool::new(false));
                let release=self.exit.release.clone();
                let cancelled=self.exit.cancelled.clone();
                let commit=op=="commit";
                let operation = move |progress: crate::work::Progress| {
                    let start=Instant::now();
                    if commit{assert!(progress.finish());}
                    progress.mark("변경된 도서 확인","",1,3);
                    while !release.load(Ordering::Acquire) && start.elapsed()<Duration::from_secs(60) {
                        cancelled.store(progress.stopped(),Ordering::Release);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Ok(())
                };
                if op == "update" {
                    self.run_update_job("0.10.0".into(), w, cx, operation, |_, _, _, _| {});
                } else {
                    self.run_job("라이브러리 갱신", w, cx, operation, |_, _, _, _| {});
                }
            }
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
            "closing-release"=>self.work_busy(),
            _ if stage.starts_with("closing-")=>false,
            _=>self.work_busy(),
        }
    }
}
