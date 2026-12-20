use super::*;
use crate::sharing::scope::Scope;
use std::{collections::HashSet,fs,io::Read,path::{Path,PathBuf}};

#[derive(Default,Clone,Copy,serde::Serialize,Debug,PartialEq)]
#[serde(rename_all="camelCase")]
pub(crate) struct Summary {
    pub files:usize,
    pub folders:usize,
    pub bytes:u64,
    pub metadata_bytes:u64,
    pub cover_bytes:u64,
    pub skipped:usize,
}
impl Summary {
    pub fn large(self)->bool {self.files>100 || self.folders>30 || self.bytes>2<<30}
    pub fn blocked(self)->bool {self.files>1000 || self.folders>300 || self.bytes>files::MAX_BYTES}
    fn count(&mut self,item:&Item) {
        if item.skip.is_some(){self.skipped+=1;return;}
        if item.folder {self.folders+=1;return;}
        self.files+=1;
        self.metadata_bytes+=item.meta_len;
        self.cover_bytes+=item.cover_len;
        self.bytes=self.bytes.saturating_add(item.total());
    }
}

pub(crate) struct Item {
    pub name:String,
    pub relative:String,
    pub parent:Option<usize>,
    pub folder:bool,
    pub skip:Option<&'static str>,
    pub(super) id:String,
    pub(super) source:PathBuf,
    pub(super) file:Value,
    pub(super) cover:Value,
    pub(super) meta:Value,
    pub(super) meta_hash:Value,
    pub(super) rev:Value,
    size:u64,
    meta_len:u64,
    cover_len:u64,
}

impl Item {
    pub fn total(&self)->u64 {self.size.saturating_add(self.meta_len+self.cover_len)}
}

pub(crate) struct Plan {
    pub items:Vec<Item>,
    pub blocked:bool,
    pub(super) at:i64,
    pub(super) id:String,
    pub(super) version:u8,
    pub(super) title:String,
    pub(super) scope:Value,
}

impl Plan {
    pub fn selected(&self,excluded:&HashSet<usize>)->(Vec<bool>,Summary) {
        let mut flags=Vec::with_capacity(self.items.len());
        let mut summary=Summary::default();
        for (index,item) in self.items.iter().enumerate() {
            let included=!excluded.contains(&index) && item.parent.is_none_or(|p|flags[p]);
            if included {summary.count(item);}
            flags.push(included && item.skip.is_none());
        }
        (flags,summary)
    }
}

fn tag(meta:&Value,key:&str)->Value {meta.get(key).cloned().unwrap_or_default()}

pub(in crate::sharing::direct) fn file_key(rev:&Value)->Value {
    json!({"dev":tag(rev,"dev"),"ino":tag(rev,"ino"),"mtimeMs":tag(rev,"mtimeMs"),
        "ctimeMs":tag(rev,"ctimeMs"),"size":tag(rev,"size")})
}

pub(in crate::sharing::direct) fn digest(file:&mut fs::File,expected:u64,check:&dyn Fn()->Result<()>)->Result<String> {
    let mut h=Sha256::new();
    let mut total=0;
    let mut buffer=vec![0;256<<10];
    loop {
        check()?;
        let n=file.read(&mut buffer)?;
        if n==0 {break;}
        total+=n as u64;
        guard!(total<=expected,409,"source_changed");
        h.update(&buffer[..n]);
    }
    guard!(total==expected,409,"source_changed");
    Ok(hex(&h.finalize()))
}

pub(in crate::sharing::direct) fn open(link:&Shared,shelf:Option<&files::Shelf>,asset:&Value)->Result<fs::File> {
    let path=Path::new(string(asset,"sourcePath"));
    let (real,file)=if asset["kind"]=="cover" {
        link.readive_thumbnail(path).map_err(|_|files::CHANGED)?
    }else if let Some(shelf)=shelf {
        shelf.scope.open(path).map_err(|_|files::CHANGED)?
    }else{
        let parent=path.parent().ok_or(files::CHANGED)?;
        guard!(files::parent_chain(parent),409,"source_changed");
        link.transfer_scope(&[parent.to_path_buf()])?.open(path).map_err(|_|files::CHANGED)?
    };
    let meta=file.metadata()?;
    guard!(meta.len()<=files::MAX_BYTES && asset["size"]==meta.len() &&
        files::matches(&asset["identity"],&files::revision(&real,&meta)?),409,"source_changed");
    Ok(file)
}

struct Scanner<'a> {
    link:&'a Shared,
    allow:&'a Scope,
    check:&'a dyn Fn()->Result<()>,
    result:Plan,
    summary:Summary,
}

impl Scanner<'_> {
    fn asset(&self,item:&str,path:&Path,cover:bool,defer:bool)->Result<Value> {
        let (real,mut handle)=if cover {self.link.readive_thumbnail(path)?}else{self.allow.open(path)?};
        let before=handle.metadata()?;
        let rev=file_key(&files::revision(&real,&before)?);
        let size=before.len();
        guard!(size<=if cover {16<<20}else{files::MAX_BYTES},413,"transfer_hard_limit");
        let mime=if cover {
            use std::io::Seek;
            let mut signature=[0;32];
            let n=handle.read(&mut signature)?;
            let kind=image::guess_format(&signature[..n]).map_err(|_|Fault(400,"invalid_cover"))?;
            guard!(matches!(kind,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::Gif|
                image::ImageFormat::WebP|image::ImageFormat::Bmp),400,"invalid_cover");
            handle.rewind()?;
            kind.to_mime_type()
        }else{"application/octet-stream"};
        let sha=if defer {None}else{Some(digest(&mut handle,size,self.check)?)};
        guard!(files::matches(&rev,&files::revision(&real,&handle.metadata()?)?) &&
            files::matches(&rev,&files::revision(&real,&real.symlink_metadata()?)?),409,"source_changed");
        Ok(json!({"id":uuid(),"entryId":item,"sourcePath":real,"size":size,"identity":rev,"sha256":sha,
            "kind":if cover {"cover"}else{"file"},"mimeType":mime}))
    }

    fn visit(&mut self,path:&Path,parent:Option<usize>,depth:usize)->Result<()> {
        (self.check)()?;
        guard!(self.result.items.len()<10000 && depth<=20,413,"scan_hard_limit");
        let name=path.file_name().and_then(|n|n.to_str()).ok_or(files::INVALID)?.to_owned();
        let relative=parent.map_or_else(||name.clone(),|p|format!("{}/{name}",self.result.items[p].relative));
        guard!(relative.encode_utf16().count()<=2048 && !name.contains([':', '\\']) && !name.chars().any(char::is_control),400,"invalid_relative_path");
        let stat=path.symlink_metadata().map_err(|_|files::CHANGED)?;
        let directory=stat.is_dir();
        let mut item=Item{name,relative,parent,folder:directory,id:uuid(),source:path.into(),skip:None,
            meta_len:0,cover_len:0,size:0,file:Value::Null,cover:Value::Null,meta:Value::Null,meta_hash:Value::Null,rev:Value::Null};
        if stat.is_symlink() || !(stat.is_file() || directory) {item.skip=Some("링크 또는 특수 파일");}
        else if item.name.starts_with('.') || matches!(item.name.as_str(),"Thumbs.db"|"__MACOSX"|"node_modules") ||
            self.allow.project(path).is_err() {item.skip=Some("공유에서 제외된 항목");}
        else if !directory && files::kind(path).is_none() {item.skip=Some("지원하지 않는 형식");}
        else {
            let (_,real,meta)=self.allow.path(path).map_err(|_|files::CHANGED)?;
            item.source=real;
            item.rev=files::revision(&item.source,&meta)?;
            if !directory {
                item.size=meta.len();
                guard!(self.summary.files<1000 && self.summary.bytes.saturating_add(item.size)<=files::MAX_BYTES,413,"transfer_hard_limit");
                let text=files::kind(path).as_deref()==Some("txt");
                item.file=self.asset(&item.id,&item.source,false,self.result.version==2 && !text)?;
                guard!(files::matches(&item.file["identity"],&item.rev),409,"source_changed");
                if text && let Some((data,cover))=self.link.readive_text_info(string(&item.file,"sha256"))? {
                    let bytes=serde_json::to_vec(&data)?;
                    guard!(bytes.len()<=256*1024,413,"metadata_too_large");
                    item.meta_hash=hash(&bytes).into();
                    item.meta_len=bytes.len() as u64;
                    item.meta=data;
                    if !cover.as_os_str().is_empty() {
                        item.cover=self.asset(&item.id,&cover,true,false)?;
                        item.cover_len=item.cover["size"].as_u64().unwrap_or_default();
                    }
                }
            }
        }
        self.summary.count(&item);
        let inspect=directory && item.skip.is_none();
        let index=self.result.items.len();
        self.result.items.push(item);
        guard!(!self.summary.blocked(),413,"transfer_hard_limit");
        if inspect {
            let mut children=Vec::new();
            for child in fs::read_dir(path)? {
                (self.check)()?;
                guard!(self.result.items.len()+children.len()<10000,413,"scan_hard_limit");
                let child=child?;
                let name=child.file_name().into_string().map_err(|_|files::INVALID)?;
                if !matches!(name.as_str(),".DS_Store"|"Thumbs.db"|"__MACOSX"|".git"|"node_modules") {children.push(name);}
            }
            children.sort_by(|a,b|leaf::comic::natural(a,b));
            for name in children {self.visit(&path.join(name),Some(index),depth+1)?;}
            let item=&self.result.items[index];
            guard!(item.rev==files::revision(&item.source,&item.source.symlink_metadata()?)?,409,"source_changed");
        }
        Ok(())
    }
}

pub(super) fn scan(link:&Shared,paths:Vec<PathBuf>,mobile:Option<(&files::Shelf,Value)>,version:u8,
    check:&dyn Fn()->Result<()>)->Result<Plan> {
    guard!(!paths.is_empty() && paths.len()<=1300,400,"invalid_roots");
    let mut unique=Vec::new();
    for path in paths {
        guard!(path.is_absolute() && !path.components().any(|c|matches!(c,std::path::Component::ParentDir)),400,"invalid_roots");
        if !unique.contains(&path) {unique.push(path);}
    }
    let paths=unique.iter().filter(|p|!unique.iter().any(|q|q!=*p && p.starts_with(q))).collect::<Vec<_>>();
    let mut names=HashSet::new();
    let mut labels=Vec::new();
    let mut roots=Vec::new();
    for path in &paths {
        let label=path.file_name().and_then(|s|s.to_str()).ok_or(files::INVALID)?;
        guard!(names.insert(label.to_lowercase()),409,"duplicate_root_name");
        labels.push(label);
        let parent=path.parent().ok_or(files::INVALID)?;
        guard!(files::parent_chain(parent),409,"source_changed");
        let base=if path.symlink_metadata()?.is_dir(){path.as_path()}else{parent};
        if !roots.iter().any(|root|root==base){roots.push(base.to_path_buf());}
    }
    let desktop;
    let (allow,scope)=if let Some((shelf,scope))=mobile {(&shelf.scope,scope)}else{
        desktop=link.transfer_scope(&roots)?;
        (&desktop,Value::Null)
    };
    let result=Plan{items:Vec::new(),blocked:false,at:now(),id:uuid(),version,title:labels.join(", ").chars().take(200).collect(),scope};
    let mut scanner=Scanner{allow,link,check,result,summary:Summary::default()};
    for path in paths {
        if let Err(error)=scanner.visit(path,None,0) {
            if matches!(error.downcast_ref::<Fault>(),Some(Fault(413,"scan_hard_limit"|"transfer_hard_limit"))) {
                scanner.result.blocked=true;
                break;
            }
            return Err(error);
        }
    }
    (scanner.check)()?;
    Ok(scanner.result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_include_exact_limits_and_additional_assets() {
        let mut s=Summary{files:100,folders:30,bytes:2<<30,..Default::default()};
        assert!(!s.large() && !s.blocked());
        for next in [Summary{files:101,..s},Summary{folders:31,..s},Summary{bytes:(2<<30)+1,..s}] {
            assert!(next.large() && !next.blocked());
        }
        s=Summary{files:1000,folders:300,bytes:10<<30,..Default::default()};
        assert!(s.large() && !s.blocked());
        for next in [Summary{files:1001,..s},Summary{folders:301,..s},Summary{bytes:(10<<30)+1,..s}] {
            assert!(next.blocked());
        }
        let item=Item{name:"TXT".into(),relative:"TXT".into(),parent:None,folder:false,skip:None,id:uuid(),source:PathBuf::new(),
            file:Value::Null,cover:Value::Null,meta:Value::Null,meta_hash:Value::Null,rev:Value::Null,size:10,cover_len:41,meta_len:12};
        let mut summary=Summary::default();
        summary.count(&item);
        assert_eq!((summary.files,summary.bytes,summary.metadata_bytes,summary.cover_bytes),(1,63,12,41));
    }
}
