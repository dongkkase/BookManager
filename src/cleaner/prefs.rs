use super::*;
use crate::{import::{identity,Identity},profile};
use serde_json::{Value,json};

#[derive(Serialize,Clone)]
pub(crate) struct Preset {
    pub name:String,
    pub options:Options,
}

#[derive(Clone,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Recent {
    pub file_path:PathBuf,
    pub updated_at:i64,
}

#[derive(Default,Clone)]
pub(crate) struct Preferences {
    pub options:Options,
    pub presets:Vec<Preset>,
    pub recent:Vec<Recent>,
    rejected:bool,
    stamp:Option<Identity>,
}

fn options(value:&Value)->Options {
    let mut defaults=serde_json::to_value(Options::default()).unwrap();
    for (k,v) in defaults.as_object_mut().unwrap() {
        let input=&value[k];
        if k=="paragraphIndentSize" {
            if let Some(n)=input.as_i64() {*v=json!(n.clamp(1,8));}
        } else if v.is_boolean() && input.is_boolean() ||
            k=="lineJoinMode" && matches!(input.as_str(),Some("word"|"space")) {*v=input.clone();}
    }
    serde_json::from_value(defaults).unwrap_or_default()
}

fn same(a:&Path,b:&Path)->bool {
    if cfg!(windows) {a.to_string_lossy().replace('\\',"/").to_lowercase()==b.to_string_lossy().replace('\\',"/").to_lowercase()}
    else {a==b}
}

fn valid(s:&str)->bool {
    !s.trim().is_empty() && s.trim().encode_utf16().count()<=40 && !s.chars().any(|c|c.is_ascii_control())
}

impl Preferences {
    fn from_values(settings:&Value,recent:&Value)->Self {
        let mut prefs=Self::default();
        if settings["version"]==1 {
            prefs.options=options(&settings["options"]);
            for item in settings["presets"].as_array().into_iter().flatten() {
                let Some(name)=item["name"].as_str().filter(|v|valid(v)).map(str::trim) else {continue;};
                if !item["options"].is_object() || prefs.presets.iter().any(|p|p.name==name) {continue;}
                prefs.presets.push(Preset{name:name.into(),options:options(&item["options"])});
                if prefs.presets.len()==20 {break;}
            }
        }
        let mut all=recent.as_array().into_iter().flatten().filter_map(|v|serde_json::from_value::<Recent>(v.clone()).ok())
            .filter(|v|v.file_path.is_absolute() && crate::publication::extension(&v.file_path)=="txt"
                && !v.file_path.to_string_lossy().contains('\0') && (1..=8_640_000_000_000_000).contains(&v.updated_at))
            .collect::<Vec<_>>();
        all.sort_by_key(|v|std::cmp::Reverse(v.updated_at));
        for item in all {
            if !prefs.recent.iter().any(|p|same(&p.file_path,&item.file_path)) {prefs.recent.push(item);}
            if prefs.recent.len()==20 {break;}
        }
        prefs
    }

    pub fn load(root:&Path,import:bool)->Result<Self> {
        let path=root.join("TextCleaner.json");
        if let Some(stamp)=identity(&path)? {
            ensure!(stamp.size<=512<<10,"텍본 정리기 설정 파일이 너무 큽니다.");
            let value=serde_json::from_slice::<Value>(&std::fs::read(&path)?).unwrap_or(Value::Null);
            let mut prefs=Self::from_values(&value,&value["recent"]);
            prefs.stamp=Some(stamp);
            prefs.rejected=!value["version"].is_null() && value["version"]!=1;
            return Ok(prefs);
        }
        if !import {return Ok(Self::default());}
        let [settings,history]=crate::reader::legacy::cleaner_preferences()?;
        Ok(Self::from_values(&settings,&history))
    }

    pub fn persist(&mut self,root:&Path)->Result<()> {
        ensure!(!self.rejected,"다른 버전의 텍본 설정을 덮어쓰지 않았습니다.");
        let path=root.join("TextCleaner.json");
        profile::ensure_private(root)?;
        let lock=profile::open_private(&root.join(".text-cleaner-lock"))?;
        lock.try_lock().context("다른 창에서 설정을 저장하고 있습니다.")?;
        ensure!(identity(&path)?==self.stamp,"다른 창에서 바꾼 텍본 설정을 유지했습니다.");
        let data=json!({"version":1,"options":self.options,"presets":self.presets,"recent":self.recent});
        profile::publish(&path,&serde_json::to_vec(&data)?)?;
        self.stamp=identity(&path)?;
        Ok(())
    }

    pub fn remember(&mut self,path:&Path) {
        self.recent.retain(|v|!same(&v.file_path,path));
        self.recent.insert(0,Recent{file_path:path.into(),updated_at:chrono::Utc::now().timestamp_millis()});
        self.recent.truncate(20);
    }

    pub fn save_preset(&mut self,name:&str)->Result<()> {
        ensure!(valid(name),"이름은 제어 문자를 제외하고 1~40자로 입력하세요.");
        let name=name.trim();
        if let Some(old)=self.presets.iter_mut().find(|v|v.name==name) {old.options=self.options;}
        else {
            ensure!(self.presets.len()<20,"설정 묶음은 20개까지 저장할 수 있습니다.");
            self.presets.push(Preset{name:name.into(),options:self.options});
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_only_known_fields_limits_history_and_never_overwrites_a_newer_version()->Result<()> {
        let dir=tempfile::tempdir()?;
        let root=dir.path().join("profile");
        let mut prefs=Preferences::from_values(&json!({"version":1,"options":{"paragraphIndentSize":12,
            "trimLeadingWhitespace":"no","indentParagraphs":true,"backup":false,"text":"private"},
            "presets":[{"name":"  규칙 ","options":{}},{"name":"규칙","options":{}}]}),&Value::Null);
        assert_eq!(prefs.options.paragraph_indent_size,8);
        assert!(prefs.options.trim_leading_whitespace && prefs.options.indent_paragraphs);
        prefs.save_preset("규칙")?;
        assert_eq!(prefs.presets.len(),1);
        assert!(prefs.save_preset(" ").is_err() && prefs.save_preset(&"한".repeat(41)).is_err());
        for i in 0..26 {prefs.remember(&dir.path().join(format!("{i}.txt")));}
        prefs.remember(&dir.path().join("18.txt"));
        prefs.persist(&root)?;
        let mut saved=Preferences::load(&root,false)?;
        assert_eq!(saved.recent.len(),20);
        assert!(saved.recent[0].file_path.ends_with("18.txt"));
        let path=root.join("TextCleaner.json");
        let raw=std::fs::read_to_string(&path)?;
        assert!(!raw.contains("backup") && !raw.contains("private"));
        profile::publish(&path,b"{\"version\":5}")?;
        assert!(saved.persist(&root).is_err());
        let mut future=Preferences::load(&root,false)?;
        assert!(future.persist(&root).is_err());
        assert_eq!(std::fs::read_to_string(path)?,"{\"version\":5}");
        Ok(())
    }
}
