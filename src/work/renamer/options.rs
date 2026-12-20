use crate::work::limits;
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::path::{Path,PathBuf};

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    #[serde(rename="rename_pattern_idx")]
    pub pattern:usize,
    #[serde(rename="custom_text")]
    pub custom:String,
    #[serde(rename="start_num")]
    pub start:usize,
    #[serde(rename="keep_internal_name")]
    pub keep:bool,
    #[serde(rename="renamer_default_cap_opt")]
    pub optimize:bool,
    #[serde(rename="renamer_default_exif_opt")]
    pub strip:bool,
    #[serde(rename="backup_on")]
    pub backup:bool,
    #[serde(rename="flatten_folders")]
    pub flatten:bool,
    #[serde(rename="webp_conversion")]
    pub webp:bool,
    #[serde(rename="img_quality")]
    pub quality:u8,
    #[serde(rename="target_format")]
    pub format:String,
    #[serde(rename="renamer_archive_compression")]
    pub compression:String,
    #[serde(rename="file_processing_log_enabled")]
    pub logging:bool,
    #[serde(rename="file_processing_log_detailed")]
    pub detailed:bool,
    pub play_sound:bool,
    #[serde(rename="completion_sound")]
    pub sound:String,
    pub max_threads:usize,
}

impl Default for Options {
    fn default()->Self {
        Self{pattern:0,custom:String::new(),start:0,keep:false,optimize:false,strip:false,backup:true,
            flatten:false,webp:false,quality:100,format:"none".into(),compression:"auto".into(),logging:false,detailed:false,
            play_sound:true,sound:"Default.wav".into(),max_threads:limits::default_workers()}
    }
}

pub const FORMATS:[&str;5]=["none","zip","cbz","cbr","7z"];
pub const MODES:[&str;3]=["auto","fast","maximum"];

impl Options {
    pub fn read(raw:&Value)->Self {
        let flag=|key:&str|raw[key].as_bool().unwrap_or(false);
        let int=|key:&str|raw[key].as_u64().or_else(||raw[key].as_str()?.parse().ok());
        let choice=|key:&str,items:&[&str]|{
            let requested=raw[key].as_str().unwrap_or("").trim_start_matches('.');
            items.iter().find(|item|item.eq_ignore_ascii_case(requested)).unwrap_or(&items[0]).to_string()
        };
        let sound=raw["completion_sound"].as_str().filter(|s|!s.is_empty() && s.len()<=512 && !s.chars().any(char::is_control));
        let threads=int("max_threads").filter(|&n|n>0).unwrap_or(limits::default_workers() as u64);
        Self {
            pattern:int("rename_pattern_idx").unwrap_or(0).min(4) as usize,
            custom:raw["custom_text"].as_str().unwrap_or_default().chars().take(256).collect(),
            start:int("start_num").unwrap_or(0).min(999999) as usize,
            keep:flag("keep_internal_name"),optimize:flag("renamer_default_cap_opt"),strip:flag("renamer_default_exif_opt"),
            backup:raw["backup_on"].as_bool().or(raw["backup"].as_bool()).unwrap_or(true),
            flatten:raw["flatten_folders"].as_bool().unwrap_or_else(||flag("flatten")),
            webp:raw["webp_conversion"].as_bool().unwrap_or_else(||flag("convert_webp")),
            play_sound:raw["play_sound"].as_bool().unwrap_or(true),
            sound:sound.unwrap_or("Default.wav").to_string(),
            max_threads:threads.clamp(1,limits::core_limit(limits::cores()) as u64) as usize,
            logging:flag("file_processing_log_enabled"),detailed:flag("file_processing_log_detailed"),
            quality:int("img_quality").or_else(||int("jpg_quality")).unwrap_or(100).clamp(1,100) as u8,
            format:choice("target_format",&FORMATS),compression:choice("renamer_archive_compression",&MODES),
        }
    }

    pub fn target(&self,path:&Path)->PathBuf {
        if self.format=="none" || !FORMATS.contains(&self.format.as_str()) || crate::work::intake::ext(path)==self.format {
            path.to_owned()
        } else {path.with_extension(&self.format)}
    }

    pub fn merge(&self,before:&Self,raw:&mut Value)->anyhow::Result<()> {
        let from=serde_json::to_value(before)?;
        let current=serde_json::to_value(Self::read(raw))?;
        let next=serde_json::to_value(self)?;
        for (key,v) in next.as_object().unwrap() {
            if from[key]==*v {continue;}
            anyhow::ensure!(current[key]==from[key] || current[key]==*v,
                "다른 창에서 작업 설정이 변경되었습니다. F5로 다시 확인하세요.");
            raw[key]=v.clone();
            match key.as_str() {
                "backup_on"=>raw["backup"]=v.clone(),
                "flatten_folders"=>raw["flatten"]=v.clone(),
                "webp_conversion"=>raw["convert_webp"]=v.clone(),
                _=>{}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_names_and_worker_bounds_are_shared_with_preferences(){
        let mut raw=serde_json::json!({"backup":false,"flatten":true,"convert_webp":true,"max_threads":"65535",
            "file_processing_log_enabled":"true","file_processing_log_detailed":true});
        let original=Options::read(&raw);
        assert!(!original.backup && original.flatten && original.webp);
        assert!(!original.logging && original.detailed);
        assert_eq!(original.max_threads,limits::core_limit(limits::cores()));
        assert_eq!(original,crate::preferences::Values::read(&raw).archive);
        let next=Options{backup:true,flatten:false,webp:false,..original.clone()};
        next.merge(&original,&mut raw).unwrap();
        assert_eq!(raw["backup"],true);
        assert_eq!(raw["backup_on"],true);
        assert_eq!(raw["convert_webp"],false);
        assert_eq!(raw["flatten"],false);
        assert_eq!(Options::read(&raw),next);
    }

    #[test]
    fn only_modified_options_are_shared_and_conflicting_writes_are_rejected() {
        let mut raw=serde_json::json!({"start_num":"4","custom_text":"기본","target_format":"CBZ","other":[1]});
        let original=Options::read(&raw);
        assert_eq!(original.format,"cbz");
        let mut after=original.clone();
        after.quality=76;
        after.strip=true;
        raw["custom_text"]="이전 앱".into();
        after.merge(&original,&mut raw).unwrap();
        assert_eq!(raw["custom_text"],"이전 앱");
        assert_eq!(raw["img_quality"],76);
        assert_eq!(raw["start_num"],"4");
        assert_eq!(raw["other"][0],1);
        raw["img_quality"]=87.into();
        assert!(after.merge(&original,&mut raw).is_err());
    }
}
