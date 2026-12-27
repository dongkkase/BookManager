use super::*;
use std::fs;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone,Copy,PartialEq,Debug,Default)]
pub(super) enum Scope {#[default] All,Books,Custom}

#[derive(Debug,Clone,PartialEq)]
pub(super) struct Rules {
    pub scope:Scope,
    pub custom:String,
    pub recursive:bool,
    pub hidden:bool,
    pub backup:bool,
    pub modern:bool,
    pub compat:bool,
}

impl Default for Rules {
    fn default()->Self {
        Self{scope:Scope::All,custom:String::new(),recursive:true,hidden:false,backup:false,modern:true,compat:true}
    }
}

impl Rules {
    pub fn validate(&self)->Result<HashSet<String>> {
        ensure!(self.modern || self.compat,"분리 한글 검사 규칙을 한 가지 이상 켜세요.");
        if self.scope!=Scope::Custom {return Ok(HashSet::new());}
        let mut allowed=HashSet::new();
        for suffix in self.custom.split(|c:char|c.is_whitespace() || matches!(c,';'|',')).filter(|s|!s.is_empty()) {
            let ext=suffix.strip_prefix("*.").or_else(||suffix.strip_prefix('.')).unwrap_or(suffix);
            ensure!(!ext.is_empty() && ext.chars().all(|c|c.is_alphanumeric() || c=='-' || c=='_'),"확장자를 쉼표 또는 공백으로 구분하세요.");
            allowed.insert(format!(".{}",ext.nfc().collect::<String>().to_lowercase()));
        }
        ensure!(!allowed.is_empty(),"검사할 확장자를 입력하세요.");
        Ok(allowed)
    }

    fn skip(&self,name:&str)->bool {
        if !self.hidden && name.starts_with('.') {return true;}
        if self.backup {return false;}
        let lower=name.to_ascii_lowercase();
        lower=="bak" || lower.contains(".bak.") || lower.ends_with(".bak")
    }
}

#[derive(PartialEq,Debug,Clone,Copy)]
pub(super) enum State {Ready,Occupied,Unchanged,Invalid,Stale,Checking(u64)}

#[derive(Clone)]
pub(super) struct Row {
    pub path:PathBuf,
    pub stamp:Version,
    pub name:String,
    pub next:String,
    pub suggested:String,
    pub reason:names::Reason,
    pub review:bool,
    pub checked:bool,
    pub duplicate:bool,
    pub state:State,
}

impl Row {
    pub fn valid(&self)->bool {self.state==State::Ready && !self.duplicate}
    pub fn target(&self)->PathBuf {self.path.with_file_name(&self.next)}
    pub fn change(&self)->Change {Change{from:self.path.clone(),to:self.target(),version:self.stamp.clone()}}

    pub fn status(&self)->&'static str {
        match self.state {
            State::Ready if self.duplicate => "이름 중복",
            State::Ready if self.review => "확인 필요",
            State::Ready => "정상",
            State::Occupied => "이름 중복",
            State::Unchanged => "변경 없음",
            State::Invalid | State::Stale => "사용 불가",
            State::Checking(_) => "확인 중",
        }
    }

    pub fn examine(&self)->State {
        if !names::valid(&self.name,&self.next) {return State::Invalid;}
        if self.next==self.name {return State::Unchanged;}
        if engine::check_parent(&self.path).is_err() || self.stamp.check(&self.path).is_err() {return State::Stale;}
        let dest=self.target();
        match fs::symlink_metadata(&dest) {
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>State::Ready,
            Err(_)=>State::Stale,
            Ok(info)=>{
                if info.is_file() && self.name.nfc().eq(self.next.nfc()) && self.stamp.check(&dest).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::MetadataExt;
                        if info.nlink()==1 {return State::Unchanged;}
                    }
                    if let (Ok(a),Ok(b))=(self.path.canonicalize(),dest.canonicalize()) && a==b {return State::Unchanged;}
                }
                State::Occupied
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Listing {
    pub rows:Vec<Row>,
    pub errors:Vec<(PathBuf,String)>,
    pub scanned:usize,
}

impl Listing {
    pub fn conflicts(&mut self) {
        let mut seen=HashMap::new();
        let mut duplicate=HashSet::new();
        for (i,row) in self.rows.iter().enumerate() {
            if !matches!(row.state,State::Ready|State::Occupied) {continue;}
            let folder=intake::combined(row.path.parent().unwrap_or(Path::new("")).to_string_lossy().as_ref(),true);
            let name=row.next.nfc().collect::<String>().to_lowercase();
            if let Some(first)=seen.insert((folder,name),i) {
                duplicate.insert(first);
                duplicate.insert(i);
            }
        }
        for (i,row) in self.rows.iter_mut().enumerate() {
            row.duplicate=duplicate.contains(&i);
            row.checked&=row.valid();
        }
    }

    fn add(&mut self,path:PathBuf,options:&Rules,extensions:&HashSet<String>,p:&Progress)->Result<()> {
        let name=path.file_name().and_then(|s|s.to_str()).context("파일 이름을 읽을 수 없습니다.")?;
        match options.scope {
            Scope::Books if !crate::shared::scan::supported(&path)=>return Ok(()),
            Scope::Custom if !extensions.contains(&names::split(name).1.nfc().collect::<String>().to_lowercase())=>return Ok(()),
            _=>{}
        }
        self.scanned+=1;
        if self.scanned%64==1 {p.mark("파일명 검사",name,self.scanned,0);}
        let Some(suggestion)=names::propose(name,options.modern,options.compat) else {return Ok(());};
        let stamp=Version::read(&path)?;
        ensure!(!stamp.folder,"파일이 폴더로 바뀌었습니다.");
        let mut row=Row{name:name.to_string(),path,stamp,next:suggestion.name.clone(),suggested:suggestion.name,
            reason:suggestion.reason,review:suggestion.review,checked:!suggestion.review,duplicate:false,state:State::Ready};
        row.state=row.examine();
        if row.state!=State::Unchanged {self.rows.push(row);}
        Ok(())
    }

    fn report(&mut self,path:&Path,err:impl std::fmt::Display) {
        self.errors.push((path.to_owned(),err.to_string()));
    }

    pub fn scan(paths:&[PathBuf],rules:&Rules,omit:&HashSet<PathBuf>,old:Vec<Row>,p:&Progress)->Result<Self> {
        let extensions=rules.validate()?;
        let mut result=Self::default();
        let mut pending=paths.iter().cloned().rev().collect::<Vec<_>>();
        let mut dirs=HashSet::new();
        let mut explicit=HashSet::new();
        while let Some(path)=pending.pop() {
            ensure!(!p.stopped(),"검사를 중단했습니다.");
            ensure!(result.rows.len()+result.errors.len()<=250_000,"검사 후보가 25만 건을 넘었습니다. 대상을 나눠서 검사하세요.");
            if !path.is_absolute() || path.to_str().is_none() || path.components().any(|v|v==std::path::Component::ParentDir) {
                result.report(&path,"절대 경로를 확인하세요.");
                continue;
            }
            if path.iter().any(|v|v.to_str().is_some_and(|s|rules.skip(s))) {continue;}
            let info=match path.symlink_metadata() {
                Ok(v)=>v,Err(e)=>{result.report(&path,e);continue;}
            };
            if linked(&info) {continue;}
            if info.is_file() {
                if path.parent().is_some_and(|v|dirs.contains(v)) || !explicit.insert(path.clone()) || omit.contains(&path) {continue;}
                if let Err(e)=engine::check_parent(&path).and_then(|_|result.add(path.clone(),rules,&extensions,p)) {result.report(&path,e);}
                continue;
            }
            if !info.is_dir() || !dirs.insert(path.clone()) {continue;}
            if let Err(e)=engine::check_parent(&path.join("file")) {result.report(&path,e);continue;}
            let files=match fs::read_dir(&path) {
                Ok(iter)=>iter,Err(e)=>{result.report(&path,e);continue;}
            };
            for item in files {
                ensure!(!p.stopped(),"검사를 중단했습니다.");
                ensure!(result.rows.len()+result.errors.len()<=250_000 && pending.len()<=250_000,"검사 대상이 너무 많습니다. 폴더를 나눠 주세요.");
                let f=match item {Ok(v)=>v,Err(e)=>{result.report(&path,e);continue;}};
                let entry=f.path();
                if rules.skip(&filename(&entry)) || omit.contains(&entry) {continue;}
                let kind=match f.file_type() {Ok(v)=>v,Err(e)=>{result.report(&entry,e);continue;}};
                if kind.is_symlink() {continue;}
                #[cfg(windows)]
                if f.metadata().is_ok_and(|m|linked(&m)) {continue;}
                if kind.is_dir() && rules.recursive {pending.push(entry);}
                else if kind.is_file() && !explicit.contains(&entry)
                    && let Err(e)=result.add(entry.clone(),rules,&extensions,p) {result.report(&entry,e);}
            }
        }
        if !old.is_empty() {
            let mut before=old.into_iter().map(|row|(row.path.clone(),row)).collect::<HashMap<_,_>>();
            for row in &mut result.rows {
                if let Some(prior)=before.remove(&row.path) && prior.stamp==row.stamp && row.suggested==prior.suggested {
                    row.checked=prior.checked;
                    if prior.next!=row.next {
                        row.next=prior.next;
                        row.state=row.examine();
                    }
                }
            }
        }
        // Keep discovery order, including the order of individual files dropped
        // from several folders. Only regroup when a folder occurs in two runs.
        let mut order = HashMap::new();
        let mut previous = None;
        let mut regroup = false;
        for row in &result.rows {
            let folder = row.path.parent();
            if folder != previous {
                let index = order.len();
                regroup |= *order.entry(folder.unwrap_or(Path::new("")).to_owned()).or_insert(index) != index;
                previous = folder;
            }
        }
        if regroup {
            result.rows.sort_by_cached_key(|row| order[row.path.parent().unwrap_or(Path::new(""))]);
        }
        result.conflicts();
        p.mark("파일명 검사 완료","",result.scanned,result.scanned);
        ensure!(!p.stopped(),"검사를 중단했습니다.");
        Ok(result)
    }
}

fn linked(m:&fs::Metadata)->bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes()&0x400!=0 {return true;}
    }
    m.is_symlink()
}
