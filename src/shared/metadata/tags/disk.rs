use super::*;
use serde::{Serialize,Deserialize};
use std::time::SystemTime;

#[derive(Clone,PartialEq,Eq,Serialize,Deserialize,Debug)]
pub(super) struct Stamp {
    pub id:(u64,u64),
    pub size:u64,
    pub modified:SystemTime,
    #[cfg(unix)]
    changed:(i64,i64),
}

impl Stamp {
    fn from_file(file:&File)->Result<Self> {
        let m=file.metadata()?;
        ensure!(m.is_file(),"일반 파일만 사용할 수 있습니다.");
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(unix)]
        let id={
            ensure!(m.nlink()==1,"하드 링크 파일은 수정하지 않습니다.");
            (m.dev(),m.ino())
        };
        #[cfg(windows)]
        let id={
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandle;
            let mut info=std::mem::MaybeUninit::uninit();
            // The OS fills a complete BY_HANDLE_FILE_INFORMATION on success.
            let info=unsafe {
                if GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())==0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                info.assume_init()
            };
            ensure!(info.nNumberOfLinks==1 && info.dwFileAttributes&0x400==0,"링크 파일은 수정하지 않습니다.");
            (u64::from(info.dwVolumeSerialNumber),u64::from(info.nFileIndexHigh)<<32|u64::from(info.nFileIndexLow))
        };
        Ok(Self{id,size:m.len(),modified:m.modified()?,#[cfg(unix)] changed:(m.ctime(),m.ctime_nsec())})
    }

    pub fn read(path:&Path,file:&File)->Result<Self> {
        let initial=Self::from_file(file)?;
        initial.check(path,file)?;
        Ok(initial)
    }

    pub fn check(&self,path:&Path,file:&File)->Result<()> {
        engine::check_parent(path)?;
        let info=path.symlink_metadata()?;
        ensure!(info.is_file() && &Self::from_file(file)?==self,"작업 중 파일이 바뀌었습니다.");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!((info.dev(),info.ino())==self.id && info.nlink()==1 && info.len()==self.size
                && info.modified()?==self.modified && (info.ctime(),info.ctime_nsec())==self.changed,
                "파일 경로와 열려 있는 파일이 다릅니다.");
        }
        #[cfg(windows)]
        ensure!(Self::from_file(&open(path,false,false)?)?==*self,"파일 경로와 열려 있는 파일이 다릅니다.");
        Ok(())
    }
}

pub(super) fn open(path:&Path,write:bool,append:bool)->Result<File> {
    engine::check_parent(path)?;
    ensure!(path.symlink_metadata()?.is_file(),"일반 파일만 열 수 있습니다.");
    let mut options=fs::OpenOptions::new();
    options.read(true).write(write).append(append);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    Ok(options.open(path)?)
}

pub(super) fn create(path:&Path)->Result<File> {
    engine::check_parent(path)?;
    let mut options=fs::OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}

pub(super) fn directory(path:&Path,require_new:bool)->Result<()> {
    engine::check_parent(path)?;
    let builder=fs::DirBuilder::new();
    #[cfg(unix)]
    let builder={
        use std::os::unix::fs::DirBuilderExt;
        let mut builder=builder;
        builder.mode(0o700);
        builder
    };
    match builder.create(path) {
        Ok(())=>sync(path.parent().context("상위 폴더가 없습니다.")?)?,
        Err(e) if !require_new && e.kind()==io::ErrorKind::AlreadyExists=>{},
        Err(e)=>return Err(e.into()),
    }
    ensure!(path.symlink_metadata()?.is_dir(),"백업·기록 경로가 일반 폴더가 아닙니다.");
    engine::check_parent(&path.join("entry"))
}

#[cfg(unix)]
pub(super) fn sync(path:&Path)->Result<()> {
    if let Err(e)=File::open(path)?.sync_all()
        && !matches!(e.raw_os_error(),Some(libc::EINVAL|libc::ENOTSUP)) {return Err(e.into());}
    Ok(())
}

#[cfg(windows)]
pub(super) fn sync(_path:&Path)->Result<()> {Ok(())}

#[cfg(unix)]
pub(super) fn space(folder:&Path)->Result<u64> {
    use std::{ffi::CString,os::unix::ffi::OsStrExt};
    let path=CString::new(folder.as_os_str().as_bytes())?;
    let mut data=std::mem::MaybeUninit::uninit();
    // statvfs reads the path and initializes the output buffer on success.
    let data=unsafe {
        if libc::statvfs(path.as_ptr(),data.as_mut_ptr())!=0 {return Err(io::Error::last_os_error().into());}
        data.assume_init()
    };
    Ok((u128::from(data.f_frsize)*u128::from(data.f_bavail)).min(u64::MAX as u128) as u64)
}

#[cfg(windows)]
pub(super) fn space(folder:&Path)->Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path=folder.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    let mut available=0;
    // Path and the output slot outlive the Win32 call, optional outputs are NULL.
    if unsafe {GetDiskFreeSpaceExW(path.as_ptr(),&mut available,std::ptr::null_mut(),std::ptr::null_mut())}==0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(available)
}
