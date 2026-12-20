use super::*;
use crate::{publication::replace::Replacement,shared::Shared};
use flate2::{Compression,write::DeflateEncoder};
use std::fs;

#[derive(Default)]
pub(crate) struct Outcome {
    pub size:u64,
    pub backup:Option<PathBuf>,
    pub changed:usize,
    pub removed:Vec<String>,
    pub warnings:Vec<String>,
    pub updated:Option<Analysis>,
}

fn smaller(data:&[u8],than:u64)->Result<bool> {
    if (data.len() as u64)<than {return Ok(true);}
    let mut enc=DeflateEncoder::new(std::io::sink(),Compression::best());
    enc.write_all(data)?;
    enc.try_finish()?;
    Ok(enc.total_out()<than)
}

impl Analysis {
    fn verify(&self,p:&Progress)->Result<()> {
        ensure!(self.path.canonicalize()?==self.target && digest(&self.target,p)?==self.hash,
            "분석 후 원본이 변경됐습니다. 다시 검사하세요.");
        check(&self.target,&self.stamp)
    }

    fn stage(&self,dest:&Path,settings:&Settings,out:&mut Outcome,p:&Progress)->Result<bool> {
        let (book,graph,mut zip)=inspect::load(&self.path,p)?;
        ensure!(book.stamp==self.stamp && book.hash==self.hash && book.target==self.target,"분석 후 원본이 변경됐습니다.");
        let dir=tempfile::tempdir()?;
        let mut remove=HashSet::new();
        let mut fonts=HashSet::new();
        let mut by_index=HashMap::new();
        let stop=||p.stopped();
        for r in &book.resources {
            ensure!(!stop(),"작업 중단");
            let action=settings.action(r,book.fixed);
            by_index.insert(r.index,(r,action));
            if action.remove {
                remove.insert(r.name.clone());
                out.removed.push(r.name.clone());
            } else if action.convert && r.kind==Kind::Font {
                let data=zip.read(r.index,ASSET)?;
                match font::compress(&data,&stop) {
                    Ok(Some(bytes)) if smaller(&bytes,r.packed)?=>{
                        fs::write(dir.path().join(r.index.to_string()),bytes)?;
                        fonts.insert(r.name.clone());
                    }
                    Err(_) if stop()=>bail!("작업 중단"),
                    Err(_)=>out.warnings.push(format!("폰트 원본 유지 · {}",r.name)),
                    _=>{}
                }
            }
        }
        let changed=zip.write(dest,&stop,|archive,i|{
            let (r,action)=by_index[&i];
            if action.remove {return Ok(Payload::Remove);}
            if fonts.contains(&r.name) {
                return Ok(Payload::Required(fs::read(dir.path().join(i.to_string()))?));
            }
            if let Some(bytes)=graph.revise(&r.name,&remove,&fonts,||archive.read(i,TEXT))? {
                return Ok(Payload::Required(bytes));
            }
            if action.convert && r.kind==Kind::Image {
                let bytes=archive.read(i,ASSET)?;
                match picture::transform(&bytes,&r.media,action) {
                    Ok(data) if smaller(&data,r.packed)?=>{
                        return Ok(Payload::Smaller(data));
                    }
                    Err(_)=>out.warnings.push(format!("이미지 원본 유지 · {}",r.name)),
                    _=>{}
                }
                if action.repack {return Ok(Payload::Smaller(bytes));}
            } else if action.repack {return Ok(Payload::Smaller(archive.read(i,REPACK)?));}
            Ok(Payload::Keep)
        })?;
        let (after,_,result)=inspect::load(dest,p)?;
        ensure!(result.standard && after.missing==self.missing && after.version==self.version
            && after.fixed==self.fixed && after.resources.len()+remove.len()==book.resources.len()
            && after.resources.iter().all(|r|!remove.contains(&r.name) && (!fonts.contains(&r.name) || r.media=="font/woff")),
            "EPUB 구성 또는 자료 참조가 변경되었습니다.");
        self.verify(p)?;
        if after.stamp.size>=self.stamp.size {
            out.removed.clear();
            return Ok(false);
        }
        out.changed=changed;
        out.size=after.stamp.size;
        Ok(true)
    }

    pub fn save(&self,settings:&Settings,backup:bool,link:&Shared,p:&Progress)->Result<Outcome> {
        crate::files::engine::check_parent(&self.target)?;
        let mut out=Outcome{size:self.stamp.size,..Default::default()};
        let Some(mut file)=Replacement::prepare_if(&self.target,&self.stamp,backup,|_,dest|{
            self.stage(dest,settings,&mut out,p)
        })? else {return Ok(out);};
        ensure!(digest(file.rollback_path()?,p)?==self.hash,"복구용 사본이 원본과 다릅니다.");
        self.verify(p)?;
        out.backup=file.numbered_backup()?;
        ensure!(!p.stopped(),"작업 중단");
        let after=match link.install_optimized(&self.path,&self.target,&mut file,p) {
            Ok(after)=>after,
            Err(error)=>{
                if let Some(copy)=&out.backup && file.rollback_path().is_ok() && file.attempted() {
                    file.complete();
                    return Err(error.context(format!("원본 교체를 확인하세요. 백업 · {}",copy.display())));
                }
                return Err(error);
            }
        };
        file.complete();
        match Analysis::read(&self.path,p) {
            Ok(updated) if updated.stamp==after=>out.updated=Some(updated),
            _=>out.warnings.push("저장은 완료했습니다. 다음 실행 전 다시 검사하세요.".into()),
        }
        Ok(out)
    }
}
