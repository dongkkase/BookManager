//! Interface text belongs to the GPUI event thread. Book text, folder names,
//! field values and other owned strings are never used as translation keys.
use gpui::{App,Font,FontFallbacks,FontWeight,SharedString,font};
use std::{cell::{Cell,RefCell},collections::{HashMap,HashSet},sync::OnceLock};

pub const LANGUAGES:[(&str,&str);3]=[("ko","한국어"),("en","English"),("ja","日本語")];
pub const BUNDLED:[&str;5]=["Default","Noto Sans KR","Jua","Nanum Gothic","Nanum Gothic Coding"];
const TEXT:&str=include_str!("../assets/interface.tsv");

thread_local!{
    static LANGUAGE:Cell<usize>=const{Cell::new(0)};
    static SCALE:Cell<u16>=const{Cell::new(100)};
    static FACE:RefCell<(String,Option<SharedString>)>=const{RefCell::new((String::new(),None))};
}

pub fn language(key:&str)->usize {
    LANGUAGES.iter().position(|p|p.0==key).unwrap_or(0)
}

pub fn current()->usize {LANGUAGE.get()}

fn lookup(key:&str,id:usize)->&str {
    if id==0 || key.is_ascii(){return key;}
    static TABLE:OnceLock<HashMap<&str,[&str;2]>>=OnceLock::new();
    TABLE.get_or_init(||TEXT.lines().filter_map(|line|{
        let (ko,rest)=line.split_once('\t')?;
        let (en,ja)=rest.split_once('\t')?;
        Some((ko,[en,ja]))
    }).collect()).get(key).map(|v|v[id-1]).unwrap_or(key)
}

pub fn tr(key:&str)->&str {lookup(key,current())}

/// Weekday abbreviations share Korean characters with volume and date units.
pub fn weekday(day:usize)->&'static str {
    [["일","월","화","수","목","금","토"],["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],["日","月","火","水","木","金","土"]][current()][day%7]
}

pub fn format(key:&str,values:&[&str])->String {
    let template=if current()==1 && values.first()==Some(&"1") {
        match key {
            "{}권"=>"{} book","{}일"=>"{} day","저자 {}명"=>"{} author","파일 {}개"=>"{} file",
            "폴더 {}개"=>"{} folder","그룹 {}개"=>"{} group","저자 · {}권"=>"Author · {} book",
            "서버 {}개 실행 중"=>"{} server running",_=>tr(key),
        }
    }else{tr(key)};
    let mut fragments=template.split("{}");
    let mut result=fragments.next().unwrap_or_default().to_owned();
    for (rest,value) in fragments.zip(values) {
        result.push_str(value);
        result.push_str(rest);
    }
    result
}

pub fn library_summary(books:usize,libraries:usize)->String {
    let count=crate::library::number(books);
    if current()==1 {
        return format!("{} {} · {} {}",count,if books==1{"book"}else{"books"},libraries,if libraries==1{"library"}else{"libraries"});
    }
    format("도서 {}권 · 라이브러리 {}개",&[&count,&libraries.to_string()])
}

macro_rules! translated {
    ($key:literal,$($value:expr),+ $(,)?)=>{
        $crate::interface::format($key,&[$(&($value).to_string()),+])
    }
}
pub(crate) use translated;

pub trait Caption:Into<SharedString> {
    fn caption(self)->SharedString {self.into()}
}
impl Caption for &'static str {
    fn caption(self)->SharedString {tr(self).into()}
}
impl Caption for String {}
impl Caption for SharedString {}

fn font_list(mut names:Vec<String>)->Vec<String>{
    names.sort_by_cached_key(|name|name.to_lowercase());
    let mut seen:HashSet<_>=BUNDLED.iter().map(|n|n.to_lowercase()).collect();
    seen.extend(["nanumgothic".to_owned(),"nanumgothiccoding".to_owned()]);
    let mut result=BUNDLED.iter().map(|s|s.to_string()).collect::<Vec<_>>();
    for name in names {
        let name=name.trim();
        if !name.is_empty() && name.len()<=512 && !name.chars().any(char::is_control)
            && !name.starts_with(['.','@']) && !name.starts_with("BM Reader ")
            && seen.insert(name.to_lowercase()) {
            result.push(name.to_owned());
        }
    }
    result
}

pub fn fonts(cx:&App)->&'static [String] {
    static INSTALLED:OnceLock<Vec<String>>=OnceLock::new();
    INSTALLED.get_or_init(||font_list(cx.text_system().all_font_names()))
}

pub fn canonical(name:&str)->&str {
    match name {
        "NanumGothic"=>"Nanum Gothic",
        "NanumGothicCoding"=>"Nanum Gothic Coding",
        _=>name,
    }
}

fn face(name:&str,cx:&App)->Option<SharedString> {
    match canonical(name) {
        "Noto Sans KR"|"Default"|""=>None,
        "Nanum Gothic"=>Some("NanumGothic".into()),
        "Nanum Gothic Coding"=>Some("NanumGothicCoding".into()),
        "Jua"=>Some("Jua".into()),
        family=>fonts(cx).iter().find(|s|s.eq_ignore_ascii_case(family)).map(|s|s.as_str().into()),
    }
}

pub fn sync(lang:&str,family:&str,scale:u16,cx:&mut App) {
    let lang=language(lang);
    let scale=scale.clamp(80,155);
    let language_changed=LANGUAGE.replace(lang)!=lang;
    let scale_changed=SCALE.replace(scale)!=scale;
    let face_changed=FACE.with_borrow_mut(|saved|{
        if saved.0==family{return false;}
        *saved=(family.to_owned(),face(family,cx));
        true
    });
    if language_changed || scale_changed || face_changed {cx.refresh_windows();}
}

pub fn scale()->f32 {SCALE.get() as f32 / 100.}
/// Keep hit targets usable when reducing text and reserve vertical space
/// for enlarged text in both the virtual list and its hit testing geometry.
pub fn row_height(base:f32)->f32 {base+(size(17.)-17.).max(0.)}

pub fn size(points:f32)->f32 {
    let percent=SCALE.get();
    if percent==100 {points}else{(points*percent as f32/100.).round().max(8.)}
}

fn resolved(weight:f32,chosen:Option<SharedString>)->Font {
    let default=match weight.round() as u16 {
        0..=548=>"BM Reader 500",
        549..=639=>"BM Reader 600",
        640..=749=>"BM Reader 700",
        _=>"BM Reader 800",
    };
    let mut font=if let Some(family)=chosen {
        static FALLBACK:OnceLock<FontFallbacks>=OnceLock::new();
        let mut f=font(family);
        f.fallbacks=Some(FALLBACK.get_or_init(||FontFallbacks::from_fonts(vec![
            "BM Reader 500".into(),if cfg!(windows){"Yu Gothic UI"}else{"Hiragino Sans"}.into(),
            if cfg!(windows){"Segoe UI Emoji"}else{"Apple Color Emoji"}.into(),
        ])).clone());
        f
    }else{font(default)};
    font.weight=FontWeight(weight);
    font
}

pub fn ui_font(weight:f32)->Font {
    FACE.with_borrow(|pair|resolved(weight,pair.1.clone()))
}

pub fn preview(family:&str,cx:&App)->Font {resolved(500.,face(family,cx))}

#[cfg(test)]
mod tests {
    use super::{BUNDLED,TEXT,Caption,LANGUAGE,LANGUAGES,SCALE,font_list,language,lookup,size};
    use std::collections::HashSet;

    #[test]
    fn all_labels_have_three_forms_and_owned_book_names_stay_literal(){
        let mut seen=HashSet::new();
        for line in TEXT.lines() {
            let cells:Vec<_>=line.split('\t').collect();
            assert!(cells.len()==3 && cells.iter().all(|s|!s.is_empty() && s.trim()==*s),"{line}");
            assert!(seen.insert(cells[0]),"duplicate {}",cells[0]);
            for (id,&value) in cells.iter().enumerate(){
                assert_eq!(lookup(cells[0],id),value);
                assert_eq!(cells[0].matches("{}").count(),value.matches("{}").count(),"{line}");
            }
        }
        for (id,(key,_)) in LANGUAGES.iter().enumerate(){
            LANGUAGE.set(language(key));
            assert_eq!("설정".caption().as_str(),["설정","Settings","設定"][id]);
            assert_eq!("설정".to_owned().caption().as_str(),"설정");
        }
        LANGUAGE.set(0);
    }

    #[test]
    fn deduplicates_families_and_keeps_the_original_at_normal_scale(){
        let list=font_list(["Arial","ARIAL","Jua","NanumGothic","Noto Sans KR","System","BM Reader 600",".Hidden","@Vertical"]
            .into_iter().map(String::from).collect());
        assert_eq!(list.len(),BUNDLED.len()+2);
        assert_eq!(list[BUNDLED.len()],"Arial");
        for (scale,expected) in [(80,10.),(155,19.),(100,12.5)]{
            SCALE.set(scale);
            assert_eq!(size(12.5),expected);
        }
    }
}
