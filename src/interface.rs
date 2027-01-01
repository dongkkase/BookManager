//! Interface text belongs to the GPUI event thread. Book text, folder names,
//! field values and other owned strings are never used as translation keys.
use gpui::{App,Font,FontFallbacks,FontWeight,SharedString,font};
use std::{cell::{Cell,RefCell},collections::{HashMap,HashSet},sync::OnceLock};

pub(crate) mod collation;

pub const LANGUAGES:[(&str,&str);3]=[("ko","한국어"),("en","English"),("ja","日本語")];
pub const BUNDLED:[&str;5]=["Default","Jua","Nanum Gothic","Nanum Gothic Coding","Noto Sans KR"];
const TEXT:&str=include_str!("../assets/interface.tsv");

thread_local!{
    static LANGUAGE:Cell<usize>=const{Cell::new(0)};
    static SCALE:Cell<u16>=const{Cell::new(100)};
    static WINDOW_FONTS:Cell<bool>=const{Cell::new(false)};
    static FACE:RefCell<(String,Option<SharedString>)>=const{RefCell::new((String::new(),None))};
}

pub fn language(key:&str)->usize {
    LANGUAGES.iter().position(|p|p.0==key).unwrap_or(0)
}

pub fn current()->usize {LANGUAGE.get()}

/// Only wrap synchronous work. A pooled GPUI worker can run another task
/// immediately afterwards, including when a job unwinds.
pub fn with_language<T>(id:usize, task:impl FnOnce()->T)->T {
    struct Previous(usize);
    impl Drop for Previous {
        fn drop(&mut self){LANGUAGE.set(self.0);}
    }
    let _previous=Previous(LANGUAGE.replace(id));
    task()
}

fn lookup(key:&str,id:usize)->&str {
    if id==0 {return key;}
    static TABLE:OnceLock<HashMap<&str,[&str;2]>>=OnceLock::new();
    TABLE.get_or_init(||TEXT.lines().filter_map(|line|{
        let (ko,rest)=line.split_once('\t')?;
        let (en,ja)=rest.split_once('\t')?;
        Some((ko,[en,ja]))
    }).chain([
        ("상품 식별번호\n(GTIN / ISBN)", ["Product identifier\n(GTIN / ISBN)", "商品識別番号\n(GTIN / ISBN)"]),
        ("시리즈 그룹\n(세계관 묶기 등)", ["Series Group\n(e.g. universe)", "シリーズグループ\n（世界観など）"]),
        ("프로필 정보와 함께 사진도 변경할까요?\n\n예: 선택한 프로필의 사진으로 변경합니다.\n아니오: 기존 사진을 유지하고 프로필 정보만 변경합니다.", [
            "Change the photo along with the profile information?\n\nYes: Use the selected profile’s photo.\nNo: Keep the current photo and update only the profile information.",
            "プロフィール情報と一緒に写真も変更しますか？\n\nはい：選択したプロフィールの写真に変更します。\nいいえ：現在の写真を保持し、プロフィール情報のみ変更します。",
        ]),
        ("선택한 프로필에는 사진이 없습니다. 기존 사진을 지우고 이니셜로 표시할까요?\n\n예: 사진 없이 새 프로필을 저장합니다.\n아니오: 기존 사진을 유지하고 프로필 정보만 변경합니다.", [
            "The selected profile has no photo. Remove the current photo and show initials?\n\nYes: Save the new profile without a photo.\nNo: Keep the current photo and update only the profile information.",
            "選択したプロフィールには写真がありません。現在の写真を削除し、イニシャルを表示しますか？\n\nはい：写真なしで新しいプロフィールを保存します。\nいいえ：現在の写真を保持し、プロフィール情報のみ変更します。",
        ]),
    ]).collect()).get(key).map(|v|v[id-1]).unwrap_or(key)
}

pub fn tr(key:&str)->&str {lookup(key,current())}

// The navigation section and a single folder have the same Korean label.
pub(crate) fn folder_section() -> &'static str {
    ["폴더", "Folders", "フォルダ"][current()]
}

// The shelf's item type also differs from the file tools in Japanese.
pub(crate) fn folder_item() -> &'static str {
    ["폴더", "Folder", "フォルダ"][current()]
}

// The transfer dialog uses different labels from the library and file tools.
pub(crate) fn readive(key: &str) -> &str {
    match (current(), key) {
        (1, "등록 해제") => "Unregister",
        (1, "완료") => "Completed",
        (2, "상위 폴더") => "上のフォルダー",
        (1, "파일") => "Files",
        (1, "폴더") => "Folders",
        (1, "전체 해제") => "Deselect all",
        (2, "전체 해제") => "すべて選択解除",
        (1, "전체 선택") => "Select all",
        (1, "다시 검사") => "Inspect again",
        (2, "다시 검사") => "再確認",
        _ => tr(key),
    }
}

pub(crate) fn readive_progress(total: usize, saved: usize) -> String {
    let total = crate::library::number(total);
    let saved = crate::library::number(saved);
    match current() {
        1 => format!("{saved} of {total} files saved"),
        2 => format!("{total}件中{saved}件保存済み"),
        _ => format!("{total}개 중 {saved}개 저장 완료"),
    }
}

pub(crate) fn readive_sources(count: usize) -> String {
    let count = crate::library::number(count);
    match current() {
        1 => format!("{count} selected files and folders"),
        2 => format!("選択したファイル・フォルダー{count}件"),
        _ => format!("선택한 파일·폴더 {count}개"),
    }
}

pub(crate) fn workspace_settings() -> &'static str {
    ["환경 설정", "Settings", "環境設定"][current()]
}

pub(crate) fn workspace_shortcuts() -> &'static str {
    ["단축키", "Keyboard shortcuts", "ショートカット"][current()]
}

pub(crate) fn more_actions() -> &'static str {
    ["더보기", "More actions", "その他の操作"][current()]
}

pub(crate) fn clear_searches() -> &'static str {
    ["전체 삭제", "Clear all", "すべて削除"][current()]
}

pub(crate) fn search_scope(global: bool) -> &'static str {
    if global { ["전체 서재", "All libraries", "全ライブラリ"][current()] }
    else { ["현재 위치", "This folder", "現在の場所"][current()] }
}

pub(crate) fn system_timestamp(value: &str) -> Option<String> {
    let time = chrono::DateTime::parse_from_rfc3339(value).ok()?;
    Some(system_time(time.with_timezone(&chrono::Local)))
}

pub(crate) fn system_time(local: chrono::DateTime<chrono::Local>) -> String {
    local_time_for(local, collation::system_language().unwrap_or_else(current))
}

pub(crate) fn local_time(local: chrono::DateTime<chrono::Local>) -> String {
    local_time_for(local, current())
}

fn local_time_for(local: chrono::DateTime<chrono::Local>, language: usize) -> String {
    use chrono::Timelike;
    let pattern = match language {
        1 => "%-m/%-d/%Y, %-I:%M:%S %p",
        2 => "%Y/%-m/%-d %-H:%M:%S",
        _ if local.hour() < 12 => "%Y. %-m. %-d. 오전 %-I:%M:%S",
        _ => "%Y. %-m. %-d. 오후 %-I:%M:%S",
    };
    local.format(pattern).to_string()
}

/// Weekday abbreviations share Korean characters with volume and date units.
pub fn weekday(day:usize)->&'static str {
    [["일","월","화","수","목","금","토"],["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],["日","月","火","水","木","金","土"]][current()][day%7]
}

pub fn format(key:&str,values:&[&str])->String {
    let trimmed = key.trim_start();
    let prefix = &key[..key.len() - trimmed.len()];
    let key = trimmed;
    let template=if current()==1 && values.first()==Some(&"1") {
        match key {
            "{}개"=>"{} item","{}건"=>"{} entry","{}대"=>"{} device","{}쪽 삭제 예정"=>"{} page to delete","{}행"=>"{} line",
            "{}권"=>"{} book","{}일"=>"{} day","저자 {}명"=>"{} author","파일 {}개"=>"{} file",
            "{}개 파일"=>"{} file","{}개 파일 체크"=>"{} file checked","{}개 그룹"=>"{} group","{}개 항목"=>"{} item",
            "{}개 그룹 선택"=>"{} group selected","하위 항목 {}개 선택"=>"{} entry selected",
            "폴더 {}개"=>"{} folder","그룹 {}개"=>"{} group","저자 · {}권"=>"Author · {} book",
            "서버 {}개 실행 중"=>"{} server running","소장 {}권"=>"{} book","소장 {}권 · {}"=>"{} book · {}",
            "검색 결과 {}건"=>"{} result","주석 {}개"=>"{} annotation","{}자리"=>"{} digit","{}장"=>"{} page",
            "읽기 상태 변경 {}권"=>"Updated reading status for {} book",
            "읽기 기록 {}건을 비웠습니다."=>"Cleared {} reading record.",
            "새 주석 {}개를 추가했습니다."=>"Added {} new annotation.",
            "주석 {}개를 저장했습니다."=>"Saved {} annotation.",
            "컬렉션에 항목 {}개를 추가했습니다."=>"Added {} item to the collection.",
            "컬렉션에서 항목 {}개를 제외했습니다."=>"Removed {} item from the collection.",
            "새 컬렉션에 항목 {}개를 추가했습니다."=>"Added {} item to the new collection.",
            "읽고 싶은 책에 항목 {}개를 추가했습니다."=>"Added {} item to Want to Read.",
            "읽고 싶은 책에서 항목 {}개를 제외했습니다."=>"Removed {} item from Want to Read.",
            _=>tr(key),
        }
    }else{tr(key)};
    let mut fragments=template.split("{}");
    let mut result = prefix.to_owned();
    result.push_str(fragments.next().unwrap_or_default());
    for (rest,value) in fragments.zip(values) {
        result.push_str(value);
        result.push_str(rest);
    }
    result
}

/// A page count has a different English word order from a page number.
pub fn page_count(n:usize)->String {
    format(if current()==1{"{}장"}else{"{}쪽"},&[&crate::library::number(n)])
}

pub fn line_number(n:usize)->String {
    if current()==1{return format!("Line {}",crate::library::number(n));}
    format("{}행",&[&crate::library::number(n)])
}

pub fn library_summary(books: usize, libraries: usize) -> String {
    format("도서 {}권 · 라이브러리 {}개", &[&crate::library::number(books), &crate::library::number(libraries)])
}

pub(crate) fn minute_count(minutes: usize) -> String {
    match current() {
        1 => format!("{minutes} min"),
        2 => format!("{minutes}分"),
        _ => format!("{minutes}분"),
    }
}

pub(crate) fn reading_duration(minutes: usize) -> String {
    if minutes < 60 { return minute_count(minutes); }
    let hours = crate::library::number(minutes / 60);
    let rest = minute_count(minutes % 60);
    match current() {
        1 => format!("{hours} hr {rest}"),
        2 => format!("{hours}時間{rest}"),
        _ => format!("{hours}시간 {rest}"),
    }
}

pub(crate) fn directory_totals(count: usize) -> String {
    let count = crate::library::number(count);
    match current() {
        1 => format!("{count} folders"),
        2 => format!("フォルダー {count} 件"),
        _ => format!("폴더 {count}개"),
    }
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

// Legacy's separate viewer and audio windows inherit the language and palette.
// Their controls use the default UI font even while a workspace preview is open.
#[must_use]
pub(crate) struct WindowFonts(bool);

impl Drop for WindowFonts {
    fn drop(&mut self) { WINDOW_FONTS.set(self.0); }
}

pub(crate) fn window_fonts() -> WindowFonts {
    WindowFonts(WINDOW_FONTS.replace(true))
}

pub(crate) fn using_window_fonts() -> bool { WINDOW_FONTS.get() }

fn font_percent() -> u16 { if using_window_fonts() { 100 } else { SCALE.get() } }

pub fn scale()->f32 {f32::from(font_percent()) / 100.}
/// Keep hit targets usable when reducing text and reserve vertical space
/// for enlarged text in both the virtual list and its hit testing geometry.
pub fn row_height(base:f32)->f32 {base+(size(17.)-17.).max(0.)}

pub fn size(points:f32)->f32 {
    let percent=font_percent();
    if percent==100 {points}else{(points*percent as f32/100.).round().max(8.)}
}

// CodeMirror and the HEX fields both use Chromium's generic monospace family.
pub(crate) fn code_family() -> &'static str {
    if cfg!(windows) { "Consolas" }
    else if cfg!(target_os = "macos") && current() == 2 { "Hiragino Kaku Gothic ProN" }
    else { "Menlo" }
}

fn bundled_face(weight: f32) -> (&'static str, f32) {
    match weight.round() as u16 {
        0..=599 => ("Noto Sans KR", 400.),
        600..=779 => ("BM Reader 500", 500.),
        780..=849 => ("BM Reader 600", 600.),
        _ => ("BM Reader 700", 700.),
    }
}

fn resolved(weight:f32,chosen:Option<SharedString>)->Font {
    // Each bundled family has one face. Request its actual weight so DirectWrite
    // doesn't simulate bold on top of the selected outlines.
    let (default, face_weight) = bundled_face(weight);
    let weight = if cfg!(windows) && chosen.is_none() { face_weight } else { weight };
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

// The macOS renderer has separate medium and semibold families. In the
// legacy file list, 600–700 captions share the regular Noto Sans KR outlines.
// Keep the requested weight for user-selected faces and DirectWrite.
pub(crate) fn list_weight(weight: f32) -> f32 {
    if cfg!(target_os = "macos") && (600.0..=700.0).contains(&weight) && FACE.with_borrow(|pair| pair.1.is_none()) {
        400.
    } else { weight }
}

pub(crate) fn uses_bundled_face() -> bool {
    using_window_fonts() || FACE.with_borrow(|pair| pair.1.is_none())
}

pub fn ui_font(weight:f32)->Font {
    if using_window_fonts() { return resolved(weight, None); }
    FACE.with_borrow(|pair|resolved(weight,pair.1.clone()))
}

pub fn preview(family:&str,cx:&App)->Font {resolved(400.,face(family,cx))}

#[cfg(test)]
mod tests {
    use super::{BUNDLED,TEXT,Caption,LANGUAGE,LANGUAGES,SCALE,font_list,language,lookup,size};
    use super::{readive, readive_progress, readive_sources, tr, with_language};
    use std::collections::HashSet;

    #[test]
    fn transfer_labels_keep_file_counts_and_device_actions_in_context() {
        for (lang, expected) in ["12개 중 3개 저장 완료", "3 of 12 files saved", "12件中3件保存済み"].iter().enumerate() {
            with_language(lang, || assert_eq!(readive_progress(12, 3), *expected));
        }
        with_language(1, || {
            assert_eq!(readive("등록 해제"), "Unregister");
            assert_eq!(tr("등록 해제"), "Remove");
            assert_eq!(readive("다시 검사"), "Inspect again");
            assert_eq!(tr("받을 기기를 선택하세요"), "Choose a receiving device");
            assert_eq!(readive_sources(2), "2 selected files and folders");
        });
        with_language(2, || {
            assert_eq!(readive("상위 폴더"), "上のフォルダー");
            assert_eq!(readive("전체 해제"), "すべて選択解除");
            assert_eq!(tr("전체 해제"), "すべて解除");
            assert_eq!(tr("전송을 완료했습니다"), "転送が完了しました");
        });
    }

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
            assert_eq!("SF".caption().as_str(),["SF","Sci-Fi","SF"][id]);
            assert_eq!("SF".to_owned().caption().as_str(),"SF");
        }
        LANGUAGE.set(0);
    }

    #[test]
    fn formatting_preserves_values_order_and_whitespace_across_preview_changes() {
        let path="설정/{} 저장.txt";
        let values=["123","238"];
        LANGUAGE.set(1);
        assert_eq!(super::page_count(1),"1 page");
        assert_eq!(super::page_count(12),"12 pages");
        assert_eq!(super::translated!("{}쪽",12),"Page 12");
        assert_eq!(super::translated!("파일 {}개",1),"1 file");
        assert_eq!(super::translated!("파일 {}개",2),"2 files");
        assert_eq!(super::translated!("{}개 그룹 선택",1),"1 group selected");
        assert_eq!(super::translated!("하위 항목 {}개 선택",1),"1 entry selected");
        assert_eq!(super::translated!("하위 항목 {}개 선택",2),"2 entries selected");
        assert_eq!(super::translated!("   ·   실패 {}개",23),"   ·   23 failed");
        assert_eq!(super::format("선택 {} / 전체 {}",&values),"123 selected / 238 total");
        assert_eq!(super::translated!("UTF-8로 저장했습니다. 원본 백업: {}",path),"Saved as UTF-8. Original backup: 설정/{} 저장.txt");
        LANGUAGE.set(2);
        assert_eq!(super::format("선택 {} / 전체 {}",&values),"選択 123 / 全 238");
        assert_eq!(super::translated!("   ·   실패 {}개",23),"   ·   失敗23件");
        assert_eq!(super::translated!("UTF-8로 저장했습니다. 원본 백업: {}",path),"UTF-8で保存しました。元ファイルのバックアップ: 설정/{} 저장.txt");
        LANGUAGE.set(0);
        assert_eq!(super::translated!("   ·   실패 {}개",23),"   ·   실패 23개");
        assert_eq!(super::page_count(12),"12쪽");
        assert_eq!(super::format("선택 {} / 전체 {}",&values),"선택 123 / 전체 238");
    }

    #[test]
    fn document_controls_keep_the_window_font_across_workspace_previews() {
        let old = SCALE.replace(155);
        let face = super::FACE.replace(("Jua".into(), Some("Jua".into())));
        super::with_language(1, || {
            let _window = super::window_fonts();
            assert_eq!(size(13.), 13.);
            assert_eq!(super::ui_font(400.).family.as_str(), "Noto Sans KR");
            assert_eq!(super::tr("뷰어 설정"), "Viewer settings");
            let _ = std::panic::catch_unwind(|| {
                let _nested = super::window_fonts();
                panic!("interrupted frame");
            });
            assert_eq!(super::scale(), 1.);
        });
        assert_eq!(size(13.), 20.);
        assert_eq!(super::ui_font(400.).family.as_str(), "Jua");
        super::FACE.set(face);
        SCALE.set(old);
    }

    #[test]
    fn search_history_and_image_masks_name_their_own_delete_actions() {
        for (id, history, masks) in [(0, "전체 삭제", "전체 삭제"), (1, "Clear all", "Delete all areas"),
            (2, "すべて削除", "すべて削除")] {
            super::with_language(id, || {
                assert_eq!(super::clear_searches().caption().as_str(), history);
                assert_eq!("전체 삭제".caption().as_str(), masks);
            });
        }
    }

    #[test]
    fn dashboard_and_directory_totals_follow_their_own_language_patterns() {
        for (id, books, folders) in [
            (0, "도서 161,770권 · 라이브러리 10개", "폴더 5,926개"),
            (1, "Books: 161,770 · Libraries: 10", "5,926 folders"),
            (2, "書籍 161,770冊 · ライブラリ 10件", "フォルダー 5,926 件"),
        ] {
            super::with_language(id, || {
                assert_eq!(super::library_summary(161_770, 10), books);
                assert_eq!(super::directory_totals(5_926), folders);
            });
        }
    }

    #[test]
    fn folder_navigation_keeps_the_entry_kind_singular() {
        for (id, section, entry, tool) in [
            (0, "폴더", "폴더", "폴더"),
            (1, "Folders", "Folder", "Folder"),
            (2, "フォルダ", "フォルダ", "フォルダー"),
        ] {
            super::with_language(id, || {
                assert_eq!(super::folder_section(), section);
                assert_eq!(super::folder_item(), entry);
                assert_eq!(super::tr("폴더"), tool);
            });
        }
    }

    #[test]
    fn worker_language_is_restored_on_return_and_panic() {
        let id=language("ja");
        std::thread::spawn(move||{
            let result=super::with_language(id,||{
                let crashed=std::panic::catch_unwind(||super::with_language(1,||panic!("test job")));
                assert!(crashed.is_err());
                super::tr("설정")
            });
            assert_eq!(result,"設定");
            assert_eq!(super::tr("설정"),"설정");
        }).join().unwrap();
    }

    #[test]
    fn default_labels_use_the_regular_face_and_custom_weights_are_kept() {
        for (weight,face) in [(450.,"Noto Sans KR"),(570.,"Noto Sans KR"),(605.,"BM Reader 500"),
            (720.,"BM Reader 500"),(780.,"BM Reader 600"),(850.,"BM Reader 700")] {
            let label=super::resolved(weight,None);
            assert_eq!(label.family.as_ref(),face);
            assert_eq!(label.weight.0, if cfg!(windows) { super::bundled_face(weight).1 } else { weight });
            let custom=super::resolved(weight,Some("My Typeface".into()));
            assert_eq!(custom.family.as_ref(),"My Typeface");
            assert_eq!(custom.weight.0,weight);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn synthetic_italic_keeps_advances_and_plain_runs_separate() {
        use gpui::{FontRun, PlatformTextSystem, RenderGlyphParams, font, point, px};
        use std::borrow::Cow;

        let system = gpui_platform_apple::AppleTextSystem::new();
        system.add_fonts(vec![Cow::Borrowed(include_bytes!("../backup/legacy2/src/fonts/NotoSansKR-Regular.ttf"))]).unwrap();
        let regular = system.font_id(&font("Noto Sans KR")).unwrap();
        let italic = system.font_id(&font("Noto Sans KR").italic()).unwrap();
        assert_ne!(regular, italic);
        let size = px(24.);
        let text = "한A🧭B";
        let line = |font_id| system.layout_line(text, size, &[
            FontRun { font_id: regular, len: "한".len() },
            FontRun { font_id, len: "A🧭".len() },
            FontRun { font_id: regular, len: 1 },
        ]);
        let normal = line(regular);
        let tilted = line(italic);
        assert_eq!(normal.width, tilted.width);
        let positions = |layout: &gpui::LineLayout| layout.runs.iter()
            .flat_map(|run| run.glyphs.iter().map(|g| (g.index, g.position))).collect::<Vec<_>>();
        assert_eq!(positions(&normal), positions(&tilted));
        assert_eq!(tilted.runs.first().unwrap().font_id, regular);
        assert_eq!(tilted.runs.last().unwrap().font_id, regular);
        assert!(tilted.runs.iter().any(|run| run.font_id == italic));
        let emoji = |layout: &gpui::LineLayout| layout.runs.iter()
            .find(|run| run.glyphs.iter().any(|g| g.is_emoji)).unwrap().font_id;
        assert_eq!(emoji(&normal), emoji(&tilted));

        let raster = |font_id| {
            let params = RenderGlyphParams {
                font_id, font_size: size, glyph_id: system.glyph_for_char(font_id, 'I').unwrap(),
                is_emoji: false, subpixel_variant: point(0, 0), scale_factor: 2.,
                subpixel_rendering: false, dilation: 0,
            };
            let bounds = system.glyph_raster_bounds(&params).unwrap();
            system.rasterize_glyph(&params, bounds).unwrap()
        };
        let (plain, _) = raster(regular);
        let (sloped, pixels) = raster(italic);
        assert!(sloped.width > plain.width);
        assert!(pixels.iter().any(|&v| v != 0));
        assert_eq!(raster(italic), (sloped, pixels));
    }

    #[test]
    fn windows_ui_weights_match_the_bundled_font_files() {
        for (weight, data) in [
            (520., include_bytes!("../backup/legacy2/src/fonts/NotoSansKR-Regular.ttf").as_slice()),
            (690., include_bytes!("../assets/Reader500.ttf").as_slice()),
            (780., include_bytes!("../assets/Reader600.ttf").as_slice()),
            (850., include_bytes!("../assets/Reader700.ttf").as_slice()),
        ] {
            let (family, expected) = super::bundled_face(weight);
            let face = ttf_parser::Face::parse(data, 0).unwrap();
            assert_eq!(f32::from(face.weight().to_number()), expected, "{family}");
            for ch in "압축파일구조정리BookManager012".chars() {
                assert!(face.glyph_index(ch).is_some(), "{family} missing {ch}");
            }
        }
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
