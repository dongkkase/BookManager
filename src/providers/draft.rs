//! Metadata settings share the ordinary Apply/Cancel boundary. Only keys
//! entered during this edit can be held here. Existing credentials stay in
//! the shared settings file, represented in Policy by status and revision.
use super::{API_FIELDS, Changes, Key, Policy, Provider, ALL, TYPES, type_key};
use anyhow::{ensure,Result};
use std::{collections::BTreeMap,sync::Arc};

#[derive(Clone)]
pub(crate) struct Draft {
    original: Policy,
    pub current: Policy,
    replacements: BTreeMap<Key,Arc<str>>,
}

impl Draft {
    pub fn new(policy:Policy)->Self {
        Self { original:policy.clone(),current:policy,replacements:BTreeMap::new() }
    }

    pub fn dirty(&self)->bool {
        !self.replacements.is_empty() || self.original!=self.current
    }

    pub fn staged(&self,key:Key)->Option<bool> {
        self.replacements.get(key).map(|value|!value.is_empty())
    }

    pub fn configured(&self,provider:Provider)->bool {
        provider.key().is_none_or(|key|self.staged(key).unwrap_or(self.current.keys_present.contains(key)))
    }

    pub fn replace(&mut self,key:Key,value:Option<&str>,saving:bool)->Result<()> {
        let text=value.unwrap_or_default().trim();
        ensure!(API_FIELDS.iter().any(|&(k,_)|k==key) && (value.is_none() || !text.is_empty())
            && text.len()<=if key.starts_with("naver_") {1024}else{8192}
            && text.is_ascii() && !text.chars().any(char::is_control),"인증 값의 형식을 확인하세요.");
        if text.is_empty() && !saving && !self.original.keys_present.contains(key) {
            self.replacements.remove(key);
        } else {
            self.replacements.insert(key,Arc::from(text));
        }
        Ok(())
    }

    pub fn revert(&mut self,key:Key) {
        self.replacements.remove(key);
    }

    pub fn invalidates_cache(&self)->bool {
        !self.replacements.is_empty() || self.current.options!=self.original.options
    }

    pub fn commit(&self,raw:&mut serde_json::Value)->Result<Policy> {
        let changes=Changes(self.replacements.iter().map(|(&k,v)|(k,v.to_string())).collect());
        self.current.merge(&self.original,changes,raw)
    }

    // The settings file may have changed in a different window. Reapply
    // only the edits made after the submitted snapshot to the saved policy.
    pub fn acknowledge(&mut self,submitted:&Self,saved:Policy) {
        let mut merged=saved.clone();
        let now=&self.current;
        let sent=&submitted.current;
        for provider in ALL {
            if now.disabled.contains(&provider)!=sent.disabled.contains(&provider) {
                if now.disabled.contains(&provider) {merged.disabled.insert(provider);}
                else {merged.disabled.remove(&provider);}
            }
        }
        fn pending<T:PartialEq+Clone>(now:&T,sent:&T,saved:&mut T) {
            if now!=sent {saved.clone_from(now);}
        }
        for (kind,choice) in &now.preferences {
            pending(choice,&sent.preferences[kind],merged.preferences.get_mut(kind).unwrap());
        }
        for media in TYPES {
            let fields=&mut merged.filters.get_mut(type_key(media)).unwrap().0;
            for (i,field) in fields.iter_mut().enumerate() {
                pending(&now.filter(media).0[i],&sent.filter(media).0[i],field);
            }
        }
        for (i,option) in merged.options.iter_mut().enumerate() {
            pending(&now.options[i],&sent.options[i],option);
        }
        for (i,model) in merged.models.iter_mut().enumerate() {
            pending(&now.models[i],&sent.models[i],model);
        }
        pending(&now.ai,&sent.ai,&mut merged.ai);
        pending(&now.tag_rules,&sent.tag_rules,&mut merged.tag_rules);
        self.replacements.retain(|key,value|submitted.replacements.get(key)!=Some(value)
            && (!value.is_empty() || saved.keys_present.contains(key)));
        self.original=saved;
        self.current=merged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use crate::publication::metadata::Media;

    #[test]
    fn independent_changes_are_retained_including_edits_while_saving()->Result<()> {
        let mut raw=json!({"api_keys":{"yes24":"old","tts_openai_key":"voice"}});
        let mut editor=Draft::new(Policy::read(&raw));
        assert!(!editor.dirty());
        editor.current.disabled.insert(Provider::Kmas);
        editor.current.models[0]="model-test".into();
        editor.current.tag_rules="sf -> SF".into();
        editor.replace("yes24",None,false)?;
        assert!(!editor.configured(Provider::Yes24));
        let submitted=editor.clone();
        editor.current.disabled.remove(&Provider::Kmas);
        editor.current.tag_rules="sf -> 공상과학".into();
        editor.current.filters.get_mut("pdf").unwrap().0[1]=vec!["draft".into()];
        editor.replace("yes24",Some("new"),true)?;
        raw["metadata_api_enabled"]=json!({(Provider::Google.name()):false});
        raw["metadata_search_settings"]=json!({"pdf":{"excludedTags":["outside"]}});
        let saved=submitted.commit(&mut raw)?;
        assert_eq!(raw["api_keys"]["tts_openai_key"],"voice");
        assert_eq!(raw["api_keys"]["yes24"],"");
        assert!(saved.disabled.contains(&Provider::Kmas));
        editor.acknowledge(&submitted,saved);
        assert!(editor.dirty());
        assert!(editor.current.disabled.contains(&Provider::Google));
        assert!(!editor.current.disabled.contains(&Provider::Kmas));
        assert_eq!(editor.current.filter(Media::Pdf).0[2],["outside"]);
        assert_eq!(editor.current.filter(Media::Pdf).0[1],["draft"]);
        assert!(editor.configured(Provider::Yes24));
        let second=editor.clone();
        let saved=second.commit(&mut raw)?;
        editor.acknowledge(&second,saved);
        assert!(!editor.dirty());
        assert_eq!(raw["api_keys"]["yes24"],"new");
        assert_eq!(raw["api_keys"]["tag_rules"],"sf -> 공상과학");
        assert_eq!(raw["api_keys"]["tts_openai_key"],"voice");
        Ok(())
    }

    #[test]
    fn secrets_never_appear_as_initial_edits_and_invalid_replacements_are_ignored()->Result<()> {
        let raw=json!({"api_keys":{"yes24":"mock"}});
        let mut editor=Draft::new(Policy::read(&raw));
        assert!(editor.configured(Provider::Yes24));
        assert_eq!(editor.staged("yes24"),None);
        assert!(editor.replace("yes24",Some("  "),false).is_err());
        assert!(editor.replace("yes24",Some("line\nbreak"),false).is_err());
        assert!(editor.replace("naver_client_id",Some(&"x".repeat(1025)),false).is_err());
        assert!(editor.replace("tts_openai_key",Some("voice"),false).is_err());
        assert!(!editor.dirty());
        editor.replace("google",Some("  inserted  "),false)?;
        assert!(editor.configured(Provider::Google) && editor.invalidates_cache());
        editor.replace("google",None,false)?;
        assert!(!editor.dirty());
        editor.replace("google",Some("submitted"),false)?;
        let submitted=editor.clone();
        editor.replace("google",None,true)?;
        let mut raw=raw;
        let updated=submitted.commit(&mut raw)?;
        editor.acknowledge(&submitted,updated);
        assert_eq!(editor.staged("google"),Some(false));
        assert!(!editor.configured(Provider::Google) && editor.dirty());
        Ok(())
    }
}
