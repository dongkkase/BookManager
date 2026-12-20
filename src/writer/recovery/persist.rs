use super::*;

impl Store {
    pub fn persist(&self,work:&mut Recovery,stop:&impl Fn()->bool)->Result<()> {
        check(stop)?;
        let _lock=self.lock()?;
        ensure!(session_id(&work.id),"프로젝트 ID를 확인하세요.");
        let dir=self.root.join(&work.id);
        let previous=&work.cache;
        let pending=if previous.header.is_none() {
            ensure!(!dir.try_exists()? && !dir.is_symlink(),"다른 창에서 작업을 이어서 편집하고 있습니다.");
            let dir=tempfile::Builder::new().prefix(".draft-").tempdir_in(&self.root)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(dir.path(),fs::Permissions::from_mode(0o700))?;
            }
            Some(dir)
        } else {None};
        let base=pending.as_ref().map_or(dir.as_path(),|v|v.path());
        profile::ensure_private(base)?;
        let manifest=base.join("recovery.json");
        ensure!(identity(&manifest)?==previous.header,"다른 창에서 복구 작업을 바꿨습니다.");
        let chapters=base.join("chapters");
        let assets=base.join("assets");
        profile::ensure_private(&chapters)?;
        profile::ensure_private(&assets)?;
        let mut next=Cache::default();
        let mut order=Vec::new();
        let mut created=Vec::new();
        let commit=||->Result<()> {
            let mut bytes=0;
            let mut header=work.book.project.clone();
            work.book.project.validate_by(|ch|{
                check(stop)?;
                let info=if let Some(old)=previous.files.get(&ch.id)
                    && old.chapter.ptr_eq(&Arc::downgrade(ch)) {
                    ensure!(identity(&chapters.join(&old.file))?.as_ref()==Some(&old.stamp),
                        "복구 폴더의 장 파일이 바뀌었습니다.");
                    old.clone()
                } else {
                    let nodes=ch.validate()?;
                    let file=format!("{}.json",Uuid::new_v4());
                    let path=chapters.join(&file);
                    let data=serde_json::to_vec(ch)?;
                    ensure!(data.len()+bytes<=DOCUMENT,"프로젝트 본문 한도를 넘습니다.");
                    profile::publish(&path,&data)?;
                    created.push(path.clone());
                    let stamp=identity(&path)?.context("저장한 장을 확인할 수 없습니다.")?;
                    Cached{chapter:Arc::downgrade(ch),nodes,file,stamp}
                };
                bytes+=info.stamp.size as usize;
                order.push(info.file.clone());
                let nodes=info.nodes;
                next.files.insert(ch.id.clone(),info);
                Ok(nodes)
            })?;
            header.chapters.clear();
            for asset in &header.assets {
                check(stop)?;
                let data=work.book.resources.get(&asset.id).context("자료가 빠졌습니다.")?;
                let path=assets.join(asset.filename());
                let stamp=if let Some((saved,expected))=previous.assets.get(&asset.id)
                    && saved.ptr_eq(&Arc::downgrade(data)) {
                    ensure!(identity(&path)?.as_ref()==Some(expected),"복구 폴더의 자료가 바뀌었습니다.");
                    expected.clone()
                } else {
                    asset.verify(data)?;
                    if path.try_exists()? {
                        let (existing,_)=read(&path,asset.size)?;
                        ensure!(&existing[..]==data.as_ref(),"자료 ID가 충돌합니다.");
                    } else {
                        profile::publish(&path,data)?;
                        created.push(path.clone());
                    }
                    identity(&path)?.context("저장한 자료를 확인할 수 없습니다.")?
                };
                next.assets.insert(asset.id.clone(),(Arc::downgrade(data),stamp));
            }
            let total=serde_json::to_vec(&header)?.len()+bytes+work.book.project.chapters.len()+12;
            ensure!(total<=DOCUMENT,"저장할 본문이 384 MiB를 초과했습니다.");
            let head=Header{recovery_version:Some(2),project:header,chapter_files:order,saved_path:work.saved_path.clone(),
                saved_hash:work.saved_hash.clone(),saved_revision:work.saved_revision,
                updated_at:chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true)};
            let data=serde_json::to_vec(&head)?;
            ensure!(data.len()+bytes<=LIMIT && identity(&manifest)?==previous.header,"복구 기록의 크기나 변경 상태를 확인하세요.");
            check(stop)?;
            profile::publish(&manifest,&data)?;
            Ok(())
        };
        if let Err(e)=commit() {
            for path in created {let _=fs::remove_file(path);}
            return Err(e);
        }
        if let Some(pending)=pending {
            fs::rename(pending.path(),&dir)?;
            let _=pending.keep();
        }
        next.header=Some(identity(&dir.join("recovery.json"))?.context("저장한 복구 기록을 찾을 수 없습니다.")?);
        let chapter_dir=dir.join("chapters");
        for (id,old) in &previous.files {
            if !next.files.get(id).is_some_and(|f|f.file==old.file) {
                let path=chapter_dir.join(&old.file);
                if identity(&path).ok().flatten().as_ref()==Some(&old.stamp) {let _=fs::remove_file(path);}
            }
        }
        if previous.assets.keys().any(|id|!next.assets.contains_key(id)) {
            let folder=dir.join("assets");
            for (id,(_,stamp)) in &previous.assets {
                if next.assets.contains_key(id) {continue;}
                for ext in ["png","jpg","webp","ttf","otf","woff","woff2","mp3","m4a"] {
                    let path=folder.join(format!("{id}.{ext}"));
                    if identity(&path).ok().flatten().as_ref()==Some(stamp) {let _=fs::remove_file(path);}
                }
            }
        }
        work.cache=next;
        work.recorded=Some(work.book.project.revision);
        Ok(())
    }
}
