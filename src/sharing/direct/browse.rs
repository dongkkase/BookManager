use super::*;
use super::files::{Entry,Shelf,INVALID,OFFLINE};
use crate::sharing::{catalog,tags};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine as _};
use ring::hmac;
use rusqlite::Connection;

const BAD:Fault=Fault(400,"invalid_cursor");
const STALE:Fault=Fault(409,"catalog_changed");
const SIZE:usize=200;

pub(super) struct Catalog {
    key:hmac::Key,
    slots:tokio::sync::Semaphore,
    pub readers:readers::Readers,
}

impl Catalog {
    pub fn new()->Result<Self> {
        Ok(Self{key:hmac::Key::new(hmac::HMAC_SHA256,token()?.as_bytes()),
            slots:tokio::sync::Semaphore::new(4),readers:readers::Readers::default()})
    }

    pub fn sign(&self,bytes:&[u8])->String {hex(hmac::sign(&self.key,bytes).as_ref())}

    fn page(&self,scope:&str,cursor:&str,signature:&str,len:usize)->Result<(std::ops::Range<usize>,Value)> {
        let offset=if !cursor.is_empty() {
            let (payload,sig)=cursor.split_once('.').ok_or(BAD)?;
            let decode=|s:&str|URL_SAFE_NO_PAD.decode(s).map_err(|_|BAD);
            hmac::verify(&self.key,payload.as_bytes(),&decode(sig)?).map_err(|_|BAD)?;
            let v:Value=serde_json::from_slice(&decode(payload)?).map_err(|_|BAD)?;
            let n=v["offset"].as_u64().ok_or(BAD)?;
            guard!(v["scope"]==scope && v["v"]==2 && (1..=100000).contains(&n),400,"invalid_cursor");
            guard!(v["signature"]==signature && n<len as u64,409,"catalog_changed");
            n as usize
        }else{0};
        let end=(offset+SIZE).min(len);
        let mut next=Value::Null;
        if end<len {
            let payload=URL_SAFE_NO_PAD.encode(serde_json::to_vec(&json!({"scope":scope,"offset":end,"v":2,"signature":signature}))?);
            let signature=hmac::sign(&self.key,payload.as_bytes());
            next=format!("{payload}.{}",URL_SAFE_NO_PAD.encode(signature.as_ref())).into();
        }
        Ok((offset..end,next))
    }
}

pub(super) enum Target {
    Single(Box<Entry>),
    Group(Vec<catalog::Entry>),
}

fn virtual_id(server:&str,list:&str)->String {files::id(server,&format!("reading:{list}"))}

fn reading(server:&str,id:&str)->Option<&'static str> {
    catalog::LISTS.iter().find(|(key,_)|virtual_id(server,key)==id).map(|item|item.0)
}

fn member_id(item:&catalog::Entry)->String {hash(files::path_key(&item.path))[..32].to_string()}
fn join(prefix:&str,name:&str)->String {if prefix.is_empty(){name.into()}else{format!("{prefix}/{name}")}}

pub(super) fn resolve(shelf:&Shelf,db:&Connection,server:&str,id:&str,path:&str)->Result<Target> {
    guard!(files::relative(path),400,"invalid_library_path");
    let Some(list)=reading(server,id) else {
        return Ok(Target::Single(Box::new(shelf.resolve(shelf.get(id)?,path)?)));
    };
    let mut parts=path.split('/').filter(|s|!s.is_empty());
    let collection=if list=="collections" {parts.next().unwrap_or_default()}else{""};
    let (_,rows)=catalog::reading_for(db,&shelf.scope,list,collection,|p|files::kind(p).is_some()).map_err(|_|OFFLINE)?;
    let Some(key)=parts.next() else{return Ok(Target::Group(rows));};
    let item=rows.iter().find(|item|member_id(item)==key).ok_or(INVALID)?;
    let main=shelf.locate(&item.path)?;
    let mut sub=main.relative.clone();
    for name in parts {sub=join(&sub,name);}
    Ok(Target::Single(Box::new(shelf.resolve(&main.root,&sub)?)))
}

fn stamp(value:&str)->Value {if value.is_empty(){Value::Null}else{value.into()}}

fn info(entry:&Entry,id:String,rel:&str,last:&str)->Value {
    let file=entry.meta.is_file();
    let created=entry.meta.created().ok().filter(|v|*v>std::time::UNIX_EPOCH).map(catalog::date);
    json!({"id":id,"name":entry.path.file_name().unwrap_or_default().to_string_lossy(),"relativePath":rel,
        "kind":if file {"file"}else{"directory"},"size":file.then_some(entry.meta.len()),
        "format":file.then(||files::kind(&entry.path)),"createdAt":created,"lastOpenedAt":stamp(last)})
}

impl Session {
    pub(super) fn shelf(&self)->Result<Shelf> {Shelf::load(&self.link,&self.db.server_id)}
    pub(super) fn authorized(&self,device:&Device)->Result<()> {
        self.live()?;
        device.index(self.db.snapshot()?.as_ref())?;
        Ok(())
    }

    fn libraries(&self,shelf:&Shelf)->Value {
        let mut result=shelf.books.iter().map(|root|json!({"id":root.id,"name":root.name})).collect::<Vec<_>>();
        result.extend(catalog::LISTS.iter().map(|(key,name)|json!({"id":virtual_id(&self.db.server_id,key),"name":name})));
        json!({"libraries":result})
    }

    fn folder(&self,shelf:&Shelf,db:&Connection,id:&str,path:&str,cursor:&str,dir:&Entry)->Result<Value> {
        guard!(dir.meta.is_dir(),400,"invalid_library_path");
        let mut names=Vec::new();
        let mut bytes=0;
        for (i,row) in std::fs::read_dir(&dir.path).map_err(|_|STALE)?.enumerate() {
            guard!(i<100000 && bytes<=32<<20,413,"catalog_too_large");
            let row=row.map_err(|_|STALE)?;
            let Ok(name)=row.file_name().into_string() else{continue;};
            let rel=join(&dir.relative,&name);
            if !files::relative(&rel) || shelf.scope.project(&row.path()).is_err(){continue;}
            let ty=row.file_type().map_err(|_|STALE)?;
            if !(ty.is_dir() || (ty.is_file() && files::kind(&row.path()).is_some())) {continue;}
            #[cfg(windows)]
            if shelf.scope.path(&row.path()).is_err(){continue;}
            bytes+=name.len()+80;
            names.push((name,ty.is_dir()));
        }
        names.sort_by(|(a,ad),(b,bd)|bd.cmp(ad).then_with(||leaf::comic::natural(a,b)).then_with(||a.cmp(b)));
        let key=hash(format!("{id}\0{}\0{path}",dir.root.permission["approvalId"]));
        let signature=hash(serde_json::to_vec(&(&dir.rev,&names))?);
        let (range,next)=self.catalog.page(&key,cursor,&signature,names.len())?;
        let dates=catalog::dates(db,&shelf.scope)?;
        let mut entries=Vec::with_capacity(range.len());
        for (name,directory) in &names[range] {
            let rel=join(&dir.relative,name);
            let child=shelf.resolve(&dir.root,&rel).map_err(|_|STALE)?;
            guard!(child.meta.is_dir()==*directory,409,"catalog_changed");
            let read=dates.get(&child.path).map_or("",String::as_str);
            entries.push(info(&child,files::id(id,&rel),&join(path,name),read));
        }
        dir.verify(&self.shelf()?).map_err(|_|STALE)?;
        Ok(json!({"path":path,"entries":entries,"nextCursor":next}))
    }

    fn group(&self,shelf:&Shelf,id:&str,path:&str,cursor:&str,items:Vec<catalog::Entry>)->Result<Value> {
        let key=hash(format!("{id}\0{path}"));
        let mut entries=Vec::new();
        for item in items {
            if !item.collection.is_empty() && item.path.as_os_str().is_empty() {
                entries.push(json!({"id":files::id(id,&item.collection),"name":item.title,"relativePath":item.collection,
                    "kind":"directory","size":null,"format":null,"createdAt":stamp(&item.created),"lastOpenedAt":stamp(&item.read)}));
            } else if let Ok(real)=shelf.locate(&item.path) {
                let key=member_id(&item);
                entries.push(info(&real,key.clone(),&join(path,&key),&item.read));
            }
        }
        let signature=hash(serde_json::to_vec(&entries)?);
        let (range,next)=self.catalog.page(&key,cursor,&signature,entries.len())?;
        Ok(json!({"path":path,"entries":entries[range],"nextCursor":next}))
    }

    fn tag_search(&self,db:&Connection,shelf:&Shelf,id:&str,body:&Value)->Result<Value> {
        guard!(only(body,&["path","filter"]) && body["path"].is_string(),400,"invalid_tag_filter");
        guard!(reading(&self.db.server_id,id).is_none(),404,"tag_search_unavailable");
        let dir=shelf.resolve(shelf.get(id)?,string(body,"path"))?;
        guard!(dir.meta.is_dir(),400,"invalid_library_path");
        let filter=tags::Filter::parse(&body["filter"]).ok_or(Fault(400,"invalid_tag_filter"))?;
        let (mut result,matches)=tags::read(db,&shelf.scope,Some(&dir.path),&filter).map_err(|_|Fault(413,"catalog_too_large"))?;
        let mut entries=vec![];
        for item in matches {
            let Ok((_,path,_))=shelf.scope.path(&item.path) else{continue;};
            let Ok(rel)=path.strip_prefix(&dir.root.real) else{continue;};
            let rel=rel.to_string_lossy().replace(std::path::MAIN_SEPARATOR,"/");
            if let Ok(entry)=shelf.resolve(&dir.root,&rel) {
                entries.push(info(&entry,files::id(id,&rel),&rel,&item.read));
            }
        }
        result["entries"]=entries.into();
        dir.verify(&self.shelf()?)?;
        Ok(result)
    }

    pub(super) fn browse(self:&Arc<Self>,req:&Query,device:&Device,path:&str,body:&Value)->Result<Reply> {
        let method=req.method().as_str();
        if let Some((key,action))=path.strip_prefix("readers/").and_then(|p|p.split_once('/')) {
            return self.reader(req,device,key,action);
        }
        let _slot=self.catalog.slots.try_acquire().map_err(|_|Fault(429,"catalog_busy"))?;
        let shelf=self.shelf()?;
        let result=if path=="libraries" && method=="GET" {
            self.libraries(&shelf)
        }else{
            let (id,action)=path.strip_prefix("libraries/").and_then(|s|s.split_once('/')).ok_or(Fault(404,"not_found"))?;
            guard!(id.len()==32 && id.bytes().all(|b|b.is_ascii_hexdigit()),404,"not_found");
            if method=="POST" && action=="prepare" {return Ok(wire::json(200,self.prepare(device,id,body)?));}
            if let Some(rest)=action.strip_prefix("preparations/") {
                let (key,cancel)=rest.strip_suffix("/cancel").map_or((rest,false),|s|(s,true));
                guard!((cancel && method=="POST") || (!cancel && method=="GET"),404,"not_found");
                return Ok(wire::json(200,self.preparation(device,id,key,cancel)?));
            }
            let db=self.link.read()?;
            let get=|path:&str|resolve(&shelf,&db,&self.db.server_id,id,path);
            match (method,action) {
                ("GET","entries")=>{
                    let q=wire::Params::new(req).filter(|q|q.only(&["path","cursor"])).ok_or(Fault(400,"query_not_allowed"))?;
                    let (p,cursor)=(q.get("path").unwrap_or(""),q.get("cursor").unwrap_or(""));
                    match get(p)? {
                        Target::Single(dir)=>self.folder(&shelf,&db,id,p,cursor,&dir)?,
                        Target::Group(items)=>self.group(&shelf,id,p,cursor,items)?,
                    }
                }
                ("POST","tag-search")=>self.tag_search(&db,&shelf,id,body)?,
                ("POST","preview"|"read")=>{
                    guard!(only(body,&["path"]) && body["path"].is_string(),400,"invalid_library_path");
                    let rel=string(body,"path");
                    let target=get(rel)?;
                    if action=="preview" {self.preview(&db,&shelf,target,id,rel)?}
                    else {
                        let Target::Single(entry)=target else{return Err(INVALID.into());};
                        self.begin_reader(&shelf,device,*entry)?
                    }
                }
                _=>return Err(Fault(404,"not_found").into()),
            }
        };
        self.authorized(device)?;
        guard!(self.shelf()?.scope.roots==shelf.scope.roots,409,"library_unavailable");
        Ok(wire::json(200,result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_requires_same_scope_session_and_snapshot()->Result<()> {
        let c=Catalog::new()?;
        let (_,next)=c.page("here","","version",201)?;
        let cursor=next.as_str().unwrap();
        assert_eq!(c.page("here",cursor,"version",201)?.0,200..201);
        assert!(c.page("elsewhere",cursor,"version",201).is_err());
        assert!(c.page("here",cursor,"changed",201).is_err());
        assert!(Catalog::new()?.page("here",cursor,"version",201).is_err());
        assert!(c.page("here",&format!("{cursor}a"),"version",201).is_err());
        Ok(())
    }
}
