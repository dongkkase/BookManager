//! Build all destinations before offering any overwrite option.
use super::engine::{Change,Plan,Version,label,valid,folded};
use crate::work::Progress;
use std::{collections::{HashMap,HashSet},path::{Path,PathBuf},sync::LazyLock};
use anyhow::{Context,Result,ensure};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

static JUNK:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)(?-u:\b)(?:1080p|720p|480p|1440p|4k|2k|x264|x265)(?-u:\b)|\[.*?\]|\(.*?\)").unwrap());
static VOLUME:LazyLock<Regex>=LazyLock::new(||Regex::new(concat!(
    r"(?i)(?:(?-u:\b)(?:vol|v|권|화|장|편|부|제|chapter|ch|#)\s*\.?\s*[0-9].*",
    r"|[0-9]+(?:\.[0-9]+)?(?:\s*[~-]\s*[0-9]+(?:\.[0-9]+)?)?\s*(?:권|화|장|편|부|vol|ch|ep).*",
    r"|[0-9]+(?:\.[0-9]+)?\s*)$")).unwrap());

fn series(path:&Path)->String {
    let stem=path.file_stem().unwrap_or_default().to_string_lossy().nfc().collect::<String>();
    let clean=JUNK.replace_all(&stem,"");
    VOLUME.replace(&clean,"").trim().replace(['\\','/',':','*','?','"','<','>','|'],"_")
}

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Choice {Ask,Skip,Rename,Replace}

pub struct Conflict {
    pub other:PathBuf,
    pub version:Version,
    pub planned:bool,
    pub alternative:PathBuf,
    pub choice:Choice,
    replace:bool,
}

impl Conflict {
    pub fn allowed(&self,choice:Choice)->bool {choice!=Choice::Replace || self.replace}
}

pub struct Row {
    pub change:Change,
    pub conflict:Option<Conflict>,
    pub resolved:Option<PathBuf>,
}

#[derive(Default)]
pub struct Draft {
    pub rows:Vec<Row>,
    pub excluded:Vec<(PathBuf,String)>,
    // A merge can expand a single folder into many moves. The preview names the selected folder.
    pub folder_plans: Vec<(PathBuf, PathBuf)>,
    pub conflicts:Vec<usize>,
    pub cursor:usize,
    pub target:Option<PathBuf>,
    clean:HashSet<PathBuf>,
    occupied:HashSet<PathBuf>,
}

fn relative(name:&Path,folder:&Path)->Result<PathBuf> {
    Ok(folder.join(name.file_name().context("이름을 확인하세요.")?))
}

fn spare(path:&Path,used:&mut HashSet<PathBuf>,next:&mut HashMap<PathBuf,usize>)->Result<PathBuf> {
    let number=next.entry(folded(path)).or_insert(2);
    let stem=path.file_stem().context("이름을 확인하세요.")?.to_string_lossy();
    let ext=path.extension().map(|v|format!(".{}",v.to_string_lossy())).unwrap_or_default();
    while *number<=1_000_000 {
        let candidate=path.with_file_name(format!("{stem} ({number}){ext}"));
        *number+=1;
        if used.insert(folded(&candidate)) && !candidate.try_exists()? && !candidate.is_symlink() {
            ensure!(valid(&label(&candidate)),"대체 이름이 너무 깁니다.");
            return Ok(candidate);
        }
    }
    anyhow::bail!("사용 가능한 새 이름을 찾을 수 없습니다.")
}

impl Draft {
    pub fn build(paths:&[PathBuf],target:Option<PathBuf>,parent:bool,p:&Progress)->Result<Self> {
        let volume=if let Some(path)=&target {
            let v=Version::read(path).context("대상 라이브러리를 열 수 없습니다.")?;
            ensure!(v.folder,"대상 라이브러리를 확인하세요.");
            Some(v.volume())
        } else {None};
        let mut draft=Self{target:target.clone(),..Self::default()};
        let mut inputs=vec![];
        let mut seen=HashSet::new();
        let mut counts=HashMap::new();
        for path in paths {
            ensure!(!p.stopped(),"중단");
            if !seen.insert(folded(path)) {continue;}
            let Some(src_dir)=path.parent() else {continue;};
            let Ok(version)=Version::read(path) else {
                draft.excluded.push((path.clone(),"접근 불가".into()));continue;
            };
            let folder=if let Some(root)=&target {
                if !version.folder && parent {relative(src_dir,root)?} else {root.clone()}
            } else {
                let name=series(path);
                if version.folder || !valid(&name) {
                    draft.excluded.push((path.clone(),"제목을 추출할 수 없음".into()));continue;
                }
                if label(src_dir).to_lowercase()==name.to_lowercase() {
                    draft.excluded.push((path.clone(),"같은 시리즈 폴더".into()));continue;
                }
                src_dir.join(name)
            };
            let to=relative(path,&folder)?;
            if folded(&to)==folded(path) || (version.folder && folded(&to).starts_with(folded(path))) {
                draft.excluded.push((path.clone(),"같은 위치 또는 자기 하위 경로".into()));continue;
            }
            if version.folder { draft.folder_plans.push((path.clone(), to.clone())); }
            *counts.entry(folded(&to)).or_insert(0usize)+=1;
            inputs.push(Change{from:path.clone(),to,version});
        }
        let mut rows=vec![];
        for row in inputs {
            if row.version.folder && (counts[&folded(&row.to)]>1 || row.to.is_dir()
                || volume.is_some_and(|v|v!=row.version.volume())) {
                let before=rows.len();
                let mut pending=vec![(row.from.clone(),row.to)];
                while let Some((source,dest))=pending.pop() {
                    ensure!(!p.stopped(),"중단");
                    p.mark("겹치는 폴더 펼치기",&label(&source),rows.len(),0);
                    draft.clean.insert(source.clone());
                    let mut children=std::fs::read_dir(&source)?.collect::<std::io::Result<Vec<_>>>()?;
                    children.sort_by_key(|e|e.file_name());
                    for entry in children {
                        let path=entry.path();
                        let version=Version::read(&path).context("폴더 안의 링크나 접근할 수 없는 파일을 확인하세요.")?;
                        let to=dest.join(entry.file_name());
                        if version.folder {pending.push((path,to));}
                        else {rows.push(Change{from:path,to,version});}
                        ensure!(rows.len()+pending.len()+draft.clean.len()<=250_000,"하위 항목이 너무 많습니다.");
                    }
                }
                if rows.len()==before {draft.excluded.push((row.from,"이동할 하위 파일 없음".into()));}
            } else {
                if !row.version.folder && let Some(dir)=row.from.parent() {draft.clean.insert(dir.to_owned());}
                rows.push(row);
            }
        }
        let mut planned=HashMap::<PathBuf,usize>::new();
        let mut used=rows.iter().map(|v|folded(&v.to)).collect::<HashSet<_>>();
        let mut next=HashMap::new();
        let sources=rows.iter().map(|v|folded(&v.from)).collect::<HashSet<_>>();
        let total=rows.len();
        for (i,row) in rows.into_iter().enumerate() {
            ensure!(!p.stopped(),"중단");
            p.mark("대상 경로와 중복 확인",&label(&row.from),i,total);
            let key=folded(&row.to);
            if sources.contains(&key) || !valid(&label(&row.to)) {
                draft.excluded.push((row.from,"다른 원본과 겹치거나 잘못된 이름".into()));continue;
            }
            let prior=if let Some(&j)=planned.get(&key) {
                let previous=&draft.rows[j].change;
                Some((previous.from.clone(),previous.version.clone(),true))
            } else if row.to.try_exists()? || row.to.is_symlink() {
                let Ok(v)=Version::read(&row.to) else {
                    draft.excluded.push((row.from,"대상 연결 또는 잠금".into()));continue;
                };
                draft.occupied.insert(key.clone());
                Some((row.to.clone(),v,false))
            } else {None};
            let conflict=if let Some((other,v,inside))=prior {
                let alternative=spare(&row.to,&mut used,&mut next)?;
                draft.conflicts.push(draft.rows.len());
                Some(Conflict {other,replace:!v.folder && !row.version.folder,
                    version:v,planned:inside,alternative,choice:Choice::Ask})
            } else {None};
            planned.entry(key).or_insert(draft.rows.len());
            draft.rows.push(Row{change:row,conflict,resolved:None});
        }
        Ok(draft)
    }

    pub fn current(&self)->Option<&Row> {self.rows.get(*self.conflicts.get(self.cursor)?)}

    pub fn choose(&mut self,action:Choice,all:bool) {
        let Some(current)=self.conflicts.get(self.cursor).copied() else {return;};
        for &i in &self.conflicts {
            if let Some(c)=&mut self.rows[i].conflict
                && (i==current || (all && i>current && c.choice==Choice::Ask)) && c.allowed(action) {
                c.choice=action;
            }
        }
        self.cursor=self.conflicts.iter().position(|&i|self.rows[i].conflict.as_ref().unwrap().choice==Choice::Ask)
            .unwrap_or(self.cursor);
        // A later replacement may assign an alternate name to an earlier move.
        if let Ok(plan)=self.plan(false) {
            let mut resolved=plan.rows.into_iter().map(|v|(v.from,v.to)).collect::<HashMap<_,_>>();
            for row in &mut self.rows {
                row.resolved=resolved.remove(&row.change.from).filter(|p|p!=&row.change.to);
            }
        } else {
            for row in &mut self.rows {row.resolved=None;}
        }
    }

    pub fn counts(&self)->(usize,usize) {
        let (mut skipped,mut waiting)=(0,0);
        for &i in &self.conflicts {
            match self.rows[i].conflict.as_ref().unwrap().choice {
                Choice::Ask=>waiting+=1,Choice::Skip=>skipped+=1,_=>{}
            }
        }
        (self.rows.len()-skipped,waiting)
    }

    pub fn plan(&self,cleanup:bool)->Result<Plan> {
        let mut result=Vec::<Change>::new();
        let mut preserved = Vec::new();
        let mut assigned=HashMap::new();
        for row in &self.rows {
            let mut change=row.change.clone();
            let key=folded(&change.to);
            if let Some(c)=&row.conflict {
                match c.choice {
                    Choice::Ask=>anyhow::bail!("이름이 겹치는 파일을 확인하세요."),
                    Choice::Skip=>continue,
                    Choice::Rename=>change.to=c.alternative.clone(),
                    Choice::Replace=>{
                        ensure!(c.replace,"폴더는 교체할 수 없습니다.");
                        if let Some(&i)=assigned.get(&key) {
                            let prior:&mut Change=&mut result[i];
                            prior.to=c.alternative.clone();
                        } else if c.planned && self.occupied.contains(&key) {
                            // A previous move was renamed/skipped. Do not assume the on-disk
                            // destination matches a file that was only in the plan.
                            change.to=c.alternative.clone();
                        } else if !c.planned {
                            if self.target.is_some() { preserved.push(result.len()); }
                            result.push(Change {from:c.other.clone(),to:c.alternative.clone(),version:c.version.clone()});
                        }
                    }
                }
            }
            assigned.insert(folded(&change.to),result.len());
            result.push(change);
        }
        ensure!(!result.is_empty(),"이동할 항목이 없습니다.");
        let mut plan=Plan::new(result);
        plan.target=self.target.clone();
        plan.preserved = preserved;
        if self.target.is_some() {
            plan.selected_folders = self.folder_plans.iter().map(|(p, _)| p.clone()).collect();
        }
        if cleanup && self.target.is_some() {plan.cleanup=self.clean.iter().cloned().collect();}
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn extracts_series_and_excludes_self_and_unusable_names()->Result<()> {
        assert_eq!(series(Path::new("[작가] 구름 여행 01~03권 (완결).epub")),"구름 여행");
        assert_eq!(series(Path::new("어제의 책 vol. 3 [2022].pdf")),"어제의 책");
        assert_eq!(series(Path::new("Title 1080p 41.zip")),"Title");
        let root=tempfile::tempdir()?;
        let source=root.path().join("같은");
        fs::create_dir(&source)?;
        let paths=["같은 3권.cbz","3권.pdf","새책 003.zip","추가 1.epub"].map(|s|source.join(s));
        for path in &paths {fs::write(path,"file")?;}
        let draft=Draft::build(&paths,None,true,&Progress::default())?;
        assert_eq!(draft.excluded.len(),2);
        assert_eq!(draft.counts(),(2,0));
        assert_eq!(draft.rows[0].change.to,source.join("새책/새책 003.zip"));
        let dest=source.join("sub");
        fs::create_dir(&dest)?;
        assert_eq!(Draft::build(&[source],Some(dest),false,&Progress::default())?.counts(),(0,0));
        Ok(())
    }

    #[test]
    fn existing_and_batch_conflicts_preserve_every_occupant()->Result<()> {
        let temp=tempfile::tempdir()?;
        let root=temp.path().canonicalize()?;
        let file=|dir:&str|->Result<PathBuf>{
            let path=root.join(dir).join("책.epub");
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path,dir)?;
            Ok(path)
        };
        let inputs=[file("one")?,file("two")?];
        let dest=file("target")?;
        let p=Progress::default();
        let mut draft=Draft::build(&inputs,Some(root.join("target")),false,&p)?;
        assert_eq!(draft.counts(),(2,2));
        assert!(draft.plan(false).is_err());
        draft.choose(Choice::Skip,false);
        assert_eq!(draft.counts(),(1,1));
        draft.choose(Choice::Rename,false);
        let renamed=draft.plan(false)?;
        assert_eq!(renamed.rows.len(),1);
        assert_ne!(renamed.rows[0].to,dest);
        let mut draft=Draft::build(&inputs,Some(root.join("target")),false,&p)?;
        draft.choose(Choice::Replace,true);
        let plan=draft.plan(true)?;
        assert_eq!(plan.rows.len(),3);
        assert_eq!(plan.preserved, [0]);
        assert_eq!(plan.rows.len() - plan.preserved.len(), draft.counts().0);
        let profile=root.join("profile");
        crate::profile::ensure_private(&profile)?;
        plan.validate(std::slice::from_ref(&root),&[&profile],&p)?;
        plan.execute(&profile,&p,&mut crate::files::copy::Prepared::default(),||Ok(()))?;
        assert_eq!(fs::read(&dest)?,b"two");
        assert_eq!(fs::read(dest.with_file_name("책 (2).epub"))?,b"target");
        assert_eq!(fs::read(dest.with_file_name("책 (3).epub"))?,b"one");
        Ok(())
    }

    #[test]
    fn folder_merge_checks_all_descendants()->Result<()> {
        let temp=tempfile::tempdir()?;
        let root=temp.path();
        let source=root.join("source/name");
        let target=root.join("to");
        fs::create_dir_all(source.join("nested"))?;
        fs::create_dir_all(target.join("name/nested"))?;
        fs::write(target.join("name/nested/1.cbz"),"old")?;
        for n in 1..=8 {fs::write(source.join(format!("nested/{n}.cbz")),"new")?;}
        let draft=Draft::build(&[source],Some(target),true,&Progress::default())?;
        assert_eq!(draft.counts(),(8,1));
        Ok(())
    }
}
