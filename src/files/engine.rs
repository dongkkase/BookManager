//! Keep the original names available for rollback until all the databases commit.
use std::{collections::{HashMap, HashSet}, fs, path::{Path,PathBuf}, time::SystemTime};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use crate::{profile, work::Progress};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Version {
    pub folder:bool,
    size:u64,
    modified:SystemTime,
    file:(u64,u64),
}

#[cfg(windows)]
fn file_id(path:&Path)->Result<(u64,u64)> {
    use std::os::windows::{io::AsRawHandle,fs::OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle,FILE_FLAG_BACKUP_SEMANTICS,FILE_FLAG_OPEN_REPARSE_POINT};
    let f=fs::OpenOptions::new().read(true).access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let mut info=std::mem::MaybeUninit::uninit();
    // The file handle stays live until the OS has filled the output structure.
    let info=unsafe {
        if GetFileInformationByHandle(f.as_raw_handle(),info.as_mut_ptr())==0 {
            return Err(std::io::Error::last_os_error().into());
        }
        info.assume_init()
    };
    Ok((u64::from(info.dwVolumeSerialNumber),u64::from(info.nFileIndexHigh)<<32 | u64::from(info.nFileIndexLow)))
}

impl Version {
    pub fn volume(&self)->u64 {self.file.0}
    pub fn size(&self)->u64 {self.size}

    pub fn read(path:&Path)->Result<Self> {
        let m=path.symlink_metadata()?;
        ensure!(m.is_file() || m.is_dir(),"일반 파일과 폴더만 변경할 수 있습니다.");
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(unix)]
        let file=(m.dev(),m.ino());
        #[cfg(windows)]
        let file=file_id(path)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(m.file_attributes() & 0x400 == 0,"연결된 경로는 변경할 수 없습니다.");
        }
        Ok(Self{folder:m.is_dir(),size:m.len(),modified:m.modified()?,file})
    }

    pub fn check(&self,path:&Path)->Result<()> {
        let current = Self::read(path).context("파일이 변경되었거나 접근할 수 없습니다. 다시 확인하세요.")?;
        ensure!(&current == self, "파일이 변경되었거나 접근할 수 없습니다. 다시 확인하세요.");
        Ok(())
    }
}

pub fn valid(name:&str)->bool {
    let stem=name.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    !name.trim().is_empty() && !name.ends_with(['.',' '])
        && !name.chars().any(|c|c.is_control() || "\\/:*?\"<>|".contains(c))
        && !matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"CONIN$"|"CONOUT$")
        && !((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len()==4
            && stem.as_bytes()[3].is_ascii_digit())
        && name.encode_utf16().count()<=255 && (cfg!(any(windows,target_os="macos")) || name.len()<=255)
}

pub fn label(path:&Path)->String {
    path.file_name().unwrap_or_default().to_string_lossy().nfc().collect()
}

pub fn folded(path:&Path)->PathBuf {
    let name=path.to_string_lossy().nfd().flat_map(char::to_lowercase).collect::<String>();
    #[cfg(windows)]
    let name=windows_comparison_name(name);
    PathBuf::from(name)
}

// canonicalize may add a verbatim drive or UNC prefix. Normalize both
// comparison keys, leaving the paths used for I/O and device names intact.
#[cfg(any(windows,test))]
fn windows_comparison_name(name:String)->String {
    if let Some(rest)=name.strip_prefix(r"\\?\") {
        if let Some(share)=rest.strip_prefix(r"unc\") {return format!(r"\\{share}");}
        if matches!(rest.as_bytes(),[b'a'..=b'z',b':',b'\\',..]) {
            return rest.to_owned();
        }
    }
    name
}

#[test]
fn windows_comparison_preserves_the_drive_and_network_share() {
    for (name,expected) in [(r"\\?\c:\books",r"c:\books"),(r"\\?\unc\nas\books",r"\\nas\books"),
        (r"\\nas\books",r"\\nas\books"),(r"\\?\volume{123}\books",r"\\?\volume{123}\books")] {
        assert_eq!(windows_comparison_name(name.into()),expected);
    }
    #[cfg(windows)]
    {
        assert_eq!(folded(Path::new(r"\\?\C:\책")),folded(Path::new(r"C:\책")));
        assert_eq!(folded(Path::new(r"\\?\UNC\NAS\책")),folded(Path::new(r"\\nas\책")));
        assert_ne!(folded(Path::new(r"\\?\UNC\NAS\책")),folded(Path::new(r"\\nas2\책")));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub from:PathBuf,
    pub to:PathBuf,
    pub version:Version,
}

impl Change {
    pub fn reverse(&self)->Self {
        Self {from:self.to.clone(),to:self.from.clone(),version:self.version.clone()}
    }
}

// Match whole components and only once, including swaps and Unicode spellings.
#[derive(Default, Clone)]
pub struct Remap {
    files:HashMap<PathBuf,PathBuf>,
    dirs:HashMap<PathBuf,PathBuf>,
    pub cleanup_warning:bool,
    pub refresh_warning:bool,
}

impl Remap {
    pub fn build(rows:&[Change])->Self {
        let mut map=Self::default();
        for row in rows {
            let keys=if row.version.folder {&mut map.dirs} else {&mut map.files};
            keys.insert(crate::snapshot::key(&row.from),row.to.clone());
        }
        map
    }

    pub fn find(&self,p:&Path)->Option<PathBuf> {
        let path=crate::snapshot::key(p);
        if let Some(file)=self.files.get(&path) {return Some(file.clone());}
        if self.dirs.is_empty() {return None;}
        for (i,prefix) in path.ancestors().enumerate() {
            if let Some(target)=self.dirs.get(prefix) {
                let mut new=target.clone();
                let parts=p.components();
                new.extend(parts.clone().skip(parts.count()-i));
                return Some(new);
            }
        }
        None
    }

    pub fn update(&self,path:&mut PathBuf) {
        if let Some(new)=self.find(path) {*path=new;}
    }
}

#[cfg(target_os="macos")]
pub fn move_exclusive(from:&Path,to:&Path)->Result<()> {
    use std::{ffi::CString,os::unix::ffi::OsStrExt};
    let from=CString::new(from.as_os_str().as_bytes())?;
    let to=CString::new(to.as_os_str().as_bytes())?;
    // Both paths are NUL terminated and the kernel checks exclusion during the rename.
    if unsafe {libc::renamex_np(from.as_ptr(),to.as_ptr(),libc::RENAME_EXCL)}!=0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(windows)]
pub fn move_exclusive(from:&Path,to:&Path)->Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |path: &Path| -> Result<Vec<u16>> {
        // Direct Win32 calls do not get std::fs's automatic long path prefix.
        let extended;
        let path = if path.as_os_str().len() >= 248 {
            extended = verified_parent(path)?.join(path.file_name().context("파일명을 확인하세요.")?);
            &extended
        } else { path };
        Ok(path.as_os_str().encode_wide().chain(Some(0)).collect())
    };
    let (from, to) = (wide(from)?, wide(to)?);
    // No replacement or copy flags. Both UTF-16 paths live for the entire call.
    if unsafe {windows_sys::Win32::Storage::FileSystem::MoveFileExW(from.as_ptr(),to.as_ptr(),0)}==0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(any(target_os="macos",windows)))]
pub fn move_exclusive(_from:&Path,_to:&Path)->Result<()> {
    anyhow::bail!("이 시스템은 안전한 이름 변경을 지원하지 않습니다.")
}

pub fn check_parent(path:&Path)->Result<()> {
    verified_parent(path).map(drop)
}

pub(super) fn verified_parent(path: &Path) -> Result<PathBuf> {
    let parent=path.parent().context("상위 폴더를 찾을 수 없습니다.")?;
    ensure!(path.is_absolute() && path.to_str().is_some()
        && !path.components().any(|c|c==std::path::Component::ParentDir),"경로를 확인하세요.");
    let resolved=parent.canonicalize()?;
    ensure!(folded(parent)==folded(&resolved) && !parent.is_symlink(),"링크를 거친 경로는 변경할 수 없습니다.");
    Ok(resolved)
}

#[derive(Serialize,Deserialize)]
pub struct Plan {
    pub id:String,
    pub rows:Vec<Change>,
    #[serde(default)]
    pub target:Option<PathBuf>,
    #[serde(default)]
    pub cleanup:Vec<PathBuf>,
    // Existing occupants renamed out of the way are part of rollback, not the user's move count.
    #[serde(skip)]
    pub(crate) preserved: Vec<usize>,
    // Only live selections from a rename or move dialog can extend the scope.
    // Folder merges expand to children, file selections are exact paths.
    #[serde(skip)]
    pub(crate) selected_folders: Vec<PathBuf>,
    #[serde(skip)]
    pub(crate) selected_paths: HashSet<PathBuf>,
}

impl Plan {
    pub fn new(rows:Vec<Change>)->Self {
        Self { id:uuid::Uuid::new_v4().to_string(), rows, target:None, cleanup:vec![], preserved:vec![], selected_folders:vec![], selected_paths:HashSet::new() }
    }

    #[cfg(test)]
    pub fn validate(&self,roots:&[PathBuf],protected:&[&Path],progress:&Progress)->Result<()> {
        self.validate_selection(roots, &HashSet::new(), protected, progress)
    }

    pub(crate) fn validate_selection(&self, roots: &[PathBuf], selected: &HashSet<usize>, protected: &[&Path],
        progress: &Progress) -> Result<()> {
        ensure!(!self.rows.is_empty() && self.rows.len()<=250_000,"변경하려는 항목 수를 확인하세요.");
        let mut sources=HashMap::new();
        let mut destinations=HashSet::new();
        let mut parents=HashSet::new();
        let mut folders=HashSet::new();
        let roots=roots.iter().map(|p|crate::snapshot::key(p)).collect::<Vec<_>>();
        for (i,row) in self.rows.iter().enumerate() {
            ensure!(!progress.stopped(),"중단");
            progress.mark("변경 전 확인",&label(&row.from),i,self.rows.len());
            let (from,to)=(&row.from,&row.to);
            for path in [from,to] {
                ensure!(path.file_name().is_some() && path.is_absolute() && path.to_str().is_some()
                    && !path.components().any(|c|c==std::path::Component::ParentDir),"경로를 확인하세요.");
                if parents.insert(path.parent().unwrap()) { check_parent(path)?; }
                ensure!(protected.iter().all(|p|{
                    let (a,b)=(folded(path),folded(p));
                    !a.starts_with(&b) && !b.starts_with(&a)
                }),"서재 데이터 폴더 또는 그 상위 폴더를 변경할 수 없습니다.");
            }
            let src=crate::snapshot::key(from);
            let dst=crate::snapshot::key(to);
            ensure!(selected.contains(&i) || roots.iter().any(|r| src.starts_with(r)) && (roots.iter().any(|r|dst.starts_with(r))
                || (row.version.folder && roots.contains(&src) && src.parent()==dst.parent())),
                "현재 등록된 서재의 경로만 변경할 수 있습니다.");
            ensure!(valid(&label(to)) && src!=dst,"새 이름을 확인하세요.");
            ensure!(sources.insert(folded(from),&row.version).is_none() && destinations.insert(folded(to)),
                "이름이 중복됩니다.");
            if row.version.folder {folders.insert(folded(from));}
            row.version.check(from)?;
        }
        for row in &self.rows {
            for p in [&row.from,&row.to] {
                ensure!(!folded(p).ancestors().skip(1).any(|parent|folders.contains(parent)),
                    "폴더와 하위 경로를 동시에 변경할 수 없습니다.");
            }
            if row.to.try_exists()? || row.to.is_symlink() {
                let version=Version::read(&row.to)?;
                ensure!(sources.get(&folded(&row.to))==Some(&&version),"이미 같은 이름이 있습니다.");
            }
        }
        Ok(())
    }

    fn slot(&self,i:usize)->PathBuf {
        self.rows[i].from.with_file_name(format!(".bm-{}-{i}",self.id))
    }

    pub fn execute<T>(&self,root:&Path,progress:&Progress,prepared:&mut super::copy::Prepared,commit:impl FnOnce()->Result<T>)->Result<T> {
        let journal=root.join("changes.pending.json");
        ensure!(!journal.try_exists()?,"완료되지 않은 경로 변경 기록을 먼저 확인하세요.");
        let data=serde_json::to_vec(self)?;
        ensure!(data.len()<=128*1024*1024,"경로 변경 기록이 너무 큽니다. 항목을 나눠서 변경하세요.");
        profile::publish(&journal,&data)?;
        let mut work=Staged{plan:self,prepared,staged:0,placed:0,settled:false};
        let outcome=work.transfer(progress).and_then(|_|commit());
        if outcome.is_err() && !work.restore() {
            anyhow::bail!("일부 경로를 복구하지 못했습니다. 앱 데이터 폴더의 changes.pending.json을 확인하세요.");
        }
        work.settled=true;
        if outcome.is_ok() {
            work.prepared.commit();
            for &i in work.prepared.copies.keys() {
                let slot=self.slot(i);
                if self.rows[i].version.check(&slot).is_err() || fs::remove_file(slot).is_err() {
                    return outcome;
                }
            }
        }
        let _=fs::remove_file(journal);
        outcome
    }
}

struct Staged<'a> {
    plan:&'a Plan,
    prepared:&'a mut super::copy::Prepared,
    staged:usize,
    placed:usize,
    settled:bool,
}

impl Staged<'_> {
    fn transfer(&mut self,progress:&Progress)->Result<()> {
        for (i,row) in self.plan.rows.iter().enumerate() {
            ensure!(!progress.stopped(),"중단");
            progress.mark("기존 이름 보관",&label(&row.from),i,self.plan.rows.len());
            row.version.check(&row.from)?;
            move_exclusive(&row.from,&self.plan.slot(i)).context("임시 이름을 만들 수 없습니다. 파일 잠금과 권한을 확인하세요.")?;
            self.staged+=1;
        }
        let mut preserved = self.plan.preserved.iter().copied().peekable();
        let total = self.plan.rows.len() - self.plan.preserved.len();
        let mut moved = 0;
        for (i,row) in self.plan.rows.iter().enumerate() {
            ensure!(!progress.stopped(),"중단");
            if preserved.next_if_eq(&i).is_none() {
                progress.mark("새 경로 적용",&label(&row.to),moved,total);
                moved += 1;
            }
            let expected=if let Some(copy)=self.prepared.copies.get_mut(&i) {
                copy.install(&row.to)?;
                &copy.version
            } else {
                move_exclusive(&self.plan.slot(i),&row.to).context("덮어쓰지 않고 변경할 수 없습니다. 경로를 확인하세요.")?;
                &row.version
            };
            self.placed+=1;
            expected.check(&row.to)?;
        }
        ensure!(progress.finish(),"중단");
        progress.mark("이력 및 서재 저장","",self.placed,self.placed);
        Ok(())
    }

    fn restore(&mut self)->bool {
        self.settled=true;
        let mut ok=true;
        for i in (0..self.placed).rev() {
            let row=&self.plan.rows[i];
            ok &= if let Some(copy)=self.prepared.copies.get(&i) {
                copy.version.check(&row.to).is_ok() && fs::remove_file(&row.to).is_ok()
            } else {row.version.check(&row.to).is_ok() && move_exclusive(&row.to,&self.plan.slot(i)).is_ok()};
        }
        for i in (0..self.staged).rev() {
            let row=&self.plan.rows[i];
            let temp=self.plan.slot(i);
            ok &= row.version.check(&temp).is_ok() && move_exclusive(&temp,&row.from).is_ok();
        }
        ok
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) { if !self.settled {self.restore();} }
}
