//! Filename cleanup only changes a basename when the destination is absent.
//! It can therefore commit an interrupted prefix without touching the rest.
use super::*;
use crate::files::engine;
use std::collections::HashSet;

pub(crate) struct Optimized {
    pub id:Option<String>,
    pub map:Remap,
    pub saved:Vec<Change>,
    pub errors:Vec<(PathBuf,String)>,
    pub stopped:usize,
}

struct Journal {
    file:PathBuf,
    entries:Vec<Change>,
    settled:bool,
}

impl Journal {
    fn rollback(&mut self)->bool {
        let mut ok=true;
        for change in self.entries.iter().rev() {
            if change.version.check(&change.to).is_err() || engine::check_parent(&change.to).is_err()
                || engine::move_exclusive(&change.to,&change.from).is_err() {ok=false;}
        }
        self.settled=true;
        if ok {let _=std::fs::remove_file(&self.file);}
        ok
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        if !self.settled {self.rollback();}
    }
}

fn validate(change:&Change,protected:&[&Path],undo:bool)->Result<()> {
    let (from,to)=(&change.from,&change.to);
    ensure!(!change.version.folder && from.parent()==to.parent() && from!=to,"같은 폴더의 파일 이름만 바꿀 수 있습니다.");
    engine::check_parent(from)?;
    let name=to.file_name().and_then(|s|s.to_str()).context("이름을 확인하세요.")?;
    ensure!((undo || engine::valid(name)) && from.extension()==to.extension(),"확장자와 새 이름을 확인하세요.");
    for path in [from,to] {
        let target=engine::folded(path);
        ensure!(protected.iter().all(|p|!target.starts_with(engine::folded(p))),"앱 데이터는 변경할 수 없습니다.");
    }
    change.version.check(from)?;
    ensure!(matches!(std::fs::symlink_metadata(to),Err(e) if e.kind()==std::io::ErrorKind::NotFound),
        "같은 이름이 있거나 확인할 수 없습니다.");
    Ok(())
}

impl Shared {
    // A file dropped into a tool may be outside every registered library.
    // Only rename its basename, preserving the same version checks, history
    // and sidecar rollback as the regular workspace and filename tool.
    pub(crate) fn rename_source_file(&self,profile:&Path,from:&Path,to:&Path,expected:&import::Identity,p:&Progress)->Result<Remap> {
        ensure!(from!=to && from.parent()==to.parent() && from.extension()==to.extension(),
            "같은 폴더에서 파일의 확장자를 유지하세요.");
        let version=engine::Version::read(from)?;
        ensure!(!version.folder,"일반 도서 파일을 선택하세요.");
        crate::publication::replace::check(from,expected)?;
        let plan=Plan::new(vec![Change{from:from.to_owned(),to:to.to_owned(),version}]);
        let path=snapshot::key(from);
        if self.registrations()?.iter().any(|r|path.starts_with(snapshot::key(&r.path))) {
            return self.change_paths(profile,&plan,None,p);
        }
        let result=self.optimize_names(profile,&plan,None,p)?;
        if let Some((_,message))=result.errors.first() {anyhow::bail!("{message}");}
        ensure!(result.saved.len()==1 && result.stopped==0,"작업을 중단했습니다.");
        Ok(result.map)
    }

    pub(crate) fn optimize_names(&self,root:&Path,plan:&Plan,undo:Option<&str>,p:&Progress)->Result<Optimized> {
        ensure!(!plan.rows.is_empty() && plan.rows.len()<=250_000 && plan.target.is_none(),"이름 변경 범위를 확인하세요.");
        let mut settings=self.settings()?;
        let mut connection=Database::open(self,root)?;
        self.verify_paths()?;
        let file=root.join("changes.pending.json");
        for path in [&file,&root.join("deletions.pending.json"),&root.join("outputs.pending.json")] {
            ensure!(!path.try_exists()? && !path.is_symlink(),"미완료 파일 작업을 먼저 확인하세요.");
        }
        let source=self.0.source.to_str().context("서재 경로를 확인하세요.")?;
        let protected=[root,self.0.source.as_path(),self.0.backup.as_path()];
        let mut starts=HashSet::new();
        let mut targets=HashSet::new();
        for row in &plan.rows {
            ensure!(starts.insert(engine::folded(&row.from)) && targets.insert(engine::folded(&row.to)),
                "같은 원본 또는 목적지가 여러 번 포함되었습니다.");
        }
        ensure!(plan.rows.iter().all(|row|!starts.contains(&engine::folded(&row.to))
            || engine::folded(&row.from)==engine::folded(&row.to)),"다른 원본과 겹치는 목적지는 사용할 수 없습니다.");
        let data=serde_json::to_vec(plan)?;
        ensure!(data.len()<=128<<20,"변경 항목을 나누어 주세요.");
        let tx=connection.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(id)=undo {
            let expected=plan.rows.iter().map(Change::reverse).collect::<Vec<_>>();
            let latest=tx.query_row("SELECT id,changes FROM history.operations WHERE source=?1 ORDER BY seq DESC LIMIT 1",
                [source],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Vec<u8>>(1)?))).optional()?;
            ensure!(id.starts_with("names-") && latest.is_some_and(|(last,data)|last==id && serde_json::to_vec(&expected).ok()==Some(data)),
                "최근 변경 기록이 달라져 취소할 수 없습니다.");
        }
        crate::profile::publish(&file,&data)?;
        let mut journal=Journal{file,entries:vec![],settled:false};
        let apply=||->Result<Optimized>{
            let mut errors=vec![];
            let mut stopped=0;
            let total=plan.rows.len();
            for (i,change) in plan.rows.iter().enumerate() {
                if p.stopped() {stopped=total-i;break;}
                p.mark(if undo.is_some() {"이름 복원"} else {"파일명 적용"},&engine::label(&change.from),i,total);
                let result=validate(change,&protected,undo.is_some())
                    .and_then(|()|engine::move_exclusive(&change.from,&change.to));
                if let Err(err)=result {
                    errors.push((change.from.clone(),err.to_string()));
                    continue;
                }
                journal.entries.push(change.clone());
                change.version.check(&change.to)?;
            }
            p.finish();
            if journal.entries.is_empty() {
                return Ok(Optimized{id:undo.map(str::to_owned),map:Remap::default(),saved:vec![],errors,stopped});
            }
            let mut final_plan=Plan::new(journal.entries.clone());
            final_plan.id=format!("names-{}",plan.id);
            let map=Remap::build(&final_plan.rows);
            let mut next_id=Some(final_plan.id.clone());
            if let Some(id)=undo {
                let done=journal.entries.iter().map(|v|&v.from).collect::<HashSet<_>>();
                let remaining=plan.rows.iter().filter(|v|!done.contains(&v.from)).map(Change::reverse).collect::<Vec<_>>();
                if remaining.is_empty() {
                    tx.execute("DELETE FROM history.operations WHERE id=?1",[id])?;
                    next_id=None;
                } else {
                    tx.execute("UPDATE history.operations SET changes=?1 WHERE id=?2",params![serde_json::to_vec(&remaining)?,id])?;
                    next_id=Some(id.to_owned());
                }
            } else {
                tx.execute("INSERT INTO history.operations(id,source,changes) VALUES(?1,?2,?3)",
                    params![final_plan.id,source,serde_json::to_vec(&final_plan.rows)?])?;
                tx.execute("DELETE FROM history.operations WHERE source=?1 AND seq NOT IN
                    (SELECT seq FROM history.operations WHERE source=?1 ORDER BY seq DESC LIMIT 30)",[source])?;
            }
            p.mark("이력 및 서재 저장","",journal.entries.len(),total);
            remap_settings(&mut settings.value,&map)?;
            columns(&tx,&connection.columns,&final_plan,&map,&roots(&settings.value)?,false,&Progress::default())?;
            for row in &journal.entries {row.version.check(&row.to)?;}
            self.verify_paths()?;
            settings.commit(||{
                self.verify_paths()?;
                tx.commit().context("이름 변경을 저장하지 못했습니다.")
            })?;
            Ok(Optimized{id:next_id,map,saved:final_plan.rows,errors,stopped})
        };
        match apply() {
            Ok(mut out)=>{
                journal.settled=true;
                out.map.cleanup_warning=std::fs::remove_file(&journal.file).is_err();
                Ok(out)
            }
            Err(e)=>{
                ensure!(journal.rollback(),"복구되지 않은 파일이 있습니다. 프로필의 changes.pending.json을 확인하세요.");
                Err(e)
            }
        }
    }
}
