use super::*;
use serde_json::json;
use crate::narration::{cloud::auth,options::Engine};

const NAMES:[&str;2]=["tts_openai_key","tts_google_key"];

fn secret(j:&Value,i:usize)->&str {
    j["api_keys"][NAMES[i]].as_str().unwrap_or_default().trim()
}

#[derive(Clone,Default)]
pub(crate) struct Credentials([Option<String>;2]);

impl Credentials {
    pub(crate) fn editor_keys(value: &Value) -> [String; 2] {
        std::array::from_fn(|i| secret(value, i).to_owned())
    }

    pub(super) fn from(j:&Value)->Self {
        Self(std::array::from_fn(|i|{
            let s=secret(j,i);
            (!s.is_empty()).then(||leaf::neural::model::hash(s.as_bytes()))
        }))
    }

    pub fn present(&self,i:usize)->bool {self.0[i].is_some()}

    fn patch(&self,value:&mut Value,changes:[Option<String>;2])->Result<Self> {
        let live=Self::from(value);
        ensure!(changes.iter().enumerate().all(|(i,v)|v.is_none() || self.0[i]==live.0[i]),
            "다른 창에서 음성 인증 정보를 변경했습니다. 설정을 다시 여세요.");
        for (i,change) in changes.into_iter().enumerate() {
            let Some(change)=change else {continue;};
            ensure!(value["api_keys"].is_null() || value["api_keys"].is_object(),"기존 API 설정을 확인하세요.");
            value["api_keys"][NAMES[i]]=json!(change.trim());
        }
        Ok(Self::from(value))
    }
}

// New values can only come from an explicit paste or file choice.
// A read of the shared profile stores just presence and revision.
#[derive(Clone)]
pub(crate) struct Draft {
    pub original:Credentials,
    edits:[Option<String>;2],
}

impl Draft {
    pub fn new(original:Credentials)->Self {Self {original,edits:Default::default()}}

    pub fn dirty(&self)->bool {self.edits.iter().any(Option::is_some)}

    pub fn staged(&self,i:usize)->Option<bool> {
        self.edits[i].as_ref().map(|v|!v.is_empty())
    }

    pub fn stage(&mut self,i:usize,value:&str)->Result<()> {
        let text=value.trim();
        ensure!(!text.is_empty() && value.len()<=128*1024,"비어 있지 않은 인증 정보를 확인하세요.");
        if i==0 {auth::openai(text)?;}
        self.edits[i]=Some(text.to_owned());
        Ok(())
    }

    pub fn toggle_delete(&mut self,i:usize) {
        if self.edits[i].take().is_none() && self.original.present(i) {
            self.edits[i]=Some(String::new());
        }
    }

    pub(super) fn validate(&self)->Result<()> {validate(&self.edits)}

    pub(super) fn apply(&self,value:&mut Value)->Result<Credentials> {
        self.original.patch(value,self.edits.clone())
    }
}

fn validate(changes:&[Option<String>;2])->Result<()> {
    for (i,v) in changes.iter().enumerate() {
        if let Some(raw)=v.as_ref().map(|s|s.trim()).filter(|s|!s.is_empty()) {
            if i==0 {auth::openai(raw)?;} else {auth::Google::parse(raw)?;}
        }
    }
    Ok(())
}

impl Shared {
    pub fn voice_status(&self)->Result<Credentials> {
        Ok(Credentials::from(&self.settings()?.value))
    }

    pub fn voice_key(&self,engine:Engine)->Result<String> {
        let i=match engine {Engine::Openai=>0,Engine::Google=>1,_=>anyhow::bail!("클라우드 음성이 아닙니다.")};
        let key=secret(&self.settings()?.value,i).to_owned();
        if key.is_empty() {
            if engine == Engine::Google {
                anyhow::bail!("설정 > 음성 읽기 > TTS API에서 Google TTS 인증 정보를 입력하세요.");
            }
            anyhow::bail!("설정 > 음성 읽기 > TTS API에서 OpenAI TTS API Key를 입력하세요.");
        }
        Ok(key)
    }

    pub fn save_voice_keys(&self,old:&Credentials,changes:[Option<String>;2])->Result<Credentials> {
        validate(&changes)?;
        let mut settings=self.settings()?;
        let result=old.patch(&mut settings.value,changes)?;
        settings.commit(||Ok(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_draft_reverts_staged_edits_and_keeps_valid_input_on_rejection()->Result<()> {
        let mut raw=json!({"api_keys":{"tts_openai_key":"existing","ai_openai_key":"cover"}});
        let mut editor=Draft::new(Credentials::from(&raw));
        assert_eq!(editor.staged(0),None);
        assert_eq!(editor.staged(1),None);
        editor.stage(0,"  replacement ")?;
        assert!(editor.stage(0,"bad\nvalue").is_err());
        assert!(editor.stage(1,"  ").is_err());
        assert!(editor.stage(1,&"x".repeat(128*1024+1)).is_err());
        assert_eq!(editor.staged(0),Some(true));
        assert_eq!(editor.staged(1),None);
        editor.stage(1,"{}")?;
        assert!(editor.validate().is_err());
        editor.toggle_delete(1);
        editor.validate()?;
        assert!(editor.apply(&mut raw)?.present(0));
        assert_eq!(raw["api_keys"]["tts_openai_key"],"replacement");
        assert_eq!(raw["api_keys"]["ai_openai_key"],"cover");
        assert!(raw["api_keys"]["tts_google_key"].is_null());
        editor.toggle_delete(0);
        assert!(!editor.dirty());
        editor.toggle_delete(0);
        assert_eq!(editor.staged(0),Some(false));
        assert!(editor.apply(&mut raw).is_err());
        editor.toggle_delete(0);
        assert!(!editor.dirty());
        Ok(())
    }

    #[test]
    fn separate_keys_and_stale_edits() {
        let mut j=json!({"api_keys":{"ai_openai_key":"metadata","tts_google_key":"existing"},"other":42});
        let start=Credentials::from(&j);
        assert!(!start.present(0) && start.present(1));
        j["api_keys"]["tts_google_key"]=json!("modified");
        assert!(start.patch(&mut j,[Some("one".into()),Some(String::new())]).is_err());
        assert!(j["api_keys"]["tts_openai_key"].is_null());
        let current=start.patch(&mut j,[Some("voice".into()),None]).unwrap();
        assert_eq!(secret(&j,1),"modified");
        assert_eq!(secret(&j,0),"voice");
        current.patch(&mut j,[None,Some(String::new())]).unwrap();
        assert_eq!(secret(&j,1),"");
        assert_eq!(j["api_keys"]["ai_openai_key"],"metadata");
        assert_eq!(j["other"],42);
    }
}
