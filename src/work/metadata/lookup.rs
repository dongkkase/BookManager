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
pub struct Options {
    pub choices:Vec<String>,
    pub cursor:usize,
    pub scroll:ScrollHandle,
    pub error:String,
}

impl Options {
    pub fn filtered(&self,value:&str)->Vec<String> {
        let key=value.nfc().collect::<String>().trim().to_lowercase();
        self.choices.iter().filter(|v|key.is_empty() || v.to_lowercase().contains(&key)).take(200).cloned().collect()
    }
}

#[derive(Default)]
pub struct Search {
    pub pending:bool,
    pub error:String,
    pub results:Vec<Fields>,
    id:u64,
    cancelled:Arc<AtomicBool>,
}

impl Search {
    pub fn cancel(&mut self) {
        self.cancelled.store(true,Ordering::Release);
        self.id=self.id.wrapping_add(1);
        self.pending=false;
    }

    fn begin(&mut self)->(u64,Arc<AtomicBool>) {
        self.cancel();
        self.pending=true;
        self.error.clear();
        self.results.clear();
        self.cancelled=Arc::new(AtomicBool::new(false));
        (self.id,self.cancelled.clone())
    }
}

pub(super) fn multi(k:Key)->bool {
    matches!(k,"genre"|"tags"|"characters"|"teams"|"locations"|"main_character"|"story_arc")
}

pub(super) fn options(k:Key)->bool {
    multi(k) || matches!(k,"publisher"|"series_group"|"language"|"rating"|"format"|"trapped"|"age_rating"|"manga"|"black_white")
}

pub(super) fn pairs(file:&Source,k:Key)->bool {matches!(k,"genre"|"tags") && file.media()!=Media::Comic}

pub(super) fn chips(file:&Source,k:Key,bulk:bool)->Vec<String> {
    let fields=file.values(bulk);
    if pairs(file,k) {rules::tags(&format!("{}, {}",get(fields,"genre"),get(fields,"tags")))} else {rules::tags(get(fields,k))}
}

fn suggestions(link:Option<Shared>,k:Key,pair:bool,existing:Vec<String>)->(Vec<String>,String) {
    let presets:&[&str]=match k {
        "rating"=>&["1","2","3","4","5","6","7","8","9","10"],
        "language"=>&["ko","en","ja","zh","fr","de","es","ru"],
        "manga"=>&["Unknown","No","Yes","YesAndRightToLeft","Webtoon"],
        "black_white"=>&["Unknown","No","Yes"],
        "trapped"=>&["True","False","Unknown"],
        "age_rating"=>&tags::AGES,
        "format"=>&["Comic","Novel","Webtoon","Manga","Magazine"],
        "genre"|"tags"=>&["판타지","로맨스","액션","모험","일상","드라마","코미디","무협","추리","SF","공포","역사"],
        _=>&[],
    };
    let mut seen=HashSet::new();
    let mut choices=vec![];
    let mut add=|s:&str|{
        let items=if multi(k) {rules::tags(s)} else {vec![s.trim().to_string()]};
        for v in items {
            let v=v.nfc().collect::<String>();
            if !v.is_empty() && seen.insert(v.to_lowercase()) {choices.push(v);}
        }
    };
    for v in existing {add(&v);}
    for v in presets {add(v);}
    let result=(||->Result<()>{
        if let Some(link)=link && matches!(k,"publisher"|"series_group"|"genre"|"tags"|"format") {
            let db=link.read()?;
            for field in if pair {vec!["genre","tags"]} else {vec![k]} {
                let mut stmt=db.prepare(&format!("SELECT {field} FROM files WHERE {field}<>'' GROUP BY {field} ORDER BY COUNT(*) DESC,{field} LIMIT 4000"))?;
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

fn candidates(db:&Connection,term:&str,path:&Path,media:Media,latest:bool)->Result<Vec<Candidate>> {
    let prefix=if latest {title_key(term)} else {term.nfc().collect::<String>().trim().to_lowercase()};
    ensure!(!prefix.is_empty(),"조회할 제목을 입력하세요.");
    let text=prefix.replace('\\',r"\\").replace('%',r"\%").replace('_',r"\_");
    let like=if latest {format!("{text}%")} else {format!("%{text}%")};
    let mut stmt=db.prepare(r"SELECT path, title, COALESCE(CAST(volume AS TEXT),''), COALESCE(CAST(number AS TEXT),''),mtime
        FROM files WHERE title LIKE ?1 ESCAPE '\' COLLATE NOCASE OR title LIKE ?2 ESCAPE '\' COLLATE NOCASE
        ORDER BY mtime DESC,path COLLATE NOCASE LIMIT 5000")?;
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

fn search(link:&Shared,term:&str,path:&Path,media:Media,latest:bool,cancelled:&AtomicBool)->Result<Vec<Fields>> {
    let db=link.read()?;
    let list=candidates(&db,term,path,media,latest)?;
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
        self.flush_metadata(cx);
        let Some(file)=self.metadata_active() else {return;};
        let path=file.path.clone();
        let pair=pairs(file,k);
        let mut existing=if multi(k) {chips(file,k,bulk)} else {vec![get(file.values(bulk),k).to_owned()]};
        if matches!(k,"publisher"|"series_group") {
            existing.push(get(file.values(!bulk),k).to_owned());
            let mut seen=HashSet::new();
            for source in &self.work.queues[2].files {
                let value=get(&source.fields,k).trim();
                if !value.is_empty() && seen.insert(value) {existing.push(value.to_owned());}
            }
        }
        let state=&mut self.work.metadata;
        state.editing=None;
        state.picking=Some((k,bulk));
        state.filter.update(cx,|f,cx|f.set("",w,cx));
        state.picks=Options::default();
        let (id,_)=state.lookup.begin();
        let link=self.lib.shared.clone();
        self.pop(Menu::MetaPick,w,cx);
        self.work.metadata.filter.focus_handle(cx).focus(w,cx);
        let worker=cx.background_spawn(async move {suggestions(link,k,pair,existing)});
        cx.spawn(async move |view,cx|{
            let (choices,error)=worker.await;
            let _=view.update(cx,|s,cx|{
                let state=&mut s.work.metadata;
                if state.lookup.id!=id || state.bound.as_ref()!=Some(&path) {return;}
                state.lookup.pending=false;
                state.picks=Options{choices,error,..Default::default()};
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
            self.menu=Menu::None;
            self.work.metadata.lookup.cancel();
            self.focus.focus(w,cx);
        }
        cx.notify();
    }

    pub(super) fn metadata_lookup(&mut self,latest:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.flush_metadata(cx);
        let Some(link)=self.lib.shared.clone() else {self.message("기존 서재에 연결한 뒤 검색하세요.",cx);return;};
        let Some(file)=self.metadata_active() else {return;};
        let (path,media)=(file.path.clone(),file.media());
        let term=if latest {get(&file.fields,"title").to_owned()} else {self.work.metadata.query.read(cx).content.trim().to_owned()};
        if term.is_empty() {self.message("검색할 제목을 입력하세요.",cx);return;}
        self.work.metadata.editing=None;
        let (id,cancelled)=self.work.metadata.lookup.begin();
        if !latest && self.menu!=Menu::MetaSearch {self.pop(Menu::MetaSearch,w,cx);}
        self.focus.focus(w,cx);
        let guard=path.clone();
        let worker=cx.background_spawn(async move {search(&link,&term,&path,media,latest,&cancelled)});
        cx.spawn(async move |view,cx|{
            let result=worker.await;
            let _=view.update(cx,|s,cx|{
                if s.work.metadata.lookup.id!=id || s.metadata_active().is_none_or(|file|file.path!=guard) {return;}
                let state=&mut s.work.metadata.lookup;
                state.pending=false;
                match result {
                    Ok(mut files) if latest && !files.is_empty()=>{
                        let file=files.pop().unwrap();
                        s.metadata_merge(&file);
                        s.message("같은 시리즈의 최신권을 일괄 편집란에 불러왔습니다.",cx);
                    }
                    Ok(_) if latest=>s.message("같은 유형과 제목으로 저장된 다른 권을 찾지 못했습니다.",cx),
                    Ok(files)=>state.results=files,
                    Err(error) if latest=>s.message(error.to_string(),cx),
                    Err(error)=>state.error=error.to_string(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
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
    fn search_matches_korean_and_japanese_volume_markers_but_keeps_bare_numbers() {
        assert_eq!(title_key("저녁 제2권 １２화 (완결)"),"저녁");
        assert_eq!(title_key("밤 1권 ~ 5권"),"밤");
        assert_eq!(title_key("夜 【第３巻】"),"夜");
        assert_eq!(title_key("Quay [Vol. 3.1]"),"quay");
        assert_eq!(title_key("Zone 51"),"zone 51");
    }

    #[::core::prelude::v1::test]
    fn candidates_use_prefix_literal_normalization_and_sort_volume_before_mtime()->Result<()> {
        let db=Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE files(path TEXT,title TEXT,volume TEXT,number TEXT,mtime REAL);
            INSERT INTO files VALUES('a.cbz','햇빛%_ 2권','2','7',5),('b.cbz','햇빛%_ 3권','3','2',0),
            ('c.cbz','햇빛%_ 5권','5','1',5),('d.cbz','햇빛20 3권','3','9',8),('e.epub','햇빛%_ 9권','9','0',5);")?;
        let list=candidates(&db,"햇빛%_ 1권",Path::new("c.cbz"),Media::Comic,true)?;
        assert_eq!(list.iter().map(|v|filename(&v.path)).collect::<Vec<_>>(),["b.cbz","a.cbz"]);
        Ok(())
    }
}
