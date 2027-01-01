use super::*;
use anyhow::{Result,ensure};
use regex::Regex;
use rusqlite::Connection;
use std::sync::LazyLock;

static SUFFIX:LazyLock<Regex>=LazyLock::new(||{
    let n=r"[0-9０-９]+(?:[.．][0-9０-９]+)?";
    let sep=r"\s*[~〜～\-–—]\s*";
    let marker=format!(r"(?:제|第)?\s*{n}\s*[권화회巻話]");
    let range=format!(r"{n}(?:{sep}{n})?");
    let pattern=format!(r"(?i)\s*[\-–—_:,]?\s*[(\[（【]?\s*(?:{marker}{sep}{marker}|[제第]?\s*{range}\s*[권화회巻話]|(?:vol(?:ume)?|v|ch(?:apter)?|episode|ep)\.?\s*#?\s*{range})\s*[)\]）】]?(?:\s*[\-–—_:,]?\s*[(\[（【]?\s*(?:완결|完結|complete)\s*[)\]）】]?)?$");
    Regex::new(&pattern).unwrap()
});

pub(super) fn title_key(input:&str)->String {
    let normalized=input.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let mut value=normalized.as_str();
    loop {
        let next=if let Some(found)=SUFFIX.find(value) {&value[..found.start()]} else {value};
        let next=next.trim_start_matches(|c:char|c.is_whitespace() || "-–—_:|/·.,)]}）】".contains(c))
            .trim_end_matches(|c:char|c.is_whitespace() || "-–—_:|/·.,([{（【".contains(c));
        if next==value {break;}
        value=next;
    }
    value.to_lowercase()
}

#[derive(Default)]
pub(super) struct History(HashMap<Key,Vec<String>>);

impl History {
    pub(super) fn remember(&mut self,key:Key,value:&str) {
        let value=value.trim();
        if !custom(key) || value.is_empty() {return;}
        let values=self.0.entry(key).or_default();
        let value=value.nfc().collect::<String>();
        values.retain(|s|!s.eq_ignore_ascii_case(&value));
        values.insert(0,value);
        values.truncate(128);
    }

    fn candidates(&self,key:Key,files:&[Source])->Vec<String> {
        let mut items=self.0.get(key).cloned().unwrap_or_default();
        let mut seen=HashSet::new();
        for file in files {
            for fields in std::iter::once(&file.fields).chain(file.meta.iter().map(|v|&v.bulk)) {
                let value=get(fields,key).trim();
                if !value.is_empty() && seen.insert(value) {items.push(value.to_owned());}
            }
        }
        items
    }
}

#[derive(Default)]
pub struct Options {
    pub choices: Vec<String>,
    pub cursor: usize,
    pub scroll: UniformListScrollHandle,
    pub error: String,
    pub visible: Vec<usize>,
    pub anchor: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub collapsed: Option<SharedString>,
    pub after_options: Option<(usize, FocusHandle)>,
    query: Option<SharedString>,
    appended: bool,
}

impl Options {
    pub fn update(&mut self, key: Key, input: &SharedString, selected: &str) {
        if self.query.as_ref() == Some(input) { return; }
        self.query = Some(input.clone());
        if self.appended { self.choices.pop(); }
        let selected=selected.nfc().collect::<String>();
        self.appended = custom(key) && !self.choices.contains(&selected);
        if self.appended { self.choices.push(selected.clone()); }
        let query = input.nfc().collect::<String>().trim().to_lowercase();
        self.visible = self.choices.iter().enumerate().filter_map(|(i, v)| {
            (query.is_empty() || v.to_lowercase().contains(&query) ||
                option_label(key,v).to_lowercase().contains(&query)).then_some(i)
        }).collect();
        // Free-form fields include the exact typed value in the choices.
        // Filtering the fixed format list starts at its first match.
        let cursor = if searchable(key) && (!custom(key) || selected.is_empty()) { 0 }
            else { self.visible.iter().position(|&i| self.choices[i] == selected).unwrap_or(0) };
        self.focus(cursor);
    }

    pub fn focus(&mut self, index: usize) {
        self.cursor = index.min(self.visible.len().saturating_sub(1));
        if !self.visible.is_empty() { self.scroll.scroll_to_item(self.cursor, ScrollStrategy::Nearest); }
    }

    pub fn navigate(&mut self, index: usize, editing: bool, w: &Window, cx: &mut App) {
        self.cursor = index.min(self.visible.len().saturating_sub(1));
        // SearchableSelect keeps focus in the input. Its active option
        // changes independently of the user's scroll position.
        if !editing && !self.visible.is_empty() {
            crate::style::scroll::reveal_row(&self.scroll, self.cursor, px(interface::size(28.).max(35.)), w, cx);
        }
    }
}

pub(super) fn searchable(key: Key) -> bool {
    matches!(key, "publisher" | "series_group" | "format" | "age_rating")
}

pub(super) fn custom(key: Key) -> bool { matches!(key, "publisher" | "series_group" | "age_rating") }

pub(super) fn option_label(key: Key, value: &str) -> &str {
    match (key, value) {
        (_, "Unknown") => interface::tr("알 수 없음"),
        ("language", "ko") => "한국어 (ko)",
        ("language", "en") => "English (en)",
        ("language", "ja") => "日本語 (ja)",
        ("language", "zh") => "中文 (zh)",
        ("language", "zh-CN") => "简体中文 (zh-CN)",
        ("language", "zh-TW") => "繁體中文 (zh-TW)",
        ("language", "fr") => "Français (fr)",
        ("language", "de") => "Deutsch (de)",
        ("language", "es") => "Español (es)",
        ("format", "Tankobon") => interface::tr("단행본"),
        ("format", "Bunkoban") => interface::tr("문고판"),
        ("format", "Kanzenban") => interface::tr("완전판"),
        ("format", "Aizoban") => interface::tr("애장판"),
        ("format", "Shinsoban") => interface::tr("신장판"),
        ("format", "Omnibus") => interface::tr("합본"),
        ("format", "Deluxe") => interface::tr("디럭스판"),
        ("format", "SpecialEdition") => interface::tr("특별판"),
        ("format", "LimitedEdition") => interface::tr("한정판"),
        ("format", "CollectorEdition") => interface::tr("컬렉터 에디션"),
        ("format", "Hardcover") => interface::tr("하드커버"),
        ("format", "TradePaperback") => interface::tr("트레이드 페이퍼백"),
        ("format", "GraphicNovel") => interface::tr("그래픽 노블"),
        ("format" | "manga", "Webtoon") => interface::tr("웹툰 (Webtoon)"),
        ("format", "WebComic") => interface::tr("웹코믹"),
        ("format", "Digital") => interface::tr("디지털판"),
        ("manga", "No") => interface::tr("일반(No)"),
        ("manga", "Yes") => interface::tr("만화(Yes)"),
        ("manga", "YesAndRightToLeft") => interface::tr("일본식 우→좌(YesAndRightToLeft)"),
        ("black_white", "No") => interface::tr("아니오"),
        ("black_white", "Yes") => interface::tr("예"),
        _ => value,
    }
}

#[derive(Default)]
pub struct Search {
    pub pending:bool,
    pub error:String,
    pub(super) id:u64,
    cancelled:Arc<AtomicBool>,
}

impl Search {
    pub fn cancel(&mut self) {
        self.cancelled.store(true,Ordering::Release);
        self.id=self.id.wrapping_add(1);
        self.pending=false;
    }

    pub(super) fn begin(&mut self)->(u64,Arc<AtomicBool>) {
        self.cancel();
        self.pending=true;
        self.error.clear();
        self.cancelled=Arc::new(AtomicBool::new(false));
        (self.id,self.cancelled.clone())
    }
}

pub(super) fn multi(k:Key)->bool {
    matches!(k,"genre"|"tags"|"characters"|"teams"|"locations"|"main_character"|"story_arc")
}

pub(super) fn options(media: Media, key: Key) -> bool {
    match media {
        Media::Comic => matches!(key, "series_group" | "format" | "age_rating" | "manga" | "black_white"),
        _ => matches!(key, "publisher" | "language" | "trapped"),
    }
}

pub(super) fn pairs(file:&Source,k:Key)->bool {matches!(k,"genre"|"tags") && file.media()!=Media::Comic}

pub(super) fn chips(file:&Source,k:Key,bulk:bool)->Vec<String> {
    let fields=file.values(bulk);
    if pairs(file,k) {rules::tags(&format!("{}, {}",get(fields,"genre"),get(fields,"tags")))} else {rules::tags(get(fields,k))}
}

// Match the select's exact string comparison. Preserve an unlisted value
// (including differently cased language codes) until a new value is chosen.
pub(super) fn fixed_choices(key: Key, current: &str) -> (Vec<String>, usize) {
    let presets: &[&str] = match key {
        "language" => &["", "ko", "en", "ja", "zh", "zh-CN", "zh-TW", "fr", "de", "es"],
        "manga" => &["", "Unknown", "No", "Yes", "YesAndRightToLeft", "Webtoon"],
        "black_white" => &["", "Unknown", "Yes", "No"],
        "trapped" => &["", "True", "False", "Unknown"],
        _ => &[""],
    };
    let selected = presets.iter().position(|&value| value == current).unwrap_or(presets.len());
    let mut values: Vec<_> = presets.iter().map(|value| (*value).to_owned()).collect();
    if selected == values.len() { values.push(current.to_owned()); }
    (values, selected)
}

fn suggestions(db:Result<Option<Connection>>,k:Key,pair:bool,existing:Vec<String>)->(Vec<String>,String) {
    let presets:&[&str]=match k {
        "rating"=>&["1","2","3","4","5","6","7","8","9","10"],
        "age_rating"=>&tags::AGES,
        "format"=>&["Tankobon","Bunkoban","Kanzenban","Aizoban","Shinsoban","Omnibus","Deluxe","SpecialEdition",
            "LimitedEdition","CollectorEdition","Hardcover","TradePaperback","GraphicNovel","Webtoon","WebComic","Digital"],
        "genre"|"tags"=>&["판타지","로맨스","액션","모험","일상","드라마","코미디","무협","추리","SF","공포","역사"],
        _=>&[],
    };
    let mut seen=HashSet::new();
    let mut choices = if multi(k) || k == "publisher" { vec![] } else { vec![String::new()] };
    let mut add=|s:&str|{
        let items=if multi(k) {rules::tags(s)} else {vec![s.trim().to_string()]};
        for v in items {
            let v=v.nfc().collect::<String>();
            if !v.is_empty() && seen.insert(v.to_lowercase()) {choices.push(v);}
        }
    };
    for v in presets {add(v);}
    for v in existing {add(&v);}
    let result=(||->Result<()>{
        if let Some(db)=db? && (custom(k) || matches!(k,"genre"|"tags")) {
            for field in if pair {vec!["genre","tags"]} else {vec![k]} {
                let mut stmt=db.prepare(&format!("SELECT {field} FROM files WHERE TRIM({field})<>'' GROUP BY {field} ORDER BY COUNT(*) DESC,{field} COLLATE NOCASE LIMIT 5000"))?;
                for value in stmt.query_map([],|r|r.get::<_,String>(0))? {add(&value?);}
            }
        }
        Ok(())
    })();
    (choices,if result.is_err() {"서재 후보를 불러오지 못했습니다.".into()} else {String::new()})
}

struct Candidate {
    path:PathBuf,
    volume:Option<f64>,
    number:Option<f64>,
    time:f64,
}

fn numeric(value:String)->Option<f64> {
    let n=value.nfkc().collect::<String>();
    let n=n.trim();
    if n.contains(['e','E']) || n.ends_with('.') {return None;}
    n.parse::<f64>().ok().filter(|v|v.is_finite())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TitleMatch { Contains, Exact, Latest }

fn candidates(db:&Connection,term:&str,path:&Path,media:Media,mode:TitleMatch)->Result<Vec<Candidate>> {
    let latest = mode == TitleMatch::Latest;
    let prefix = match mode {
        TitleMatch::Latest => title_key(term),
        TitleMatch::Contains => term.trim().nfc().collect::<String>().to_lowercase(),
        TitleMatch::Exact => term.trim().nfc().collect(),
    };
    ensure!(!prefix.is_empty(),"조회할 제목을 입력하세요.");
    // Match before limiting either the database candidates or the visible
    // results. A newer volume must not push an older, exact title off the page.
    let (condition, like) = if mode == TitleMatch::Exact {
        ("trim(title) COLLATE BINARY IN (?1,?2)", prefix.clone())
    } else {
        let text=prefix.replace('\\',r"\\").replace('%',r"\%").replace('_',r"\_");
        let pattern=if latest {format!("{text}%")} else {format!("%{text}%")};
        (r"title LIKE ?1 ESCAPE '\' COLLATE NOCASE OR title LIKE ?2 ESCAPE '\' COLLATE NOCASE", pattern)
    };
    let mut stmt=db.prepare(&format!("SELECT path, title, COALESCE(CAST(volume AS TEXT),''), COALESCE(CAST(number AS TEXT),''),mtime
        FROM files WHERE {condition} ORDER BY mtime DESC,path COLLATE NOCASE LIMIT 5000"))?;
    let mut rows=stmt.query(rusqlite::params![like,like.nfd().collect::<String>()])?;
    let mut choices=vec![];
    let mut seen=HashSet::from([key(path)]);
    while let Some(row)=rows.next()? {
        let path=PathBuf::from(row.get::<_,String>(0)?);
        if !intake::accepts(Tab::Metadata,&intake::ext(&path)) || Media::of(&path).kind()!=media.kind()
            || !seen.insert(key(&path)) || latest && title_key(&row.get::<_,String>(1)?)!=prefix {continue;}
        choices.push(Candidate{path,volume:numeric(row.get(2)?),number:numeric(row.get(3)?),time:row.get(4).unwrap_or(0.)});
    }
    if latest {
        choices.sort_by(|a,b|b.volume.partial_cmp(&a.volume).unwrap().then_with(||b.number.partial_cmp(&a.number).unwrap())
            .then_with(||b.time.total_cmp(&a.time)).then_with(||leaf::comic::natural(&a.path.to_string_lossy(),&b.path.to_string_lossy())));
    }
    Ok(choices)
}

pub(super) fn search(link:&Shared,term:&str,path:&Path,media:Media,mode:TitleMatch,cancelled:&AtomicBool)->Result<Vec<Fields>> {
    let db=link.read()?;
    let latest = mode == TitleMatch::Latest;
    let list=candidates(&db,term,path,media,mode)?;
    let expected=title_key(term);
    let mut results=vec![];
    for item in list {
        if cancelled.load(Ordering::Acquire) {break;}
        let source=&item.path;
        let kind=Media::of(source);
        if !latest {
            let mut fields=crate::shared::metadata::catalog(&db,source,kind)?;
            fields.insert("_name",filename(source));
            results.push(fields);
            if results.len()>=100 {break;}
            continue;
        }
        if !source.symlink_metadata().is_ok_and(|s|s.is_file()) {continue;}
        let Ok(Some(stamp))=crate::import::identity(source) else {continue;};
        let Ok(mut fields)=tags::read(source) else {continue;};
        if matches!(kind,Media::Text|Media::Audio) {
            let Ok(draft)=Draft::load(Some(&db),source,&stamp,fields,Fields::new(),&Progress::default()) else {continue;};
            fields=draft.saved;
        }
        let actual=title_key(get(&fields,"title"));
        if !actual.is_empty() && actual!=expected {continue;}
        fields.retain(|k,v|!matches!(*k,"title"|"volume"|"number"|"page_count"|"pdf_creation"|"pdf_modified"|"pdf_metadata"|"modified")
            && media.keys().any(|key|key==*k) && !v.trim().is_empty());
        if !fields.is_empty() {results.push(fields);break;}
    }
    Ok(results)
}

impl Desk {
    pub(super) fn metadata_picker(&mut self,k:Key,bulk:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.finish_metadata_input(w, cx);
        let Some(file)=self.metadata_active() else {return;};
        let path=file.path.clone();
        let pair=pairs(file,k);
        let current = get(file.values(bulk), k);
        let caption = if searchable(k) { option_label(k, current).to_owned() } else { String::new() };
        let mut existing=if multi(k) {chips(file,k,bulk)} else {vec![get(file.values(bulk),k).to_owned()]};
        if custom(k) {
            existing.push(get(file.values(!bulk),k).to_owned());
            existing.extend(self.work.metadata.history.candidates(k,&self.work.queues[2].files));
        }
        let state=&mut self.work.metadata;
        state.editing=None;
        state.picking=Some((k,bulk));
        state.filter.update(cx, |f,cx| { f.placeholder = "".into(); f.replace_selection(&caption,w,cx); });
        state.picks=Options::default();
        let (id,_)=state.lookup.begin();
        let link=self.lib.shared.clone();
        self.pop(Menu::MetaPick,w,cx);
        if searchable(k) || multi(k) { self.work.metadata.filter.focus_handle(cx).focus(w,cx); }
        let worker=cx.background_spawn(async move {
            let db=link.as_ref().filter(|_|custom(k) || matches!(k,"genre"|"tags")).map(Shared::read).transpose();
            suggestions(db,k,pair,existing)
        });
        cx.spawn(async move |view,cx|{
            let (choices,error)=worker.await;
            let _=view.update(cx,|s,cx|{
                let state=&mut s.work.metadata;
                if state.lookup.id!=id || state.bound.as_ref()!=Some(&path) {return;}
                state.lookup.pending=false;
                state.picks.choices = choices;
                state.picks.appended = false;
                state.picks.error = error;
                state.picks.query = None;
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn metadata_pick(&mut self,value:&str,w:&mut Window,cx:&mut Context<Self>) {
        let Some((k,bulk))=self.work.metadata.picking else {return;};
        let q=&mut self.work.queues[2];
        let Some(file)=q.active.and_then(|i|q.files.get_mut(i)) else {return;};
        if multi(k) {
            let pair=pairs(file,k);
            for v in rules::tags(value) {rules::toggle(file.values_mut(bulk),k,&v,pair);}
            self.work.metadata.filter.update(cx,|f,cx|f.set("",w,cx));
            self.work.metadata.filter.focus_handle(cx).focus(w,cx);
        } else {
            file.values_mut(bulk).insert(k,value.trim().into());
            self.close_metadata_options(false, w, cx);
        }
        cx.notify();
    }

    pub(super) fn metadata_lookup(&mut self,latest:bool,w:&mut Window,cx:&mut Context<Self>) {
        if !latest {self.discover(1,false,w,cx);return;}
        self.finish_metadata_input(w, cx);
        let Some(link)=self.lib.shared.clone() else {self.message("기존 서재에 연결한 뒤 검색하세요.",cx);return;};
        let Some(file)=self.metadata_active() else {return;};
        let (path,media)=(file.path.clone(),file.media());
        let term = get(&file.fields, "title").trim().to_string();
        if term.is_empty() {
            self.latest_metadata_empty(cx);
            return;
        }
        self.work.metadata.editing = None;
        self.work.metadata.lookup.cancel();
        let guard = path.clone();
        self.run_atomic("라이브러리에서 최신권 메타데이터를 찾는 중...", w, cx, move || {
            Ok(search(&link, &term, &path, media, TitleMatch::Latest, &AtomicBool::new(false)))
        }, move |s, result, _, cx| {
            if s.metadata_active().is_none_or(|file| file.path != guard) { return; }
            match result {
                Ok(mut files) => {
                    let Some(fields) = files.pop().filter(|v| !v.is_empty()) else {
                        s.latest_metadata_empty(cx);
                        return;
                    };
                    // Latest-volume fields replace only this book's batch draft.
                    let q = &mut s.work.queues[2];
                    if let Some(file) = q.active.and_then(|i| q.files.get_mut(i)) {
                        *file.values_mut(true) = fields;
                    }
                    let text = "최신권 메타데이터를 일괄 편집창에 불러왔습니다.";
                    s.work.metadata.status = text.into();
                    s.notice(crate::notice::Tone::Success, text, cx);
                }
                Err(error) => {
                    let text = interface::format("최신권 메타데이터를 불러오지 못했습니다: {}", &[&error.to_string()]);
                    s.work.metadata.status = text.clone();
                    s.message(text, cx);
                }
            }
        });
    }

    fn latest_metadata_empty(&mut self, cx: &mut Context<Self>) {
        let text = "불러올 최신권 메타데이터가 없습니다.";
        self.work.metadata.status = text.into();
        self.notice(crate::notice::Tone::Warning, text, cx);
    }

    pub(super) fn metadata_merge(&mut self,fields:&Fields) {
        let q=&mut self.work.queues[2];
        if let Some(file)=q.active.and_then(|i|q.files.get_mut(i)) {
            let media=file.media();
            rules::apply(file.values_mut(true),fields,media.keys(),false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn custom_choices_collect_saved_and_draft_values_without_crossing_fields()->Result<()> {
        let dir=tempfile::tempdir()?;
        let (mut queue,_)=super::super::tests::setup(dir.path())?;
        let mut history=History::default();
        for key in ["publisher","series_group","age_rating"] {
            let db=Connection::open_in_memory()?;
            db.execute_batch("CREATE TABLE files(publisher TEXT,series_group TEXT,age_rating TEXT);")?;
            db.execute(&format!("INSERT INTO files({key}) VALUES(?1),(?2),(?3)"),["기존"," 기존 ","새빛"])?;
            history.remember(key,"직접 입력");
            history.remember(key,"");
            history.remember(key,"직접 입력");
            history.remember("format","다른 항목");
            queue.files[0].fields.insert(key,"개별".into());
            queue.files[1].values_mut(true).insert(key,"일괄".into());
            queue.files[2].fields.insert(key,"새빛".nfd().collect());
            let choices=history.candidates(key,&queue.files);
            let (choices,err)=suggestions(Ok(Some(db)),key,false,choices);
            assert!(err.is_empty());
            for s in ["직접 입력","기존","새빛","개별","일괄"] {
                assert_eq!(choices.iter().filter(|&v|v==s).count(),1,"{key} / {s}");
            }
            assert!(!choices.iter().any(|v|v=="다른 항목"));
            assert!(History::default().candidates(key,&[]).is_empty());
        }
        let (choices,err)=suggestions(Err(anyhow::anyhow!("offline")),"series_group",false,vec!["일괄".into()]);
        assert!(!err.is_empty() && choices.iter().any(|v|v=="일괄"));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn fixed_options_keep_the_files_original_value_and_order() {
        let (languages, selected) = fixed_choices("language", "en");
        assert_eq!(languages, ["", "ko", "en", "ja", "zh", "zh-CN", "zh-TW", "fr", "de", "es"]);
        assert_eq!(selected, 2);
        let (languages, selected) = fixed_choices("language", "EN");
        assert_eq!(selected, 10);
        assert_eq!(languages.last().unwrap(), "EN");
        for (field, value, index) in [("manga", "YesAndRightToLeft", 4), ("trapped", "True", 1),
            ("black_white", "No", 3), ("language", "", 0)] {
            let (values, selected) = fixed_choices(field, value);
            assert_eq!(selected, index);
            assert_eq!(values[selected], value);
        }
    }

    #[::core::prelude::v1::test]
    fn filtering_a_fixed_format_starts_at_the_first_visible_option() {
        let mut options = Options { choices: vec!["".into(), "Hardcover".into(), "Manga".into()], ..Default::default() };
        options.update("format", &"Manga".into(), "Manga");
        assert_eq!(options.visible, [2]);
        options.update("format", &"".into(), "Manga");
        assert_eq!(options.visible, [0, 1, 2]);
        assert_eq!(options.cursor, 0);
    }

    #[::core::prelude::v1::test]
    fn custom_input_prefers_the_exact_draft_over_a_longer_previous_choice() {
        let mut options=Options{choices:vec!["새빛출판".into()],..Default::default()};
        options.update("publisher",&"새빛".into(),"새빛");
        assert_eq!(options.choices[options.visible[options.cursor]],"새빛");
        options.update("publisher",&"새빛출판".into(),"새빛출판");
        assert_eq!(options.choices,["새빛출판"]);
    }

    #[::core::prelude::v1::test]
    fn search_matches_korean_and_japanese_volume_markers_but_keeps_bare_numbers() {
        assert_eq!(title_key("저녁 제2권 １２화 (완결)"),"저녁");
        assert_eq!(title_key("밤 1권 ~ 5권"),"밤");
        assert_eq!(title_key("夜 【第３巻】"),"夜");
        assert_eq!(title_key("Quay [Vol. 3.1]"),"quay");
        assert_eq!(title_key("Zone 51"),"zone 51");
    }

    #[::core::prelude::v1::test]
    fn exact_title_is_matched_before_the_local_candidate_limit() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE files(path TEXT,title TEXT,volume TEXT,number TEXT,mtime REAL);
            WITH RECURSIVE books(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM books WHERE i<5010)
            INSERT INTO files SELECT i||'.cbz', '톰 소여 '||i||'권', i, '', i FROM books;
            INSERT INTO files VALUES ('original.cbz','톰 소여','','',0), ('other.epub','톰 소여','','',2),
                ('variant.cbz','톰 소여의 모험','','',30), ('space.cbz','톰  소여','','',40),
                ('exact.cbz','Sample%_','','',1), ('lower.cbz','sample%_','','',2), ('wild.cbz','Sample12','','',3);")?;
        db.execute("INSERT INTO files VALUES ('nfd.cbz',?1,'','',1)", ["톰 소여".nfd().collect::<String>()])?;
        let query = |title, mode| candidates(&db, title, Path::new("unused.cbz"), Media::Comic, mode)
            .map(|list| list.into_iter().map(|v| filename(&v.path)).collect::<Vec<_>>());
        let broad = query("톰 소여", TitleMatch::Contains)?;
        assert_eq!(broad.len(), 5000);
        assert_eq!(broad[0], "5010.cbz");
        assert_eq!(query(" 톰 소여 ", TitleMatch::Exact)?, ["nfd.cbz", "original.cbz"]);
        assert_eq!(query("Sample%_", TitleMatch::Exact)?, ["exact.cbz"]);
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn candidates_use_prefix_literal_normalization_and_sort_volume_before_mtime()->Result<()> {
        let db=Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE files(path TEXT,title TEXT,volume TEXT,number TEXT,mtime REAL);
            INSERT INTO files VALUES('a.cbz','햇빛%_ 2권','2','7',5),('b.cbz','햇빛%_ 3권','3','2',0),
            ('c.cbz','햇빛%_ 5권','5','1',5),('d.cbz','햇빛20 3권','3','9',8),('e.epub','햇빛%_ 9권','9','0',5);")?;
        let list=candidates(&db,"햇빛%_ 1권",Path::new("c.cbz"),Media::Comic,TitleMatch::Latest)?;
        assert_eq!(list.iter().map(|v|filename(&v.path)).collect::<Vec<_>>(),["b.cbz","a.cbz"]);
        Ok(())
    }
}
