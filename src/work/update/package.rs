//! Validate each ZIP member before creating it. Never unpack links, device
//! names, arbitrary paths, or entries that do not belong to a native build.
use super::*;
use std::{collections::HashSet,io::{Read,Seek,Write}};
use format::{BINARY,EXE,ID,MAC,MANIFEST,MARKER,MAX_SIZE};

fn regular(path:&Path)->bool{
    path.symlink_metadata().is_ok_and(|v|v.is_file())
}

fn folder(path:&Path)->bool{
    path.symlink_metadata().is_ok_and(|v|v.is_dir())
}

fn identity(path:&Path)->bool{
    folder(path) && folder(&path.join("Contents")) && folder(&path.join("Contents/MacOS"))
        && folder(&path.join("Contents/Resources")) && regular(&path.join("Contents/Info.plist"))
        && regular(&path.join(BINARY)) && regular(&path.join(MARKER))
        && fs::read(path.join(MARKER)).is_ok_and(|marker|marker==format!("{ID}\n").as_bytes())
}

pub(super) fn installed(platform:Platform,executable:&Path)->Result<PathBuf>{
    if !executable.is_absolute() || !regular(executable){return Err(Issue::Target);}
    let target=match platform{
        Platform::Mac=>{
            let app=executable.ancestors().nth(3).ok_or(Issue::Development)?;
            if app.file_name()!=Some(MAC.as_ref()) || app.join(BINARY)!=executable{return Err(Issue::Development);}
            if !identity(app){return Err(Issue::Identity);}
            app
        }
        Platform::Windows=>{
            if executable.file_name()!=Some(EXE.as_ref()){return Err(Issue::Development);}
            executable
        }
    };
    if target.components().any(|c|c.as_os_str()=="AppTranslocation") {return Err(Issue::Target);}
    let resolved=target.canonicalize().map_err(|_|Issue::Target)?;
    if resolved.file_name()!=Some(platform.entry().as_ref()) {return Err(Issue::Target);}
    Ok(resolved)
}

pub(super) fn unzip(platform:Platform,source:impl Read+Seek,dest:&Path,version:Version,signal:&Progress)->Result<()>{
    let mut zip=zip::ZipArchive::new(source).map_err(|_|Issue::Archive)?;
    if zip.is_empty() || zip.len()>128 {return Err(Issue::Archive);}
    let mut names=HashSet::new();
    let mut total=0;
    let expected=format::manifest(version,platform.name().ok_or(Issue::Unsupported)?);
    let mut manifest=false;
    let mut buffer=[0u8;64*1024];
    fs::create_dir(dest).map_err(|_|Issue::Write)?;
    for i in 0..zip.len(){
        checkpoint(signal)?;
        let mut entry=zip.by_index(i).map_err(|_|Issue::Archive)?;
        let name=entry.name().to_owned();
        let kind=entry.unix_mode().unwrap_or_default()&0o170000;
        if (!platform.accepts(&name) && name!=MANIFEST) || !names.insert(name.to_ascii_lowercase())
            || entry.name_raw()!=name.as_bytes() || entry.is_dir() || entry.encrypted()
            || entry.is_symlink() || !matches!(kind,0|0o100000)
        {return Err(Issue::Archive);}
        let length=entry.size();
        if length==0 || length>MAX_SIZE-total {return Err(Issue::Size);}
        total+=length;
        if name==MANIFEST {
            if length!=expected.len() as u64{return Err(Issue::Identity);}
            let mut body=Vec::new();
            entry.take(length+1).read_to_end(&mut body).map_err(|_|Issue::Archive)?;
            if body!=expected.as_bytes(){return Err(Issue::Identity);}
            manifest=true;
            continue;
        }
        let at=dest.join(&name);
        fs::create_dir_all(at.parent().ok_or(Issue::Archive)?).map_err(|_|Issue::Write)?;
        let mut file=fs::File::create_new(&at).map_err(|_|Issue::Write)?;
        let mut actual=0;
        loop{
            checkpoint(signal)?;
            let n=entry.read(&mut buffer).map_err(|_|Issue::Archive)?;
            if n==0{break;}
            actual+=n as u64;
            if actual>length{return Err(Issue::Size);}
            file.write_all(&buffer[..n]).map_err(|_|Issue::Write)?;
        }
        if actual!=length{return Err(Issue::Size);}
        #[cfg(unix)]
        if name==format!("{MAC}/{BINARY}") {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o755)).map_err(|_|Issue::Write)?;
        }
        file.sync_all().map_err(|_|Issue::Write)?;
    }
    if !manifest{return Err(Issue::Identity);}
    let entry=dest.join(platform.entry());
    if !(match platform {Platform::Mac=>identity(&entry),Platform::Windows=>regular(&entry)}){return Err(Issue::Archive);}
    Ok(())
}

#[cfg(target_os="macos")]
pub(super) fn verify(target:&Path,version:Version)->Result<()> {
    let plist=target.join("Contents/Info.plist");
    let text=version.to_string();
    for (key,expected) in [("CFBundleIdentifier",ID),("CFBundleExecutable","BookManager"),("CFBundleShortVersionString",text.as_str())]{
        let value=std::process::Command::new("/usr/bin/plutil").args(["-extract",key,"raw"]).arg(&plist)
            .output().map_err(|_|Issue::Identity)?;
        if !value.status.success() || String::from_utf8_lossy(&value.stdout).trim()!=expected{return Err(Issue::Identity);}
    }
    let architectures:&[&str]=if Platform::Mac.universal(){&["arm64","x86_64"]}
        else if cfg!(target_arch="aarch64"){&["arm64"]}else{&["x86_64"]};
    // Some lipo versions parse the second architecture as another input file.
    for cpu in architectures{
        if !std::process::Command::new("/usr/bin/lipo").arg(target.join(BINARY)).arg("-verify_arch").arg(cpu)
            .output().is_ok_and(|p|p.status.success()){return Err(Issue::Identity);}
    }
    if !std::process::Command::new("/usr/bin/codesign").args(["--verify","--deep","--strict"]).arg(target)
        .output().is_ok_and(|p|p.status.success()){return Err(Issue::Identity);}
    Ok(())
}

#[cfg(any(windows,test))]
fn verify_pe(mut file:impl Read+Seek)->Result<()>{
    let mut head=[0;64];
    file.read_exact(&mut head).map_err(|_|Issue::Identity)?;
    if &head[..2]!=b"MZ"{return Err(Issue::Identity);}
    let offset=u32::from_le_bytes([head[60],head[61],head[62],head[63]]);
    if !(64..=1<<20).contains(&offset){return Err(Issue::Identity);}
    file.seek(std::io::SeekFrom::Start(offset.into())).map_err(|_|Issue::Identity)?;
    file.read_exact(&mut head[..6]).map_err(|_|Issue::Identity)?;
    let machine=if cfg!(target_arch="aarch64"){0xaa64}else{0x8664};
    if &head[..4]!=b"PE\0\0" || u16::from_le_bytes([head[4],head[5]])!=machine{return Err(Issue::Identity);}
    Ok(())
}

#[cfg(windows)]
pub(super) fn verify(target:&Path,_version:Version)->Result<()> {
    verify_pe(fs::File::open(target).map_err(|_|Issue::Identity)?)
}

#[cfg(not(any(windows,target_os="macos")))]
pub(super) fn verify(_target:&Path,_version:Version)->Result<()> {Err(Issue::Unsupported)}

#[cfg(test)]
mod tests;
