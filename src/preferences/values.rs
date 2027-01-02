//! Keep only the fields owned by this panel in memory. API keys and the
//! library tree have their own editors and never pass through this draft.
use crate::{launch::viewer::TYPES,settings::Motion,work::renamer::Options};
use crate::custom_media::{Collection, Kind};
use std::collections::BTreeMap;
use anyhow::{Result,ensure};
use serde::{Serialize,Deserialize};
use serde_json::Value;

pub(crate) use crate::work::limits::{core_limit,cores};

#[derive(Clone,PartialEq,Eq,Debug,Serialize,Deserialize)]
#[serde(default)]
pub(crate) struct Values {
    pub language:String,
    pub font_family:String,
    pub font_scale:u16,
    pub motion_preference:Motion,
    pub comic_button_sound:bool,
    pub loading_images: Collection,
    pub completion_sounds: Collection,
    // Earlier Rust builds stored a local override. It belongs to the workspace
    // until the user explicitly chooses how both apps should animate.
    #[serde(skip)]
    pub local_motion:Option<Motion>,
    pub viewer_paths:BTreeMap<String,String>,
    pub hardware_acceleration:bool,
    pub pass_skip_meta:bool,
    pub telemetry_error_reports:bool,
    pub telemetry_usage_stats:bool,
    #[serde(flatten)]
    pub archive:Options,
}

impl Default for Values {
    fn default()->Self {
        Self{language:"ko".into(),font_family:"Noto Sans KR".into(),font_scale:100,
            motion_preference:Motion::Full,comic_button_sound:true,local_motion:None,
            loading_images:Collection::default(),completion_sounds:Collection::default(),
            viewer_paths:BTreeMap::new(),hardware_acceleration:true,pass_skip_meta:false,telemetry_error_reports:true,
            telemetry_usage_stats:true,archive:Options::default()}
    }
}

impl Values {
    pub fn read(raw:&Value)->Self {
        let archive=Options::read(raw);
        let flag=|s:&str,d|raw[s].as_bool().unwrap_or(d);
        let lang=["language","lang"].iter().filter_map(|&k|raw[k].as_str())
            .find(|&s|matches!(s,"en"|"ko"|"ja")).unwrap_or("ko");
        let font=raw["font_family"].as_str().map(str::trim).filter(|s|!s.is_empty()
            && s.len()<=512 && !s.chars().any(char::is_control)).unwrap_or("Noto Sans KR");
        let scale=raw["font_scale"].as_i64().or_else(||raw["font_scale"].as_str()?.parse().ok()).unwrap_or(100).clamp(80,155);
        let viewer_paths=TYPES.into_iter().filter_map(|kind|{
            let value=raw["viewer_paths"][kind].as_str()?.trim();
            (!value.is_empty() && value.len()<=32768 && !value.chars().any(char::is_control))
                .then(||(kind.to_owned(),value.to_owned()))
        }).collect();
        Self{language:lang.to_owned(),viewer_paths,font_family:crate::interface::canonical(font).to_owned(),font_scale:scale as u16,archive,
            motion_preference:Motion::preference(raw["motion_preference"].as_str().unwrap_or_default()),local_motion:None,
            comic_button_sound:flag("comic_button_sound",true),
            loading_images:Collection::read(&raw["loading_images"], Kind::Image),
            completion_sounds:Collection::read(&raw["completion_sounds"], Kind::Sound),
            hardware_acceleration:flag("hardware_acceleration",true),pass_skip_meta:flag("pass_skip_meta",false),
            telemetry_error_reports:flag("telemetry_error_reports",true),telemetry_usage_stats:flag("telemetry_usage_stats",true)}
    }

    pub fn motion(&self)->Motion {self.local_motion.unwrap_or(self.motion_preference)}

    pub fn choose_motion(&mut self,mode:Motion) {
        self.local_motion=None;
        self.motion_preference=mode;
    }

    fn encoded(&self)->Result<Value>{Ok(serde_json::to_value(self)?)}

    pub(crate) fn commit(&self,before:&Self,raw:&mut Value)->Result<Self>{
        let base=before.encoded()?;
        let current=Self::read(raw).encoded()?;
        let next=self.encoded()?;
        let mut result=raw.clone();
        for (key,value) in next.as_object().unwrap(){
            let link=key=="motion_preference" && before.local_motion.is_some() && self.local_motion.is_none();
            if !link && *value==base[key]{continue;}
            if key=="viewer_paths" {
                for kind in TYPES {
                    let old=&base[key][kind];
                    let other=&current[key][kind];
                    if *old==value[kind] {continue;}
                    ensure!(*other==*old || *other==value[kind],
                        "다른 창에서 같은 형식의 뷰어를 바꿨습니다. 다시 불러온 뒤 확인하세요.");
                    ensure!(result[key].is_null() || result[key].is_object(),"뷰어 경로 설정을 확인하세요.");
                    result[key][kind]=Value::String(value[kind].as_str().unwrap_or_default().into());
                }
                continue;
            }
            ensure!(current[key]==base[key] || current[key]==*value,
                "다른 창에서 같은 설정을 바꿨습니다. 다시 불러온 뒤 확인하세요.");
            result[key]=value.clone();
            Options::sync_ui_key(&mut result, key, value);
            let alias=match key.as_str(){
                "language"=>"lang","backup_on"=>"backup","flatten_folders"=>"flatten",
                "webp_conversion"=>"convert_webp",_=>continue,
            };
            result[alias]=value.clone();
        }
        let mut saved=Self::read(&result);
        saved.local_motion=self.local_motion;
        *raw=result;
        Ok(saved)
    }

    pub fn reconcile(saved:&Self,submitted:&Self,latest:&Self)->Result<Self>{
        let mut merged=saved.encoded()?;
        let local=if latest.local_motion!=submitted.local_motion {latest.local_motion}else{saved.local_motion};
        let submitted=submitted.encoded()?;
        let edited=latest.encoded()?;
        for (key,v) in edited.as_object().unwrap() {
            if key=="viewer_paths" {
                for kind in TYPES {
                    if v[kind]!=submitted[key][kind]{merged[key][kind]=v[kind].clone();}
                }
            }else if *v!=submitted[key]{merged[key]=v.clone();}
        }
        let mut draft=Self::read(&merged);
        draft.local_motion=local;
        Ok(draft)
    }

    pub fn requires_reset(&self,old:&Self)->bool {
        self.archive.format!=old.archive.format || self.archive.quality!=old.archive.quality || self.archive.webp!=old.archive.webp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn media_lists_merge_independently_and_detect_stale_deletions() -> Result<()> {
        let image = "c38536e44c7846ffa591dc7bf436596f.gif";
        let mut raw = json!({"completion_sound":"complete.wav","play_sound":false,
            "loading_images":{"selected":image,"items":[{"id":image,"name":"달.gif"}]}});
        let old = Values::read(&raw);
        assert_eq!(old.loading_images.index(), Some(0));
        let mut next = old.clone();
        next.completion_sounds.random = true;
        raw["loading_images"]["random"] = true.into();
        let saved = next.commit(&old, &mut raw)?;
        assert!(saved.loading_images.random && saved.completion_sounds.random);
        assert_eq!(saved.archive, old.archive);
        assert!(!saved.requires_reset(&old));
        let mut latest = next.clone();
        latest.completion_sounds.random = false;
        let merged = Values::reconcile(&saved, &next, &latest)?;
        assert!(merged.loading_images.random && !merged.completion_sounds.random);
        assert_eq!(merged.loading_images.selected.as_deref(), Some(image));
        next.loading_images = Collection::default();
        let before = raw.clone();
        assert!(next.commit(&old, &mut raw).is_err());
        assert_eq!(raw, before);
        Ok(())
    }

    #[test]
    fn comic_button_sound_is_independent_of_completion_notifications() -> Result<()> {
        let mut raw = json!({"play_sound":false, "completion_sound":"complete.wav"});
        let old = Values::read(&raw);
        assert!(old.comic_button_sound);
        let mut next = old.clone();
        next.comic_button_sound = false;
        let saved = next.commit(&old, &mut raw)?;
        assert!(!saved.comic_button_sound && !Values::read(&raw).comic_button_sound);
        assert_eq!(saved.archive, old.archive);
        assert!(!saved.requires_reset(&old));
        assert_eq!(raw, json!({"play_sound":false, "completion_sound":"complete.wav", "comic_button_sound":false}));
        Ok(())
    }

    #[test]
    fn motion_is_shared_only_on_explicit_selection_and_respects_other_writers()->Result<()> {
        let mut raw=json!({"motion_preference":"reduce","unrelated":2});
        let mut old=Values::read(&raw);
        assert_eq!(old.motion(),Motion::Reduced);
        old.local_motion=Some(Motion::Full);
        let mut next=old.clone();
        next.font_scale=115;
        let old=next.commit(&old,&mut raw)?;
        assert_eq!(old.motion(),Motion::Full);
        assert_eq!(raw["motion_preference"],"reduce");
        assert!(raw.get("local_motion").is_none());
        let mut request=old.clone();
        request.choose_motion(Motion::Reduced);
        raw["motion_preference"]="system".into();
        assert!(request.commit(&old,&mut raw).is_err());
        assert_eq!(raw["motion_preference"],"system");
        raw["motion_preference"]="reduce".into();
        let saved=request.commit(&old,&mut raw)?;
        assert_eq!(saved.motion(),Motion::Reduced);
        assert_eq!(saved.local_motion,None);
        assert_eq!(raw,json!({"motion_preference":"reduced","font_scale":115,"unrelated":2}));
        let mut edited=request.clone();
        edited.choose_motion(Motion::System);
        assert_eq!(Values::reconcile(&saved,&request,&edited)?.motion(),Motion::System);
        assert_eq!(Values::reconcile(&old,&old,&request)?.motion(),Motion::Reduced);
        assert_eq!(Values::read(&json!({"motion_preference":"bad"})).motion(),Motion::Full);
        Ok(())
    }

    #[test]
    fn viewer_programs_are_merged_per_format_and_unknown_paths_survive()->Result<()> {
        let mut raw=json!({"viewer_path":"old","viewer_paths":{"comic":" one ","pdf":"two","unrecognized":"other"}});
        let old=Values::read(&raw);
        assert_eq!(old.viewer_paths["comic"],"one");
        let mut submit=old.clone();
        submit.viewer_paths.remove("pdf");
        raw["viewer_paths"]["comic"]="elsewhere".into();
        let saved=submit.commit(&old,&mut raw)?;
        assert_eq!(saved.viewer_paths["comic"],"elsewhere");
        assert_eq!(raw["viewer_paths"]["unrecognized"],"other");
        assert_eq!(raw["viewer_paths"]["pdf"],"");
        assert_eq!(raw["viewer_path"],"old");
        let mut editing=submit.clone();
        editing.viewer_paths.insert("epub".into(),"book app".into());
        let next=Values::reconcile(&saved,&submit,&editing)?;
        assert_eq!(next.viewer_paths["epub"],"book app");
        assert_eq!(next.viewer_paths["comic"],"elsewhere");
        raw["viewer_paths"]["epub"]="different".into();
        let before=raw.clone();
        assert!(next.commit(&saved,&mut raw).is_err());
        assert_eq!(raw,before);
        Ok(())
    }

    #[test]
    fn writes_only_dirty_fields_and_merges_changes_during_save()->Result<()> {
        let mut raw=json!({"lang":"ja","font_scale":105,"custom_unknown":32,"backup":false,
            "api_keys":{"private":"test"},"library_entries":[{"path":"test"}]});
        let old=Values::read(&raw);
        assert!(!old.archive.backup);
        let mut submitted=old.clone();
        submitted.archive.backup=true;
        submitted.language="en".into();
        raw["telemetry_usage_stats"]=false.into();
        let saved=submitted.commit(&old,&mut raw)?;
        assert_eq!(raw["lang"],"en");
        assert_eq!(raw["language"],"en");
        assert_eq!(raw["backup"],true);
        assert_eq!(raw["backup_on"],true);
        assert_eq!(raw["api_keys"]["private"],"test");
        assert!(raw.get("max_threads").is_none());
        assert_eq!(raw["custom_unknown"],32);
        let mut editing=submitted.clone();
        editing.archive.backup=false;
        editing.font_scale=115;
        let draft=Values::reconcile(&saved,&submitted,&editing)?;
        assert_eq!(draft.font_scale,115);
        assert!(!draft.archive.backup && !draft.telemetry_usage_stats);
        assert_eq!(draft.language,"en");
        assert!(!draft.requires_reset(&old));
        editing.archive.quality=85;
        assert!(editing.requires_reset(&draft));
        Ok(())
    }

    #[test]
    fn conflicts_are_atomic_and_thread_bounds_match_small_and_large_machines(){
        assert_eq!([0,1,2,4,5,8,12].map(core_limit),[1,1,1,3,3,6,10]);
        let mut raw=json!({"language":"ko","font_scale":100});
        let old=Values::read(&raw);
        let mut edited=old.clone();
        edited.language="ja".into();
        edited.font_scale=145;
        raw["language"]="en".into();
        let before=raw.clone();
        assert!(edited.commit(&old,&mut raw).is_err());
        assert_eq!(before,raw);
    }
}
