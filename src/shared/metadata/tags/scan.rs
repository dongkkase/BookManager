use super::*;
use rayon::prelude::*;

fn exclude(name:&std::ffi::OsStr)->bool {
    name.to_str().is_none_or(|s|s.starts_with('.') || s.eq_ignore_ascii_case("bak"))
}

pub(crate) fn direct(path:&Path)->bool {
    if !path.is_absolute() || path.iter().any(exclude) || engine::check_parent(path).is_err() {return false;}
    path.symlink_metadata().is_ok_and(|m|m.is_dir() || m.is_file() && extension(path)=="cbz")
}

fn registrations(link:&Shared,paths:&[PathBuf])->Result<Vec<(PathBuf,PathBuf)>> {
    let libraries=link.registrations()?.into_iter().map(|r|snapshot::key(&r.path)).collect::<HashSet<_>>();
    paths.iter().map(|path|{
        ensure!(libraries.contains(&snapshot::key(path)),"선택한 라이브러리가 등록 목록에서 바뀌었습니다.");
        let target=path.canonicalize()?;
        ensure!(target.is_dir(),"등록한 라이브러리 폴더를 찾을 수 없습니다.");
        Ok((path.clone(),target))
    }).collect()
}

impl Scan {
    pub(super) fn validate_roots(&self,link:&Shared)->Result<()> {
        if self.registered.is_empty() {return Ok(());}
        let selected=self.registered.iter().map(|v|v.0.clone()).collect::<Vec<_>>();
        ensure!(self.registered==registrations(link,&selected)?,"검사 후 라이브러리 폴더가 바뀌었습니다.");
        Ok(())
    }

    pub fn read(link:Option<&Shared>,paths:&[PathBuf],library:bool,add:bool,p:&Job)->Result<Arc<Self>> {
        ensure!(!paths.is_empty() && paths.len()<=100_000,"검사할 폴더·파일을 1~100,000개 선택하세요.");
        let registered=if library {
            registrations(link.context("공유 DB를 연결하세요.")?,paths)?
        } else {Vec::new()};
        let mut errors=Vec::new();
        let mut queue=if library {registered.iter().map(|v|v.1.clone()).collect()} else {
            paths.iter().filter(|path|{
                if direct(path) {return true;}
                errors.push(((*path).clone(),"숨김·백업·링크 또는 지원하지 않는 경로입니다.".to_owned()));
                false
            }).cloned().collect::<Vec<_>>()
        };
        let mut files=Vec::new();
        let mut seen=HashSet::new();
        let mut dirs=0;
        while let Some(path)=queue.pop() {
            ensure!(!p.stopped(),"중단");
            if !seen.insert(path.clone()) {continue;}
            let metadata=match path.symlink_metadata() {
                Ok(m)=>m,
                Err(e)=>{errors.push((path,e.to_string()));continue;}
            };
            if metadata.is_file() && extension(&path)=="cbz" {
                files.push(path);
            } else if metadata.is_dir() {
                dirs+=1;
                if dirs%16==1 {p.mark("대상 찾기",&engine::label(&path),dirs,0);}
                let visit=||->Result<fs::ReadDir>{
                    engine::check_parent(&path.join("entry"))?;
                    Ok(path.read_dir()?)
                };
                let children=match visit() {Ok(rows)=>rows,Err(e)=>{errors.push((path,e.to_string()));continue;}};
                for child in children {
                    ensure!(!p.stopped(),"중단");
                    match child {
                        Ok(item) if !exclude(&item.file_name())=>{
                            match item.file_type() {
                                Ok(t) if t.is_dir() || t.is_file() && extension(&item.path())=="cbz"=>queue.push(item.path()),
                                Err(e)=>errors.push((item.path(),e.to_string())),
                                _=>{}
                            }
                        }
                        Err(e)=>errors.push((path.clone(),e.to_string())),
                        _=>{}
                    }
                    ensure!(seen.len()+queue.len()+errors.len()<=500_000,"대상 폴더를 나누어 검사하세요.");
                }
            }
        }
        files.sort_unstable_by(|a,b|leaf::comic::natural(&a.to_string_lossy(),&b.to_string_lossy()));
        let pool=rayon::ThreadPoolBuilder::new().num_threads(2).build()?;
        let mut rows=Vec::new();
        let mut unique=HashSet::new();
        let mut missing=0;
        let mut bytes=0usize;
        for (i,batch) in files.chunks(32).enumerate() {
            ensure!(!p.stopped(),"중단");
            p.mark("CBZ 정보 검사",&engine::label(&batch[0]),i*32,files.len());
            let inspected=pool.install(||batch.par_iter().map(|path|{
                ensure!(!p.stopped(),"중단");
                Item::load(path,add)
            }).collect::<Vec<_>>());
            for (result,path) in inspected.into_iter().zip(batch) {
                match result {
                    Ok(Some(row)) if unique.insert(row.stamp.id)=>{
                        bytes+=row.fields.values().map(String::len).sum::<usize>();
                        ensure!(bytes<=256<<20,"태그 정보가 너무 많습니다. 대상을 나누어 검사하세요.");
                        rows.push(row);
                    }
                    Ok(Some(_))=>{}
                    Ok(None)=>missing+=1,
                    Err(e)=>errors.push((path.clone(),e.to_string())),
                }
            }
        }
        ensure!(!p.stopped(),"중단");
        let labels=selection::summarize(rows.iter().map(|r|&r.fields));
        Ok(Arc::new(Self{add,labels,registered,errors,found:files.len(),missing,rows}))
    }
}
