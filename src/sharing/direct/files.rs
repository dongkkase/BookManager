//! Readive IDs are derived from the spelling of the registered root, even
//! when macOS resolves the same path to a decomposed filesystem name.
use super::*;
use crate::sharing::{catalog,scope::Scope};
use std::{fs::{self,Metadata},path::{Path,PathBuf},time::{SystemTime,UNIX_EPOCH}};

pub(super) const MAX_BYTES:u64=10<<30;
pub(super) const CHANGED:Fault=Fault(409,"source_changed");
pub(super) const OFFLINE:Fault=Fault(409,"library_unavailable");
pub(super) const INVALID:Fault=Fault(400,"invalid_library_path");

pub(super) fn kind(path:&Path)->Option<String> {
    let suffix=catalog::ext(path);
    Some(match suffix.as_str() {
        "avif"|"bmp"|"gif"|"heic"|"heif"|"jfif"|"jpeg"|"jpg"|"png"|"svg"|"webp"=>"image".into(),
        "3gp"|"aac"|"amr"|"caf"|"flac"|"m4a"|"m4b"|"mp3"|"oga"|"ogg"|"opus"|"wav"|"wave"|"webm"|
        "zip"|"cbz"|"rar"|"cbr"|"7z"|"cb7"|"tar"|"cbt"|"pdf"|"epub"|"txt"|"text"|"log"|"md"=>suffix,
        _=>return None,
    })
}

pub(super) fn relative(path:&str)->bool {
    path.is_empty() || (path.encode_utf16().count()<=2048 && !path.contains(['\\',':']) &&
        !path.chars().any(char::is_control) && path.split('/').count()<=20 && path.split('/').all(|s|{
            !s.is_empty() && !s.starts_with('.') && !matches!(s,"Thumbs.db"|"__MACOSX"|"node_modules")
        }))
}

pub(super) fn path_key(path:&Path)->String {
    let text=path.to_string_lossy();
    if cfg!(windows) {text.to_lowercase()}else{text.into_owned()}
}
pub(super) fn id(key:&str,path:&str)->String {hash(format!("{key}\0{path}"))[..32].to_string()}
pub(super) fn millis(time:SystemTime)->f64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d)=>d.as_secs() as f64*1000.+d.subsec_nanos() as f64/1e6,
        Err(e)=> -e.duration().as_secs_f64()*1000.,
    }
}

#[cfg(unix)]
fn extra(_: &Path,attr:&Metadata)->Result<(u64,u64,f64)> {
    use std::os::unix::fs::MetadataExt;
    Ok((attr.dev(),attr.ino(),attr.ctime() as f64*1000.+attr.ctime_nsec() as f64/1e6))
}

#[cfg(windows)]
fn extra(path:&Path,_:&Metadata)->Result<(u64,u64,f64)> {
    use std::os::windows::{fs::OpenOptionsExt,io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{FILE_BASIC_INFO,FILE_FLAG_BACKUP_SEMANTICS,FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES,FileBasicInfo,GetFileInformationByHandleEx};
    let f=fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let info=winapi_util::file::information(&f)?;
    let mut stamp=FILE_BASIC_INFO::default();
    // SAFETY: f stays open and the output buffer has exactly the requested size.
    let ok=unsafe {GetFileInformationByHandleEx(f.as_raw_handle(),FileBasicInfo,
        (&raw mut stamp).cast(),std::mem::size_of::<FILE_BASIC_INFO>() as u32)};
    if ok==0 {return Err(std::io::Error::last_os_error().into());}
    Ok((info.volume_serial_number(),info.file_index(),(stamp.ChangeTime-116444736000000000) as f64/10000.))
}

pub(super) fn revision(path:&Path,attr:&Metadata)->Result<Value> {
    let (dev,ino,changed)=extra(path,attr)?;
    let birth=attr.created().map(millis).unwrap_or(0.);
    Ok(json!({"dev":dev,"ino":ino,"size":attr.len(),"mtimeMs":millis(attr.modified()?),"ctimeMs":changed,"birthtimeMs":birth}))
}

pub(super) fn matches(before:&Value,current:&Value)->bool {
    before.as_object().is_some_and(|values|!values.is_empty() && values.iter().all(|(k,v)|{
        current.get(k).is_some_and(|other|v==other || (v.is_number() && v.as_f64()==other.as_f64()))
    }))
}

pub(super) fn parent_chain(path:&Path)->bool {
    path.ancestors().all(|p|p.symlink_metadata().is_ok_and(|meta|{
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes()&0x400!=0 {return false;}
        }
        meta.is_dir() && !meta.is_symlink()
    }))
}

#[derive(Clone)]
pub(super) struct Root {
    pub id:String,
    pub name:String,
    pub real:PathBuf,
    pub permission:Value,
}

pub(super) struct Shelf {
    pub scope:Scope,
    pub books:Vec<Root>,
}

#[derive(Clone)]
pub(super) struct Entry {
    pub root:Root,
    pub path:PathBuf,
    pub relative:String,
    pub meta:Metadata,
    pub rev:Value,
}

impl Entry {
    pub fn verify(&self,shelf:&Shelf)->Result<()> {
        shelf.validate(&self.root.permission)?;
        let after=shelf.resolve(&self.root,&self.relative)?;
        guard!(after.rev==self.rev && after.path==self.path,409,"source_changed");
        Ok(())
    }
    pub fn open(&self,shelf:&Shelf)->Result<fs::File> {
        guard!(self.meta.is_file(),400,"invalid_library_path");
        let (path,file)=shelf.scope.open(&self.path).map_err(|_|CHANGED)?;
        guard!(path==self.path && revision(&path,&file.metadata()?)?==self.rev,409,"source_changed");
        Ok(file)
    }
}

impl Shelf {
    pub fn load(link:&Shared,server_id:&str)->Result<Self> {
        let (mut scope,paths)=link.readive_folders()?;
        let mut books=Vec::new();
        for path in paths {
            if !parent_chain(&path) {continue;}
            let Ok((index,real,meta))=scope.path(&path) else{continue;};
            if !meta.is_dir() || scope.roots[index].path!=real || books.iter().any(|r:&Root|r.real==real) {continue;}
            let Ok((dev,ino,_))=extra(&real,&meta) else{continue;};
            let identity=json!({"dev":dev,"ino":ino,"birthtimeMs":meta.created().map(millis).unwrap_or(0.)});
            let id=id(server_id,&path_key(&path));
            let approval=hash(serde_json::to_vec(&json!({"libraryId":id,"identity":identity}))?)[..32].to_owned();
            let permission=json!({"libraryId":id,"rootPath":path,"approvalId":approval,"identity":identity});
            let name=scope.roots[index].name.chars().take(255).collect();
            books.push(Root{id,name,real,permission});
        }
        scope.roots.retain(|root|books.iter().any(|b|b.real==root.path));
        Ok(Self{scope,books})
    }

    pub fn get(&self,id:&str)->Result<&Root> {
        self.books.iter().find(|b|b.id==id).ok_or_else(||OFFLINE.into())
    }
    pub fn validate(&self,value:&Value)->Result<()> {
        if let Some(sources)=value["sourceScopes"].as_array() {
            guard!(!sources.is_empty() && sources.len()<=500,409,"library_unavailable");
            for root in sources {self.validate_single(root)?;}
            return Ok(());
        }
        self.validate_single(value)
    }

    fn validate_single(&self,value:&Value)->Result<()> {
        let root=self.get(string(value,"libraryId"))?;
        guard!(value["rootPath"]==root.permission["rootPath"] && matches(&value["identity"],&root.permission["identity"]),409,"library_unavailable");
        Ok(())
    }

    pub fn resolve(&self,root:&Root,rel:&str)->Result<Entry> {
        guard!(relative(rel),400,"invalid_library_path");
        let (_,path,meta)=self.scope.path(&root.real.join(rel)).map_err(|_|CHANGED)?;
        guard!(path.starts_with(&root.real) && (meta.is_dir() || kind(&path).is_some()),400,"invalid_library_path");
        let rev=revision(&path,&meta).map_err(|_|CHANGED)?;
        Ok(Entry{root:root.clone(),path,relative:rel.to_owned(),meta,rev})
    }

    pub fn locate(&self,path:&Path)->Result<Entry> {
        let (_,p,_)=self.scope.path(path).map_err(|_|OFFLINE)?;
        let root=self.books.iter().find(|r|p.starts_with(&r.real)).ok_or(OFFLINE)?;
        let relative=p.strip_prefix(&root.real)?.to_str().ok_or(INVALID)?.replace(std::path::MAIN_SEPARATOR,"/");
        self.resolve(root,&relative)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_names_and_asset_kinds_respect_readive_scope() {
        assert!(relative("") && relative("한글 서재/Book 10.epub"));
        for path in ["..","/file.pdf","A/../b.pdf","c:\\Book.pdf","A:book.pdf","x//y","a/.cache","node_modules/a",
            "__MACOSX/foo","a/Thumbs.db","foo/","A/\n.txt"] {
            assert!(!relative(path));
        }
        assert!(!relative(&format!("{}q","a/".repeat(20))));
        for (name,fmt) in [("art.JFIF","image"),("part.m4b","m4b"),("book.MD","md"),("folder.cb7","cb7")] {
            assert_eq!(kind(Path::new(name)).as_deref(),Some(fmt));
        }
        assert_eq!(kind(Path::new("book.sqlite")),None);
    }
}
