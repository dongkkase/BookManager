//! All protocols resolve paths through the roots selected at startup. An
//! unregistered root cannot come back into scope via a stale URL or a link.
use anyhow::{Context,Result,ensure};
use serde_json::Value;
use std::{collections::{HashMap,HashSet},fs::{File,Metadata},path::{Component,Path,PathBuf}};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,PartialEq,Eq)]
pub(crate) struct Root {
    pub path:PathBuf,
    pub source:PathBuf,
    pub name:String,
    pub group:String,
    pub share:String,
}

#[derive(Clone)]
pub(crate) struct Scope {
    pub roots:Vec<Root>,
    private:Vec<PathBuf>,
}

fn stored(path:&Path)->PathBuf {
    #[cfg(target_os="macos")]
    if let Some(s)=path.to_str() {return PathBuf::from(s.nfd().collect::<String>());}
    path.to_owned()
}

fn allowed_name(name:&str)->bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['\\','/','\0'])
        && !name.chars().any(char::is_control)
        && (!cfg!(windows) || (!name.contains(':') && !name.ends_with([' ','.'])))
}

fn regular(attrs:&Metadata)->bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if attrs.file_attributes()&0x400!=0 {return false;}
    }
    !attrs.is_symlink() && (attrs.is_file() || attrs.is_dir())
}

fn key(s:&str)->String {
    s.trim_end_matches(['\\','/']).nfd().collect::<String>().to_lowercase()
}

fn entry(v:&Value)->Option<&str> {
    v.as_str().or_else(||v["path"].as_str()).map(str::trim).filter(|s|!s.is_empty())
}

impl Scope {
    pub(crate) fn new(value:&Value,private:&[PathBuf])->Self {
        let values=|name:&str|value[name].as_array().into_iter().flatten();
        let mut names=HashMap::<String,(String,String)>::new();
        let paths=values("libraries").chain(values("dup_check_folders")).collect::<Vec<_>>();
        for v in values("library_entries").chain(paths.iter().copied()) {
            let Some(p)=entry(v) else {continue;};
            let (alias,group)=names.entry(key(p)).or_default();
            for (target,name) in [(alias,"alias"),(group,"group")] {
                if target.is_empty() {*target=v[name].as_str().unwrap_or("").trim().chars().take(512).collect();}
            }
        }
        let source=if paths.is_empty() && !value["libraries"].is_array() && !value["dup_check_folders"].is_array() {values("library_entries").collect()}else{paths};
        let private=private.iter().map(|p|stored(&p.canonicalize().unwrap_or_else(|_|p.clone()))).collect::<Vec<_>>();
        let mut seen=HashSet::new();
        let mut shares=HashSet::new();
        let mut roots=Vec::new();
        for name in source.into_iter().filter_map(entry) {
            let dir=Path::new(name);
            if !dir.is_absolute() || !dir.symlink_metadata().is_ok_and(|m|m.is_dir() && regular(&m)) {continue;}
            let Ok(path)=dir.canonicalize() else {continue;};
            let path=stored(&path);
            if path.parent().is_none() || private.iter().any(|p|path.starts_with(p)) || !seen.insert(path.clone()) {continue;}
            let (mut alias,group)=names.remove(&key(name)).unwrap_or_default();
            if alias.is_empty() {alias=path.file_name().unwrap_or_default().to_string_lossy().nfc().collect();}
            let base=alias.replace(['\\','/',':','*','?','"','<','>','|'],"_");
            let base=if allowed_name(&base) {base}else{format!("Library_{}",roots.len()+1)};
            let mut share=base.clone();
            let mut index=0;
            while !shares.insert(key(&share)) {index+=1;share=format!("{base}_{index}");}
            roots.push(Root{path,source:stored(dir),name:alias,group,share});
        }
        Self{roots,private}
    }

    pub fn display(&self,canonical:&Path)->Result<PathBuf> {
        let root=self.roots.iter().filter(|root|canonical.starts_with(&root.path))
            .max_by_key(|r|r.path.as_os_str().len()).context("등록되지 않은 경로입니다.")?;
        if canonical==root.path {return Ok(root.source.clone());}
        Ok(root.source.join(canonical.strip_prefix(&root.path)?))
    }

    pub fn project(&self,requested:&Path)->Result<(usize,PathBuf)> {
        let requested=stored(requested);
        ensure!(requested.is_absolute() && !requested.components().any(|c|matches!(c,Component::ParentDir)),
            "잘못된 경로입니다.");
        let (index,root,relative)=self.roots.iter().enumerate().filter_map(|(index,r)|{
            let relative=requested.strip_prefix(&r.path).or_else(|_|requested.strip_prefix(&r.source)).ok()?;
            Some((index,r,relative))
        }).min_by_key(|(_,_,suffix)|suffix.as_os_str().len()).context("공유 폴더가 아닙니다.")?;
        ensure!(relative.components().all(|part|matches!(part,Component::Normal(name) if name.to_str().is_some_and(allowed_name))),
            "공유할 수 없는 이름입니다.");
        let path=if relative.as_os_str().is_empty() {root.path.clone()}else{root.path.join(relative)};
        ensure!(!self.private.iter().any(|p|path.starts_with(p)),"공유 범위를 벗어났습니다.");
        Ok((index,path))
    }

    pub fn path(&self,requested:&Path)->Result<(usize,PathBuf,Metadata)> {
        let (index,target)=self.project(requested)?;
        let root=&self.roots[index];
        let mut path=root.path.clone();
        let mut attrs=path.symlink_metadata()?;
        ensure!(attrs.is_dir() && regular(&attrs),"공유 폴더를 열 수 없습니다.");
        for part in target.strip_prefix(&root.path)?.components() {
            path.push(part);
            attrs=path.symlink_metadata()?;
            ensure!(regular(&attrs),"링크와 특수 파일은 공유할 수 없습니다.");
        }
        let canonical=stored(&path.canonicalize()?);
        ensure!(canonical.starts_with(&root.path) && !self.private.iter().any(|p|canonical.starts_with(p)),
            "공유 범위를 벗어났습니다.");
        Ok((index,canonical,attrs))
    }

    pub fn share_path(&self,parts:&[&str])->Result<PathBuf> {
        let (name,below)=parts.split_first().context("공유 폴더 이름이 필요합니다.")?;
        let root=self.roots.iter().find(|r|r.share.nfc().eq(name.nfc())).context("공유 폴더를 찾지 못했습니다.")?;
        let mut path=root.path.clone();
        for part in below {
            ensure!(allowed_name(part),"유효하지 않은 경로입니다.");
            path.push(part);
        }
        Ok(self.path(&path)?.1)
    }

    pub fn open(&self,request:&Path)->Result<(PathBuf,File)> {
        let (index,path,attributes)=self.path(request)?;
        ensure!(attributes.is_file(),"일반 파일이 아닙니다.");
        let file=open_below(&self.roots[index].path,&path)?;
        let current=file.metadata()?;
        ensure!(current.is_file(),"파일을 읽을 수 없습니다.");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!((current.dev(),current.ino())==(attributes.dev(),attributes.ino()),"파일이 변경되었습니다.");
        }
        Ok((path,file))
    }
}

#[cfg(unix)]
fn open_below(root:&Path,path:&Path)->Result<File> {
    use rustix::fs::{Mode,OFlags,openat};
    let mut dir=File::open(root)?;
    let mut iter=path.strip_prefix(root)?.components().peekable();
    while let Some(part)=iter.next() {
        let mut flags=OFlags::RDONLY|OFlags::CLOEXEC|OFlags::NONBLOCK|OFlags::NOFOLLOW;
        if iter.peek().is_some() {flags|=OFlags::DIRECTORY;}
        dir=openat(&dir,part.as_os_str(),flags,Mode::empty())?.into();
    }
    Ok(dir)
}

#[cfg(windows)]
fn open_below(root:&Path,path:&Path)->Result<File> {
    use std::{ffi::OsString,os::windows::{ffi::OsStringExt,fs::OpenOptionsExt,io::AsRawHandle}};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT,GetFinalPathNameByHandleW};
    let file=File::options().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let mut buffer=vec![0u16;32_768];
    // SAFETY: the owned file handle outlives the call and the buffer holds the specified UTF-16 units.
    let len=unsafe {GetFinalPathNameByHandleW(file.as_raw_handle(),buffer.as_mut_ptr(),buffer.len() as u32,0)} as usize;
    ensure!(len>0 && len<buffer.len(),"파일 경로를 확인할 수 없습니다.");
    let checked=PathBuf::from(OsString::from_wide(&buffer[..len]));
    ensure!(checked==path && checked.starts_with(root) && regular(&file.metadata()?),"파일이 변경되었습니다.");
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::Scope;
    use anyhow::Result;
    use std::fs;
    use serde_json::json;

    #[test]
    fn roots_come_from_registered_libraries_not_stale_display_names()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let base=tmp.path().canonicalize()?;
        let a=base.join("A");
        let b=base.join("B");
        let secret=a.join("private");
        fs::create_dir_all(&secret)?;
        fs::create_dir(&b)?;
        fs::write(secret.join("config.json"),"hidden")?;
        fs::write(a.join("book.txt"),"abc")?;
        fs::write(base.join("outside.txt"),"d")?;
        let scope=Scope::new(&json!({"libraries":[a,a],"dup_check_folders":[b],
            "library_entries":[{"path":a,"alias":"내:책","group":"가"},{"path":b,"alias":"내:책"},{"path":base}]}),std::slice::from_ref(&secret));
        assert_eq!(scope.roots.len(),2);
        assert!(Scope::new(&json!({"libraries":[],"library_entries":[{"path":a}]}),&[]).roots.is_empty());
        assert_eq!(scope.roots[0].share,"내_책");
        assert_eq!(scope.roots[1].share,"내_책_1");
        assert_eq!(scope.roots[0].group,"가");
        let file=scope.share_path(&["내_책","book.txt"])?;
        assert_eq!(scope.open(&file)?.1.metadata()?.len(),3);
        assert!(scope.open(&base.join("outside.txt")).is_err());
        assert!(scope.open(&secret.join("config.json")).is_err());
        assert!(scope.share_path(&["내_책","..","outside.txt"]).is_err());
        assert!(scope.share_path(&["내_책","..\\outside.txt"]).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("outside.txt"),a.join("file.txt"))?;
            std::os::unix::fs::symlink(&b,a.join("child"))?;
            assert!(scope.open(&a.join("file.txt")).is_err());
            assert!(scope.path(&a.join("child")).is_err());
        }
        Ok(())
    }
}
