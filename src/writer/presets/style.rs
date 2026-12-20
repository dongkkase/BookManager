use super::*;
use super::super::css::Code;

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
pub(crate) struct Style {
    pub id:String,
    pub name:String,
    pub description:String,
    pub css:String,
}

impl Entry for Style {
    const FILE:&'static str="css-presets.json";
    const KEY:&'static str="presets";
    const LIMIT:usize=4<<20;
    const ID:&'static str="css_";
    fn id(&self)->&str {&self.id}
    fn name(&self)->&str {&self.name}
    fn description(&self)->&str {&self.description}
    fn validate(&self)->Result<()> {
        ensure!(!self.css.trim().is_empty() && self.css.encode_utf16().count()<=100000,"CSS는 1~100,000자까지 입력하세요.");
        Code::validate(&self.css)
    }
}

impl Style {
    pub fn defaults()->&'static [Style] {
        static SHEETS:LazyLock<Vec<Style>>=LazyLock::new(||serde_json::from_str(include_str!("styles.json")).expect("built-in CSS"));
        &SHEETS
    }
    pub fn apply(&self,current:&str,replace:bool)->Result<String> {
        let css=if replace || current.trim().is_empty() {self.css.clone()} else {format!("{}\n\n{}",current.trim_end(),self.css)};
        ensure!(!self.css.trim().is_empty() && css.encode_utf16().count()<=100000,"적용할 CSS를 확인하세요. 100,000자까지 가능합니다.");
        Code::validate(&css)?;
        Ok(css)
    }
}
