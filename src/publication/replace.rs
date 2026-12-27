//! Prepare and verify changes off the UI thread. Keep an independent original
//! until the SQLite transaction commits, even if permanent backups are off.
use crate::import::{identity, Identity};
use anyhow::{Context, Result, ensure};
use std::{fs::{self, File}, path::{Path, PathBuf}};
use tempfile::{Builder, NamedTempFile};

pub(crate) fn check(path: &Path, before: &Identity) -> Result<()> {
    ensure!(identity(path)?.as_ref() == Some(before), "작업 중 원본 파일이 변경됐습니다. 새로고침 후 다시 시도하세요.");
    Ok(())
}

pub(crate) fn sync_output(path: &Path, original: &fs::Metadata) -> Result<()> {
    // The encoder has finished. Flush the file at the resulting path without
    // truncating it. Windows FlushFileBuffers requires a writable handle.
    let mut options = File::options();
    options.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).context("임시 결과 파일을 쓰기용으로 열 수 없습니다.")?;
    // tempfile resets Windows attributes on publish. Inheriting read-only
    // before then would prevent removal of a cancelled conversion.
    if cfg!(unix) {
        file.set_permissions(original.permissions()).context("임시 결과 파일의 권한을 설정할 수 없습니다.")?;
    }
    file.sync_all().context("임시 결과 파일을 디스크에 저장할 수 없습니다.")
}

pub(crate) struct Replacement {
    path: PathBuf,
    before: Identity,
    pending: Option<NamedTempFile>,
    rollback: Option<NamedTempFile>,
    installed: Option<Identity>,
    keep: bool,
    #[cfg(unix)]
    _lock: File,
}

impl Replacement {
    pub fn prepare(path: &Path, before: &Identity, backup: bool,
        edit: impl FnOnce(&Path, &Path) -> Result<()>) -> Result<Self> {
        Self::prepare_if(path,before,backup,|src,dest|{edit(src,dest)?;Ok(true)})?
            .context("변경 자료가 없습니다.")
    }

    pub fn prepare_if(path:&Path,before:&Identity,backup:bool,
        edit:impl FnOnce(&Path,&Path)->Result<bool>)->Result<Option<Self>> {
        ensure!(path.is_absolute(), "도서 경로가 올바르지 않습니다.");
        if super::extension(path)=="cbz" {
            let marker=super::packed::tags::marker(path)?;
            ensure!(!marker.try_exists()? && !marker.is_symlink(),"진행 중이거나 미확정인 태그 작업을 먼저 확인하세요.");
        }
        check(path, before)?;
        let stat = fs::symlink_metadata(path)?;
        ensure!(!stat.permissions().readonly(), "읽기 전용 파일입니다.");
        let source = File::options().read(true).write(true).open(path).context("원본 파일을 편집용으로 열 수 없습니다.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(stat.nlink() == 1, "하드 링크가 연결된 파일입니다.");
            source.try_lock().context("다른 작업에서 사용 중인 파일입니다.")?;
        }
        #[cfg(not(unix))]
        drop(source);
        let dir = path.parent().context("저장할 폴더를 찾지 못했습니다.")?;
        let suffix = path.extension().and_then(|s| s.to_str()).context("확장자를 찾지 못했습니다.")?;
        let pending = Builder::new().prefix(".bookmanager-edit-").suffix(&format!(".{suffix}"))
            .tempfile_in(dir).context("저장 폴더에 임시 파일을 만들 수 없습니다.")?;
        if !edit(path, pending.path())? {return Ok(None);}
        let changed = identity(pending.path())?.context("변경된 파일을 찾을 수 없습니다.")?;
        ensure!(changed.size > 0, "결과 파일이 비어 있습니다.");
        sync_output(pending.path(), &stat)?;
        check(path, before)?;
        let rollback = if backup {
            let bak = dir.join("bak");
            if !bak.try_exists()? { fs::create_dir(&bak).context("백업 폴더를 만들 수 없습니다.")?; }
            ensure!(fs::symlink_metadata(&bak)?.is_dir(), "백업 폴더가 일반 폴더가 아닙니다.");
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            Builder::new().prefix(&format!("{stem}_")).rand_bytes(18).suffix(&format!(".{suffix}")).tempfile_in(bak)?
        } else {
            Builder::new().prefix(".bookmanager-restore-").tempfile_in(dir)?
        };
        let copied = fs::copy(path, rollback.path()).context("복구용 원본을 복사할 수 없습니다.")?;
        ensure!(copied == before.size, "원본 백업을 완료하지 못했습니다.");
        rollback.as_file().set_modified(stat.modified()?)?;
        rollback.as_file().sync_all().context("복구용 원본을 디스크에 저장할 수 없습니다.")?;
        check(path, before)?;
        Ok(Some(Self {
            path: path.to_owned(), before: before.clone(), pending: Some(pending), rollback: Some(rollback),
            installed: None, keep: backup,
            #[cfg(unix)]
            _lock: source,
        }))
    }

    pub fn numbered_backup(&mut self)->Result<Option<PathBuf>> {
        if !self.keep {return Ok(None);}
        let mut file=self.rollback.take().context("백업을 확인할 수 없습니다.")?;
        let parent=file.path().parent().context("백업 위치를 확인할 수 없습니다.")?.to_owned();
        let stem=self.path.file_stem().unwrap_or_default().to_string_lossy();
        let suffix=self.path.extension().unwrap_or_default().to_string_lossy();
        for i in 0..10_000 {
            let name=if i==0 {format!("{stem}.{suffix}")} else {format!("{stem}_{i}.{suffix}")};
            let path=parent.join(name);
            match file.persist_noclobber(&path) {
                Ok(handle)=>{
                    self.rollback=Some(NamedTempFile::from_parts(handle,tempfile::TempPath::try_from_path(&path)?));
                    return Ok(Some(path));
                }
                Err(e) if e.error.kind()==std::io::ErrorKind::AlreadyExists=>file=e.file,
                Err(e)=>return Err(e.error.into()),
            }
        }
        anyhow::bail!("같은 이름의 백업이 너무 많습니다.")
    }

    pub fn keep_backup_at(&mut self,path:&Path)->Result<()> {
        ensure!(path.parent()==self.path.parent() && path!=self.path,"원본 옆의 백업 위치를 확인하세요.");
        let file=self.rollback.take().context("백업을 찾을 수 없습니다.")?;
        let handle=file.persist_noclobber(path).map_err(|e|e.error).context("기존 백업을 덮어쓸 수 없습니다.")?;
        self.rollback=Some(NamedTempFile::from_parts(handle,tempfile::TempPath::try_from_path(path)?));
        self.keep=true;
        Ok(())
    }

    pub fn rollback_path(&self)->Result<&Path> {
        self.rollback.as_ref().map(|file|file.path()).context("복구할 파일이 없습니다.")
    }

    pub fn attempted(&self)->bool {self.pending.is_none()}

    pub(crate) fn backup_path(&self)->Option<PathBuf> {
        self.rollback.as_ref().filter(|_|self.keep).map(|v|v.path().to_path_buf())
    }

    pub fn install(&mut self) -> Result<Identity> {
        check(&self.path, &self.before)?;
        let temp = self.pending.take().context("이미 처리된 파일입니다.")?;
        let file = temp.persist(&self.path).map_err(|e|e.error).context("원본 교체 실패")?;
        let current = identity(&self.path);
        if let Ok(Some(after)) = current {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if let (Ok(now), Ok(saved)) = (self.path.symlink_metadata(), file.metadata())
                    && now.ino() == saved.ino() && now.dev() == saved.dev() {
                    self.installed = Some(after.clone());
                    return Ok(after);
                }
            }
            #[cfg(not(unix))]
            if file.metadata().is_ok_and(|m|m.len() == after.size) {
                self.installed = Some(after.clone());
                return Ok(after);
            }
        }
        self.retain_original();
        anyhow::bail!("교체 직후 파일이 변경됐습니다. 복구용 원본을 보관했습니다.")
    }

    fn retain_original(&mut self) {
        if let Some(original) = self.rollback.take() {
            let _ = original.keep();
        }
    }

    pub fn complete(mut self) {
        self.installed = None;
        if self.keep { self.retain_original(); }
    }

    pub fn restore(&mut self) -> Result<()> {
        if let Some(changed) = self.installed.take()
            && let Some(original) = self.rollback.take() {
            if check(&self.path, &changed).is_err() {
                let _ = original.keep();
                anyhow::bail!("교체 뒤 다른 변경이 있어 복구용 원본을 남겼습니다.");
            }
            if let Err(error) = original.persist(&self.path) {
                let _ = error.file.keep();
                anyhow::bail!("복원에 실패해 복구용 원본을 남겼습니다.");
            }
        }
        Ok(())
    }
}

impl Drop for Replacement {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modify(_: &Path, dest: &Path) -> Result<()> { Ok(fs::write(dest, b"after")?) }

    #[test]
    fn output_sync_requires_an_existing_file_and_keeps_its_contents() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let original = dir.path().join("원본.epub");
        let staged = dir.path().join("임시.epub");
        fs::write(&original, b"before")?;
        let stat = original.metadata()?;
        let err = sync_output(&staged, &stat).unwrap_err();
        assert_eq!(err.downcast_ref::<std::io::Error>().unwrap().kind(), std::io::ErrorKind::NotFound);
        assert!(!staged.exists());
        fs::write(&staged, b"complete output")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o200))?;
        }
        sync_output(&staged, &stat)?;
        assert_eq!(fs::read(&staged)?, b"complete output");
        assert_eq!(fs::read(&original)?, b"before");
        Ok(())
    }

    #[test]
    fn replace_requires_explicit_commit_and_preserves_the_optional_backup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.epub");
        fs::write(&path, b"before")?;
        for keep in [false, true] {
            let mut update = Replacement::prepare(&path, &identity(&path)?.unwrap(), keep, modify)?;
            assert_eq!(fs::read(&path)?, b"before");
            update.install()?;
            assert_eq!(fs::read(&path)?, b"after");
            drop(update);
            assert_eq!(fs::read(&path)?, b"before");
        }
        let mut update = Replacement::prepare(&path, &identity(&path)?.unwrap(), true, modify)?;
        update.install()?;
        update.complete();
        let copies = fs::read_dir(dir.path().join("bak"))?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(copies.len(), 1);
        assert_eq!(fs::read(copies[0].path())?, b"before");
        assert_eq!(fs::read(&path)?, b"after");
        Ok(())
    }

    #[test]
    fn reject_changes_during_preparation_or_before_commit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.pdf");
        fs::write(&path, b"original")?;
        let stage = |edit| Replacement::prepare(&path, &identity(&path)?.unwrap(), false, edit);
        let mut update = stage(modify as fn(&Path, &Path) -> Result<()>)?;
        fs::write(&path, b"concurrent edit")?;
        assert!(update.install().is_err());
        drop(update);
        let result = stage(|source, dest| {
            fs::write(source, b"newer")?;
            modify(source, dest)
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path)?, b"newer");
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}
