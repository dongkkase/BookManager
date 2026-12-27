use super::*;
use journal::Outcome;

pub(crate) struct Update {
    pub path:PathBuf,
    pub journal: PathBuf,
    pub stamp:Identity,
    pub backup:Option<PathBuf>,
    pub db_error:Option<String>,
    pub appended:bool,
    previous:Identity,
    before:Fields,
    changes:Fields,
    data:Value,
}

#[derive(Default)]
pub(crate) struct Report {
    pub saved:Vec<Update>,
    pub errors:Vec<(PathBuf,String)>,
    pub skipped:usize,
    pub blocked:bool,
}

fn record_result(link:&Shared,output:&Outcome)->Result<Value> {
    let path=&output.path;
    link.write(|tx|{
        check(path,&output.stamp)?;
        let before=record::row(tx,path)?;
        if before.is_null() {return Ok(Value::Null);}
        let mut row=json!({"path":before["path"],"mtime":output.stamp.modified_time(),"size":output.stamp.size});
        for key in LABELS.into_iter().chain(NUMBERS) {
            if LABELS.contains(&key) || output.changes.contains_key(key) {
                row[key]=json!(get(&output.fields,key));
            }
        }
        record::store(tx,&row,&before)?;
        check(path,&output.stamp)?;
        let after=record::row(tx,path)?;
        let mut changed=json!({});
        for name in row.as_object().context("저장 결과를 확인하세요.")?.keys() {
            if let Some(value)=after.get(name) {changed[name]=value.clone();}
        }
        Ok(changed)
    })
}

impl Update {
    fn from_output(link:&Shared,output:Outcome)->Self {
        let (data,db_error)=match record_result(link,&output) {
            Ok(row)=>(row,None),
            Err(error)=>(Value::Null,Some(error.to_string())),
        };
        Self{path:output.path,journal:output.journal,stamp:output.stamp,backup:output.backup,appended:output.appended,db_error,previous:output.previous,
            before:output.before,changes:output.changes,data}
    }

    pub fn sync(&self,stamp:&mut Identity,fields:&mut Fields,draft:Option<&mut Draft>)->bool {
        if &self.previous!=stamp {return false;}
        *stamp=self.stamp.clone();
        let Some(draft)=draft else {return true;};
        if draft.state.row.is_object() && let Some(changes)=self.data.as_object() {
            for (key,value) in changes {draft.state.row[key]=value.clone();}
        }
        let mut conflicts=false;
        for (&key,value) in &self.changes {
            let current=get(fields,key);
            let previous=get(&self.before,key);
            if current==previous || current==get(&draft.saved,key) {
                fields.insert(key,value.clone());
            } else if LABELS.contains(&key) {
                let list=|text:&str|text.split([',','\n','\r']).map(|v|v.trim().nfc().collect::<String>())
                    .filter(|v|!v.is_empty()).collect::<Vec<_>>();
                let before=list(previous).into_iter().collect::<HashSet<_>>();
                let after=list(value);
                let removed=before.difference(&after.iter().cloned().collect()).cloned().collect::<HashSet<_>>();
                let extra=after.into_iter().filter(|s|!before.contains(s)).collect::<Vec<_>>().join(", ");
                let changed=remove(current,&removed);
                fields.insert(key,if extra.is_empty() {changed} else {merge(&changed,&extra)});
            } else if current!=value {conflicts=true;}
            draft.saved.insert(key,value.clone());
            draft.original.insert(key,value.clone());
            draft.embedded.insert(key,value.clone());
        }
        !conflicts
    }
}

fn allowed(link:&Shared,path:&Path,root:&Path)->Result<()> {
    let name=engine::folded(path);
    ensure!(extension(path)=="cbz" && [link.0.source.as_path(),&link.0.backup,root].iter()
        .all(|p|!name.starts_with(engine::folded(p))),"앱 데이터는 태그 작업 대상이 아닙니다.");
    engine::check_parent(path)
}

impl Plan {
    pub fn apply(self,link:&Shared,root:&Path,p:&Job)->Result<Report> {
        ensure!(!self.edits.is_empty(),"변경할 파일이 없습니다.");
        let (_guard,dir)=journal::queue(root)?;
        link.verify_paths()?;
        self.scan.validate_roots(link)?;
        let config=link.0.source.join("config.json");
        let mut version=identity(&config)?;
        let mut report=Report::default();
        let total=self.len();
        for (n,edit) in self.edits.iter().enumerate() {
            let item=&self.scan.rows[edit.i];
            let path=&item.path;
            if p.stopped() {report.skipped=total-n;break;}
            let mut stop=true;
            let name=engine::label(path);
            let mut stage="저장 전 확인";
            let saved=(||->Result<Update>{
                p.mark(stage,&name,n,total);
                if !self.scan.registered.is_empty() {
                    let now=identity(&config)?;
                    if now!=version {self.scan.validate_roots(link)?;version=now;}
                }
                allowed(link,path,root)?;
                no_marker(path)?;
                let mut file=disk::open(path,false,true)?;
                #[cfg(unix)]
                file.try_lock().context("다른 작업에서 파일을 사용 중입니다.")?;
                stop=false;
                let packet=item.packet(&mut file,&edit.changes)?;
                let hash:[u8;32]=Sha256::digest(&packet.bytes).into();
                ensure!(hash==edit.hash && packet.bytes.len() as u64==edit.growth,"미리보기 결과와 달라졌습니다.");
                stop=true;
                journal::space(&dir,item,edit.growth,self.backup)?;
                ensure!(!p.stopped(),"중단");
                stage="복구 기록 준비";
                let mut j=journal::Journal::begin(&dir,item,edit,&packet,self.backup)?;
                stage=if self.backup {"백업 후 추가 저장"} else {"추가 저장"};
                p.mark(stage,&name,n,total);
                let saved=j.store(file,packet,p)?;
                p.mark("서재 갱신",&name,n+1,total);
                Ok(Update::from_output(link,saved))
            })();
            match saved {
                Ok(saved)=>report.saved.push(saved),
                Err(e)=>{
                    stop|=e.downcast_ref::<io::Error>().is_some() || p.stopped();
                    if !p.stopped() {report.errors.push((path.clone(),format!("{stage} · {e:#}")));}
                    if stop {
                        report.blocked=matches!(stage,"복구 기록 준비"|"백업 후 추가 저장"|"추가 저장")
                            && no_marker(path).is_err();
                        report.skipped=total-n-usize::from(!p.stopped());
                        break;
                    }
                }
            }
        }
        Ok(report)
    }
}

pub(crate) fn resolve(root:&Path,link:&Shared,task:&Pending,p:&Job)->Result<Report> {
    allowed(link,&task.path,root)?;
    link.verify_paths()?;
    let output=journal::recover(root,&task.id,&task.path,p)?;
    Ok(Report{saved:vec![Update::from_output(link,output)],..Report::default()})
}
