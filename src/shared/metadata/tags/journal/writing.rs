use super::*;
use std::io::{Seek,SeekFrom};

pub(in crate::shared::metadata::tags) fn space(dir:&Path,item:&Item,growth:u64,backup:bool)->Result<()> {
    let folder=item.path.parent().context(STOP)?;
    let copy=if backup {item.stamp.size} else {0};
    ensure!(enough_space(copy,growth,disk::space(folder)?,disk::space(dir)?),
        "백업과 추가 데이터를 저장할 공간이 부족합니다.");
    Ok(())
}

fn enough_space(copy:u64,growth:u64,shelf:u64,profile:u64)->bool {
    let margin=16<<20;
    shelf>=copy+growth*2+margin && profile>=growth+margin
}

#[test]
fn reserves_temporary_and_backup_space_on_each_volume() {
    const M:u64=1<<20;
    assert!(enough_space(8*M,M,26*M,17*M));
    assert!(!enough_space(8*M,M,26*M-1,17*M));
    assert!(!enough_space(0,M,26*M,17*M-1));
    assert!(enough_space(0,M,18*M,17*M));
}

impl Journal {
    pub(super) fn backup(&mut self,source:&mut File,p:&Job)->Result<()> {
        let h=&self.head;
        let Some(backup)=&h.backup_path else {return Ok(());};
        let dir=backup.parent().context(STOP)?;
        disk::directory(dir.parent().context(STOP)?,false)?;
        disk::directory(dir,true)?;
        let partial=dir.join("original.partial");
        let mut target=disk::create(&partial)?;
        source.rewind()?;
        let mut buffer=vec![0;1<<20];
        let mut done=0;
        while done<h.original.size {
            ensure!(!p.stopped(),"중단");
            let len=(h.original.size-done).min(buffer.len() as u64) as usize;
            source.read_exact(&mut buffer[..len])?;
            target.write_all(&buffer[..len])?;
            done+=len as u64;
        }
        target.sync_all()?;
        drop(target);
        h.stamp.check(&h.source_path,source)?;
        engine::move_exclusive(&partial,backup)?;
        let mut record=disk::create(&dir.join("original.json"))?;
        record.write_all(&h.bytes()?)?;
        record.sync_all()?;
        drop(record);
        disk::sync(dir)?;
        self.check_backup(false,p)?;
        self.record("backup-verified")
    }

    pub(super) fn prepare(&mut self,packet:Packet)->Result<()> {
        let temp=self.head.temp();
        disk::directory(&temp,true)?;
        let mut file=disk::create(&temp.join("append.bin"))?;
        file.write_all(&packet.bytes)?;
        file.sync_all()?;
        drop(file);
        disk::sync(&temp)?;
        ensure!(self.payload()?==packet.bytes,STOP);
        self.record("prepared")
    }

    pub(in crate::shared::metadata::tags) fn store(&mut self,mut source:File,packet:Packet,p:&Job)->Result<Outcome> {
        let result=(||->Result<Outcome>{
            self.backup(&mut source,p)?;
            ensure!(!p.stopped(),"중단");
            p.tag_stage("저장 준비");
            self.prepare(packet)?;
            let bytes=self.payload()?;
            self.head.stamp.check(&self.head.source_path,&source)?;
            self.owner()?;
            self.check_backup(false,p)?;
            ensure!(!p.stopped(),"중단");
            p.tag_stage("메타데이터 추가 저장");
            self.record("append-started")?;
            self.owner()?;
            self.head.stamp.check(&self.head.source_path,&source)?;
            ensure!(source.seek(SeekFrom::End(0))?==self.head.original.size,STOP);
            source.write_all(&bytes)?;
            source.sync_all()?;
            drop(source);
            self.owner()?;
            p.tag_stage("수정 결과 검증");
            let out=self.outcome(false,p)?;
            ensure!(out.appended,STOP);
            self.record("verified")?;
            self.finish("completed")?;
            Ok(out)
        })();
        if result.is_err() && !self.started && !self.terminal() && self.owner().is_ok() {
            self.finish("aborted")?;
        }
        result
    }
}
