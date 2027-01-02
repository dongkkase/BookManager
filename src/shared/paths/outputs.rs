//! Coordinate archive writes with the existing catalog and reader-side tables.
use super::*;
use crate::files::output::{Batch,Output};

fn record(db:&Connection,books:&[Output],roots:&[PathBuf],plan:&Plan,local:bool)->Result<()> {
    let index=has(db,"dup_target_index","full_path")?;
    let mut changed=plan.rows.iter().filter(|r|r.from.parent()!=r.to.parent())
        .flat_map(|row|[row.from.as_path(),row.to.as_path()]).collect::<Vec<_>>();
    let normalized=roots.iter().map(|path|snapshot::key(path)).collect::<Vec<_>>();
    for book in books {
        let path=&book.path;
        let key_path=snapshot::key(path);
        let registered=normalized.iter().filter(|d|key_path.starts_with(d)).max_by_key(|d|d.components().count());
        let previous=file_key(db,path)?;
        if let Some(map) = &book.page_map {
            // A standalone reader may have progress and bookmarks even if
            // the output is outside every registered library.
            positions::update(db, local, path, positions::Pages::Comic(map))?;
        }
        if previous.is_none() && (registered.is_none() || !scan::supported(path)) {continue;}
        if previous.is_none() {changed.push(path);}
        let stamp=identity(path)?.context("결과 파일을 열 수 없습니다.")?;
        let ext=format!(".{}",crate::publication::extension(path));
        let db_path=previous.unwrap_or(key(path)?);
        db.execute("INSERT INTO files(path,ext,size,mtime,page_count,has_metadata) VALUES(?1,?2,?3,?4,?5,0)
            ON CONFLICT(path) DO UPDATE SET ext=excluded.ext,size=excluded.size,mtime=excluded.mtime,
            page_count=coalesce(excluded.page_count,files.page_count)",
            params![db_path,ext,stamp.size,stamp.modified_time(),book.pages])?;
        if let Some(folder)=registered && index {
            let file=key(path)?;
            let nfc=file.nfc().collect::<String>();
            let stored=db.query_row("SELECT full_path FROM dup_target_index WHERE full_path IN (?1,?2) ORDER BY full_path=?1 DESC LIMIT 1",
                params![file,nfc],|r|r.get::<_,String>(0)).optional()?.unwrap_or(file);
            let name=Path::new(&stored).file_name().unwrap_or_default().to_string_lossy();
            db.execute("INSERT INTO dup_target_index(full_path,target_folder,name,size,mtime) VALUES(?1,?2,?3,?4,?5)
                ON CONFLICT(full_path) DO UPDATE SET target_folder=excluded.target_folder,name=excluded.name,
                size=excluded.size,mtime=excluded.mtime",
                params![stored,key(folder)?,name,stamp.size,stamp.modified_time()*1000.])?;
        }
    }
    tree::refresh(db,roots,&changed,"archive")
}

impl Shared {
    pub(crate) fn publish(&self,root:&Path,batch:Batch,progress:&Progress,
        extra:impl FnOnce(&Transaction)->Result<()>)->Result<Remap> {
        self.publish_with_access(root, batch, progress, None, extra)
    }

    pub(in crate::shared) fn publish_with_access(&self, root: &Path, batch: Batch, progress: &Progress,
        edit: Option<ReaderEdit>, extra: impl FnOnce(&Transaction) -> Result<()>) -> Result<Remap> {
        ensure!(!progress.stopped(),"작업 중단");
        // Cover conversion creates a new CBZ and never remaps an existing book.
        let plan=batch.plan();
        ensure!(edit.is_none() || (plan.rows.is_empty() && batch.outputs.len() == 1), "저장 경로를 다시 확인하세요.");
        let mut settings = self.settings().context("저장 전 서재 설정 확인 실패")?;
        let mut connection = Database::with_access(Some(self), root, edit).context("저장 전 서재 DB 열기 실패")?;
        for draft in ["deletions.pending.json","changes.pending.json"] {
            let pending = root.join(draft);
            ensure!(!pending.try_exists()?, "완료되지 않은 경로 작업을 먼저 확인하세요.\n{}", pending.display());
        }
        batch.check(&[root,&self.0.source,&self.0.backup])?;
        let mut map=Remap::build(&plan.rows);
        let registered=roots(&settings.value)?;
        let tx = connection.db.transaction_with_behavior(TransactionBehavior::Immediate)
            .context("서재 DB 쓰기 준비 실패")?;
        if !plan.rows.is_empty() {
            remap_settings(&mut settings.value,&map)?;
            columns(&tx, &connection.columns, &plan, &map, &registered, false, progress)
                .context("서재에서 원본 파일의 경로와 읽기 기록 변경 실패")?;
        }
        self.verify_paths()?;
        map.cleanup_warning=batch.publish(root,progress,|books|{
            record(&tx,books,&registered,&plan,connection.columns.contains(&("reader.storage", "book")))
                .context("서재에 결과 파일 등록 실패")?;
            extra(&tx)?;
            self.verify_paths()?;
            settings.commit(|| Ok(tx.commit()?)).context("서재 설정과 DB 변경 사항 저장 실패")
        })?;
        Ok(map)
    }
}
