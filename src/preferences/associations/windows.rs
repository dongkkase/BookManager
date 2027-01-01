use super::*;
use super::registration::{self,Registry};
use std::{ffi::c_void,io,ptr::{null,null_mut}};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND,ERROR_PATH_NOT_FOUND,ERROR_SUCCESS},
    System::Registry::*,
    UI::Shell::*,
};

struct CurrentUser;
fn wide(text:&str)->Vec<u16>{text.encode_utf16().chain([0]).collect()}

fn last(code:u32)->Result<()>{
    if code!=ERROR_SUCCESS {return Err(io::Error::from_raw_os_error(code as i32).into());}
    Ok(())
}

fn query(ext:Extension,prop:ASSOCSTR)->Option<String>{
    let key=wide(&format!(".{ext}"));
    let mut out=vec![0u16;32768];
    let mut len=out.len() as u32;
    // Buffers are NUL-terminated. AssocQueryString measures capacity in WCHARs.
    let hr=unsafe{AssocQueryStringW(ASSOCF_NOTRUNCATE,prop,key.as_ptr(),null(),out.as_mut_ptr(),&mut len)};
    if hr!=0 || len<2 || len as usize>out.len(){return None;}
    String::from_utf16(&out[..len as usize-1]).ok()
}

impl Registry for CurrentUser {
    fn get(&self,key:&str,name:&str)->Result<Option<String>>{
        let mut out=vec![0u16;32768];
        let mut bytes=(out.len()*2) as u32;
        // REG_SZ only. HKCU is implicit in all four operations.
        let code=unsafe{RegGetValueW(HKEY_CURRENT_USER,wide(key).as_ptr(),wide(name).as_ptr(),RRF_RT_REG_SZ,
            null_mut(),out.as_mut_ptr().cast::<c_void>(),&mut bytes)};
        if matches!(code,ERROR_FILE_NOT_FOUND|ERROR_PATH_NOT_FOUND){return Ok(None);}
        last(code)?;
        let len=bytes as usize/2;
        anyhow::ensure!(len>0 && len<=out.len() && bytes.is_multiple_of(2) && out[len-1]==0,"잘못된 등록 값입니다.");
        Ok(Some(String::from_utf16(&out[..len-1])?))
    }

    fn set(&mut self,key:&str,name:&str,text:&str)->Result<()>{
        let data=wide(text);
        last(unsafe{RegSetKeyValueW(HKEY_CURRENT_USER,wide(key).as_ptr(),wide(name).as_ptr(),REG_SZ,
            data.as_ptr().cast::<c_void>(),(data.len()*2).try_into()?)})
    }

    fn remove(&mut self,key:&str,name:&str)->Result<()>{
        last(unsafe{RegDeleteKeyValueW(HKEY_CURRENT_USER,wide(key).as_ptr(),wide(name).as_ptr())})
    }

    fn is_default(&self,ext:Extension)->Result<bool>{
        let ours=registration::id(ext);
        let key=format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice");
        if self.get(&key,"ProgId")?.is_some_and(|id|id.eq_ignore_ascii_case(&ours)){return Ok(true);}
        if query(ext,ASSOCSTR_PROGID).is_some_and(|id|id.eq_ignore_ascii_case(&ours)){return Ok(true);}
        Ok(query(ext,ASSOCSTR_EXECUTABLE).zip(program()).is_some_and(|(a,b)|a.eq_ignore_ascii_case(&b)))
    }
}

fn program()->Option<String>{
    let exe=std::env::current_exe().ok()?;
    let raw=exe.to_str()?;
    let path=raw.strip_prefix(r"\\?\").unwrap_or(raw);
    if !exe.is_file() || !std::path::Path::new(path).is_absolute() || path.contains('"') || path.contains("%1") {return None;}
    Some(path.to_owned())
}

pub(super) fn inspect()->Status {
    let Some(exe)=program() else{return Status{windows:true,disabled:Some("프로그램 경로를 확인하세요."),..Default::default()};};
    let entries=policy().map(|ext|{
        let default=CurrentUser.is_default(ext);
        let registered=registration::registered(&CurrentUser,ext,&exe);
        let handler=query(ext,ASSOCSTR_FRIENDLYAPPNAME).or_else(||query(ext,ASSOCSTR_PROGID)).unwrap_or_default();
        Entry{ext,handler:registration::display_name(handler),supported:registered.is_ok() && default.is_ok(),
            registered:registered.unwrap_or_default(),default:default.unwrap_or_default()}
    }).collect();
    Status{windows:true,entries,disabled:None}
}

pub(super) fn apply(choices:&Selection)->Applied{
    let Some(exe)=program() else{return Applied{failed:choices.clone(),..Default::default()};};
    let result=registration::update(&mut CurrentUser,&exe,choices);
    unsafe{SHChangeNotify(SHCNE_ASSOCCHANGED as i32,SHCNF_IDLIST,null(),null());}
    result
}

pub(super) fn settings()->bool{
    let id = registration::registration_id(&CurrentUser).ok();
    let target = id.map(|name| format!("ms-settings:defaultapps?registeredAppUser={}", name.replace(' ', "%20")));
    target.as_deref().into_iter().chain(["ms-settings:defaultapps"]).any(|uri|{
        let status=unsafe{ShellExecuteW(null_mut(),wide("open").as_ptr(),wide(uri).as_ptr(),null(),null(),1)};
        (status as isize)>32
    })
}
