//! Editor-wide settings are initially read from legacy2. The first native edit
//! publishes an independent, compatible library. Existing manuscripts carry
//! their own copies of style definitions and resources.
use super::*;
use crate::{profile,import::{identity,Identity}};
use serde::de::DeserializeOwned;
use std::{fs,io::Write};

mod paragraph;
mod style;
pub(crate) use style::Style;
mod template;
pub(crate) use paragraph::Format;
pub(crate) use template::Template;
#[cfg(test)]
mod tests;

pub(crate) trait Entry:Clone+Serialize+DeserializeOwned {
    const FILE:&'static str;
    const KEY:&'static str;
    const LIMIT:usize;
    const ID:&'static str;
    fn id(&self)->&str;
    fn name(&self)->&str;
    fn description(&self)->&str;
    fn validate(&self)->Result<()>;
    fn assets(&self)->&[Asset] {&[]}
}

#[derive(Clone)]
pub(crate) struct Library<T> {
    pub records:Vec<T>,
    pub revision:u64,
    native:PathBuf,
    source:PathBuf,
    stamp:Option<Identity>,
}

pub(crate) type Resources=HashMap<String,Arc<[u8]>>;

struct Pending(Vec<(PathBuf,Identity)>);
impl Drop for Pending {
    fn drop(&mut self) {
        for (file,before) in self.0.drain(..) {
            if identity(&file).ok().flatten()==Some(before) && !file.is_symlink() {let _=fs::remove_file(file);}
        }
    }
}

fn assets<T:Entry>(rows:&[T])->Result<HashMap<&str,&Asset>> {
    let mut out=HashMap::new();
    for row in rows {
        for item in row.assets() {
            if let Some(previous)=out.insert(item.id.as_str(),item) {
                ensure!(previous==item,"공유 중인 자료의 정보가 서로 다릅니다.");
            }
        }
    }
    Ok(out)
}

fn check_entries<T:Entry>(items:&[T])->Result<()> {
    ensure!(items.len()<=100,"사용자 항목은 최대 100개까지 저장할 수 있습니다.");
    let mut ids=HashSet::new();
    let mut names=HashSet::new();
    for item in items {
        let id=item.id();
        let raw=id.strip_prefix(T::ID).context("저장된 항목의 ID를 확인하세요.")?;
        ensure!(raw.len()==36 && Uuid::parse_str(raw).is_ok() && ids.insert(id),"사용자 항목의 ID를 확인하세요.");
        ensure!(!item.name().trim().is_empty() && item.name().encode_utf16().count()<=80 &&
            item.description().encode_utf16().count()<=240,"이름은 1~80자, 설명은 240자까지 입력하세요.");
        ensure!(names.insert(item.name().trim().to_lowercase()),"같은 이름을 사용하고 있습니다.");
        item.validate()?;
    }
    ensure!(assets(items)?.values().map(|a|a.size).sum::<usize>()<=256<<20,"보관함의 자료가 256 MiB를 넘습니다.");
    Ok(())
}

impl<T:Entry> Library<T> {
    pub fn load(store:&Store)->Result<Self> {
        let native=store.root.clone();
        ensure!(!native.is_symlink(),"편집기 저장 위치를 확인하세요.");
        let mut source=native.clone();
        if !native.join(T::FILE).try_exists()? && let Some(legacy)=&store.legacy
            && !legacy.is_symlink() && legacy.join(T::FILE).try_exists()? {
            source=legacy.clone();
        }
        let path=source.join(T::FILE);
        ensure!(!path.is_symlink(),"사용자 설정 파일이 링크입니다.");
        let (revision,records,stamp)=if path.try_exists()? {
            let (data,stamp)=recovery::read(&path,T::LIMIT)?;
            let mut value:Value=serde_json::from_slice(&data).context("보관함을 읽을 수 없습니다. 원래 파일을 유지합니다.")?;
            let revision=value["revision"].as_u64().context("보관함 버전을 확인하세요.")?;
            ensure!(value["version"]==1 && revision<=9_007_199_254_740_991,"지원하는 보관함 형식이 아닙니다.");
            let records:Vec<T>=serde_json::from_value(value[T::KEY].take())?;
            check_entries(&records)?;
            (revision,records,Some(stamp))
        } else {(0,vec![],None)};
        Ok(Self{records,revision,native,source,stamp})
    }

    pub fn current(&self)->Result<()> {
        ensure!(identity(&self.source.join(T::FILE))?==self.stamp && !self.source.is_symlink()
            && (self.native==self.source || !self.native.join(T::FILE).try_exists()?),
            "다른 창에서 보관함이 변경됐습니다. 다시 열어 주세요.");
        Ok(())
    }

    fn asset(&self,item:&Asset)->Result<Arc<[u8]>> {
        let dir=self.source.join("template-assets");
        ensure!(!self.source.is_symlink() && !dir.is_symlink(),"자료 폴더가 링크입니다.");
        let (data,_)=recovery::read(&dir.join(item.filename()),SINGLE)?;
        item.verify(&data)?;
        Ok(data.into())
    }

    pub fn resources(&self,row:&T)->Result<Resources> {
        self.current()?;
        let values=row.assets().iter().map(|a|Ok((a.id.clone(),self.asset(a)?))).collect::<Result<_>>()?;
        self.current()?;
        Ok(values)
    }

    fn persist(&mut self,next:Vec<T>,data:&Resources)->Result<()> {
        check_entries(&next)?;
        let revision=self.revision+1;
        ensure!(revision<=9_007_199_254_740_991,"보관함 버전을 확인하세요.");
        let bytes=serde_json::to_vec(&json!({"version":1,"revision":revision,(T::KEY):next}))?;
        ensure!(bytes.len()<=T::LIMIT,"보관함 파일의 허용 크기를 넘습니다.");
        profile::ensure_private(&self.native)?;
        let lock=profile::open_private(&self.native.join(".presets-lock"))?;
        lock.try_lock().context("다른 창에서 보관함을 저장 중입니다.")?;
        self.current()?;
        let old=assets(&self.records)?;
        let keep=assets(&next)?;
        let dir=self.native.join("template-assets");
        if !keep.is_empty() || !old.is_empty() {profile::ensure_private(&dir)?;}
        let mut pending=Pending(vec![]);
        for (&id,&item) in &keep {
            let saved=old.get(id).copied();
            if let Some(prev)=saved {
                ensure!(item==prev,"기존 자료를 다른 내용으로 바꿀 수 없습니다.");
                if self.source==self.native {
                    ensure!(identity(&dir.join(prev.filename()))?.is_some_and(|i|i.size==prev.size as u64),
                        "보관한 자료가 변경됐습니다.");
                    continue;
                }
            }
            let buffer=if saved.is_some() {self.asset(item)?} else {data.get(id).context("보관할 자료가 없습니다.")?.clone()};
            item.verify(&buffer)?;
            let dest=dir.join(item.filename());
            let mut file=tempfile::NamedTempFile::new_in(&dir)?;
            file.write_all(&buffer)?;
            file.as_file().sync_all()?;
            file.persist_noclobber(&dest)?;
            pending.0.push((dest.clone(),identity(&dest)?.context("저장한 자료를 확인할 수 없습니다.")?));
        }
        self.current()?;
        let path=self.native.join(T::FILE);
        profile::publish(&path,&bytes)?;
        pending.0.clear();
        if self.source==self.native {
            for (key,item) in old {
                if !keep.contains_key(key) {
                    let path=dir.join(item.filename());
                    if !path.is_symlink() && path.metadata().is_ok_and(|i|i.is_file() && i.len()==item.size as u64) {
                        let _=fs::remove_file(path);
                    }
                }
            }
        }
        self.stamp=identity(&path)?;
        self.records=next;
        self.revision=revision;
        self.source=self.native.clone();
        Ok(())
    }

    pub fn save(&mut self,item:T,data:&Resources)->Result<usize> {
        let mut next=self.records.clone();
        let index=if let Some(i)=next.iter().position(|v|v.id()==item.id()) {next[i]=item;i}
            else {next.push(item);next.len()-1};
        self.persist(next,data)?;
        Ok(index)
    }

    pub fn remove(&mut self,i:usize)->Result<()> {
        let mut next=self.records.clone();
        ensure!(i<next.len(),"삭제할 항목을 선택하세요.");
        next.remove(i);
        self.persist(next,&Resources::new())
    }
}
