//! A cross-volume move is a verified copy plus a reversible rename on each side.
//! The source is retired only after the catalog transaction succeeds.
use super::engine::{Change,Plan,Version,check_parent,label};
use crate::{snapshot,work::Progress};
use std::{collections::{HashMap,HashSet},fs::{self,File},io::{Read,Seek,Write},path::{Path,PathBuf}};
use anyhow::{Context,Result,ensure};
use tempfile::NamedTempFile;

#[derive(Default)]
pub struct Prepared {
    pub dirs:Vec<PathBuf>,
    keep:bool,
    pub copies:HashMap<usize,Copy>,
}

pub struct Copy {
    temp:Option<NamedTempFile>,
    pub version:Version,
}

impl Copy {
    pub fn install(&mut self,path:&Path)->Result<()> {
        self.temp.take().context("새 파일을 찾지 못했습니다.")?
            .persist_noclobber(path).context("대상 파일이 이미 있거나 변경할 수 없습니다.")?;
        Ok(())
    }
}

fn transfer(row:&Change,p:&Progress)->Result<Copy> {
    let parent=row.to.parent().context("대상 폴더를 확인하세요.")?;
    let mut source=File::open(&row.from)?;
    let metadata=source.metadata()?;
    // A cross-volume move must be able to retire the original after commit.
    #[cfg(windows)]
    ensure!(!metadata.permissions().readonly(),"{} · 읽기 전용 파일은 다른 디스크로 이동할 수 없습니다.",label(&row.from));
    let mut temp=NamedTempFile::new_in(parent)?;
    let mut buf=vec![0u8;1024*1024];
    let mut actual=vec![0u8;buf.len()];
    let name=label(&row.from);
    let mut length=0;
    loop {
        ensure!(!p.stopped(),"중단");
        let n=source.read(&mut buf)?;
        if n==0 {break;}
        temp.write_all(&buf[..n])?;
        length+=n;
        p.mark("다른 디스크로 복사",&name,length,metadata.len() as usize);
    }
    ensure!(length as u64==metadata.len(),"복사 중 원본 길이가 달라졌습니다.");
    temp.as_file().sync_all()?;
    temp.rewind()?;
    source.rewind()?;
    let mut checked=0;
    while checked<length {
        ensure!(!p.stopped(),"중단");
        let n=(length-checked).min(buf.len());
        source.read_exact(&mut buf[..n])?;
        temp.read_exact(&mut actual[..n])?;
        ensure!(buf[..n]==actual[..n],"복사된 파일이 원본과 일치하지 않습니다.");
        checked+=n;
        p.mark("복사 내용 확인",&name,checked,length);
    }
    temp.as_file().set_modified(metadata.modified()?)?;
    #[cfg(unix)]
    temp.as_file().set_permissions(metadata.permissions())?;
    temp.as_file().sync_all()?;
    row.version.check(&row.from)?;
    let version=Version::read(temp.path())?;
    Ok(Copy{version,temp:Some(temp)})
}

impl Prepared {
    pub fn folders(plan:&Plan,roots:&[PathBuf],protected:&[&Path])->Result<Self> {
        let mut prepared=Self::default();
        let roots=roots.iter().map(|p|snapshot::key(p)).collect::<Vec<_>>();
        let mut seen=HashSet::new();
        for change in &plan.rows {
            let dest=change.to.parent().context("대상 폴더를 확인하세요.")?;
            if !seen.insert(dest) || dest.try_exists()? {continue;}
            ensure!(dest.is_absolute() && !dest.components().any(|c|c==std::path::Component::ParentDir),
                "대상 폴더를 확인하세요.");
            let key=snapshot::key(dest);
            let root=roots.iter().filter(|r|key.starts_with(r)).max_by_key(|r|r.components().count())
                .context("대상은 등록된 서재 안에 있어야 합니다.")?;
            ensure!(protected.iter().all(|p|!key.starts_with(snapshot::key(p))),"데이터 폴더 안에는 만들 수 없습니다.");
            let mut missing=vec![];
            for dir in dest.ancestors() {
                if dir.try_exists()? {break;}
                ensure!(snapshot::key(dir)!=*root && !dir.is_symlink() && super::engine::valid(&label(dir)),
                    "등록된 서재가 연결되지 않았거나 새 폴더명을 사용할 수 없습니다.");
                missing.push(dir);
            }
            for dir in missing.into_iter().rev() {
                check_parent(dir)?;
                fs::create_dir(dir).context("대상 폴더를 만들지 못했습니다.")?;
                prepared.dirs.push(dir.to_owned());
            }
        }
        Ok(prepared)
    }

    pub fn copy_files(&mut self,plan:&Plan,p:&Progress,force:bool)->Result<()> {
        let mut volumes=HashMap::new();
        for (i,change) in plan.rows.iter().enumerate() {
            ensure!(!p.stopped(),"중단");
            let parent=change.to.parent().context("대상 폴더가 없습니다.")?;
            let volume=match volumes.get(parent) {
                Some(v)=>*v,
                None=>{
                    let volume=Version::read(parent)?.volume();
                    volumes.insert(parent,volume);
                    volume
                }
            };
            if force || volume!=change.version.volume() {
                ensure!(!change.version.folder,"다른 디스크의 폴더는 항목별로 준비하세요.");
                if plan.target.is_some() { p.move_copy(self.copies.len()); }
                self.copies.insert(i,transfer(change,p)?);
            }
        }
        Ok(())
    }

    pub fn destination(&self,plan:&Plan)->Vec<Change> {
        plan.rows.iter().enumerate().map(|(i,row)|{
            let mut target=row.clone();
            if let Some(copy)=self.copies.get(&i) {target.version=copy.version.clone();}
            target
        }).collect()
    }

    pub fn commit(&mut self) {self.keep=true;}
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if self.keep {return;}
        self.copies.clear();
        for dir in self.dirs.iter().rev() {let _=fs::remove_dir(dir);}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile;

    #[cfg(windows)]
    #[test]
    fn read_only_move_stops_before_staging_or_renaming_the_original()->Result<()> {
        let temp=tempfile::tempdir()?;
        let root=temp.path().canonicalize()?;
        let from=root.join("원본.cbz");
        fs::write(&from,b"original")?;
        let original=from.metadata()?.permissions();
        let mut locked=original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&from,locked)?;
        let row=Change{from:from.clone(),to:root.join("결과.cbz"),version:Version::read(&from)?};
        let result=transfer(&row,&Progress::default());
        let still_locked=from.metadata()?.permissions().readonly();
        fs::set_permissions(&from,original)?;
        assert!(still_locked && result.err().unwrap().to_string().contains("읽기 전용"));
        assert_eq!(fs::read(&from)?,b"original");
        assert_eq!(fs::read_dir(&root)?.count(),1);
        Ok(())
    }

    #[test]
    fn verified_copy_preserves_source_until_commit_and_restores_on_failure()->Result<()> {
        let temp=tempfile::tempdir()?;
        let root=temp.path().canonicalize()?;
        let profile=root.join("profile");
        profile::ensure_private(&profile)?;
        let file=root.join("book.cbz");
        let target=root.join("new/group/book.cbz");
        let content=(0..(2<<20)+119).map(|v|(v%229) as u8).collect::<Vec<_>>();
        fs::write(&file,&content)?;
        let plan=Plan::new(vec![Change {from:file.clone(),to:target.clone(),version:Version::read(&file)?}]);
        let roots=std::slice::from_ref(&root);
        for fail in [true,false] {
            let p=Progress::default();
            let mut prepared=Prepared::folders(&plan,roots,&[&profile])?;
            plan.validate(roots,&[&profile],&p)?;
            prepared.copy_files(&plan,&p,true)?;
            let destinations=prepared.destination(&plan);
            let result=plan.execute(&profile,&p,&mut prepared,||{
                assert_eq!(fs::read(&target)?,content);
                destinations[0].version.check(&target)?;
                assert!(root.join(format!(".bm-{}-0",plan.id)).is_file());
                ensure!(!fail,"rollback");
                Ok(())
            });
            drop(prepared);
            assert_eq!(result.is_err(),fail);
            if fail {
                assert_eq!(fs::read(&file)?,content);
                assert!(!root.join("new").exists());
            } else {
                assert!(!file.exists());
                assert_eq!(fs::read(&target)?,content);
            }
            assert!(!root.join(format!(".bm-{}-0",plan.id)).exists());
        }
        Ok(())
    }
}
