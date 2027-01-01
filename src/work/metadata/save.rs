use super::*;
use crate::work::results::{LogEntry,Outcome};
use crate::import::Identity;

struct Item {
    index:usize,
    path:PathBuf,
    stamp:Identity,
    draft:Box<Draft>,
    fields:Fields,
}

#[derive(Default)]
pub(super) struct Report {
    pub saved:usize,
    pub skipped:usize,
    pub failed:usize,
    pub cancelled:usize,
    pub entries:Vec<LogEntry>,
    pub log_warning:bool,
}

pub(super) fn targets(q:&Queue,all:bool)->impl Iterator<Item=(usize,&Source)> {
    q.files.iter().enumerate().filter(move |(i,f)|if all {f.checked} else {Some(*i)==q.active})
}

fn run(files:Vec<Item>,options:&renamer::Options,link:&Shared,p:&Progress)->(Report,Vec<Item>) {
    let total=files.len();
    let mut report=Report::default();
    let mut done=vec![];
    for (i,mut file) in files.into_iter().enumerate() {
        if p.stopped(){
            report.cancelled+=1;
            report.entries.push(LogEntry::new(&file.path,Outcome::Skipped,interface::tr("중단됨")));
            continue;
        }
        let name=filename(&file.path);
        p.mark("작업을 진행 중입니다...",&name,i,total);
        if let Some(reason)=tags::supported(&file.path,file.stamp.size) {
            report.skipped+=1;
            report.entries.push(LogEntry::new(&file.path,Outcome::Skipped,reason));
            continue;
        }
        let log=options.logging.then(||history::Record::metadata(&file.path,options,&file.draft,&file.stamp,p));
        let result=file.draft.save(link,&file.path,&file.stamp,&mut file.fields,(options.backup,&crate::profile::root()),p);
        if let Some(mut log)=log {
            if let Ok(stamp)=&result {log.after_metadata(&file.draft,stamp);}
            report.log_warning|=history::finish(vec![log],result.is_ok(),p);
        }
        match result {
            Ok(stamp)=>{
                report.entries.push(LogEntry::new(&file.path,Outcome::Saved,""));
                file.stamp=stamp;
                done.push(file);
                report.saved+=1;
            }
            Err(err)=>{
                if p.stopped() && err.to_string()=="작업 중단" {
                    report.cancelled+=1;
                    report.entries.push(LogEntry::new(&file.path,Outcome::Skipped,interface::tr("중단됨")));
                }else{
                    report.failed+=1;
                    report.entries.push(LogEntry::new(&file.path,Outcome::Error,err.to_string()));
                }
            }
        }
    }
    p.finish();
    (report,done)
}

impl Desk {
    pub(super) fn metadata_save(&mut self,all:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        let queue=&self.work.queues[2];
        if self.menu != Menu::None || self.pending || self.work_busy() {return;}
        if self.work.metadata.covers.origin.is_some() {self.message("표지를 확인한 뒤 저장하세요.",cx);return;}
        if !all && let Some(file) = queue.active.and_then(|i| queue.files.get(i))
            && let Some(reason) = tags::supported(&file.path,file.stamp.size) {
            self.work.metadata.status = reason.to_string();
            self.message(reason,cx);
            return;
        }
        if targets(queue,all).next().is_none() {
            self.message(if all {"먼저 저장할 파일을 체크하세요."} else {"파일 한 개를 선택하세요."},cx);
            return;
        }
        self.work.metadata.editing=None;
        self.work.metadata.lookup.cancel();
        let files=targets(&self.work.queues[2],all).filter_map(|(i,f)|Some(Item{
            index:i,path:f.path.clone(),stamp:f.stamp.clone(),draft:f.meta.clone()?,fields:f.fields.clone(),
        })).collect::<Vec<_>>();
        if files.is_empty() || !self.work_output_allowed(files.iter().map(|f|&f.path),cx) {return;}
        let link=self.lib.shared.clone().unwrap();
        let opts=self.work.rename.opts.clone();
        self.work.metadata.result=None;
        self.clear_previews(w,cx);
        let comic = !all && self.metadata_active().is_some_and(|f| f.media() == Media::Comic);
        self.run_job("작업을 진행 중입니다...",w,cx,move |p|{
            use crate::telemetry::{Activity,Feature,Outcome,Fault};
            let event=Activity::start(Feature::Metadata,None);
            let (report,done)=run(files,&opts,&link,&p);
            if p.stopped() || report.cancelled>0 {event.end(Outcome::Cancelled,None);}
            else if report.failed>0 {event.end(Outcome::Failed,Some(Fault::Operation));}
            else {event.end(Outcome::Completed,None);}
            Ok((report,done))
        },move |s,(report,done),w,cx|{
            for item in done {
                if let Some(file)=s.work.queues[2].files.get_mut(item.index).filter(|f|f.path==item.path) {
                    file.stamp=item.stamp;
                    file.fields=item.fields;
                    file.meta=Some(item.draft);
                }
            }
            if report.saved>0 {
                s.refresh_artwork(w,cx);
                s.reset_other_tasks(Tab::Metadata, cx);
                s.rescan(w,cx);
            }
            if report.cancelled == 0 && !report.entries.is_empty() {
                s.work_sound();
            }
            s.work.metadata.status.clear();
            let note = if report.cancelled > 0 {
                "사용자에 의해 작업이 중단되었습니다.".into()
            } else if all {
                interface::translated!("총 {}건 성공, {}건 실패.", report.saved, report.failed)
            } else if report.saved == 0 {
                let reason = report.entries.first().map_or("", |f| f.detail.as_str());
                if reason.is_empty() { "실패".into() } else { format!("{}: {reason}", interface::tr("실패")) }
            } else if comic {
                "ComicInfo.xml 저장 성공.".into()
            } else {
                "메타데이터를 저장했습니다.".into()
            };
            if report.cancelled == 0 || report.saved > 0 { s.message(note, cx); }
            s.work.metadata.result=Some(report);
            s.pop(Menu::MetaDone,w,cx);
        });
    }
}
