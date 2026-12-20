//! Manual and automatic records are independent. A manual null suppresses
//! automatic suggestions. Clearing that choice reveals the automatic record.
use super::key;
use crate::profile;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{collections::HashMap, path::Path};

pub const MANUAL:&str="bookmanager.authorProfiles";
pub const AUTO:&str="bookmanager.authorProfiles.automatic";
const DATABASE:&str="Authors.sqlite";

#[derive(Default,Debug,Serialize,Deserialize,Clone,PartialEq,Eq)]
#[serde(default,rename_all="camelCase")]
pub struct Profile {
    pub name:String,
    pub birth_date:String,
    pub death_date:String,
    pub description:String,
    pub top_work:String,
    pub works:Vec<String>,
    pub alternate_names:Vec<String>,
    pub provider:String,
    pub id:String,
    pub entity_id:String,
    pub source_url:String,
    pub photo_url:String,
    pub image_source_url:String,
    pub image_artist:String,
    pub image_license:String,
    pub photo:String,
    pub verified:Option<bool>,
}

pub fn plain(text:&str,max:usize)->String {
    text.trim().chars().filter(|&c|!c.is_control() || c=='\n').take(max).collect()
}

impl Profile {
    fn decode(data:&Value) -> Option<Self> {
        let field=|name:&str|max_text(&data[name]);
        let list=|name:&str|data[name].as_array().into_iter().flatten().take(32).map(max_text)
            .filter(|v|!v.is_empty()).collect::<Vec<_>>();
        let name=field("name");
        if name.is_empty() {return None;}
        let stored=if data["photoOverride"].is_object() {&data["photoOverride"]} else {&data["storedPhoto"]};
        let photo=stored["id"].as_str().filter(|s|s.len()==64 && s.bytes().all(|b|b.is_ascii_hexdigit()))
            .map_or(String::new(),|s|format!("legacy:{s}"));
        let image=|name:&str|if stored[name].as_str().is_some_and(|s|!s.is_empty()) {
            max_text(&stored[name])
        } else {field(name)};
        Some(Self {
            name,birth_date:field("birthDate"),death_date:field("deathDate"),description:field("description"),
            top_work:field("topWork"),works:list("works"),alternate_names:if data["alternateNames"].is_array() {
                list("alternateNames")
            } else {list("aliases")},provider:field("provider"),id:field("id"),entity_id:field("entityId"),
            source_url:field("sourceUrl"),photo_url:field("photoUrl"),image_source_url:image("imageSourceUrl"),
            image_artist:image("imageArtist"),image_license:image("imageLicense"),photo,
            verified:data["authorVerified"].as_bool(),
        })
    }
}

fn max_text(value:&Value)->String {plain(value.as_str().unwrap_or_default(),1000)}

#[derive(Clone,Default)]
pub struct Automatic {
    pub info: Option<Profile>,
    pub expires: i64,
    pub failed: bool,
}

#[derive(Default)]
pub struct Profiles {
    pub manual:HashMap<String,Option<Profile>>,
    pub automatic:HashMap<String,Automatic>,
    revisions:HashMap<String,i64>,
    pub error:bool,
    pub scope:Option<[u8;32]>,
    pub(super) lookup:bool,
}

#[derive(Clone)]
pub enum Update {
    Manual(Option<Profile>),
    Restore,
    Automatic(Automatic),
}

impl Profiles {
    pub fn imported(manual:Value,automatic:Value)->Self {
        let mut data=Self::default();
        for (name,value) in manual.as_object().into_iter().flatten() {
            let name=key(name);
            let profile=Profile::decode(value);
            if !name.is_empty() && (value.is_null() || profile.is_some()) {data.manual.insert(name,profile);}
        }
        for (name,value) in automatic.as_object().into_iter().flatten() {
            let name=key(name);
            let profile=Profile::decode(&value["profile"]);
            let (Some(checked),Some(expires))=(value["checkedAt"].as_i64(),value["expiresAt"].as_i64()) else {continue;};
            if name.is_empty() || checked<0 || expires<=checked || !value["profile"].is_null() && profile.is_none()
                || profile.as_ref().is_some_and(|p|matches!(p.provider.as_str(),"local"|"naver"))
                || value["profile"]["photoOverride"].is_object() {continue;}
            data.automatic.insert(name,Automatic { info:profile,expires:if value["version"]==2 {expires} else {0},
                failed:value["failed"]==true });
        }
        data
    }

    pub fn current(&self,name:&str)->Option<&Profile> {
        let k=key(name);
        match self.manual.get(&k) {
            Some(profile)=>profile.as_ref(),
            None=>self.automatic.get(&k)?.info.as_ref(),
        }
    }

    pub fn revision(&self,k:&str)->i64 {self.revisions.get(k).copied().unwrap_or_default()}

    pub fn apply(&mut self,k:String,change:Update,revision:i64) {
        self.revisions.insert(k.clone(),revision);
        match change {
            Update::Manual(value)=>{self.manual.insert(k,value);}
            Update::Restore=>{self.manual.remove(&k);}
            Update::Automatic(item)=>{self.automatic.insert(k,item);}
        }
    }

    pub fn overlay(&mut self,root:&Path)->Result<()> {
        let Some(db)=connection(root,false)? else {return Ok(());};
        if let Some(scope)=self.scope {self.lookup=allowed(&db,&scope)?;}
        let mut query=db.prepare("SELECT name,manual,automatic,expires,failed,revision FROM author_profiles")?;
        let mut rows=query.query([])?;
        while let Some(row)=rows.next()? {
            let name:String=row.get(0)?;
            self.revisions.insert(name.clone(),row.get(5)?);
            if let Some(text)=row.get::<_,Option<String>>(1)? {
                if text.is_empty() {self.manual.remove(&name);}
                else { self.manual.insert(name.clone(),serde_json::from_str(&text)?); }
            }
            if let Some(text)=row.get::<_,Option<String>>(2)? {
                self.automatic.insert(name,Automatic {info:serde_json::from_str(&text)?,expires:row.get(3)?,failed:row.get(4)?});
            }
        }
        Ok(())
    }
}

fn connection(root:&Path,write:bool)->Result<Option<Connection>> {
    let path=root.join(DATABASE);
    if !write && !path.try_exists()? {return Ok(None);}
    ensure!(!root.is_symlink() && !path.is_symlink(),"저자 프로필 저장 경로를 확인하세요.");
    let db=if write {
        profile::ensure_private(root)?;
        profile::open_private(&path)?;
        let db=Connection::open(&path)?;
        db.execute_batch("PRAGMA trusted_schema=OFF;
            CREATE TABLE IF NOT EXISTS author_profiles(
                name TEXT PRIMARY KEY,manual TEXT,automatic TEXT,expires INTEGER,failed INTEGER,revision INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS author_lookup(scope BLOB PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS photos(id TEXT PRIMARY KEY,author TEXT NOT NULL,png BLOB NOT NULL);")?;
        db
    } else {
        Connection::open_with_flags(&path,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?
    };
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cache_size=-1024;")?;
    Ok(Some(db))
}

pub fn photo(root:&Path,id:&str)->Result<Vec<u8>> {
    if let Some(legacy)=id.strip_prefix("legacy:") {
        ensure!(legacy.len()==64 && legacy.bytes().all(|v|v.is_ascii_hexdigit()),"저자 사진 식별자를 확인하세요.");
        let folder=profile::source().context("기존 데이터 위치가 없습니다.")?.join("author-photos");
        ensure!(folder.symlink_metadata()?.is_dir(),"저자 사진 폴더를 확인하세요.");
        return super::photo::bytes(&folder.join(format!("{legacy}.png")));
    }
    let db=connection(root,false)?.context("저장한 사진이 없습니다.")?;
    Ok(db.query_row("SELECT png FROM photos WHERE id=?1 AND length(png)<=16777216",[id],|row|row.get(0))?)
}

fn allowed(db:&Connection,scope:&[u8;32])->Result<bool> {
    if !db.table_exists(None,"author_lookup")? {return Ok(false);}
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM author_lookup WHERE scope=?1)",[scope.as_slice()],|r|r.get(0))?)
}

pub(super) fn set_lookup(root:&Path,scope:&[u8;32],enabled:bool)->Result<()> {
    let db=connection(root,true)?.context("저장소를 열 수 없습니다.")?;
    if enabled {
        db.execute("INSERT OR IGNORE INTO author_lookup(scope) VALUES(?1)",[scope.as_slice()])?;
    } else {db.execute("DELETE FROM author_lookup WHERE scope=?1",[scope.as_slice()])?;}
    Ok(())
}

pub(super) fn can_lookup(root:&Path,scope:&[u8;32],k:&str,revision:i64)->Result<bool> {
    let Some(db)=connection(root,false)? else {return Ok(false);};
    if !allowed(&db,scope)? {return Ok(false);}
    let current=db.query_row("SELECT revision,COALESCE(manual,'')='' FROM author_profiles WHERE name=?1",[k],
        |r|Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?))).optional()?.unwrap_or((0,true));
    Ok(current==(revision,true))
}

pub(super) fn save_automatic(root:&Path,k:&str,revision:i64,change:&Automatic,image:Option<&[u8]>,scope:&[u8;32])->Result<()> {
    persist(root,k,revision,&Update::Automatic(change.clone()),image,Some(scope))
}

pub fn save(root:&Path,k:&str,revision:i64,change:&Update,image:Option<&[u8]>)->Result<()> {
    persist(root,k,revision,change,image,None)
}

fn persist(root:&Path,k:&str,revision:i64,change:&Update,image:Option<&[u8]>,scope:Option<&[u8;32]>)->Result<()> {
    ensure!(!k.is_empty(),"저자 이름이 필요합니다.");
    let mut db=connection(root,true)?.context("저장소를 열 수 없습니다.")?;
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(scope)=scope {
        ensure!(allowed(&tx,scope)?,"저자 자동 조회가 꺼졌습니다.");
        let manual:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM author_profiles WHERE name=?1 AND manual!='')",[k],|r|r.get(0))?;
        ensure!(!manual,"직접 저장한 정보가 우선합니다.");
    }
    tx.execute("INSERT OR IGNORE INTO author_profiles(name,revision) VALUES(?1,0)",[k])?;
    let count=tx.execute("UPDATE author_profiles SET revision=revision+1 WHERE name=?1 AND revision=?2",params![k,revision])?;
    ensure!(count==1,"다른 창에서 저자 정보를 변경했습니다. F5로 다시 확인하세요.");
    let info=match change {
        Update::Manual(value)=>{
            tx.execute("UPDATE author_profiles SET manual=?2 WHERE name=?1",params![k,serde_json::to_string(&value)?])?;
            value.as_ref()
        }
        Update::Restore=>{
            tx.execute("UPDATE author_profiles SET manual='' WHERE name=?1",[k])?;
            None
        }
        Update::Automatic(record)=>{
            tx.execute("UPDATE author_profiles SET automatic=?2,expires=?3,failed=?4 WHERE name=?1",
                params![k,serde_json::to_string(&record.info)?,record.expires,record.failed])?;
            record.info.as_ref()
        }
    };
    if let Some(png)=image {
        let id=&info.context("프로필이 없습니다.")?.photo;
        ensure!(uuid::Uuid::parse_str(id).is_ok() && png.len()<=16<<20 && png.starts_with(b"\x89PNG\r\n\x1a\n"),"사진을 확인하세요.");
        tx.execute("INSERT INTO photos(id,author,png) VALUES(?1,?2,?3)",params![id,k,png])?;
    }
    let mut ids=Vec::new();
    for column in ["manual","automatic"] {
        let value=tx.query_row(&format!("SELECT {column} FROM author_profiles WHERE name=?1"),[k],
            |row|row.get::<_,Option<String>>(0)).optional()?.flatten();
        let id=value.as_deref().and_then(|v|serde_json::from_str::<Profile>(v).ok()).map_or(String::new(),|p|p.photo);
        ids.push(id);
    }
    tx.execute("DELETE FROM photos WHERE author=?1 AND id NOT IN (?2,?3)",params![k,ids[0],ids[1]])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn import_manual_overrides_and_clear_keep_automatic_distinct_and_versioned()->Result<()> {
        let dir=tempfile::tempdir()?;
        let root=dir.path().join("profile");
        let load=||->Result<Profiles>{
            let mut p=Profiles::imported(json!({" Author ":{"name":"표시","birthDate":"1902","aliases":["A"]}}),
                json!({"author":{"profile":{"name":"자동","provider":"wikidata"},"checkedAt":2,"expiresAt":4,"version":2}}));
            p.overlay(&root)?;
            Ok(p)
        };
        assert_eq!(load()?.current("author").unwrap().alternate_names,["A"]);
        save(&root,"author",0,&Update::Manual(None),None)?;
        assert!(load()?.current("author").is_none());
        assert!(save(&root,"author",0,&Update::Restore,None).is_err());
        save(&root,"author",1,&Update::Restore,None)?;
        let data=load()?;
        assert_eq!(data.current("AUTHOR").unwrap().name,"자동");
        assert_eq!(data.revision("author"),2);
        assert!(photo(&root,"legacy:../path").is_err());
        Ok(())
    }
}
