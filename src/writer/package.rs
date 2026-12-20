//! Read only declared resources. Do not extract entry names to disk.
use super::*;
use crate::{
    import::{identity,Identity},
    publication::{extension,packed::epub::Archive,replace::{Replacement,check as unchanged}},
    files::engine::check_parent,shared::metadata::hex_digest,work::Progress,
};
use std::{fs::File,io::{Read,Write}};
use sha2::{Digest,Sha256};
use zip::{ZipWriter,write::SimpleFileOptions,CompressionMethod};

const LIMIT:u64=(DOCUMENT+ASSETS+(1<<20)) as u64;

#[derive(Clone)]
pub(crate) struct Target {
    pub path:PathBuf,
    pub stamp:Option<Identity>,
    pub hash:Option<String>,
}

pub(super) fn digest(path:&Path,stop:&impl Fn()->bool)->Result<String> {
    let mut bytes=File::open(path)?;
    let mut hash=Sha256::new();
    let mut block=vec![0;256<<10];
    loop {
        check(stop)?;
        let n=bytes.read(&mut block)?;
        if n==0 {break;}
        hash.update(&block[..n]);
    }
    Ok(hex_digest(&hash.finalize()))
}

impl Target {
    pub fn read(path:&Path,stop:&impl Fn()->bool)->Result<Self> {
        ensure!(path.is_absolute() && !path.is_symlink(),"프로젝트의 파일 경로를 확인하세요.");
        let stamp=identity(path)?;
        if let Some(before)=&stamp {
            ensure!(before.size<=LIMIT,"파일 크기가 허용 범위를 넘습니다.");
            let hash=digest(path,stop)?;
            unchanged(path,before)?;
            Ok(Self{path:path.into(),stamp,hash:Some(hash)})
        } else {Ok(Self{path:path.into(),stamp:None,hash:None})}
    }

    pub fn verify(&self,stop:&impl Fn()->bool)->Result<()> {
        ensure!(identity(&self.path)?==self.stamp,"파일이 변경됐습니다. 다른 이름으로 저장하세요.");
        if let Some(expected)=&self.hash {
            ensure!(digest(&self.path,stop)?==*expected,"외부에서 수정한 파일입니다. 다른 이름으로 저장하세요.");
        }
        check(stop)
    }

    pub fn install(&self,p:&Progress,build:impl FnOnce(&Path)->Result<()>)->Result<String> {
        check_parent(&self.path)?;
        ensure!(matches!(extension(&self.path).as_str(),"bmepub"|"epub"),"파일의 확장자를 확인하세요.");
        let stop=||p.stopped();
        let prepare=|file:&Path|->Result<String>{
            build(file)?;
            check(&stop)?;
            File::options().write(true).open(file)?.sync_all()?;
            let hash=digest(file,&stop)?;
            self.verify(&stop)?;
            Ok(hash)
        };
        if let Some(before)=&self.stamp {
            let mut hash=String::new();
            let mut replacement=Replacement::prepare(&self.path,before,false,|_,dest|{
                hash=prepare(dest)?;
                Ok(())
            })?;
            ensure!(p.finish(),"저장을 중단했습니다.");
            replacement.install()?;
            replacement.complete();
            Ok(hash)
        } else {
            let tmp=tempfile::NamedTempFile::new_in(self.path.parent().context("폴더를 확인하세요.")?)?;
            let hash=prepare(tmp.path())?;
            ensure!(p.finish(),"저장을 중단했습니다.");
            tmp.persist_noclobber(&self.path).map_err(|e|e.error).context("새 파일을 만들지 못했습니다. 저장할 경로를 확인하세요.")?;
            Ok(hash)
        }
    }
}

fn contents(path:&Path,stop:&impl Fn()->bool)->Result<Book> {
    check(stop)?;
    let mut archive=Archive::open(path)?;
    ensure!((1..=1001).contains(&archive.entries.len()),"프로젝트의 자료 수가 올바르지 않습니다.");
    let mut files=HashMap::new();
    let mut total=0;
    for (i,entry) in archive.entries.iter().enumerate() {
        let name=&entry.name;
        let manifest=name=="project.json";
        ensure!(!entry.directory && (manifest || name.starts_with("assets/"))
            && entry.size<=if manifest {DOCUMENT as u64} else {SINGLE as u64},"프로젝트 안의 파일을 확인하세요.");
        total+=entry.size;
        files.insert(name.clone(),i);
    }
    ensure!(total<=(DOCUMENT+ASSETS) as u64,"프로젝트의 전체 크기가 너무 큽니다.");
    let i=files.remove("project.json").context("project.json을 찾을 수 없습니다.")?;
    let project:Project=serde_json::from_slice(&archive.read(i,DOCUMENT as u64)?)
        .context("프로젝트 본문을 읽을 수 없습니다.")?;
    project.validate()?;
    ensure!(files.len()==project.assets.len(),"프로젝트 자료 수가 다릅니다.");
    let mut resources=HashMap::new();
    for asset in &project.assets {
        check(stop)?;
        let key=format!("assets/{}",asset.filename());
        let file=files.remove(&key).context("프로젝트에 빠진 자료가 있습니다.")?;
        let bytes=archive.read(file,SINGLE as u64)?;
        asset.verify(&bytes)?;
        resources.insert(asset.id.clone(),bytes.into());
    }
    check(stop)?;
    Ok(Book{project,resources})
}

impl Book {
    pub fn open(path:&Path,stop:&impl Fn()->bool)->Result<(Self,String)> {
        ensure!(extension(path)=="bmepub","북매니저 프로젝트(.bmepub)를 선택하세요.");
        let target=Target::read(path,stop)?;
        let book=contents(path,stop)?;
        target.verify(stop)?;
        Ok((book,target.hash.context("프로젝트 파일을 찾을 수 없습니다.")?))
    }

    pub fn save(&self,path:&Target,p:&Progress)->Result<String> {
        ensure!(extension(&path.path)=="bmepub","프로젝트 확장자는 .bmepub입니다.");
        self.project.validate()?;
        path.install(p,|dest|{
            let stop=||p.stopped();
            let mut archive=ZipWriter::new(File::create(dest)?);
            let options=SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            archive.start_file("project.json",options)?;
            serde_json::to_writer(&mut archive,&self.project)?;
            let total=self.project.assets.len()+1;
            for (i,asset) in self.project.assets.iter().enumerate() {
                check(&stop)?;
                p.mark("프로젝트 저장",&asset.name,i,total);
                let bytes=self.resources.get(&asset.id).context("자료를 찾지 못했습니다.")?;
                archive.start_file(format!("assets/{}",asset.filename()),options.compression_method(CompressionMethod::Stored))?;
                archive.write_all(bytes)?;
            }
            archive.finish()?.sync_all()?;
            p.mark("본문과 자료 검증","",total-1,total);
            let copy=contents(dest,&stop)?;
            ensure!(copy.project==self.project && copy.resources==self.resources,"검증한 프로젝트와 작업 내용이 다릅니다.");
            Ok(())
        })
    }
}
