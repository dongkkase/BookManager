//! Stage every output beside its destination. Keep the original on its own
//! volume until the final catalogue transaction succeeds, including on error.
use super::engine::{Change,Plan,Version,check_parent,folded,label,move_exclusive,valid};
use crate::{import::{Identity,identity},profile,publication::replace::{check,sync_output},work::Progress};
use anyhow::{Context,Result,ensure};
use std::{collections::HashSet,fs,path::{Path,PathBuf}};
use tempfile::TempPath;

// A Windows indexer can briefly deny sharing just after an archive closes.
// Retry only lock conflicts, with the identity and no-overwrite checks inside each attempt.
fn retry_locked<T>(mut attempt: impl FnMut() -> Result<T>) -> Result<T> {
    #[cfg(windows)]
    for delay in [40, 80, 160, 320, 500] {
        use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
        match attempt() {
            Err(error) if matches!(error.downcast_ref::<std::io::Error>()
                .and_then(|e| e.raw_os_error()).map(|code| code as u32),
                Some(ERROR_LOCK_VIOLATION | ERROR_SHARING_VIOLATION)) => {
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                }
            other => return other,
        }
    }
    attempt()
}

struct Original {
    source:PathBuf,
    stamp:Identity,
    version:Version,
    saved:PathBuf,
    backup:bool,
    moved:bool,
    #[cfg(unix)]
    _lock:fs::File,
}

pub struct Output {
    pub path:PathBuf,
    pub pages:Option<usize>,
    pub page_map: Option<crate::publication::artwork::comic::Map>,
    temp:Option<TempPath>,
    version:Version,
    installed:bool,
}

#[derive(Default)]
pub struct Batch {
    originals:Vec<Original>,
    changed:Vec<Change>,
    pub outputs:Vec<Output>,
    names:HashSet<PathBuf>,
    sources:HashSet<PathBuf>,
    dirs:Vec<PathBuf>,
    complete:bool,
}

impl Batch {
    pub(crate) fn journal(root: &Path) -> Result<PathBuf> {
        let path = root.join("outputs.pending.json");
        ensure!(!path.try_exists()? && !path.is_symlink(),
            "이전 파일 작업의 outputs.pending.json을 먼저 확인하세요.\n{}", path.display());
        Ok(path)
    }

    pub(crate) fn create_parent(&mut self,path:&Path)->Result<PathBuf> {
        ensure!(path.is_absolute() && path.to_str().is_some()
            && !path.components().any(|c|c==std::path::Component::ParentDir),"경로를 확인하세요.");
        let mut missing=Vec::new();
        for parent in path.ancestors().skip(1) {
            if parent.try_exists()? {break;}
            ensure!(valid(&label(parent)) && !parent.is_symlink() && missing.len()<64,"저장 폴더를 확인하세요.");
            missing.push(parent.to_owned());
        }
        for folder in missing.into_iter().rev() {
            check_parent(&folder)?;
            fs::create_dir(&folder)?;
            self.dirs.push(folder);
        }
        super::engine::verified_parent(path)
    }

    pub fn stage(&mut self,source:&Path,stamp:&Identity,dest:&Path,pages:Option<usize>,
        build:impl FnOnce(&Path)->Result<()>)->Result<&Path> {
        ensure!(valid(&label(dest)) && self.names.insert(folded(dest)),"같은 출력 경로나 잘못된 파일명입니다.");
        let folder = self.create_parent(dest)?;
        check_parent(source)?;
        check(source,stamp)?;
        let stat=source.symlink_metadata()?;
        ensure!(source!=dest || !stat.permissions().readonly(),"읽기 전용 파일입니다.");
        ensure!(source==dest || identity(dest)?.is_none(),"같은 이름의 파일이 이미 있습니다.");
        let suffix=dest.extension().and_then(|s|s.to_str()).context("저장 확장자를 확인하세요.")?;
        let temp=tempfile::Builder::new().prefix(".bm-output-").suffix(&format!(".{suffix}"))
            .tempfile_in(folder).context("저장 폴더에 임시 파일을 만들 수 없습니다.")?.into_temp_path();
        build(&temp)?;
        retry_locked(|| sync_output(&temp, &stat))?;
        let version = retry_locked(|| Version::read(&temp))?;
        ensure!(!version.folder && version.size()>0,"빈 파일은 저장하지 않습니다.");
        check(source,stamp)?;
        self.outputs.push(Output{path:dest.to_owned(),pages,page_map:None,temp:Some(temp),version,installed:false});
        Ok(self.outputs.last().unwrap().temp.as_deref().unwrap())
    }

    /// Record the one-to-one path used by reading lists. Additional volumes get
    /// their own new catalog entries and never inherit an unrelated history.
    pub fn replace(&mut self,source:&Path,stamp:&Identity,first:&Path,backup:bool)->Result<()> {
        // Staging has finished on the workers. Include the original name
        // when a lock or a backup fails on the coordinator.
        self.reserve_original(source, stamp, first, backup)
            .map_err(|e| anyhow::anyhow!("{} · {e:#}", label(source)))
    }

    fn reserve_original(&mut self, source: &Path, stamp: &Identity, first: &Path, backup: bool) -> Result<()> {
        check_parent(source)?;
        check(source,stamp)?;
        ensure!(self.sources.insert(folded(source)) && self.names.contains(&folded(first)),
            "입력 파일과 결과 파일의 연결을 확인하세요.");
        ensure!(!source.symlink_metadata()?.permissions().readonly(),"읽기 전용 파일입니다.");
        let version = retry_locked(|| Version::read(source))?;
        #[cfg(unix)]
        let lock={
            use std::os::unix::fs::MetadataExt;
            let file=fs::File::open(source)?;
            ensure!(file.metadata()?.nlink()==1,"하드 링크가 연결된 파일입니다.");
            file.try_lock().context("다른 창에서 파일을 사용 중입니다.")?;
            file
        };
        let dir=source.parent().context("원본 폴더를 확인하세요.")?;
        let id=uuid::Uuid::new_v4();
        let saved=if backup {
            let folder=dir.join("bak");
            let name=label(source);
            let mut place=folder.join(&name);
            self.create_parent(&place).context("백업 폴더를 준비할 수 없습니다.")?;
            ensure!(folder.symlink_metadata().context("백업 위치 확인 실패")?.is_dir(), "백업 위치 bak가 폴더가 아닙니다.");
            if place.try_exists().context("기존 백업 확인 실패")? || self.names.contains(&folded(&place)) || !valid(&name) {
                let ext=source.extension().unwrap_or_default().to_string_lossy();
                let stem=source.file_stem().unwrap_or_default().to_string_lossy().chars().take(64).collect::<String>();
                place=folder.join(format!("{stem}_{id}.{ext}"));
            }
            place
        } else {dir.join(format!(".bm-original-{id}"))};
        ensure!(identity(&saved)?.is_none() && self.names.insert(folded(&saved)),"원본 보관 경로가 겹칩니다.");
        if source!=first {
            self.changed.push(Change{from:source.to_owned(),to:first.to_owned(),version:version.clone()});
        }
        self.originals.push(Original{source:source.to_owned(),stamp:stamp.clone(),version,saved,backup,moved:false,
            #[cfg(unix)]
            _lock:lock,
        });
        Ok(())
    }

    // An archive and all of its volumes enter the transaction together.
    // Only the coordinator may reserve originals and publish the transaction.
    pub(crate) fn join_stages(&mut self,mut part:Batch)->Result<()> {
        ensure!(self.names.is_disjoint(&part.names) && self.sources.is_disjoint(&part.sources),
            "작업에 중복된 경로가 있습니다.");
        self.names.extend(part.names.drain());
        self.sources.extend(part.sources.drain());
        self.originals.append(&mut part.originals);
        self.changed.append(&mut part.changed);
        self.outputs.append(&mut part.outputs);
        self.dirs.append(&mut part.dirs);
        Ok(())
    }

    pub fn discard_last(&mut self) {
        if let Some(out)=self.outputs.pop() {self.names.remove(&folded(&out.path));}
    }

    pub fn plan(&self)->Plan {Plan::new(self.changed.clone())}

    pub fn check(&self,protected:&[&Path])->Result<()> {
        ensure!(!self.outputs.is_empty(),"저장할 파일이 없습니다.");
        for path in self.originals.iter().flat_map(|o|[&o.source,&o.saved]).chain(self.outputs.iter().map(|o|&o.path)) {
            check_parent(path)?;
            let key=folded(path);
            ensure!(!protected.iter().any(|dir|key.starts_with(folded(dir))),"앱 데이터 폴더는 변경할 수 없습니다.");
        }
        for o in &self.originals {
            retry_locked(|| {
                check(&o.source, &o.stamp)?;
                o.version.check(&o.source)
            }).with_context(|| format!("{} · 저장 전 원본 확인 실패", label(&o.source)))?;
            ensure!(!o.saved.try_exists()?, "원본 보관 위치에 파일이 생겼습니다.\n{}", o.saved.display());
        }
        for o in &self.outputs {
            ensure!(self.sources.contains(&folded(&o.path)) || !o.path.try_exists()?,
                "저장 위치에 파일이 생겼습니다.\n{}", o.path.display());
            let temp = o.temp.as_deref().context("작업 파일을 확인하세요.")?;
            retry_locked(|| o.version.check(temp)).with_context(|| format!("{} · 압축 결과 확인 실패", label(&o.path)))?;
        }
        Ok(())
    }

    fn install(&mut self,p:&Progress)->Result<()> {
        for o in &mut self.originals {
            retry_locked(|| {
                ensure!(!p.stopped(), "작업 중단");
                check(&o.source, &o.stamp)?;
                move_exclusive(&o.source, &o.saved)
            }).with_context(|| format!("{} · 원본 보관 실패", label(&o.source)))?;
            o.moved=true;
            retry_locked(|| o.version.check(&o.saved)).with_context(|| format!("{} · 보관한 원본 확인 실패", label(&o.source)))?;
        }
        let total=self.outputs.len();
        for (i,o) in self.outputs.iter_mut().enumerate() {
            ensure!(!p.stopped(),"작업 중단");
            p.mark("저장 위치 확인",&label(&o.path),i,total);
            retry_locked(|| {
                ensure!(!p.stopped(), "작업 중단");
                let temp = o.temp.as_deref().context("저장할 파일을 찾지 못했습니다.")?;
                o.version.check(temp)?;
                // Use the verified sibling directory for both arguments to MoveFileExW.
                let target = temp.with_file_name(o.path.file_name().context("저장할 파일명을 확인하세요.")?);
                let staged = o.temp.take().context("저장할 파일을 찾지 못했습니다.")?;
                if let Err(error) = staged.persist_noclobber(target) {
                    o.temp = Some(error.path);
                    return Err(error.error.into());
                }
                Ok(())
            }).with_context(|| format!("{} · 결과 파일 저장 실패", label(&o.path)))?;
            o.installed=true;
            retry_locked(|| o.version.check(&o.path)).with_context(|| format!("{} · 저장한 파일 확인 실패", label(&o.path)))?;
        }
        Ok(())
    }

    fn rollback(&mut self, progress: Option<&Progress>) -> bool {
        let mut ok=true;
        for o in self.outputs.iter_mut().rev().filter(|o|o.installed) {
            if retry_locked(|| {
                o.version.check(&o.path)?;
                Ok(fs::remove_file(&o.path)?)
            }).is_err() {ok=false;}
            else {o.installed=false;}
        }
        for o in self.originals.iter_mut().rev().filter(|o|o.moved) {
            if retry_locked(|| {
                o.version.check(&o.saved)?;
                move_exclusive(&o.saved, &o.source)
            }).is_err() {ok=false;}
            else {
                o.moved = false;
                // On macOS a move back changes ctime. Refresh only the original we
                // moved and verified, while its lock is still held. A later edit
                // will still fail the exact stamp check on the next attempt.
                if let Some(p) = progress && let Ok(Some(after)) = identity(&o.source)
                    && after != o.stamp && o.version.check(&o.source).is_ok() {
                    p.restored_archive(&o.source, &o.stamp, after);
                }
            }
        }
        ok
    }

    pub fn publish(mut self,root:&Path,p:&Progress,commit:impl FnOnce(&[Output])->Result<()>)->Result<bool> {
        let journal = Self::journal(root)?;
        let data=serde_json::to_vec(&serde_json::json!({
            "originals":self.originals.iter().map(|o|(&o.source,&o.saved,&o.version,o.backup)).collect::<Vec<_>>(),
            "outputs":self.outputs.iter().map(|o|(&o.path,&o.version)).collect::<Vec<_>>(),
        }))?;
        ensure!(data.len()<=128<<20,"작업 목록을 나눠 주세요.");
        profile::publish(&journal, &data)
            .with_context(|| format!("작업 복구 기록을 저장하지 못했습니다.\n{}", journal.display()))?;
        if let Err(err)=self.install(p).and_then(|()|{
            ensure!(p.finish(),"작업 중단");
            commit(&self.outputs)
        }) {
            if !self.rollback(Some(p)) {
                return Err(err).with_context(|| format!("원본 복구가 끝나지 않았습니다. 다음 파일을 확인하세요.\n{}", journal.display()));
            }
            if let Err(cleanup) = retry_locked(|| Ok(fs::remove_file(&journal)?)) {
                return Err(err).with_context(|| format!("원본 복구 후 작업 기록 정리 실패 · {cleanup:#}\n{}", journal.display()));
            }
            return Err(err);
        }
        self.complete=true;
        let mut warning=false;
        for o in self.originals.iter().filter(|o|!o.backup) {
            if retry_locked(|| {
                o.version.check(&o.saved)?;
                Ok(fs::remove_file(&o.saved)?)
            }).is_err() {warning=true;}
        }
        if !warning {warning=retry_locked(|| Ok(fs::remove_file(&journal)?)).is_err();}
        Ok(warning)
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        if !self.complete {
            self.rollback(None);
            self.outputs.clear();
            for dir in self.dirs.iter().rev() {let _=fs::remove_dir(dir);}
        }
    }
}

#[test]
fn long_archive_paths_publish_and_roll_back_under_the_original_spelling() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?;
    #[cfg(windows)]
    let base = PathBuf::from(base.to_string_lossy().trim_start_matches(r"\\?\"));
    let mut folder = base.join("로컬 서재");
    for _ in 0..5 { folder.push("shelf".repeat(11)); }
    fs::create_dir_all(&folder)?;
    let source = folder.join("모험 03권.zip");
    let output = folder.join("(미완) 모험/모험★ 03권.cbz");
    let backup = folder.join("bak/모험 03권.zip");
    let root = base.join("profile");
    fs::write(&source, b"original")?;
    for rollback in [true, false] {
        let stamp = identity(&source)?.unwrap();
        let mut part = Batch::default();
        part.stage(&source, &stamp, &output, None, |file| Ok(fs::write(file, b"converted")?))?;
        part.replace(&source, &stamp, &output, true)?;
        let mut batch = Batch::default();
        batch.join_stages(part)?;
        batch.check(&[&root])?;
        let result = batch.publish(&root, &Progress::default(), |_| {
            assert_eq!(fs::read(&output)?, b"converted");
            assert_eq!(fs::read(&backup)?, b"original");
            ensure!(!rollback, "catalog failure");
            Ok(())
        });
        if rollback {
            assert_eq!(result.unwrap_err().to_string(), "catalog failure");
            assert_eq!(fs::read(&source)?, b"original");
            assert!(!output.exists() && !backup.exists());
        } else {
            assert!(!result?);
            assert!(!source.exists());
            assert_eq!(fs::read(&output)?, b"converted");
            assert_eq!(fs::read(&backup)?, b"original");
        }
        assert!(!root.join("outputs.pending.json").exists());
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_archive_retries_only_the_temporary_sharing_violation() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("작업.zip");
    let target = temp.path().join("완료.cbz");
    fs::write(&source, b"original")?;
    let mut guard = Some(fs::OpenOptions::new().read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(&source)?);
    let mut attempts = 0;
    retry_locked(|| {
        attempts += 1;
        let moved = move_exclusive(&source, &target);
        drop(guard.take());
        moved
    })?;
    assert_eq!(attempts, 2);
    fs::write(&source, b"new")?;
    attempts = 0;
    assert!(retry_locked(|| {
        attempts += 1;
        move_exclusive(&source, &target)
    }).is_err());
    assert_eq!(attempts, 1);
    assert_eq!(fs::read(&source)?, b"new");
    assert_eq!(fs::read(&target)?, b"original");
    Ok(())
}

#[test]
fn read_only_source_can_be_exported_but_not_replaced()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let dir=tmp.path().canonicalize()?;
    let source=dir.join("읽기 전용.zip");
    let export=dir.join("변환.cbz");
    fs::write(&source,b"original")?;
    let permissions=source.metadata()?.permissions();
    let mut locked=permissions.clone();
    locked.set_readonly(true);
    fs::set_permissions(&source,locked)?;
    let stamp=identity(&source)?.unwrap();
    let mut batch=Batch::default();
    let err=batch.stage(&source,&stamp,&source,None,|_|panic!("read-only input must not be rewritten")).unwrap_err();
    assert!(err.to_string().contains("읽기 전용"));
    let staged=batch.stage(&source,&stamp,&export,None,|file|Ok(fs::write(file,b"converted")?))?;
    assert_eq!(fs::read(staged)?,b"converted");
    assert!(batch.replace(&source,&stamp,&export,false).is_err());
    drop(batch);
    assert!(source.metadata()?.permissions().readonly());
    fs::set_permissions(&source,permissions)?;
    assert_eq!(fs::read(&source)?,b"original");
    assert_eq!(fs::read_dir(&dir)?.count(),1);
    Ok(())
}

#[test]
fn failed_backup_names_the_source_and_keeps_the_existing_file() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let book = dir.join("한글 03권.zip");
    fs::write(&book, b"original")?;
    fs::write(dir.join("bak"), b"unrelated")?;
    let stamp = identity(&book)?.unwrap();
    let mut batch = Batch::default();
    batch.stage(&book, &stamp, &book, None, |file| Ok(fs::write(file, b"edited")?))?;
    let error = batch.replace(&book, &stamp, &book, true).unwrap_err().to_string();
    assert!(error.contains("한글 03권.zip") && error.contains("백업"), "{error}");
    drop(batch);
    assert_eq!(fs::read(&book)?, b"original");
    assert_eq!(fs::read(dir.join("bak"))?, b"unrelated");
    assert_eq!(fs::read_dir(&dir)?.count(), 2);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_locked_volume_is_identified_before_any_original_is_moved() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let mut batch = Batch::default();
    for n in 1..=3 {
        let book = dir.join(format!("시리즈／한글 {n}권.zip"));
        fs::write(&book, [n])?;
        let stamp = identity(&book)?.unwrap();
        batch.stage(&book, &stamp, &book, None, |file| Ok(fs::write(file, b"edited")?))?;
        if n == 3 {
            let other = fs::File::open(&book)?;
            other.try_lock()?;
            let error = batch.replace(&book, &stamp, &book, false).unwrap_err().to_string();
            assert!(error.contains("시리즈／한글 3권.zip") && error.contains("사용 중"), "{error}");
        } else {
            batch.replace(&book, &stamp, &book, false)?;
        }
    }
    drop(batch);
    for n in 1..=3 {
        assert_eq!(fs::read(dir.join(format!("시리즈／한글 {n}권.zip")))?, [n]);
    }
    assert_eq!(fs::read_dir(&dir)?.count(), 3);
    Ok(())
}
