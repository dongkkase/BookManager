use super::*;
use objc2::rc::{Retained,autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle,NSError,NSString,NSURL};
use objc2_uniform_type_identifiers::UTType;
use std::{collections::BTreeMap,sync::mpsc,time::Duration};

const IDENTIFIER:&str="com.bookmanager.native";

fn application()->Option<Retained<NSURL>>{
    let exe=std::env::current_exe().ok()?.canonicalize().ok()?;
    let app=exe.ancestors().find(|p|p.extension().is_some_and(|e|e.eq_ignore_ascii_case("app")))?;
    let url=NSURL::from_directory_path(app)?;
    let id=NSBundle::bundleWithURL(&url)?.bundleIdentifier()?;
    (id.to_string()==IDENTIFIER).then_some(url)
}

fn current(url:&NSURL,app:Option<&NSURL>)->bool {
    if let Some(app)=app
        && let Some(path)=app.to_file_path()
        && url.to_file_path().and_then(|p|p.canonicalize().ok()).is_some_and(|p|p==path) {return true;}
    NSBundle::bundleWithURL(url).and_then(|b|b.bundleIdentifier()).is_some_and(|s|s.to_string()==IDENTIFIER)
}

fn content(ext:Extension)->Option<Retained<UTType>>{
    UTType::typeWithFilenameExtension(&NSString::from_str(ext))
}

fn compatible()->bool {objc2::available!(macos=12.0)}

pub(super) fn inspect()->Status {
    if !compatible(){return Status{disabled:Some("파일 연결은 macOS 12 이상에서 사용할 수 있습니다."),..Default::default()};}
    autoreleasepool(|_|{
        let app=application();
        let workspace=NSWorkspace::sharedWorkspace();
        let entries=policy().map(|ext|{
            let Some(kind)=content(ext) else{return Entry{ext,..Default::default()};};
            let url=workspace.URLForApplicationToOpenContentType(&kind);
            let default=url.as_ref().is_some_and(|url|current(url,app.as_deref()));
            let handler=url.and_then(|url|url.to_file_path()).and_then(|p|p.file_stem().map(|s|s.to_string_lossy().to_string())).unwrap_or_default();
            Entry{ext,default,handler,supported:true,registered:false}
        }).collect();
        let disabled=app.is_none().then_some("기본 앱으로 연결하려면 빌드한 BookManager.app을 실행하세요.");
        Status{windows:false,entries,disabled}
    })
}

// Called only on a background worker. AppKit may ask for confirmation on
// the main thread. Each distinct type is requested at most once per apply.
pub(super) fn apply(choices:&Selection)->Applied {
    let failed=||Applied{failed:choices.clone(),..Default::default()};
    if !compatible() || choices.is_empty(){return failed();}
    autoreleasepool(|_|{
        let Some(app)=application() else{return failed();};
        let workspace=NSWorkspace::sharedWorkspace();
        let mut results=BTreeMap::new();
        let mut result=Applied::default();
        let mut timeout=false;
        for ext in policy().filter(|ext|choices.contains(ext)) {
            let Some(kind)=content(ext) else{result.failed.insert(ext);continue;};
            let success=results.entry(kind.identifier().to_string()).or_insert_with(||{
                if workspace.URLForApplicationToOpenContentType(&kind).is_some_and(|url|current(&url,Some(&app))) {
                    return true;
                }
                if timeout {return false;}
                let (tx,rx)=mpsc::channel();
                let handler=block2::RcBlock::new(move|error:*mut NSError|{let _=tx.send(error.is_null());});
                workspace.setDefaultApplicationAtURL_toOpenContentType_completionHandler(&app,&kind,Some(&handler));
                match rx.recv_timeout(Duration::from_secs(45)) {
                    Ok(success)=>success,
                    Err(_)=>{timeout=true;false}
                }
            });
            if !*success {result.failed.insert(ext);}
        }
        result
    })
}

pub(super) fn settings()->bool {false}

#[cfg(test)]
mod tests {
    use super::{inspect,policy};
    #[test]
    #[ignore="queries macOS Launch Services, never changes a default"]
    fn inspect_types_on_mac_without_writing() {
        let status=inspect();
        assert_eq!(status.entries.len(),policy().count());
        assert_eq!(status.available().len(),28);
        assert_eq!(status.selected(),status.current());
        assert!(status.disabled.is_some());
    }
}
