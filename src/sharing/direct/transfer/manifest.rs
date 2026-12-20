use super::*;
use std::{collections::HashSet,path::Path};
use rusqlite::{Connection,OptionalExtension};

fn as_json(row:&rusqlite::Row<'_>,index:usize)->Value {
    use rusqlite::types::ValueRef;
    match row.get_ref(index) {
        Ok(ValueRef::Integer(i))=>json!(i),
        Ok(ValueRef::Real(f)) if f.fract()==0.=>json!(f as i64),
        Ok(ValueRef::Real(f))=>json!(f),
        Ok(ValueRef::Text(s))=>json!(String::from_utf8_lossy(s)),
        _=>Value::Null,
    }
}

fn baseline(db:&Connection,path:&Path)->Result<Option<Value>> {
    let key=crate::shared::file_key(db,path)?.unwrap_or_else(||path.to_string_lossy().into_owned());
    Ok(db.query_row("SELECT revision,page_index,scroll_percent,position_seconds,status FROM reading_states WHERE file_path=?1",
        [key],|row|{
            let signal=Value::Array((1..5).map(|n|as_json(row,n)).collect());
            Ok(json!({"revision":as_json(row,0),"signature":signal.to_string()}))
        }).optional()?)
}

pub(in crate::sharing::direct) fn register(db:&Connection,state:&mut Value,asset:&Value,fmt:&str,device:&Device)->Result<Value> {
    let hash=string(asset,"sha256");
    guard!(hash.len()==64 && hash.bytes().all(|c|c.is_ascii_hexdigit()),409,"file_not_ready");
    let path=Path::new(string(asset,"sourcePath"));
    let source=files::path_key(path);
    for name in ["pathContentHashes","items"] {
        if state[name].is_null(){state[name]=json!({});}
        ensure!(state[name].is_object(),"기존 전송 기록을 확인하세요.");
    }
    let prior=state["pathContentHashes"][&source].as_str().or_else(||{
        state["items"].as_object()?.values().find(|v|{
            files::path_key(Path::new(string(v,"sourcePath")))==source
        })?.get("contentHash")?.as_str()
    });
    let changed=prior.is_some_and(|old|old!=hash);
    state["pathContentHashes"][&source]=hash.into();
    let item=&mut state["items"][hash];
    if item.is_null(){*item=json!({"itemId":uuid(),"contentHash":hash,"deviceIds":[]});}
    ensure!(item["itemId"].is_string() && item["contentHash"]==hash,"기존 책 연결을 확인하세요.");
    if changed {
        if let Some(base)=baseline(db,path)? {item["localReadingBaseline"]=base;}
        else if let Some(map)=item.as_object_mut(){map.remove("localReadingBaseline");}
    }
    let format=match fmt {
        "zip"|"cbz"|"rar"|"cbr"|"7z"|"cb7"|"tar"|"cbt"=>"comic",
        "txt"|"text"|"log"|"md"=>"text",
        "epub"|"pdf"|"image"=>fmt,
        _=>"audio"
    };
    item["sourcePath"]=asset["sourcePath"].clone();
    item["identity"]=asset["identity"].clone();
    item["format"]=format.into();
    let devices=item["deviceIds"].as_array_mut().context("책 접근 권한을 확인하세요.")?;
    if !devices.iter().any(|id|id==&device.id) {devices.push(device.id.clone().into());}
    Ok(item["itemId"].clone())
}

impl Session {
    pub(in crate::sharing::direct) fn permission(&self,scope:&Value)->Result<Option<files::Shelf>> {
        if scope.is_null(){return Ok(None);}
        let shelf=self.shelf()?;
        shelf.validate(scope)?;
        Ok(Some(shelf))
    }

    pub(super) fn enqueue(&self,plan:&Plan,device:&Device,excluded:&HashSet<usize>,destination:&Value,
        confirm:bool,check:&dyn Fn()->Result<()>)->Result<Value> {
        guard!((0..=1800000).contains(&(now()-plan.at)),409,"snapshot_expired");
        guard!(!plan.blocked,413,"transfer_hard_limit");
        guard!(excluded.iter().all(|i|*i<plan.items.len()),400,"invalid_exclusions");
        let (selected,mut summary)=plan.selected(excluded);
        guard!(summary.files>0 || (!plan.scope.is_null() && summary.folders>0),400,"empty_transfer");
        guard!(!summary.blocked() && (!summary.large() || confirm),409,"large_confirmation_required");
        summary.skipped=0;
        self.authorized(device)?;
        let shelf=self.permission(&plan.scope)?;
        for (index,item) in plan.items.iter().enumerate() {
            if !selected[index]{continue;}
            check()?;
            if item.folder {
                let meta=item.source.symlink_metadata()?;
                guard!(meta.is_dir() && files::revision(&item.source,&meta)?==item.rev,409,"source_changed");
            }else{
                for asset in [&item.file,&item.cover].into_iter().filter(|asset|asset.is_object()) {
                    plan::open(&self.link,shelf.as_ref(),asset)?;
                }
                if !item.meta.is_null() {
                    let record=self.link.readive_text_info(string(&item.file,"sha256"))?;
                    guard!(record.is_some_and(|(v,p)|v==item.meta && p==Path::new(string(&item.cover,"sourcePath"))),409,"source_changed");
                }
            }
        }
        let db=self.link.read()?;
        let job=self.db.edit(|state|{
            check()?;
            self.live()?;
            device.index(state)?;
            if state["entryIds"].is_null(){state["entryIds"]=json!({});}
            ensure!(state["entryIds"].is_object(),"기존 전송 기록을 확인하세요.");
            let (mut names,mut assets,mut mapping)=(vec![String::new();plan.items.len()],json!({}),json!({}));
            let (mut directories,mut files)=(Vec::new(),Vec::new());
            let mut total=0;
            for (index,item) in plan.items.iter().enumerate() {
                if !selected[index]{continue;}
                check()?;
                let key=files::path_key(&item.source);
                let stable=&mut state["entryIds"][key];
                if stable.is_null(){*stable=uuid().into();}
                let id=stable.as_str().context("기존 전송 항목을 확인하세요.")?.to_owned();
                names[index]=id.clone();
                let mut node=json!({"id":id,"parentId":item.parent.map(|i|&names[i]),"name":item.name,"relativePath":item.relative});
                if item.folder {directories.push(node);continue;}
                let fmt=files::kind(&item.source).ok_or(files::INVALID)?;
                let asset=&item.file;
                let cover=&item.cover;
                node["itemId"]=if asset["sha256"].is_string(){register(&db,state,asset,&fmt,device)?}
                else{
                    node["sourceVersion"]=hash(serde_json::to_vec(&asset["identity"])?).into();
                    Value::Null
                };
                node["size"]=asset["size"].clone();
                node["sha256"]=asset["sha256"].clone();
                node["format"]=fmt.into();
                node["metadata"]=item.meta.clone();
                node["metadataHash"]=item.meta_hash.clone();
                node["cover"]=if cover.is_null(){Value::Null}else{
                    json!({"size":cover["size"],"sha256":cover["sha256"],"mimeType":cover["mimeType"]})
                };
                total+=serde_json::to_vec(&node)?.len();
                guard!(total<=8<<20,413,"manifest_too_large");
                for value in [asset,cover].into_iter().filter(|v|v.is_object()) {
                    assets[string(value,"id")]=value.clone();
                }
                mapping[&id]=json!({"file":asset["id"],"cover":cover["id"]});
                files.push(node);
            }
            let mut manifest=json!({"version":plan.version,"directories":directories,"files":files,"totalBytes":summary.bytes});
            let fingerprint=hash(serde_json::to_vec(&(&device.id,destination,&plan.scope["approvalId"],&manifest))?);
            manifest["id"]=plan.id.clone().into();
            guard!(serde_json::to_vec(&manifest)?.len()<=8<<20,413,"manifest_too_large");
            let jobs=state["jobs"].as_array_mut().context("기존 작업을 확인하세요.")?;
            let live=|v:&Value|matches!(string(v,"state"),"queued"|"accepted");
            if let Some(queued)=jobs.iter().find(|j|j["fingerprint"]==fingerprint && live(j)) {
                let mut result=devices::public_job(queued);
                result["duplicate"]=true.into();
                return Ok(result);
            }
            guard!(jobs.iter().filter(|j|live(j)).count()<20,409,"too_many_jobs");
            while jobs.len()>=100 {
                let old=jobs.iter().position(|j|matches!(string(j,"state"),"cancelled"|"completed")).ok_or(Fault(409,"too_many_jobs"))?;
                jobs.remove(old);
            }
            let mut job=json!({"id":uuid(),"deviceId":device.id,"title":plan.title,"state":"queued","createdAt":iso(now()),
                "manifest":manifest,"assets":assets,"summary":summary,"fileAssets":mapping,
                "completedFileIds":[],"fingerprint":fingerprint,"destination":destination});
            if !plan.scope.is_null(){job["libraryScope"]=plan.scope.clone();}
            check()?;
            self.live()?;
            self.permission(&plan.scope)?;
            let result=devices::public_job(&job);
            jobs.push(job);
            Ok(result)
        })?;
        let _=self.events.try_send("전송할 책을 준비했습니다.");
        Ok(job)
    }
}
