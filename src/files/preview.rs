use super::{engine::{self,Change,Version},rule::Rule};
use std::{collections::{HashMap,VecDeque},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
use anyhow::{Result,ensure};

pub struct Source {
    pub path:PathBuf,
    pub old:String,
    pub version:Option<Version>,
}

impl Source {
    pub fn read(path:PathBuf)->Self {
        let old=engine::label(&path);
        let version=Version::read(&path).ok();
        Self{path,old,version}
    }

    pub fn parent(&self)->String {
        self.path.parent().map(engine::label).unwrap_or_default()
    }
}

#[derive(Copy,Clone,PartialEq,Eq,Default,Debug)]
pub enum State {
    #[default]
    Ready,
    Same,
    Conflict,
    WrongExtension,
    Invalid,
    Unavailable,
}

impl State {
    pub fn text(self)->&'static str {
        match self {
            Self::Ready=>"정상",Self::Same=>"변경 없음",Self::Conflict=>"이름 중복",
            Self::WrongExtension=>"파일 확장자를 변경할 수 없습니다.",
            Self::Invalid=>"사용 불가",Self::Unavailable=>"접근 불가",
        }
    }
}

#[derive(Default)]
pub struct Row {
    pub next:String,
    pub state:State,
}

#[derive(Default)]
pub struct Preview {
    pub rows:Vec<Row>,
    pub changes:Vec<Change>,
}

// Output drafts live only in the organizer. No filesystem probes or rename plan here.
pub fn draft(files:&[Source],rule:&Rule,serial:&AtomicU64,id:u64)->Result<Preview> {
    let mut data=Preview::default();
    let mut reserved = std::collections::HashSet::new();
    let pattern=rule.compile()?;
    for (i,file) in files.iter().enumerate() {
        ensure!(serial.load(Ordering::Relaxed)==id,"취소");
        let next=pattern.name(&file.old,i);
        let state=if !engine::valid(&next) {State::Invalid}
            else {
                let duplicate = !reserved.insert(engine::folded(&file.path.with_file_name(&next)));
                if next == file.old { State::Same } else if duplicate { State::Conflict } else { State::Ready }
            };
        data.rows.push(Row{next,state});
    }
    Ok(data)
}

fn single_name(file: &Source, input: &str) -> Result<String, State> {
    let value = input.trim();
    if value.is_empty() { return Ok(file.old.clone()); }
    if file.version.as_ref().is_some_and(|v| !v.folder)
        && let Some(ext) = Path::new(&file.old).extension().and_then(|e| e.to_str()) {
        let Some(next) = Path::new(value).extension().and_then(|e| e.to_str()) else {
            if !engine::valid(value) { return Err(State::Invalid); }
            let name = format!("{value}.{ext}");
            if name == file.old { return Err(State::Conflict); }
            return Ok(name);
        };
        if !next.eq_ignore_ascii_case(ext) { return Err(State::WrongExtension); }
    }
    Ok(value.to_owned())
}

pub fn make(files:&[Source],rule:&Rule,serial:&AtomicU64,id:u64,single:bool)->Result<Preview> {
    let mut data=Preview::default();
    let mut sources=HashMap::new();
    let mut targets=HashMap::new();
    let pattern = (!single).then(|| rule.compile()).transpose()?;
    for (i,file) in files.iter().enumerate() {
        ensure!(serial.load(Ordering::Relaxed)==id,"취소");
        sources.insert(engine::folded(&file.path),i);
        let next = if let Some(pattern) = &pattern {
            pattern.name(&file.old, i)
        } else {
            match single_name(file, &rule.new) {
                Ok(value) => value,
                Err(state) => {
                    data.rows.push(Row { next: rule.new.clone(), state });
                    continue;
                }
            }
        };
        let state=if file.version.is_none() {State::Unavailable}
            else if !engine::valid(&next) || (file.version.as_ref().is_some_and(|v|!v.folder)
                && Path::new(&file.old).extension().is_some() && Path::new(&next).extension().is_none()) {State::Invalid}
            else if next==file.old {State::Same}
            else if targets.insert(engine::folded(&file.path.with_file_name(&next)),i).is_some() {State::Conflict}
            else {State::Ready};
        data.rows.push(Row{next,state});
    }
    // Only a valid moving file can vacate a name. Propagate conflicts back
    // along the chain without treating an actual permutation as a collision.
    let mut incoming=vec![Vec::<usize>::new();files.len()];
    let mut blocked=VecDeque::new();
    for (i,row) in data.rows.iter_mut().enumerate() {
        ensure!(serial.load(Ordering::Relaxed)==id,"취소");
        if row.state==State::Ready {
            let dest=files[i].path.with_file_name(&row.next);
            match dest.try_exists() {
                Ok(true) if single => row.state = State::Conflict,
                Ok(true) if !dest.is_symlink()=>{
                    if let Some(&other)=sources.get(&engine::folded(&dest))
                        && files[other].version.as_ref().is_some_and(|v|v.check(&dest).is_ok()) {
                        incoming[other].push(i);
                    } else {row.state=State::Conflict;}
                }
                Ok(false) if !dest.is_symlink()=>{}
                _=>row.state=State::Unavailable,
            }
        }
        if row.state!=State::Ready {blocked.push_back(i);}
    }
    while let Some(i)=blocked.pop_front() {
        for &source in &incoming[i] {
            if data.rows[source].state!=State::Ready {continue;}
            data.rows[source].state=State::Conflict;
            blocked.push_back(source);
        }
    }
    for (file,row) in files.iter().zip(&data.rows) {
        if row.state==State::Ready {
            data.changes.push(Change{from:file.path.clone(),to:file.path.with_file_name(&row.next),
                version:file.version.clone().unwrap()});
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_name_keeps_the_file_type_but_allows_dotted_folders() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("옛 이름.EPUB");
        std::fs::write(&path, b"original")?;
        let file = Source::read(path);
        assert_eq!(single_name(&file, "  다른 이름  ").unwrap(), "다른 이름.EPUB");
        assert_eq!(single_name(&file, "  새 파일.epub ").unwrap(), "새 파일.epub");
        assert_eq!(single_name(&file, "").unwrap(), file.old);
        assert_eq!(single_name(&file, "옛 이름"), Err(State::Conflict));
        assert_eq!(single_name(&file, "1.zip"), Err(State::WrongExtension));
        assert_eq!(single_name(&file, "../new"), Err(State::Invalid));
        let folder = dir.path().join("시리즈.01");
        std::fs::create_dir(&folder)?;
        let folder = Source::read(folder);
        assert_eq!(single_name(&folder, "시리즈.02").unwrap(), "시리즈.02");
        assert_eq!(single_name(&folder, "시리즈").unwrap(), "시리즈");
        Ok(())
    }

    #[test]
    fn direct_rename_does_not_schedule_extension_changes_or_existing_targets() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let files = ["A.epub", "B.epub"].map(|name| {
            let path = dir.path().join(name);
            std::fs::write(&path, name).unwrap();
            Source::read(path)
        });
        for (input, expected) in [
            (" ", State::Same), ("A.epub", State::Same), ("A", State::Conflict),
            ("B", State::Conflict), ("B.epub", State::Conflict), ("B.zip", State::WrongExtension),
            ("../escape", State::Invalid), ("C", State::Ready),
        ] {
            let rule = Rule { new: input.into(), ..Rule::default() };
            let result = make(&files[..1], &rule, &AtomicU64::new(1), 1, true)?;
            assert_eq!(result.rows[0].state, expected, "{input}");
            assert_eq!(result.changes.len(), usize::from(expected == State::Ready));
        }
        Ok(())
    }

    #[test]
    fn batch_rules_also_apply_to_one_file_and_keep_output_names_unique() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let names = ["책 1권.cbz", "책 2권.cbz"];
        let files = names.map(|name| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"original").unwrap();
            Source::read(path)
        });
        let serial = AtomicU64::new(1);
        let mut rule = Rule {
            old: names[0].to_owned(), new: names[0].to_owned(),
            sequence: true, width: 2, ..Rule::default()
        };
        let result = make(&files[..1], &rule, &serial, 1, false)?;
        assert_eq!(result.rows[0].next, "01_책 1권.cbz");
        assert_eq!(draft(&files[..1], &rule, &serial, 1)?.rows[0].next, result.rows[0].next);
        rule.width = 10;
        rule.start = 99_999;
        assert_eq!(rule.compile()?.name(names[0], 1), "0000100000_책 1권.cbz");
        rule.width = 11;
        assert!(rule.compile().is_err());
        let assign = Rule { new: "같은 이름".into(), ..Rule::default() };
        let result = draft(&files, &assign, &serial, 1)?;
        assert_eq!(result.rows[0].state, State::Ready);
        assert_eq!(result.rows[1].state, State::Conflict);
        Ok(())
    }

    #[test]
    fn preview_cascades_conflicts_and_stale_work_stops() -> Result<()> {
        let dir=tempfile::tempdir()?;
        let paths=["1.epub","2.epub","3.epub","blocked.epub"].map(|name|dir.path().join(name));
        for p in &paths {std::fs::write(p,b"sample")?;}
        let files=paths[..3].iter().cloned().map(Source::read).collect::<Vec<_>>();
        let serial=AtomicU64::new(7);
        let rule=Rule {old:"%1.epub".into(),new:"blocked.epub".into(),..Default::default()};
        assert!(make(&files,&rule,&serial,5,false).is_err());
        let preview=make(&files,&rule,&serial,7,false)?;
        assert_eq!(preview.changes.len(),0);
        assert!(preview.rows.iter().all(|r|r.state==State::Conflict));
        let rule=Rule {old:"1".into(),new:"2".into(),..rule};
        assert_eq!(make(&files,&rule,&serial,7,false)?.rows[0].state,State::Conflict);
        let rule=Rule {old:"1".into(),new:"파일".into(),..rule};
        assert_eq!(make(&files,&rule,&serial,7,false)?.changes.len(),1);
        for name in ["..","../test","CON.txt","Q:folder","a.epub ","*",""] {
            assert!(!engine::valid(name));
        }
        Ok(())
    }
}
