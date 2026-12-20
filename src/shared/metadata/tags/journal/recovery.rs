use super::*;
use std::io::{Seek,SeekFrom};

impl Journal {
    pub(super) fn resolve(&mut self,p:&Job)->Result<Outcome> {
        let path=self.head.source_path.clone();
        let owns=self.head.marker_path.try_exists()?;
        if owns {self.owner()?;} else {ensure!(!self.started && self.state=="created",STOP);}
        let name=engine::label(&path);
        p.mark("원본 무결성 확인",&name,0,3);
        let (mut file,stamp,_)=self.check_source(true,p)?;
        if self.started || self.head.backup_path.as_ref().is_some_and(|path|path.exists()) {
            p.mark("백업 검사",&name,1,3);
            self.check_backup(true,p)?;
        }
        p.mark("추가된 데이터 확인",&name,2,3);
        let initial=self.head.original.size;
        let added=(stamp.size-initial) as usize;
        if added>0 {
            ensure!(self.started,STOP);
            let prepared=self.payload()?;
            let mut actual=vec![0;added];
            file.seek(SeekFrom::Start(initial))?;
            file.read_exact(&mut actual)?;
            ensure!(prepared.starts_with(&actual),"기록에 없는 변경이 있습니다. 파일을 변경하지 않았습니다.");
            stamp.check(&path,&file)?;
            if added<prepared.len() {
                ensure!(p.finish(),"중단");
                self.record("rollback-started")?;
                self.owner()?;
                drop(file);
                let mut writer=disk::open(&path,true,false)?;
                #[cfg(unix)]
                writer.try_lock().context("파일을 사용 중입니다.")?;
                stamp.check(&path,&writer)?;
                writer.seek(SeekFrom::Start(initial))?;
                writer.read_exact(&mut actual)?;
                ensure!(prepared.starts_with(&actual),STOP);
                self.owner()?;
                stamp.check(&path,&writer)?;
                writer.set_len(initial)?;
                writer.sync_all()?;
                drop(writer);
            }
        } else {
            stamp.check(&path,&file)?;
        }
        let out=self.outcome(true,p)?;
        ensure!(out.appended==(stamp.size==self.head.result.size),STOP);
        ensure!(!p.stopped(),"중단");
        if owns {
            self.owner()?;
            self.finish("resolved")?;
        } else {
            self.record("aborted")?;
            self.archive()?;
        }
        Ok(out)
    }
}
