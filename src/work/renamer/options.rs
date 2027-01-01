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

// The legacy renderer reads its UI keys first, including false, zero and
// empty strings. Only a null or absent key falls back to the saved name.
fn ui_key(key: &str) -> Option<&'static str> {
    match key {
        "rename_pattern_idx" => Some("patternIndex"),
        "custom_text" => Some("customText"),
        "keep_internal_name" => Some("keepName"),
        "start_num" => Some("startNum"),
        "renamer_default_cap_opt" => Some("capOpt"),
        "renamer_default_exif_opt" => Some("exifOpt"),
        _ => None,
    }
}

fn option<'a>(raw: &'a Value, key: &str) -> &'a Value {
    ui_key(key).and_then(|alias| raw.get(alias)).filter(|v| !v.is_null()).unwrap_or(&raw[key])
}

fn renamer_flag(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(text) => !text.is_empty(),
        _ => false,
    }
}

// renamerPolicy.js uses parseInt(value, 10) before clamping the two counters.
fn counter(value: &Value, limit: usize) -> usize {
    let number = if let Some(text) = value.as_str() {
        let text = text.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
        let digits = text.strip_prefix('+').unwrap_or(text);
        let end = digits.bytes().take_while(u8::is_ascii_digit).count();
        digits[..end].parse::<f64>().ok()
    } else { value.as_f64() };
    number.filter(|v| v.is_finite()).map_or(0, |v| (v as usize).min(limit))
}

impl Options {
    pub(crate) fn sync_ui_key(raw: &mut Value, key: &str, value: &Value) {
        if let Some(alias) = ui_key(key) && !raw[alias].is_null() {
            raw[alias] = value.clone();
        }
    }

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
            pattern: counter(option(raw, "rename_pattern_idx"), 4),
            custom: match option(raw, "custom_text") {
                Value::String(text) => text.chars().take(256).collect(),
                v @ (Value::Number(_) | Value::Bool(_)) => v.to_string(),
                _ => String::new(),
            },
            start: counter(option(raw, "start_num"), 999999),
            keep: renamer_flag(option(raw, "keep_internal_name")),
            optimize: renamer_flag(option(raw, "renamer_default_cap_opt")),
            strip: renamer_flag(option(raw, "renamer_default_exif_opt")),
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

    pub(super) fn same_naming(&self, other: &Self) -> bool {
        self.pattern == other.pattern && self.custom == other.custom && self.start == other.start
            && self.keep == other.keep && self.webp == other.webp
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
                _ => Self::sync_ui_key(raw, key, v),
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
    fn renderer_keys_override_saved_options_and_only_edited_keys_are_synchronized() {
        let mut raw = serde_json::json!({
            "patternIndex":4, "rename_pattern_idx":1, "customText":"", "custom_text":"Other",
            "keepName":false, "keep_internal_name":true, "startNum":"0012", "start_num":7,
            "capOpt":true, "renamer_default_cap_opt":false, "exifOpt":false, "renamer_default_exif_opt":true
        });
        let before = Options::read(&raw);
        assert_eq!((before.pattern, before.custom.as_str(), before.start), (4, "", 12));
        assert!(!before.keep && before.optimize && !before.strip);
        let next = Options { pattern: 0, start: 0, strip: true, ..before.clone() };
        next.merge(&before, &mut raw).unwrap();
        assert_eq!(Options::read(&raw), next);
        for key in ["start_num", "rename_pattern_idx", "renamer_default_exif_opt"] {
            assert_eq!(raw[key], raw[ui_key(key).unwrap()]);
        }
        assert_eq!(raw["custom_text"], "Other");
        assert_eq!(raw["keep_internal_name"], true);
        assert_eq!(raw["renamer_default_cap_opt"], false);
        let mut prefs = crate::preferences::Values::read(&raw);
        let old = prefs.clone();
        prefs.archive.custom = "Inside".into();
        prefs.archive.keep = true;
        prefs.archive.optimize = false;
        let saved = prefs.commit(&old, &mut raw).unwrap();
        assert_eq!(saved.archive, prefs.archive);
        assert_eq!(raw["customText"], "Inside");
        assert_eq!(raw["keepName"], true);
        assert_eq!(raw["capOpt"], false);
        raw["startNum"] = 18.into();
        let newer = Options { start: 24, ..saved.archive.clone() };
        assert!(newer.merge(&saved.archive, &mut raw).is_err());
        assert_eq!(raw["startNum"], 18);
    }

    #[test]
    fn renderer_counters_support_numeric_prefixes_clamping_and_null_fallbacks() {
        let mut raw = serde_json::json!({"patternIndex":null, "rename_pattern_idx":"  +4x",
            "startNum":null, "start_num":" 22차", "customText":777, "keepName":0});
        let before = Options::read(&raw);
        assert_eq!((before.pattern, before.start, before.custom.as_str(), before.keep), (4, 22, "777", false));
        let next = Options { start: 9, optimize: true, ..before.clone() };
        next.merge(&before, &mut raw).unwrap();
        assert_eq!(Options::read(&raw), next);
        assert!(raw["startNum"].is_null() && raw.get("capOpt").is_none());
        for (value, expected) in [(serde_json::json!(-5), 0), (2.9.into(), 2), ("-99".into(), 0),
            ("99999999999999999999999999".into(), 999999), ("".into(), 0), ("+1.75".into(), 1)] {
            raw["startNum"] = value;
            assert_eq!(Options::read(&raw).start, expected);
        }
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
