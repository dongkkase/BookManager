use super::*;
use sha2::{Digest,Sha256};
use std::collections::BTreeMap;

pub const API_FIELDS:[(Key,Key);8]=[
    ("yes24","YES24"),("google","Google Books"),("vine","Comic Vine"),
    ("hardcover","Hardcover"),("naver_client_id","네이버 Client ID"),("naver_client_secret","네이버 Client Secret"),
    ("ai_gemini_key","Gemini"),("ai_openai_key","OpenAI"),
];

pub(super) fn revision(keys:&Value)->[u8;32] {
    Sha256::digest(keys.to_string().as_bytes()).into()
}

// User-supplied replacements are held only until Save or Cancel. No Debug,
// serialization or readback of credentials through the form.
#[derive(Default)]
pub struct Changes(pub BTreeMap<Key,String>);

fn unchanged<T:PartialEq>(live:&T,old:&T,new:&T)->Result<bool> {
    if old==new {return Ok(false);}
    ensure!(live==old || live==new,"다른 창에서 검색 설정을 변경했습니다. 닫고 다시 열어 확인하세요.");
    Ok(true)
}

fn object(v:&mut Value)->Result<&mut Value> {
    ensure!(v.is_null() || v.is_object(),"기존 검색 설정 형식을 확인하세요.");
    if v.is_null() {*v=json!({});}
    Ok(v)
}

impl Policy {
    pub fn merge(&self,old:&Self,edits:Changes,v:&mut Value)->Result<Self> {
        let live=Policy::read(v);
        object(v)?;
        for p in ALL {
            let new=self.disabled.contains(&p);
            if unchanged(&live.disabled.contains(&p),&old.disabled.contains(&p),&new)? {
                object(&mut v["metadata_api_enabled"])?[p.name()]=json!(!new);
            }
        }
        for (&k,&p) in &self.preferences {
            if unchanged(&live.preferences[k],&old.preferences[k],&p)? {
                ensure!(p==Provider::Unified || ALL.contains(&p),"지원하지 않는 검색원입니다.");
                v[format!("preferred_meta_api_{k}")]=json!(p.name());
            }
        }
        for media in TYPES {
            let key=type_key(media);
            for (i,name) in FILTER_NAMES.into_iter().enumerate() {
                let new=&self.filter(media).0[i];
                if unchanged(&live.filter(media).0[i],&old.filter(media).0[i],new)? {
                    ensure!(new.len()<=2000 && new.iter().all(|s|s.len()<=2048),"제외 항목 수 또는 길이가 한도를 넘었습니다.");
                    object(&mut object(&mut v["metadata_search_settings"])?[key])?[name]=json!(new);
                }
            }
        }
        for (i,k) in PROVIDER_KEYS.into_iter().enumerate() {
            if unchanged(&live.options[i],&old.options[i],&self.options[i])? {
                ensure!(PROVIDER_OPTIONS[i].contains(&self.options[i].as_str()),"지원하지 않는 지역 또는 언어입니다.");
                object(&mut v["metadata_providers"])?[k]=json!(self.options[i]);
            }
        }
        let ai_change=old.ai!=self.ai || edits.0.keys().any(|&k|matches!(k,"ai_openai_key"|"ai_gemini_key"));
        if ai_change {
            let keys=object(&mut v["api_keys"])?;
            if keys.get("ai_gemini_key").is_none() && keys.get("ai_openai_key").is_none() {
                let prior=if live.ai=="OpenAI" {"ai_openai_key"} else {"ai_gemini_key"};
                if let Some(token)=keys["ai_key"].as_str() {keys[prior]=json!(token);}
            }
        }
        if !edits.0.is_empty() {
            ensure!(live.keys_version==old.keys_version,"인증 설정이 변경되었습니다. 다시 열어 확인하세요.");
            for (k,text) in edits.0 {
                ensure!(API_FIELDS.iter().any(|&(key,_)|key==k) && text.is_ascii() && text.len()<=(if k.starts_with("naver_") {1024} else {8192}) && !text.chars().any(char::is_control),
                    "인증 값의 형식을 확인하세요.");
                object(&mut v["api_keys"])?[k]=json!(text.trim());
            }
        }
        if unchanged(&live.ai,&old.ai,&self.ai)? {
            object(&mut v["api_keys"])?["ai_provider"]=json!(self.ai);
        }
        if ai_change {
            let keys=object(&mut v["api_keys"])?;
            let k=if keys["ai_provider"]=="OpenAI" {"ai_openai_key"} else {"ai_gemini_key"};
            keys["ai_key"]=json!(keys[k].as_str().unwrap_or_default());
        }
        for (i,k) in ["ai_gemini_model","ai_openai_model"].into_iter().enumerate() {
            let new=&self.models[i];
            if unchanged(&live.models[i],&old.models[i],new)? {
                ensure!(new.len()<=120 && new.bytes().all(|b|b.is_ascii_alphanumeric() || b"-._".contains(&b)),"모델 이름을 확인하세요.");
                object(&mut v["api_keys"])?[k]=json!(new);
            }
        }
        if unchanged(&live.tag_rules,&old.tag_rules,&self.tag_rules)? {
            ensure!(self.tag_rules.len()<=65536,"태그 규칙이 너무 깁니다.");
            object(&mut v["api_keys"])?["tag_rules"]=json!(self.tag_rules);
        }
        Ok(Policy::read(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrating_old_ai_credentials_never_reuses_one_providers_token_for_another()->Result<()> {
        let mut v=json!({"api_keys":{"ai_provider":"Gemini","ai_key":"test","tts_openai_key":"audio"}});
        let old=Policy::read(&v);
        assert!(old.ai_ready);
        assert_eq!(Access::read(&v).get("ai_gemini_key"),"test");
        let mut next=old.clone();
        next.ai="OpenAI";
        let next=next.merge(&old,Changes::default(),&mut v)?;
        assert!(!next.ai_ready);
        assert_eq!(v["api_keys"]["ai_key"],"");
        assert_eq!(v["api_keys"]["ai_gemini_key"],"test");
        let edits=Changes(BTreeMap::from([("ai_openai_key","new".into())]));
        let registered=next.merge(&next,edits,&mut v)?;
        assert_eq!(v["api_keys"]["ai_key"],"new");
        let cleared=registered.merge(&registered,Changes(BTreeMap::from([("ai_openai_key",String::new())])),&mut v)?;
        assert!(!cleared.ai_ready);
        assert_eq!(v["api_keys"]["ai_key"],"");
        assert_eq!(v["api_keys"]["tts_openai_key"],"audio");
        v["api_keys"]["ai_key"]=json!("stale");
        assert!(!Policy::read(&v).ai_ready);
        assert_eq!(Access::read(&v).get("ai_openai_key"),"");
        Ok(())
    }

    #[test]
    fn separate_search_preferences_and_unknown_config_keys_survive_concurrent_saves()->Result<()> {
        let mut live=json!({"libraries":["/keep"],"api_keys":{"other":"untouched","yes24":"old"},
            "metadata_search_settings":{"txt":{"custom":true},"epub":{"excludedTags":["old"]}}});
        let old=Policy::read(&live);
        let mut next=old.clone();
        next.filters.get_mut("txt").unwrap().toggle(2,"tag");
        next.preferences.insert("comic",Provider::Vine);
        next.disabled.insert(Provider::Kobo);
        next.options[0]="KR".into();
        live["metadata_search_settings"]["epub"]["excludedTags"]=json!(["new"]);
        live["api_keys"]["yes24"]=json!("changed");
        next.merge(&old,Changes::default(),&mut live)?;
        assert_eq!(live["metadata_search_settings"]["epub"]["excludedTags"],json!(["new"]));
        assert_eq!(live["metadata_search_settings"]["txt"],json!({"custom":true,"excludedTags":["tag"]}));
        assert_eq!(live["preferred_meta_api_comic"],"Vine");
        assert_eq!(live["metadata_api_enabled"]["Kobo"],false);
        assert_eq!(live["api_keys"]["other"],"untouched");
        assert_eq!(live["metadata_providers"]["itunes_country"],"KR");
        let mut edits=Changes::default();
        edits.0.insert("yes24",String::new());
        assert!(old.merge(&old,edits,&mut live).is_err());
        assert_eq!(live["api_keys"]["yes24"],"changed");
        live["metadata_search_settings"]["txt"]["excludedTags"]=json!(["another"]);
        assert!(next.merge(&old,Changes::default(),&mut live).is_err());
        Ok(())
    }
}
