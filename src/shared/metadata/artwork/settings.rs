use super::*;
use crate::providers::{self,Provider,Policy};

const SLOT:&str="folder_cover_editor_options";

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct Choices {
    pub options:Options,
    pub group:bool,
    pub source:Provider,
}

impl Default for Choices {
    fn default()->Self {
        Self{options:Options{backup:true,..Default::default()},group:true,source:Provider::Unified}
    }
}

impl Choices {
    fn read(data:&Value)->Self {
        let v=&data[SLOT];
        Self{
            group:v["coverScope"]!="individual",
            options:Options{
                backup:v["backup"].as_bool().unwrap_or(true),
                prepend:v["mode"]=="add",
                renumber:v["renumber"].as_bool().unwrap_or(v["mode"]=="add"),
            },
            source:providers::ALL.into_iter().find(|s|v["apiSource"]==s.name()).unwrap_or(Provider::Unified),
        }
    }

    fn json(self)->Value {
        json!({
            "mode":if self.options.prepend {"add"} else {"replace"},
            "backup":self.options.backup,
            "renumber":self.options.renumber,
            "coverScope":if self.group {"group"} else {"individual"},
            "apiSource":self.source.name(),
        })
    }

    fn apply(self,old:Self,data:&mut Value)->Result<Self> {
        let current=Self::read(data).json();
        let last=old.json();
        let next=self.json();
        if data[SLOT].is_null() {data[SLOT]=json!({});}
        ensure!(data[SLOT].is_object(),"표지 설정 형식이 달라졌습니다.");
        for k in ["mode","backup","renumber","coverScope","apiSource"] {
            if last[k]==next[k] {continue;}
            ensure!(last[k]==current[k] || next[k]==current[k],"다른 창에서 같은 표지 설정을 바꿨습니다.");
            data[SLOT][k]=next[k].clone();
        }
        Ok(Self::read(data))
    }
}

impl Shared {
    pub(crate) fn cover_choices(&self)->Result<(Choices,Policy)> {
        let data=&self.settings()?.value;
        Ok((Choices::read(data),Policy::read(data)))
    }

    pub(crate) fn save_cover_choices(&self,old:Choices,next:Choices)->Result<Choices> {
        let mut s=self.settings()?;
        let result=next.apply(old,&mut s.value)?;
        s.commit(||Ok(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_options_keep_other_device_changes_and_reject_same_key_changes()->Result<()> {
        let mut data=json!({SLOT:{"mode":"add","backup":false,"unknown":31},"other":12});
        let mut old=Choices::read(&data);
        assert!(old.options.prepend && !old.options.backup && old.options.renumber);
        let mut next=old;
        next.source=Provider::Anilist;
        next.group=false;
        data[SLOT]["backup"]=json!(true);
        let saved=next.apply(old,&mut data)?;
        assert_eq!(data[SLOT]["apiSource"],"Anilist");
        assert_eq!(data[SLOT]["coverScope"],"individual");
        assert!(saved.options.backup);
        assert_eq!(data[SLOT]["unknown"],31);
        assert_eq!(data["other"],12);
        old=saved;
        data[SLOT]["apiSource"]=json!("YES24");
        assert!(Choices{source:Provider::Kobo,..old}.apply(old,&mut data).is_err());
        assert_eq!(data[SLOT]["apiSource"],"YES24");
        Ok(())
    }
}
