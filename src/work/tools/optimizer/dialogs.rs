use super::*;

impl Desk {
    pub(in crate::work) fn optimizer_log_report(&self,errors:bool)->Option<crate::work::results::Report>{
        use crate::work::results::{LogEntry,Outcome,Report};
        let t=&self.work.tools.optimizer;
        if errors{
            let entries=t.list.errors.iter().map(|(path,note)|LogEntry::new(path,Outcome::Error,note.clone())).collect();
            return Some(Report::new("검사하지 못한 경로",entries));
        }
        let r=t.report.as_ref()?;
        let entries=r.logs.iter().map(|(path,note,ok)|
            LogEntry::new(path,if *ok{Outcome::Saved}else{Outcome::Error},note.clone())).collect();
        let mut report=Report::new("파일명 작업 결과",entries);
        report.summary=interface::translated!("{}  ·  중단 {}개",r.title,number(r.stopped));
        report.cancelled=r.stopped>0;
        Some(report)
    }

}
