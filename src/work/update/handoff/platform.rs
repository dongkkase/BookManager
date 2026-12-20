use super::*;

#[cfg(target_os="macos")]
pub(super) use macos::*;

#[cfg(target_os="macos")]
mod macos{
    use super::*;
    use std::{ffi::CString,os::unix::ffi::OsStrExt};

    pub struct Parent(libc::pid_t);
    impl Parent{
        pub fn open(pid:u32)->Result<Self>{
            // getppid has no arguments and does not borrow process memory.
            let parent=unsafe{libc::getppid()};
            if parent<=1 || parent as u32!=pid{return Err(Issue::Launch);}
            Ok(Self(parent))
        }

        pub fn exited(&self)->bool{
            let start=Instant::now();
            while start.elapsed()<Duration::from_secs(90){
                // Reparenting ends the wait, even if the PID is reused.
                if unsafe{libc::getppid()}!=self.0{return true;}
                std::thread::sleep(Duration::from_millis(100));
            }
            false
        }
    }

    fn swap(a:&Path,b:&Path)->Result<()>{
        let a=CString::new(a.as_os_str().as_bytes()).map_err(|_|Issue::Target)?;
        let b=CString::new(b.as_os_str().as_bytes()).map_err(|_|Issue::Target)?;
        // Both paths are owned C strings on the same filesystem. If the
        // volume does not support an atomic exchange we keep the old bundle.
        if unsafe{libc::renamex_np(a.as_ptr(),b.as_ptr(),libc::RENAME_SWAP)}!=0 {return Err(Issue::Write);}
        Ok(())
    }

    pub fn replace(target:&Path,new:&Path,_stage:&Path)->Result<PathBuf>{
        swap(target,new)?;
        Ok(new.to_path_buf())
    }

    pub fn restore(target:&Path,backup:&Path)->Result<()>{swap(target,backup)}
}

#[cfg(windows)]
pub(super) use windows::*;

#[cfg(windows)]
mod windows{
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::{CloseHandle,HANDLE,WAIT_OBJECT_0},
        Storage::FileSystem::ReplaceFileW,
        System::Threading::{OpenProcess,PROCESS_SYNCHRONIZE,WaitForSingleObject},
    };

    pub struct Parent(HANDLE);
    impl Parent{
        pub fn open(pid:u32)->Result<Self>{
            // Request only permission to wait on this identified process.
            let handle=unsafe{OpenProcess(PROCESS_SYNCHRONIZE,0,pid)};
            if handle.is_null(){return Err(Issue::Launch);}
            Ok(Self(handle))
        }

        pub fn exited(&self)->bool{
            // Parent owns the handle throughout the wait.
            unsafe{WaitForSingleObject(self.0,90_000)==WAIT_OBJECT_0}
        }
    }

    impl Drop for Parent{
        fn drop(&mut self){
            // A successful OpenProcess supplied this non-null owned handle.
            unsafe{CloseHandle(self.0);}
        }
    }

    fn substitute(target:&Path,new:&Path,backup:&Path)->Result<()>{
        let wide=|p:&Path|p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let (a,b,c)=(wide(target),wide(new),wide(backup));
        // The three UTF-16 buffers are NUL-terminated and survive this call.
        if unsafe{ReplaceFileW(a.as_ptr(),b.as_ptr(),c.as_ptr(),0,std::ptr::null(),std::ptr::null())}==0{
            if !target.exists() && backup.is_file(){let _=fs::rename(backup,target);}
            return Err(Issue::Write);
        }
        Ok(())
    }

    pub fn replace(target:&Path,new:&Path,stage:&Path)->Result<PathBuf>{
        let backup=stage.join("previous.exe");
        substitute(target,new,&backup)?;
        Ok(backup)
    }

    pub fn restore(target:&Path,backup:&Path)->Result<()>{
        substitute(target,backup,&backup.with_file_name("failed.exe"))
    }
}

#[cfg(not(any(windows,target_os="macos")))]
pub(super) use other::*;

#[cfg(not(any(windows,target_os="macos")))]
mod other{
    use super::*;
    pub struct Parent;
    impl Parent{
        pub fn open(_:u32)->Result<Self>{Err(Issue::Unsupported)}
        pub fn exited(&self)->bool{false}
    }
    pub fn replace(_: &Path,_:&Path,_:&Path)->Result<PathBuf>{Err(Issue::Unsupported)}
    pub fn restore(_:&Path,_:&Path)->Result<()>{Err(Issue::Unsupported)}
}

#[cfg(all(test,any(target_os="macos",windows)))]
mod tests{
    use super::*;

    #[test]
    fn staging_swaps_and_can_roll_back_only_temporary_sentinel_files(){
        let sandbox=tempfile::tempdir().unwrap();
        let old=sandbox.path().join("old.txt");
        let dir=sandbox.path().join("stage");
        fs::create_dir(&dir).unwrap();
        let new=dir.join("new.txt");
        fs::write(&old,b"original").unwrap();
        assert!(replace(&old,&new,&dir).is_err());
        assert_eq!(fs::read(&old).unwrap(),b"original");
        fs::write(&new,b"candidate").unwrap();
        let backup=replace(&old,&new,&dir).unwrap();
        assert_eq!(fs::read(&old).unwrap(),b"candidate");
        assert_eq!(fs::read(&backup).unwrap(),b"original");
        restore(&old,&backup).unwrap();
        assert_eq!(fs::read(&old).unwrap(),b"original");
    }
}
