//! Use the OS trash service. A failed request never calls a filesystem delete.
use std::path::Path;
use anyhow::Result;

#[cfg(target_os="macos")]
pub fn send(path:&Path)->Result<()> {
    use objc2_foundation::{NSFileManager,NSString,NSURL};
    use anyhow::Context;
    objc2::rc::autoreleasepool(|_|{
        let name=NSString::from_str(path.to_str().context("경로를 읽을 수 없습니다.")?);
        let url=NSURL::fileURLWithPath(&name);
        NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url,None)
            .map_err(|err|anyhow::anyhow!("휴지통 이동 실패 · {}",err.localizedDescription()))
    })
}

#[cfg(windows)]
pub fn send(path:&Path)->Result<()> {
    use windows::{core::HSTRING,Win32::{System::Com::*,UI::Shell::*}};
    let name=HSTRING::from(path.as_os_str());
    // Use a dedicated STA so an existing worker apartment is never changed.
    std::thread::scope(|s|s.spawn(move||->Result<()>{
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {unsafe {CoUninitialize()};}
        }
        // The shell objects are created and released on this thread with COM live.
        unsafe {
            CoInitializeEx(None,COINIT_APARTMENTTHREADED).ok()?;
            let _apartment=Apartment;
            let item:IShellItem=SHCreateItemFromParsingName(&name,None)?;
            let operation:IFileOperation=CoCreateInstance(&FileOperation,None,CLSCTX_INPROC_SERVER)?;
            operation.SetOperationFlags(FOFX_RECYCLEONDELETE|FOF_ALLOWUNDO|FOFX_EARLYFAILURE
                |FOF_NOCONFIRMATION|FOF_NOERRORUI|FOF_SILENT|FOF_WANTNUKEWARNING)?;
            operation.DeleteItem(&item,None)?;
            operation.PerformOperations()?;
            anyhow::ensure!(!operation.GetAnyOperationsAborted()?.as_bool(),"휴지통 이동을 완료하지 못했습니다.");
        }
        Ok(())
    }).join().map_err(|_|anyhow::anyhow!("휴지통 요청을 처리하지 못했습니다."))?)
}

#[cfg(not(any(target_os="macos",windows)))]
pub fn send(_path:&Path)->Result<()> {
    anyhow::bail!("이 시스템의 휴지통에 접근할 수 없습니다.")
}
