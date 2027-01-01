//! End-of-task logs are independent of the optional file history on disk.
//! Keep each path attached to its own outcome, including split archives.
use super::*;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub(in crate::work) enum Outcome{Error,Saved,Skipped}

impl Outcome {
    fn heading(self)->&'static str{
        match self{Self::Error=>"[ERRORS]",Self::Saved=>"[SUCCESS]",Self::Skipped=>"[SKIPPED]"}
    }

    pub(super) fn name(self)->&'static str{
        match self{Self::Error=>"오류",Self::Saved=>"완료",Self::Skipped=>"건너뜀"}
    }
}

#[derive(Debug,Clone)]
pub(in crate::work) struct LogEntry{
    pub path:PathBuf,
    pub kind:Outcome,
    pub detail:String,
    verbatim: bool,
    source_name: Option<Box<str>>,
    pub(super) show_path: bool,
}

impl LogEntry{
    pub fn new(path:&Path,kind:Outcome,detail:impl Into<String>)->Self{
        Self{path:path.to_path_buf(),kind,detail:detail.into(),verbatim:false,source_name:None,show_path:true}
    }

    pub fn line(path: &Path, kind: Outcome, text: String) -> Self {
        Self { verbatim: true, ..Self::new(path, kind, text) }
    }

    pub fn renamed_archive(source: &Path, saved: &Path) -> Self {
        let mut entry = Self::new(saved, Outcome::Saved, "");
        if source.file_name() != saved.file_name() {
            entry.source_name = Some(intake::filename(source).into_boxed_str());
        }
        entry
    }

    fn name(&self) -> String {
        self.source_name.as_deref().map_or_else(|| intake::filename(&self.path), str::to_owned)
    }

    pub(super) fn display_lines(&self, hide_path: bool) -> (String, String) {
        if self.verbatim {
            let (first, rest) = self.detail.split_once('\n').unwrap_or((&self.detail, ""));
            return (first.to_owned(), rest.to_owned());
        }
        let path = self.path.to_string_lossy();
        let detail = if hide_path || !self.show_path || path.is_empty() { self.detail.clone() }
            else if self.detail.is_empty() { path.into_owned() }
            else { format!("{path}\n{}", self.detail) };
        (self.name(), detail)
    }

    pub(super) fn text(&self)->String{
        if self.verbatim { return self.detail.clone(); }
        let mut text=self.name();
        if !self.detail.is_empty(){
            text.push_str(if self.kind==Outcome::Saved{"\n"}else{" - "});
            text.push_str(&self.detail);
        }
        text
    }

    fn matches(&self,query:&str)->bool{
        if normalize(&self.path.to_string_lossy()).contains(query) { return true; }
        if self.detail.is_empty() && self.source_name.is_none() { return false; }
        // A pasted log line may span the filename and the reason after " - ".
        if self.verbatim { normalize(&self.detail).contains(query) }
        else { normalize(&self.text()).contains(query) }
    }
}

fn normalize(text:&str)->String{text.nfc().flat_map(char::to_lowercase).collect()}

pub(super) fn full_text<'a>(entries:impl IntoIterator<Item=&'a LogEntry>)->String{
    let mut previous=None;
    let mut plain=String::new();
    for item in entries{
        if previous!=Some(item.kind){
            if previous.is_some(){plain.push_str("\n\n");}
            plain.push_str(item.kind.heading());
            previous=Some(item.kind);
        }
        plain.push('\n');
        plain.push_str(&item.text());
    }
    plain
}

#[derive(Default)]
pub(super) struct Selection{
    pub rows:Vec<usize>,
    pub lines:Vec<String>,
}

impl Selection{
    pub fn new(items:&[LogEntry],query:&str,plain:bool)->Self{
        let q=normalize(query.trim());
        let rows=(0..items.len()).filter(|&i|q.is_empty() || items[i].matches(&q)).collect::<Vec<_>>();
        let lines=if plain{
            full_text(rows.iter().map(|&i|&items[i])).lines().map(str::to_owned).collect()
        }else{vec![]};
        Self{rows,lines}
    }

    pub fn size(&self,plain:bool)->usize{if plain{self.lines.len()}else{self.rows.len()}}
}

#[derive(Clone)]
pub(in crate::work) struct Report{
    pub title:&'static str,
    pub entries:Arc<Vec<LogEntry>>,
    pub summary:String,
    pub warnings:Vec<String>,
    pub cancelled:bool,
    pub next:Option<(Tab,Vec<PathBuf>)>,
}

impl Report{
    // The legacy log shows paths only for successful, unambiguous source names.
    // Keep the actual path for hover, search and handoff even when it is hidden.
    pub fn archive(title: &'static str, mut entries: Vec<LogEntry>) -> Self {
        let mut names = HashMap::with_capacity(entries.len());
        for i in 0..entries.len() {
            let name = entries[i].name().nfc().collect::<String>();
            entries[i].show_path = entries[i].kind == Outcome::Saved;
            if let Some(previous) = names.insert(name, i) {
                entries[previous].show_path = false;
                entries[i].show_path = false;
            }
        }
        Self::new(title, entries)
    }

    pub(super) fn issue_summary(&self) -> String {
        let [saved, _, errors] = self.counts();
        let (ok, total) = (number(saved), number(self.entries.len()));
        let counts = if interface::current() == 1 { [ok.as_str(), total.as_str()] } else { [total.as_str(), ok.as_str()] };
        if errors > 0 { interface::format("오류 발생 · {}건 중 {}건 성공", &counts) }
        else { interface::format("건너뛴 항목 있음 · {}건 중 {}건 성공", &counts) }
    }

    // All staged files share the final disk and catalog transaction.
    // A rejected transaction must never forward temporary paths to the next tool.
    pub fn archive_failure(title: &'static str, sources: &[PathBuf], error: anyhow::Error, cancelled: bool) -> Self {
        let detail = format!("{error:#}");
        let kind = if cancelled { Outcome::Skipped } else { Outcome::Error };
        let entries = sources.iter().map(|path| LogEntry::new(path, kind, &detail)).collect();
        let mut report = Self::archive(title, entries);
        report.cancelled = cancelled;
        report
    }

    pub fn new(title:&'static str,mut entries:Vec<LogEntry>)->Self{
        entries.sort_by_key(|entry|entry.kind);
        Self{title,entries:Arc::new(entries),summary:String::new(),warnings:Vec::new(),cancelled:false,next:None}
    }

    pub fn warn(&mut self,condition:bool,text:&str){
        if condition{self.warnings.push(interface::tr(text).to_owned());}
    }

    pub fn forward(&mut self,tab:Tab,paths:Vec<PathBuf>){
        if !self.cancelled && !paths.is_empty(){self.next=Some((tab,paths));}
    }

    pub(super) fn counts(&self)->[usize;3]{
        let errors=self.entries.partition_point(|e|e.kind==Outcome::Error);
        let changed=self.entries.partition_point(|e|e.kind!=Outcome::Skipped);
        [changed-errors,self.entries.len()-changed,errors]
    }
}

// A result can remain open after an external tool has deleted or moved the
// output. Preserve the original order and let intake recheck each identity.
pub(super) fn existing(paths:Vec<PathBuf>,stop:&AtomicBool)->Vec<PathBuf>{
    let mut seen=HashSet::new();
    let mut found=Vec::new();
    for path in paths{
        if stop.load(Ordering::Acquire){return Vec::new();}
        if !path.as_os_str().is_empty() && seen.insert(path.clone())
            && path.symlink_metadata().is_ok_and(|stat|stat.is_file()){
            found.push(path);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn filename_changes_are_searchable_by_both_paths_and_copied_once() {
        let path = Path::new("/새 경로/한글.txt");
        let entries = [
            LogEntry::line(path, Outcome::Saved, "/예전/ㅎㅏㄴㄱㅡㄹ.txt → /새 경로/한글.txt".into()),
            LogEntry::line(Path::new("/예전/대기.txt"), Outcome::Skipped, "/예전/대기.txt\n작업 중단".into()),
        ];
        assert_eq!(entries[0].display_lines(false), (entries[0].detail.clone(), String::new()));
        assert_eq!(entries[1].display_lines(false), ("/예전/대기.txt".into(), "작업 중단".into()));
        assert_eq!(Selection::new(&entries, "예전/ㅎ", false).rows, vec![0]);
        assert_eq!(Selection::new(&entries, "경로/한글", false).rows, vec![0]);
        assert_eq!(full_text(entries.iter()), "[SUCCESS]\n/예전/ㅎㅏㄴㄱㅡㄹ.txt → /새 경로/한글.txt\n\n[SKIPPED]\n/예전/대기.txt\n작업 중단");
    }

    #[::core::prelude::v1::test]
    fn archive_rows_separate_source_names_output_paths_and_reasons() {
        let report = Report::archive("결과", vec![
            LogEntry::renamed_archive(Path::new("/A/바다.cbz"), Path::new("/A/바다.zip")),
            LogEntry::new(Path::new("/B/여름.zip"), Outcome::Saved, ""),
            LogEntry::new(Path::new(&"/C/여름.zip".nfd().collect::<String>()), Outcome::Saved, ""),
            LogEntry::new(Path::new("/D/겨울.zip"), Outcome::Error, "폴더를 만들 수 없습니다."),
            LogEntry::new(Path::new("/E/보관.zip"), Outcome::Skipped, "원본 유지"),
        ]);
        let rows = &report.entries;
        assert_eq!(rows[0].display_lines(false), ("겨울.zip".into(), "폴더를 만들 수 없습니다.".into()));
        assert_eq!(rows[1].display_lines(false), ("바다.cbz".into(), "/A/바다.zip".into()));
        assert_eq!(rows[1].text(), "바다.cbz");
        assert_eq!(Selection::new(rows, "바다.cbz", false).rows, [1]);
        assert_eq!(Selection::new(rows, "바다.zip", false).rows, [1]);
        assert!(rows[2].display_lines(false).1.is_empty());
        assert!(rows[3].display_lines(false).1.is_empty());
        assert_eq!(Selection::new(rows, "/C/여름.zip", false).rows, [3]);
        assert_eq!(rows[4].display_lines(false), ("보관.zip".into(), "원본 유지".into()));
    }

    #[::core::prelude::v1::test]
    fn archive_error_summary_uses_the_languages_count_order() {
        let report = Report::new("결과", vec![
            LogEntry::new(Path::new("A.zip"), Outcome::Saved, ""),
            LogEntry::new(Path::new("B.zip"), Outcome::Error, "오류"),
        ]);
        assert_eq!(interface::with_language(0, || report.issue_summary()), "오류 발생 · 2건 중 1건 성공");
        assert_eq!(interface::with_language(1, || report.issue_summary()), "Errors occurred · 1 of 2 succeeded");
        assert_eq!(interface::with_language(2, || report.issue_summary()), "エラー発生 · 2 件中 1 件成功");
    }

    #[::core::prelude::v1::test]
    fn search_finds_a_copied_archive_error_or_skip_across_the_separator() {
        let entries = [
            LogEntry::new(Path::new("/서재/바다 1~14권.zip"), Outcome::Error, "ZIP 항목의 경로가 일치하지 않습니다."),
            LogEntry::new(Path::new("/서재/준비.epub"), Outcome::Skipped, "원본 유지"),
        ];
        for (index, entry) in entries.iter().enumerate() {
            let query = entry.text().nfd().collect::<String>();
            assert_eq!(Selection::new(&entries, &query, false).rows, [index]);
            assert_eq!(Selection::new(&entries, &query, true).lines[1], entry.text());
        }
        assert_eq!(Selection::new(&entries, ".ZIP - zip 항목", false).rows, [0]);
        assert!(Selection::new(&entries, ".zip - 원본 유지", false).rows.is_empty());
    }

    #[::core::prelude::v1::test]
    fn all_rows_preserve_paths_order_details_and_korean_composition(){
        let mut entries=(0..40_000).map(|i|LogEntry::new(&PathBuf::from(format!("/section/{i}.cbz")),Outcome::Saved,"")).collect::<Vec<_>>();
        entries.push(LogEntry::new(Path::new("/A/동일.epub"),Outcome::Skipped,"기존 정보 유지"));
        entries.push(LogEntry::new(Path::new("/B/동일.epub"),Outcome::Error,"읽기 오류\n아래쪽도 표시"));
        let mut report=Report::new("저장",entries);
        assert_eq!(report.counts(),[40_000,1,1]);
        let all=&report.entries;
        let plain=full_text(all.iter());
        assert!(plain.starts_with("[ERRORS]\n동일.epub - 읽기 오류\n아래쪽도 표시\n\n[SUCCESS]\n0.cbz\n1.cbz"));
        assert!(plain.ends_with("39999.cbz\n\n[SKIPPED]\n동일.epub - 기존 정보 유지"));
        assert_eq!(Selection::new(all,"",true).lines.join("\n"),plain);
        let needle="  /a/동일.EPUB  ".nfd().collect::<String>();
        let matches=Selection::new(all,&needle,true);
        assert_eq!(matches.rows,vec![40_001]);
        assert_eq!(matches.lines,vec!["[SKIPPED]","동일.epub - 기존 정보 유지"]);
        assert_eq!(Selection::new(all,"아래쪽",false).rows,vec![0]);
        assert!(Selection::new(all,"no-match",true).lines.is_empty());
        report.forward(Tab::Renamer,vec![]);
        assert!(report.next.is_none());
        report.cancelled=true;
        report.forward(Tab::Renamer,vec!["out.cbz".into()]);
        assert!(report.next.is_none());
    }

    #[::core::prelude::v1::test]
    fn handoff_keeps_files_only_once_in_output_order(){
        let tmp=tempfile::tempdir().unwrap();
        let a=tmp.path().join("a.cbz");
        let b=tmp.path().join("b.cbz");
        std::fs::write(&a,b"one").unwrap();
        std::fs::write(&b,b"two").unwrap();
        let mut paths=vec![tmp.path().into(),b.clone(),a.clone(),tmp.path().join("missing.cbz"),b.clone()];
        paths.push(PathBuf::new());
        #[cfg(unix)]
        {
            let symlink=tmp.path().join("link.cbz");
            std::os::unix::fs::symlink(&b,&symlink).unwrap();
            paths.push(symlink);
        }
        assert!(existing(paths.clone(),&AtomicBool::new(true)).is_empty());
        assert_eq!(existing(paths,&AtomicBool::new(false)),vec![b,a]);
    }
}
