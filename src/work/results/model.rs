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
    pub(super) verbatim: bool,
}

impl LogEntry{
    pub fn new(path:&Path,kind:Outcome,detail:impl Into<String>)->Self{
        Self{path:path.to_path_buf(),kind,detail:detail.into(),verbatim:false}
    }

    pub fn line(path: &Path, kind: Outcome, text: String) -> Self {
        Self { path: path.to_path_buf(), kind, detail: text, verbatim: true }
    }

    pub(super) fn name(&self)->String{intake::filename(&self.path)}

    pub(super) fn display_lines(&self, hide_path: bool) -> (String, String) {
        if self.verbatim {
            let (first, rest) = self.detail.split_once('\n').unwrap_or((&self.detail, ""));
            return (first.to_owned(), rest.to_owned());
        }
        let path = self.path.to_string_lossy();
        let detail = if hide_path || path.is_empty() { self.detail.clone() }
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
        normalize(self.path.to_string_lossy().as_ref()).contains(query) || normalize(&self.detail).contains(query)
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
