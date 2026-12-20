//! The native app owns a separate HKCU namespace. The Electron registration,
//! shell user choices and associations with other applications stay intact.
use super::*;

pub(super) const APP:&str="BookManager Rust";
pub(super) const ROOT:&str=r"Software\BookManager.Native\Capabilities";
const REGISTERED:&str=r"Software\RegisteredApplications";

struct Value {
    key:String,
    name:String,
    text:String,
}

fn value(key:&str,name:&str,text:&str)->Value {
    Value{key:key.to_owned(),name:name.to_owned(),text:text.to_owned()}
}

fn base(exe:&str)->[Value;4] {
    [
        value(ROOT,"ApplicationName",APP),
        value(ROOT,"ApplicationDescription","BookManager - eBooks, comics and audiobooks"),
        value(ROOT,"ApplicationIcon",&format!(r#""{exe}",0"#)),
        value(REGISTERED,APP,ROOT),
    ]
}

pub(super) fn id(ext:Extension)->String {format!("BookManager.Native.{ext}")}

fn bindings(ext:Extension,exe:&str)->[Value;4]{
    let prog=id(ext);
    let class=format!(r"Software\Classes\{prog}");
    [
        value(&class,"",&format!("BookManager {} File",ext.to_ascii_uppercase())),
        value(&format!(r"{class}\DefaultIcon"),"",&format!(r#""{exe}",0"#)),
        value(&format!(r"{class}\shell\open\command"),"",&format!(r#""{exe}" "%1""#)),
        value(&format!(r"{ROOT}\FileAssociations"),&format!(".{ext}"),&prog),
    ]
}

pub(super) trait Registry {
    fn get(&self,key:&str,name:&str)->Result<Option<String>>;
    fn set(&mut self,key:&str,name:&str,text:&str)->Result<()>;
    fn remove(&mut self,key:&str,name:&str)->Result<()>;
    fn is_default(&self,ext:Extension)->Result<bool>;
}

fn equals(reg:&impl Registry,v:&Value)->Result<bool>{
    Ok(reg.get(&v.key,&v.name)?.is_some_and(|text|text.eq_ignore_ascii_case(&v.text)))
}

pub(super) fn registered(reg:&impl Registry,ext:Extension,exe:&str)->Result<bool>{
    let app=value(REGISTERED,APP,ROOT);
    let [_,_,cmd,link]=bindings(ext,exe);
    Ok(equals(reg,&app)? && equals(reg,&link)? && equals(reg,&cmd)?)
}

fn add(reg:&mut impl Registry,values:&[Value])->Result<()>{
    for v in values {
        if !equals(reg,v)? {reg.set(&v.key,&v.name,&v.text)?;}
    }
    Ok(())
}

fn change(reg:&mut impl Registry,exe:&str,ext:Extension,selected:bool)->Result<bool>{
    let entries=bindings(ext,exe);
    let link=&entries[3];
    let old=reg.get(&link.key,&link.name)?;
    if let Some(ref current)=old {
        anyhow::ensure!(current.eq_ignore_ascii_case(&link.text),"다른 등록 정보가 있습니다.");
    }
    if selected {
        add(reg,&entries)?;
    }else if old.is_some() {
        if reg.is_default(ext)? {return Ok(true);}
        // Never delete an entire key. Leave values not installed by this exe.
        for v in entries.iter().rev(){
            if equals(reg,v)? {reg.remove(&v.key,&v.name)?;}
        }
    }
    Ok(false)
}

pub(super) fn update(reg:&mut impl Registry,exe:&str,choices:&Selection)->Applied{
    let failed=||Applied{failed:choices.clone(),..Default::default()};
    if choices.is_empty() || !choices.is_subset(&policy().collect()) {return failed();}
    match reg.get(REGISTERED,APP){
        Ok(None)=>{}
        Ok(Some(root)) if root.eq_ignore_ascii_case(ROOT)=>{}
        _=>return failed(),
    }
    if add(reg,&base(exe)).is_err(){return failed();}
    let mut result=Applied::default();
    for ext in policy() {
        match change(reg,exe,ext,choices.contains(ext)) {
            Ok(true)=>{result.retained.insert(ext);}
            Err(_)=>{result.failed.insert(ext);}
            _=>{}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Extension,Registry,Result,Selection,registered,update};
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Fake {
        data:BTreeMap<(String,String),String>,
        current:Selection,
        deny:Option<String>,
    }
    impl Registry for Fake {
        fn get(&self,k:&str,n:&str)->Result<Option<String>>{Ok(self.data.get(&(k.to_owned(),n.to_owned())).cloned())}
        fn set(&mut self,k:&str,n:&str,v:&str)->Result<()>{
            anyhow::ensure!(!k.contains("UserChoice") && Some(n)!=self.deny.as_deref());
            self.data.insert((k.to_owned(),n.to_owned()),v.to_owned());
            Ok(())
        }
        fn remove(&mut self,k:&str,n:&str)->Result<()>{
            self.data.remove(&(k.to_owned(),n.to_owned()));
            Ok(())
        }
        fn is_default(&self,ext:Extension)->Result<bool>{Ok(self.current.contains(ext))}
    }

    #[test]
    fn windows_registration_keeps_defaults_other_programs_and_failed_choices_separate()->Result<()>{
        let mut reg=Fake::default();
        let exe=r"C:\Books & Files\리더.exe";
        reg.set(r"Software\BookManager\Capabilities\FileAssociations",".zip","BookManager.zip")?;
        let old=reg.data.clone();
        assert!(update(&mut reg,exe,&Selection::new()).failed.is_empty());
        assert!(!update(&mut reg,exe,&Selection::from(["exe"])).failed.is_empty());
        assert_eq!(reg.data,old);
        reg.deny=Some(".pdf".into());
        let result=update(&mut reg,exe,&Selection::from(["pdf","zip","rar","epub"]));
        assert_eq!(result.failed,Selection::from(["pdf"]));
        for ext in ["zip","rar","epub"] {assert!(registered(&reg,ext,exe)?);}
        assert!(!registered(&reg,"pdf",exe)?);
        let cmd=reg.get(r"Software\Classes\BookManager.Native.zip\shell\open\command","")?.unwrap();
        assert_eq!(cmd,r#""C:\Books & Files\리더.exe" "%1""#);
        reg.current.insert("zip");
        reg.deny=None;
        let other=r"Software\Classes\BookManager.Native.rar\DefaultIcon";
        reg.set(other,"","Other icon")?;
        let result=update(&mut reg,exe,&Selection::from(["pdf"]));
        assert_eq!(result.retained,Selection::from(["zip"]));
        assert!(registered(&reg,"pdf",exe)? && registered(&reg,"zip",exe)?);
        assert!(!registered(&reg,"epub",exe)? && !registered(&reg,"rar",exe)?);
        assert_eq!(reg.get(other,"")?.as_deref(),Some("Other icon"));
        for (k,v) in old {assert_eq!(reg.data[&k],v);}
        Ok(())
    }
}
